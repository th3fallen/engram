"""mem0-compatible facade.

Existing mem0 code can switch to engram by changing only the import::

    # from mem0 import MemoryClient
    from engram_client.mem0 import MemoryClient

    m = MemoryClient(host="http://127.0.0.1:8888")
    m.add([{"role": "user", "content": "I'm vegetarian"}], user_id="alice")
    m.search("what can alice eat?", user_id="alice")

All calls hit engram's mem0-compatible routes (``/memories``, ``/search``, ``/reset``) and return
plain dicts / lists exactly like mem0 does. Pass ``bank_id=`` to target a bank other than the
server's default bank.
"""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any, Optional, Union

from .client import DEFAULT_BASE_URL, AsyncEngram, Engram, _Request, _compact, _seg

__all__ = ["Memory", "MemoryClient", "AsyncMemory", "AsyncMemoryClient"]

MessagesLike = Union[str, Mapping[str, Any], list]


def _norm_messages(messages: MessagesLike) -> list[dict[str, Any]]:
    if isinstance(messages, str):
        return [{"role": "user", "content": messages}]
    if isinstance(messages, Mapping):
        return [dict(messages)]
    return [dict(m) for m in messages]


class _Mem0Routes:
    """Request builders shared by the sync and async facades."""

    bank_id: Optional[str]
    _client: Any

    def _q(self, **params: Any) -> Optional[dict[str, Any]]:
        q = _compact(bank_id=self.bank_id, **params)
        return q or None

    def _c(self, req: _Request) -> Any:
        return self._client._call(req)

    def add(
        self,
        messages: MessagesLike,
        user_id: Optional[str] = None,
        agent_id: Optional[str] = None,
        run_id: Optional[str] = None,
        metadata: Optional[Mapping[str, Any]] = None,
        infer: bool = True,
        **kwargs: Any,
    ) -> dict[str, Any]:
        """Extract and store memories from ``messages`` -> ``{"results": [{"id","memory","event"}]}``."""
        body = _compact(
            messages=_norm_messages(messages),
            user_id=user_id,
            agent_id=agent_id,
            run_id=run_id,
            metadata=dict(metadata) if metadata is not None else None,
            infer=infer,
            bank_id=self.bank_id,
        )
        body.update({k: v for k, v in kwargs.items() if v is not None})
        return self._c(_Request("POST", "/memories", params=self._q(), json=body))

    def search(
        self,
        query: str,
        user_id: Optional[str] = None,
        agent_id: Optional[str] = None,
        run_id: Optional[str] = None,
        limit: Optional[int] = None,
        filters: Optional[Mapping[str, Any]] = None,
        **kwargs: Any,
    ) -> dict[str, Any]:
        """Semantic search -> ``{"results": [Mem0Memory + "score"]}``."""
        if limit is None and "top_k" in kwargs:
            limit = kwargs.pop("top_k")
        body = _compact(
            query=query,
            user_id=user_id,
            agent_id=agent_id,
            run_id=run_id,
            limit=limit,
            filters=dict(filters) if filters is not None else None,
            bank_id=self.bank_id,
        )
        body.update({k: v for k, v in kwargs.items() if v is not None})
        return self._c(_Request("POST", "/search", params=self._q(), json=body))

    def get(self, memory_id: str) -> dict[str, Any]:
        return self._c(_Request("GET", f"/memories/{_seg(memory_id)}", params=self._q()))

    def get_all(
        self,
        user_id: Optional[str] = None,
        agent_id: Optional[str] = None,
        run_id: Optional[str] = None,
        limit: Optional[int] = None,
        **kwargs: Any,
    ) -> dict[str, Any]:
        params = self._q(user_id=user_id, agent_id=agent_id, run_id=run_id, limit=limit)
        return self._c(_Request("GET", "/memories", params=params))

    def update(self, memory_id: str, data: str) -> dict[str, Any]:
        return self._c(_Request("PUT", f"/memories/{_seg(memory_id)}", params=self._q(), json={"text": data}))

    def delete(self, memory_id: str) -> dict[str, Any]:
        return self._c(_Request("DELETE", f"/memories/{_seg(memory_id)}", params=self._q()))

    def delete_all(
        self,
        user_id: Optional[str] = None,
        agent_id: Optional[str] = None,
        run_id: Optional[str] = None,
    ) -> dict[str, Any]:
        if not (user_id or agent_id or run_id):
            raise ValueError("At least one filter is required to delete all memories (user_id, agent_id, run_id).")
        params = self._q(user_id=user_id, agent_id=agent_id, run_id=run_id)
        return self._c(_Request("DELETE", "/memories", params=params))

    def history(self, memory_id: str) -> list[dict[str, Any]]:
        return self._c(_Request("GET", f"/memories/{_seg(memory_id)}/history", params=self._q()))

    def reset(self) -> dict[str, Any]:
        """Delete every memory in the bank."""
        return self._c(_Request("POST", "/reset", params=self._q()))


def _from_config(config: Optional[Mapping[str, Any]]) -> dict[str, Any]:
    cfg = dict(config or {})
    # accept {"engram": {...}} or flat dicts; ignore mem0-only keys (llm, embedder, vector_store...)
    cfg = dict(cfg.get("engram", cfg))
    return {
        "host": cfg.get("host") or cfg.get("base_url") or cfg.get("url"),
        "api_key": cfg.get("api_key"),
        "bank_id": cfg.get("bank_id") or cfg.get("bank"),
    }


class Memory(_Mem0Routes):
    """Drop-in replacement for mem0's ``Memory`` / ``MemoryClient`` backed by an engram server."""

    def __init__(
        self,
        host: Optional[str] = None,
        api_key: Optional[str] = None,
        bank_id: Optional[str] = None,
        *,
        base_url: Optional[str] = None,
        client: Optional[Engram] = None,
        timeout: float = 120,
        **kwargs: Any,
    ) -> None:
        self.bank_id = bank_id
        self._client = client or Engram(
            base_url or host or DEFAULT_BASE_URL, api_key=api_key, timeout=timeout, **kwargs
        )

    @classmethod
    def from_config(cls, config: Optional[Mapping[str, Any]] = None) -> "Memory":
        return cls(**_from_config(config))

    def close(self) -> None:
        self._client.close()

    def __enter__(self) -> "Memory":
        return self

    def __exit__(self, *exc: Any) -> None:
        self.close()


MemoryClient = Memory


class AsyncMemory(_Mem0Routes):
    """Async variant (mirrors mem0's ``AsyncMemory`` / ``AsyncMemoryClient``); every call is awaited."""

    def __init__(
        self,
        host: Optional[str] = None,
        api_key: Optional[str] = None,
        bank_id: Optional[str] = None,
        *,
        base_url: Optional[str] = None,
        client: Optional[AsyncEngram] = None,
        timeout: float = 120,
        **kwargs: Any,
    ) -> None:
        self.bank_id = bank_id
        self._client = client or AsyncEngram(
            base_url or host or DEFAULT_BASE_URL, api_key=api_key, timeout=timeout, **kwargs
        )

    @classmethod
    def from_config(cls, config: Optional[Mapping[str, Any]] = None) -> "AsyncMemory":
        return cls(**_from_config(config))

    async def aclose(self) -> None:
        await self._client.aclose()

    async def __aenter__(self) -> "AsyncMemory":
        return self

    async def __aexit__(self, *exc: Any) -> None:
        await self.aclose()


AsyncMemoryClient = AsyncMemory
