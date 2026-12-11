"""Automatic memory for LLM clients (Hindsight-style wrappers).

``wrap_openai`` / ``wrap_anthropic`` return a proxy around an existing OpenAI / Anthropic client
object (sync or async; duck-typed -- neither SDK is a dependency). Each
``chat.completions.create(...)`` / ``messages.create(...)`` call:

1. recalls memories relevant to the last user message from ``bank``,
2. injects them into the system prompt,
3. calls the real client,
4. retains the exchange (user message + assistant reply) in ``bank``.

Memory failures (recall *or* retain) are logged and never break the LLM call. Per-call overrides:
pass ``engram_user_id=`` / ``engram_bank=`` to ``create``; they are stripped before the real call.
"""

from __future__ import annotations

import asyncio
import inspect
import logging
from collections.abc import Mapping, Sequence
from typing import Any, Optional, Union

from .client import AsyncEngram, Engram

__all__ = ["wrap_openai", "wrap_anthropic", "format_memories"]

log = logging.getLogger("engram_client.integrations")

EngramLike = Union[Engram, AsyncEngram]

DEFAULT_HEADER = "Relevant long-term memories (from engram). Use them if helpful; they may be outdated:"


# ---------------------------------------------------------------------------
# small duck-typing helpers
# ---------------------------------------------------------------------------


def _get(obj: Any, key: str, default: Any = None) -> Any:
    if isinstance(obj, Mapping):
        return obj.get(key, default)
    return getattr(obj, key, default)


def _text_of(content: Any) -> str:
    """Flatten OpenAI/Anthropic message content (string or list of parts) to text."""
    if content is None:
        return ""
    if isinstance(content, str):
        return content
    if isinstance(content, Sequence):
        parts = []
        for part in content:
            if isinstance(part, str):
                parts.append(part)
                continue
            ptype = _get(part, "type")
            text = _get(part, "text")
            if isinstance(text, str) and ptype in (None, "text", "input_text", "output_text"):
                parts.append(text)
        return "\n".join(p for p in parts if p)
    return str(content)


def _last_user_text(messages: Any) -> str:
    if not messages:
        return ""
    for msg in reversed(list(messages)):
        if _get(msg, "role") == "user":
            return _text_of(_get(msg, "content")).strip()
    return ""


def format_memories(texts: Sequence[str], header: str = DEFAULT_HEADER) -> str:
    return header + "\n" + "\n".join(f"- {t}" for t in texts)


def _memory_line(mem: Any) -> str:
    text = _get(mem, "text", "")
    when = _get(mem, "occurred_start") or None
    return f"{text} ({str(when)[:10]})" if when else str(text)


def _looks_async(client: Any, fn: Any) -> bool:
    if inspect.iscoroutinefunction(fn) or inspect.iscoroutinefunction(getattr(fn, "__wrapped__", None)):
        return True
    return type(client).__name__.startswith("Async")


# ---------------------------------------------------------------------------
# memory hook
# ---------------------------------------------------------------------------


class _Hook:
    def __init__(
        self,
        engram: EngramLike,
        bank: str,
        *,
        user_id: Optional[str],
        agent_id: Optional[str],
        top_k: int,
        max_tokens: Optional[int],
        context: str,
        tags: Optional[Sequence[str]],
        recall: bool,
        retain: bool,
        header: str,
    ) -> None:
        self.engram = engram
        self.bank = bank
        self.user_id = user_id
        self.agent_id = agent_id
        self.top_k = top_k
        self.max_tokens = max_tokens
        self.context = context
        self.tags = list(tags) if tags else None
        self.do_recall = recall
        self.do_retain = retain
        self.header = header
        self.engram_is_async = isinstance(engram, AsyncEngram) or inspect.iscoroutinefunction(
            getattr(engram, "recall", None)
        )

    @staticmethod
    def pop_overrides(kwargs: dict[str, Any]) -> dict[str, Any]:
        return {
            "bank": kwargs.pop("engram_bank", None),
            "user_id": kwargs.pop("engram_user_id", None),
        }

    # -- request shapes --

    def _recall_args(self, query: str, ov: Mapping[str, Any]) -> tuple[tuple, dict]:
        user_id = ov.get("user_id") or self.user_id
        kw: dict[str, Any] = {"top_k": self.top_k}
        if self.max_tokens:
            kw["max_tokens"] = self.max_tokens
        if user_id:
            kw["filter"] = {"user_id": user_id}
        return (ov.get("bank") or self.bank, query), kw

    def _retain_args(self, user: str, assistant: Optional[str], ov: Mapping[str, Any]) -> tuple[tuple, dict]:
        messages = [{"role": "user", "content": user}]
        if assistant:
            messages.append({"role": "assistant", "content": assistant})
        kw: dict[str, Any] = {"messages": messages, "context": self.context}
        user_id = ov.get("user_id") or self.user_id
        if user_id:
            kw["user_id"] = user_id
        if self.agent_id:
            kw["agent_id"] = self.agent_id
        if self.tags:
            kw["tags"] = self.tags
        return (ov.get("bank") or self.bank,), kw

    def _block(self, resp: Any) -> Optional[str]:
        results = _get(resp, "results") or []
        lines = [_memory_line(_get(hit, "memory")) for hit in results]
        lines = [line for line in lines if line]
        return format_memories(lines, self.header) if lines else None

    # -- sync --

    def recall_sync(self, query: str, ov: Mapping[str, Any]) -> Optional[str]:
        if not (self.do_recall and query):
            return None
        try:
            args, kw = self._recall_args(query, ov)
            return self._block(self.engram.recall(*args, **kw))
        except Exception as exc:  # noqa: BLE001 - memory must never break the LLM call
            log.warning("engram recall failed: %s", exc)
            return None

    def retain_sync(self, user: str, assistant: Optional[str], ov: Mapping[str, Any]) -> None:
        if not (self.do_retain and user):
            return
        try:
            args, kw = self._retain_args(user, assistant, ov)
            self.engram.retain(*args, **kw)
        except Exception as exc:  # noqa: BLE001
            log.warning("engram retain failed: %s", exc)

    # -- async --

    async def _run(self, method: str, args: tuple, kw: dict) -> Any:
        fn = getattr(self.engram, method)
        if self.engram_is_async:
            return await fn(*args, **kw)
        return await asyncio.to_thread(fn, *args, **kw)

    async def recall_async(self, query: str, ov: Mapping[str, Any]) -> Optional[str]:
        if not (self.do_recall and query):
            return None
        try:
            args, kw = self._recall_args(query, ov)
            return self._block(await self._run("recall", args, kw))
        except Exception as exc:  # noqa: BLE001
            log.warning("engram recall failed: %s", exc)
            return None

    async def retain_async(self, user: str, assistant: Optional[str], ov: Mapping[str, Any]) -> None:
        if not (self.do_retain and user):
            return
        try:
            args, kw = self._retain_args(user, assistant, ov)
            await self._run("retain", args, kw)
        except Exception as exc:  # noqa: BLE001
            log.warning("engram retain failed: %s", exc)


class _Passthrough:
    """Forward every attribute not explicitly overridden to the wrapped object."""

    def __init__(self, inner: Any) -> None:
        object.__setattr__(self, "_inner", inner)

    def __getattr__(self, name: str) -> Any:
        return getattr(self._inner, name)

    def __setattr__(self, name: str, value: Any) -> None:
        if name.startswith("_engram") or name == "_inner":
            object.__setattr__(self, name, value)
        else:
            setattr(self._inner, name, value)

    def __repr__(self) -> str:
        return f"<engram-wrapped {self._inner!r}>"


class _Creator(_Passthrough):
    """Shared create() orchestration; subclasses define injection + reply extraction."""

    def __init__(self, inner: Any, hook: _Hook, is_async: bool) -> None:
        super().__init__(inner)
        self._engram_hook = hook
        self._engram_async = is_async

    def _engram_query(self, kwargs: Mapping[str, Any]) -> str:
        return _last_user_text(kwargs.get("messages"))

    def _engram_inject(self, kwargs: dict[str, Any], block: str) -> None:  # pragma: no cover
        raise NotImplementedError

    def _engram_reply(self, resp: Any) -> Optional[str]:  # pragma: no cover
        raise NotImplementedError

    def _engram_reply_safe(self, resp: Any, kwargs: Mapping[str, Any]) -> Optional[str]:
        if kwargs.get("stream"):
            return None  # streamed replies are not captured; the user turn is still retained
        try:
            return self._engram_reply(resp)
        except Exception:  # noqa: BLE001
            return None

    def create(self, *args: Any, **kwargs: Any) -> Any:
        hook = self._engram_hook
        ov = hook.pop_overrides(kwargs)
        if self._engram_async:
            return self._engram_acreate(args, kwargs, ov)
        if hook.engram_is_async:
            raise TypeError("a sync LLM client needs a sync Engram client (got AsyncEngram)")
        query = self._engram_query(kwargs)
        block = hook.recall_sync(query, ov)
        if block:
            self._engram_inject(kwargs, block)
        resp = self._inner.create(*args, **kwargs)
        if inspect.isawaitable(resp):  # async client not detected up front
            return self._engram_finish(resp, query, kwargs, ov)
        hook.retain_sync(query, self._engram_reply_safe(resp, kwargs), ov)
        return resp

    async def _engram_finish(self, pending: Any, query: str, kwargs: dict, ov: dict) -> Any:
        resp = await pending
        self._engram_hook.retain_sync(query, self._engram_reply_safe(resp, kwargs), ov)
        return resp

    async def _engram_acreate(self, args: tuple, kwargs: dict[str, Any], ov: dict) -> Any:
        hook = self._engram_hook
        query = self._engram_query(kwargs)
        block = await hook.recall_async(query, ov)
        if block:
            self._engram_inject(kwargs, block)
        resp = self._inner.create(*args, **kwargs)
        if inspect.isawaitable(resp):
            resp = await resp
        await hook.retain_async(query, self._engram_reply_safe(resp, kwargs), ov)
        return resp


# ---------------------------------------------------------------------------
# OpenAI
# ---------------------------------------------------------------------------


class _OpenAICompletions(_Creator):
    def _engram_inject(self, kwargs: dict[str, Any], block: str) -> None:
        messages = list(kwargs.get("messages") or [])
        if messages and _get(messages[0], "role") in ("system", "developer"):
            first = messages[0]
            role = _get(first, "role")
            content = _get(first, "content")
            if isinstance(content, str) or content is None:
                new_content: Any = f"{content}\n\n{block}" if content else block
            else:
                new_content = list(content) + [{"type": "text", "text": block}]
            extra = dict(first) if isinstance(first, Mapping) else {}
            extra.update({"role": role, "content": new_content})
            messages[0] = extra
        else:
            messages.insert(0, {"role": "system", "content": block})
        kwargs["messages"] = messages

    def _engram_reply(self, resp: Any) -> Optional[str]:
        choices = _get(resp, "choices") or []
        if not choices:
            return None
        message = _get(choices[0], "message")
        return _text_of(_get(message, "content")) or None


class _OpenAIChat(_Passthrough):
    def __init__(self, inner: Any, hook: _Hook, is_async: bool) -> None:
        super().__init__(inner)
        self._engram_completions = _OpenAICompletions(inner.completions, hook, is_async)

    @property
    def completions(self) -> Any:
        return self._engram_completions


class _OpenAIProxy(_Passthrough):
    def __init__(self, inner: Any, hook: _Hook, is_async: bool) -> None:
        super().__init__(inner)
        self._engram_chat = _OpenAIChat(inner.chat, hook, is_async)
        self._engram_hook = hook

    @property
    def chat(self) -> Any:
        return self._engram_chat

    @property
    def engram(self) -> EngramLike:
        return self._engram_hook.engram


# ---------------------------------------------------------------------------
# Anthropic
# ---------------------------------------------------------------------------


class _AnthropicMessages(_Creator):
    def _engram_inject(self, kwargs: dict[str, Any], block: str) -> None:
        system = kwargs.get("system")
        if not system:
            kwargs["system"] = block
        elif isinstance(system, str):
            kwargs["system"] = f"{system}\n\n{block}"
        else:
            kwargs["system"] = list(system) + [{"type": "text", "text": block}]

    def _engram_reply(self, resp: Any) -> Optional[str]:
        return _text_of(_get(resp, "content")) or None


class _AnthropicProxy(_Passthrough):
    def __init__(self, inner: Any, hook: _Hook, is_async: bool) -> None:
        super().__init__(inner)
        self._engram_messages = _AnthropicMessages(inner.messages, hook, is_async)
        self._engram_hook = hook

    @property
    def messages(self) -> Any:
        return self._engram_messages

    @property
    def engram(self) -> EngramLike:
        return self._engram_hook.engram


# ---------------------------------------------------------------------------
# public API
# ---------------------------------------------------------------------------


def _make_hook(engram: EngramLike, bank: str, **kw: Any) -> _Hook:
    return _Hook(engram, bank, **kw)


def wrap_openai(
    client: Any,
    engram: EngramLike,
    bank: str,
    user_id: Optional[str] = None,
    top_k: int = 8,
    *,
    agent_id: Optional[str] = None,
    max_tokens: Optional[int] = None,
    context: str = "chat conversation",
    tags: Optional[Sequence[str]] = None,
    recall: bool = True,
    retain: bool = True,
    header: str = DEFAULT_HEADER,
    is_async: Optional[bool] = None,
) -> Any:
    """Wrap an ``openai.OpenAI`` / ``openai.AsyncOpenAI`` (or compatible) client with engram memory.

    ``is_async`` is auto-detected (``AsyncOpenAI`` or a coroutine ``create``); pass it to override.
    """
    hook = _make_hook(
        engram,
        bank,
        user_id=user_id,
        agent_id=agent_id,
        top_k=top_k,
        max_tokens=max_tokens,
        context=context,
        tags=tags,
        recall=recall,
        retain=retain,
        header=header,
    )
    if is_async is None:
        is_async = _looks_async(client, client.chat.completions.create)
    if not is_async and hook.engram_is_async:
        raise TypeError("wrap_openai: a sync OpenAI client needs a sync Engram client")
    return _OpenAIProxy(client, hook, is_async)


def wrap_anthropic(
    client: Any,
    engram: EngramLike,
    bank: str,
    user_id: Optional[str] = None,
    top_k: int = 8,
    *,
    agent_id: Optional[str] = None,
    max_tokens: Optional[int] = None,
    context: str = "chat conversation",
    tags: Optional[Sequence[str]] = None,
    recall: bool = True,
    retain: bool = True,
    header: str = DEFAULT_HEADER,
    is_async: Optional[bool] = None,
) -> Any:
    """Wrap an ``anthropic.Anthropic`` / ``anthropic.AsyncAnthropic`` (or compatible) client."""
    hook = _make_hook(
        engram,
        bank,
        user_id=user_id,
        agent_id=agent_id,
        top_k=top_k,
        max_tokens=max_tokens,
        context=context,
        tags=tags,
        recall=recall,
        retain=retain,
        header=header,
    )
    if is_async is None:
        is_async = _looks_async(client, client.messages.create)
    if not is_async and hook.engram_is_async:
        raise TypeError("wrap_anthropic: a sync Anthropic client needs a sync Engram client")
    return _AnthropicProxy(client, hook, is_async)
