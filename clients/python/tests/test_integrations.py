from __future__ import annotations

import json
from types import SimpleNamespace
from typing import Any

import httpx
import pytest

from engram_client import AsyncEngram, Engram
from engram_client.integrations import wrap_anthropic, wrap_openai

from .conftest import MEMORY, RETAIN_RESPONSE


# ---------------------------------------------------------------------------
# fake engram server
# ---------------------------------------------------------------------------


class FakeServer:
    def __init__(self, fail_recall: bool = False, fail_retain: bool = False) -> None:
        self.fail_recall = fail_recall
        self.fail_retain = fail_retain
        self.recalls: list[dict] = []
        self.retains: list[dict] = []

    def __call__(self, request: httpx.Request) -> httpx.Response:
        body = json.loads(request.content) if request.content else None
        if request.url.path.endswith("/recall"):
            self.recalls.append({"path": request.url.path, **body})
            if self.fail_recall:
                return httpx.Response(500, json={"error": {"code": "internal", "message": "db down"}})
            return httpx.Response(200, json={"results": [{"memory": MEMORY, "score": 0.9, "sources": []}],
                                             "total_tokens": 10})
        if request.url.path.endswith("/retain"):
            self.retains.append({"path": request.url.path, **body})
            if self.fail_retain:
                return httpx.Response(502, json={"error": {"code": "llm_error", "message": "llm down"}})
            return httpx.Response(200, json=RETAIN_RESPONSE)
        return httpx.Response(404, json={"error": {"code": "not_found", "message": "?"}})


def sync_engram(server: FakeServer) -> Engram:
    return Engram("http://e.test", transport=httpx.MockTransport(server))


def async_engram(server: FakeServer) -> AsyncEngram:
    return AsyncEngram("http://e.test", transport=httpx.MockTransport(server))


# ---------------------------------------------------------------------------
# fake LLM SDKs
# ---------------------------------------------------------------------------


class FakeOpenAICompletions:
    def __init__(self) -> None:
        self.calls: list[dict] = []

    def create(self, **kwargs: Any) -> Any:
        self.calls.append(kwargs)
        return SimpleNamespace(choices=[SimpleNamespace(message=SimpleNamespace(role="assistant", content="Hi Alice!"))])


class FakeOpenAI:
    def __init__(self) -> None:
        self.chat = SimpleNamespace(completions=FakeOpenAICompletions())
        self.models = SimpleNamespace(list=lambda: ["gpt-x"])
        self.api_key = "sk-test"


class AsyncFakeOpenAICompletions(FakeOpenAICompletions):
    async def create(self, **kwargs: Any) -> Any:  # type: ignore[override]
        return FakeOpenAICompletions.create(self, **kwargs)


class AsyncFakeOpenAI:
    def __init__(self) -> None:
        self.chat = SimpleNamespace(completions=AsyncFakeOpenAICompletions())


class FakeAnthropicMessages:
    def __init__(self) -> None:
        self.calls: list[dict] = []

    def create(self, **kwargs: Any) -> Any:
        self.calls.append(kwargs)
        return {"role": "assistant", "content": [{"type": "text", "text": "Hello from Claude"}]}


class FakeAnthropic:
    def __init__(self) -> None:
        self.messages = FakeAnthropicMessages()


class AsyncFakeAnthropic:
    """Async client whose create is *not* a coroutine function (returns an awaitable)."""

    def __init__(self) -> None:
        inner = FakeAnthropicMessages()

        async def _do(kwargs: dict) -> Any:
            return inner.create(**kwargs)

        self.messages = SimpleNamespace(calls=inner.calls, create=lambda **kw: _do(kw))


# ---------------------------------------------------------------------------
# OpenAI
# ---------------------------------------------------------------------------


def test_openai_sync_recall_inject_retain() -> None:
    server = FakeServer()
    raw = FakeOpenAI()
    client = wrap_openai(raw, sync_engram(server), "bank1", user_id="u1", top_k=5)

    original = [{"role": "system", "content": "You are helpful."}, {"role": "user", "content": "Who runs Acme?"}]
    resp = client.chat.completions.create(model="gpt-x", messages=original)

    assert resp.choices[0].message.content == "Hi Alice!"
    # recall
    assert server.recalls == [{"path": "/v1/banks/bank1/recall", "query": "Who runs Acme?", "top_k": 5,
                               "filter": {"user_id": "u1"}}]
    # injected into the existing system prompt, caller's list untouched
    sent = raw.chat.completions.calls[0]["messages"]
    assert sent[0]["role"] == "system"
    assert sent[0]["content"].startswith("You are helpful.\n\n")
    assert "Alice is the CTO of Acme. (2026-12-07)" in sent[0]["content"]
    assert sent[1] == original[1]
    assert original[0]["content"] == "You are helpful."
    # retain
    assert server.retains == [{
        "path": "/v1/banks/bank1/retain",
        "messages": [{"role": "user", "content": "Who runs Acme?"}, {"role": "assistant", "content": "Hi Alice!"}],
        "context": "chat conversation",
        "user_id": "u1",
    }]
    # passthrough of other attributes
    assert client.models.list() == ["gpt-x"]
    assert client.api_key == "sk-test"


def test_openai_inserts_system_message_and_handles_parts() -> None:
    server = FakeServer()
    raw = FakeOpenAI()
    client = wrap_openai(raw, sync_engram(server), "b")
    client.chat.completions.create(
        model="m",
        messages=[{"role": "user", "content": [{"type": "text", "text": "part one"}, {"type": "image_url"}]}],
    )
    sent = raw.chat.completions.calls[0]["messages"]
    assert sent[0]["role"] == "system" and "Alice is the CTO" in sent[0]["content"]
    assert server.recalls[0]["query"] == "part one"
    assert "filter" not in server.recalls[0]


def test_openai_memory_failures_do_not_break_call(caplog: pytest.LogCaptureFixture) -> None:
    server = FakeServer(fail_recall=True, fail_retain=True)
    raw = FakeOpenAI()
    client = wrap_openai(raw, sync_engram(server), "b")
    resp = client.chat.completions.create(model="m", messages=[{"role": "user", "content": "hi"}])
    assert resp.choices[0].message.content == "Hi Alice!"
    assert raw.chat.completions.calls[0]["messages"] == [{"role": "user", "content": "hi"}]
    assert len(server.retains) == 1
    assert "recall failed" in caplog.text and "retain failed" in caplog.text


def test_openai_unreachable_engram() -> None:
    def down(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("refused", request=request)

    raw = FakeOpenAI()
    client = wrap_openai(raw, Engram(transport=httpx.MockTransport(down)), "b")
    assert client.chat.completions.create(messages=[{"role": "user", "content": "x"}]).choices


def test_openai_overrides_and_stream() -> None:
    server = FakeServer()
    raw = FakeOpenAI()
    client = wrap_openai(raw, sync_engram(server), "b", user_id="u1", tags=["chat"], agent_id="bot")
    client.chat.completions.create(messages=[{"role": "user", "content": "x"}], stream=True,
                                   engram_user_id="u2", engram_bank="other")
    assert "engram_user_id" not in raw.chat.completions.calls[0]
    assert server.recalls[0]["path"] == "/v1/banks/other/recall"
    assert server.recalls[0]["filter"] == {"user_id": "u2"}
    # streaming: only the user turn is retained
    assert server.retains[0]["messages"] == [{"role": "user", "content": "x"}]
    assert server.retains[0]["user_id"] == "u2" and server.retains[0]["tags"] == ["chat"]
    assert server.retains[0]["agent_id"] == "bot"


def test_openai_no_user_message_skips_memory() -> None:
    server = FakeServer()
    raw = FakeOpenAI()
    wrap_openai(raw, sync_engram(server), "b").chat.completions.create(
        messages=[{"role": "system", "content": "s"}])
    assert server.recalls == [] and server.retains == []


async def test_openai_async_client_with_async_engram() -> None:
    server = FakeServer()
    raw = AsyncFakeOpenAI()
    client = wrap_openai(raw, async_engram(server), "b", user_id="u")
    resp = await client.chat.completions.create(model="m", messages=[{"role": "user", "content": "hello"}])
    assert resp.choices[0].message.content == "Hi Alice!"
    assert "Alice is the CTO" in raw.chat.completions.calls[0]["messages"][0]["content"]
    assert server.retains[0]["messages"][1] == {"role": "assistant", "content": "Hi Alice!"}


async def test_openai_async_client_with_sync_engram() -> None:
    server = FakeServer()
    raw = AsyncFakeOpenAI()
    client = wrap_openai(raw, sync_engram(server), "b")
    await client.chat.completions.create(messages=[{"role": "user", "content": "hello"}])
    assert len(server.recalls) == 1 and len(server.retains) == 1


def test_sync_client_with_async_engram_rejected() -> None:
    with pytest.raises(TypeError):
        wrap_openai(FakeOpenAI(), async_engram(FakeServer()), "b")


# ---------------------------------------------------------------------------
# Anthropic
# ---------------------------------------------------------------------------


def test_anthropic_sync() -> None:
    server = FakeServer()
    raw = FakeAnthropic()
    client = wrap_anthropic(raw, sync_engram(server), "b", user_id="u1", top_k=3)
    resp = client.messages.create(model="claude", max_tokens=100, system="Be brief.",
                                  messages=[{"role": "user", "content": "Who runs Acme?"}])
    assert resp["content"][0]["text"] == "Hello from Claude"
    sent = raw.messages.calls[0]
    assert sent["system"].startswith("Be brief.\n\n") and "Alice is the CTO" in sent["system"]
    assert sent["max_tokens"] == 100
    assert server.recalls[0]["top_k"] == 3
    assert server.retains[0]["messages"] == [
        {"role": "user", "content": "Who runs Acme?"},
        {"role": "assistant", "content": "Hello from Claude"},
    ]


def test_anthropic_system_variants() -> None:
    server = FakeServer()
    raw = FakeAnthropic()
    client = wrap_anthropic(raw, sync_engram(server), "b")
    client.messages.create(messages=[{"role": "user", "content": "q"}])
    assert "Alice is the CTO" in raw.messages.calls[0]["system"]
    client.messages.create(system=[{"type": "text", "text": "S"}], messages=[{"role": "user", "content": "q"}])
    blocks = raw.messages.calls[1]["system"]
    assert blocks[0] == {"type": "text", "text": "S"} and "Alice is the CTO" in blocks[1]["text"]


def test_anthropic_retain_failure_is_swallowed() -> None:
    server = FakeServer(fail_retain=True)
    raw = FakeAnthropic()
    resp = wrap_anthropic(raw, sync_engram(server), "b").messages.create(
        messages=[{"role": "user", "content": "q"}])
    assert resp["content"][0]["text"] == "Hello from Claude"


async def test_anthropic_async_detected_by_class_name() -> None:
    server = FakeServer()
    raw = AsyncFakeAnthropic()
    client = wrap_anthropic(raw, async_engram(server), "b")
    resp = await client.messages.create(messages=[{"role": "user", "content": "q"}])
    assert resp["content"][0]["text"] == "Hello from Claude"
    assert len(server.retains) == 1 and server.retains[0]["messages"][1]["content"] == "Hello from Claude"


async def test_undetected_async_client_still_retains() -> None:
    server = FakeServer()
    inner = FakeAnthropicMessages()

    async def _do(kw: dict) -> Any:
        return inner.create(**kw)

    raw = SimpleNamespace(messages=SimpleNamespace(create=lambda **kw: _do(kw)))  # looks sync
    client = wrap_anthropic(raw, sync_engram(server), "b")
    resp = await client.messages.create(messages=[{"role": "user", "content": "q"}])
    assert resp["content"][0]["text"] == "Hello from Claude"
    assert server.retains[0]["messages"][1]["content"] == "Hello from Claude"
