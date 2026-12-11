"""Sync (:class:`Engram`) and async (:class:`AsyncEngram`) clients for the engram REST API.

Both clients share one endpoint definition (:class:`_Endpoints`): every method builds a
:class:`_Request` and hands it to ``_call``, which is a plain function on the sync client and a
coroutine on the async client. Methods on :class:`AsyncEngram` therefore must be awaited.
"""

from __future__ import annotations

import datetime as _dt
import json
import os
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Callable, Optional, Union
from urllib.parse import quote

import httpx

from . import errors as _errors
from .types import (
    BackgroundReport,
    Bank,
    BankWithStats,
    ConsolidationReport,
    Document,
    DocumentDetail,
    Entity,
    EntityDetail,
    EntityGraph,
    HistoryEvent,
    Memory,
    MemoryFilter,
    MemoryList,
    MentalModel,
    RecallResponse,
    ReflectResponse,
    RetainResponse,
)

__all__ = ["Engram", "AsyncEngram", "DEFAULT_BASE_URL", "__version__"]

__version__ = "0.1.0"

DEFAULT_BASE_URL = "http://127.0.0.1:8888"

Timestamp = Union[str, _dt.datetime, _dt.date]
FilterLike = Union[Mapping[str, Any], MemoryFilter]
Messages = Sequence[Mapping[str, Any]]


# ---------------------------------------------------------------------------
# helpers
# ---------------------------------------------------------------------------


def _seg(value: Any) -> str:
    """Percent-encode one path segment."""
    return quote(str(value), safe="")


def _ts(value: Optional[Timestamp]) -> Optional[str]:
    """Normalise a timestamp to an RFC 3339 UTC string (naive datetimes are assumed UTC)."""
    if value is None or isinstance(value, str):
        return value
    if isinstance(value, _dt.datetime):
        if value.tzinfo is None:
            value = value.replace(tzinfo=_dt.timezone.utc)
        value = value.astimezone(_dt.timezone.utc)
        return value.isoformat().replace("+00:00", "Z")
    if isinstance(value, _dt.date):
        return f"{value.isoformat()}T00:00:00Z"
    raise TypeError(f"unsupported timestamp type: {type(value).__name__}")


def _filter(value: Optional[FilterLike]) -> Optional[dict[str, Any]]:
    if value is None:
        return None
    if isinstance(value, MemoryFilter):
        value = value.to_dict()
    out = {k: v for k, v in dict(value).items() if v is not None}
    for key in ("time_start", "time_end"):
        if key in out:
            out[key] = _ts(out[key])
    return out


def _compact(**kwargs: Any) -> dict[str, Any]:
    """Drop ``None`` values (the server treats absent and null alike)."""
    return {k: v for k, v in kwargs.items() if v is not None}


def _csv(value: Union[None, str, Iterable[str]]) -> Optional[str]:
    if value is None or isinstance(value, str):
        return value
    return ",".join(value)


def _messages(value: Optional[Messages]) -> Optional[list[dict[str, Any]]]:
    if value is None:
        return None
    out = []
    for m in value:
        d = dict(m)
        if "timestamp" in d:
            d["timestamp"] = _ts(d["timestamp"])
        out.append(d)
    return out


def _retain_body(
    content: Optional[str] = None,
    *,
    messages: Optional[Messages] = None,
    context: Optional[str] = None,
    timestamp: Optional[Timestamp] = None,
    document_id: Optional[str] = None,
    user_id: Optional[str] = None,
    agent_id: Optional[str] = None,
    run_id: Optional[str] = None,
    metadata: Optional[Mapping[str, Any]] = None,
    tags: Optional[Sequence[str]] = None,
    infer: Optional[bool] = None,
    kind: Optional[str] = None,
    redaction: Optional[str] = None,
) -> dict[str, Any]:
    if content is None and not messages:
        raise ValueError("retain requires `content` and/or `messages`")
    return _compact(
        content=content,
        messages=_messages(messages),
        context=context,
        timestamp=_ts(timestamp),
        document_id=document_id,
        user_id=user_id,
        agent_id=agent_id,
        run_id=run_id,
        metadata=dict(metadata) if metadata is not None else None,
        tags=list(tags) if tags is not None else None,
        infer=infer,
        kind=kind,
        redaction=redaction,
    )


def _bank_body(
    id: Optional[str] = None,
    name: Optional[str] = None,
    background: Optional[str] = None,
    disposition: Optional[Mapping[str, int]] = None,
    metadata: Optional[Mapping[str, Any]] = None,
) -> dict[str, Any]:
    if disposition is not None and not isinstance(disposition, Mapping):
        disposition = disposition.to_dict()  # Disposition dataclass
    return _compact(
        id=id,
        name=name,
        background=background,
        disposition=dict(disposition) if disposition is not None else None,
        metadata=dict(metadata) if metadata is not None else None,
    )


def _deleted(data: Any) -> Any:
    return data.get("deleted") if isinstance(data, dict) else data


def _identity(data: Any) -> Any:
    return data


@dataclass
class _Request:
    method: str
    path: str
    params: Optional[dict[str, Any]] = None
    json: Any = None
    parse: Callable[[Any], Any] = _identity


# ---------------------------------------------------------------------------
# endpoint definitions (shared by sync + async)
# ---------------------------------------------------------------------------


class _Endpoints:
    """All REST endpoints. ``_call`` is provided by the concrete client."""

    def _call(self, req: _Request) -> Any:  # pragma: no cover - overridden
        raise NotImplementedError

    # -- service -----------------------------------------------------------

    def health(self) -> dict[str, Any]:
        """``GET /health`` -> ``{"status": "ok", "version": ...}``."""
        return self._call(_Request("GET", "/health"))

    def config(self) -> dict[str, Any]:
        """``GET /v1/config`` -> effective server config (secrets masked)."""
        return self._call(_Request("GET", "/v1/config"))

    # -- banks -------------------------------------------------------------

    def list_banks(self) -> list[Bank]:
        return self._call(
            _Request("GET", "/v1/banks", parse=lambda d: [Bank.from_dict(b) for b in d.get("banks", [])])
        )

    def create_bank(
        self,
        id: str,
        *,
        name: Optional[str] = None,
        background: Optional[str] = None,
        disposition: Optional[Mapping[str, int]] = None,
        metadata: Optional[Mapping[str, Any]] = None,
    ) -> Bank:
        """``POST /v1/banks`` (409 if it already exists)."""
        body = _bank_body(id, name, background, disposition, metadata)
        return self._call(_Request("POST", "/v1/banks", json=body, parse=Bank.from_dict))

    def get_bank(self, bank: str) -> BankWithStats:
        return self._call(_Request("GET", f"/v1/banks/{_seg(bank)}", parse=BankWithStats.from_dict))

    def upsert_bank(
        self,
        bank: str,
        *,
        name: Optional[str] = None,
        background: Optional[str] = None,
        disposition: Optional[Mapping[str, int]] = None,
        metadata: Optional[Mapping[str, Any]] = None,
    ) -> Bank:
        """``PUT /v1/banks/{bank}`` -- create or update."""
        body = _bank_body(None, name, background, disposition, metadata)
        return self._call(_Request("PUT", f"/v1/banks/{_seg(bank)}", json=body, parse=Bank.from_dict))

    def update_bank(
        self,
        bank: str,
        *,
        name: Optional[str] = None,
        background: Optional[str] = None,
        disposition: Optional[Mapping[str, int]] = None,
        metadata: Optional[Mapping[str, Any]] = None,
    ) -> Bank:
        """``PATCH /v1/banks/{bank}`` -- 404 if missing."""
        body = _bank_body(None, name, background, disposition, metadata)
        return self._call(_Request("PATCH", f"/v1/banks/{_seg(bank)}", json=body, parse=Bank.from_dict))

    def delete_bank(self, bank: str) -> bool:
        """``DELETE /v1/banks/{bank}`` (cascades to all its data)."""
        return self._call(_Request("DELETE", f"/v1/banks/{_seg(bank)}", parse=_deleted))

    # -- retain / recall / reflect -------------------------------------------

    def retain(
        self,
        bank: str,
        content: Optional[str] = None,
        *,
        messages: Optional[Messages] = None,
        context: Optional[str] = None,
        timestamp: Optional[Timestamp] = None,
        document_id: Optional[str] = None,
        user_id: Optional[str] = None,
        agent_id: Optional[str] = None,
        run_id: Optional[str] = None,
        metadata: Optional[Mapping[str, Any]] = None,
        tags: Optional[Sequence[str]] = None,
        infer: Optional[bool] = None,
        kind: Optional[str] = None,
        redaction: Optional[str] = None,
    ) -> RetainResponse:
        """``POST /v1/banks/{bank}/retain`` -- store content and/or a chat transcript."""
        body = _retain_body(
            content,
            messages=messages,
            context=context,
            timestamp=timestamp,
            document_id=document_id,
            user_id=user_id,
            agent_id=agent_id,
            run_id=run_id,
            metadata=metadata,
            tags=tags,
            infer=infer,
            kind=kind,
            redaction=redaction,
        )
        return self._call(
            _Request("POST", f"/v1/banks/{_seg(bank)}/retain", json=body, parse=RetainResponse.from_dict)
        )

    def retain_batch(self, bank: str, items: Iterable[Mapping[str, Any]]) -> list[RetainResponse]:
        """``POST /v1/banks/{bank}/retain/batch``. Each item takes the same keys as :meth:`retain`."""
        body = {"items": [_retain_body(**dict(item)) for item in items]}
        return self._call(
            _Request(
                "POST",
                f"/v1/banks/{_seg(bank)}/retain/batch",
                json=body,
                parse=lambda d: [RetainResponse.from_dict(r) for r in d.get("results", [])],
            )
        )

    def recall(
        self,
        bank: str,
        query: str,
        *,
        top_k: Optional[int] = None,
        max_tokens: Optional[int] = None,
        kinds: Optional[Sequence[str]] = None,
        filter: Optional[FilterLike] = None,
        strategies: Optional[Sequence[str]] = None,
        rerank: Optional[bool] = None,
        budget: Optional[str] = None,
        reference_time: Optional[Timestamp] = None,
        include_entities: Optional[bool] = None,
        trace: Optional[bool] = None,
    ) -> RecallResponse:
        """``POST /v1/banks/{bank}/recall`` -- multi-strategy retrieval."""
        body = _compact(
            query=query,
            top_k=top_k,
            max_tokens=max_tokens,
            kinds=list(kinds) if kinds is not None else None,
            filter=_filter(filter),
            strategies=list(strategies) if strategies is not None else None,
            rerank=rerank,
            budget=budget,
            reference_time=_ts(reference_time),
            include_entities=include_entities,
            trace=trace,
        )
        return self._call(
            _Request("POST", f"/v1/banks/{_seg(bank)}/recall", json=body, parse=RecallResponse.from_dict)
        )

    def reflect(
        self,
        bank: str,
        query: str,
        *,
        context: Optional[str] = None,
        filter: Optional[FilterLike] = None,
        max_tokens: Optional[int] = None,
        max_iterations: Optional[int] = None,
        save_opinions: Optional[bool] = None,
        response_schema: Optional[Mapping[str, Any]] = None,
        budget: Optional[str] = None,
        reference_time: Optional[Timestamp] = None,
    ) -> ReflectResponse:
        """``POST /v1/banks/{bank}/reflect`` -- agentic answer grounded in memory."""
        body = _compact(
            query=query,
            context=context,
            filter=_filter(filter),
            max_tokens=max_tokens,
            max_iterations=max_iterations,
            save_opinions=save_opinions,
            response_schema=dict(response_schema) if response_schema is not None else None,
            budget=budget,
            reference_time=_ts(reference_time),
        )
        return self._call(
            _Request("POST", f"/v1/banks/{_seg(bank)}/reflect", json=body, parse=ReflectResponse.from_dict)
        )

    # -- memories ------------------------------------------------------------

    def list_memories(
        self,
        bank: str,
        *,
        kind: Union[None, str, Sequence[str]] = None,
        user_id: Optional[str] = None,
        agent_id: Optional[str] = None,
        run_id: Optional[str] = None,
        document_id: Optional[str] = None,
        tag: Union[None, str, Sequence[str]] = None,
        q: Optional[str] = None,
        limit: Optional[int] = None,
        offset: Optional[int] = None,
    ) -> MemoryList:
        """``GET /v1/banks/{bank}/memories``. ``kind``/``tag`` accept a string or a list."""
        params = _compact(
            kind=_csv(kind),
            user_id=user_id,
            agent_id=agent_id,
            run_id=run_id,
            document_id=document_id,
            tag=_csv(tag),
            q=q,
            limit=limit,
            offset=offset,
        )
        return self._call(
            _Request("GET", f"/v1/banks/{_seg(bank)}/memories", params=params, parse=MemoryList.from_dict)
        )

    def get_memory(self, bank: str, memory_id: str) -> Memory:
        return self._call(
            _Request("GET", f"/v1/banks/{_seg(bank)}/memories/{_seg(memory_id)}", parse=Memory.from_dict)
        )

    def update_memory(
        self,
        bank: str,
        memory_id: str,
        *,
        text: Optional[str] = None,
        tags: Optional[Sequence[str]] = None,
        metadata: Optional[Mapping[str, Any]] = None,
        occurred_start: Optional[Timestamp] = None,
        occurred_end: Optional[Timestamp] = None,
    ) -> Memory:
        """``PATCH /v1/banks/{bank}/memories/{id}``."""
        body = _compact(
            text=text,
            tags=list(tags) if tags is not None else None,
            metadata=dict(metadata) if metadata is not None else None,
            occurred_start=_ts(occurred_start),
            occurred_end=_ts(occurred_end),
        )
        return self._call(
            _Request(
                "PATCH",
                f"/v1/banks/{_seg(bank)}/memories/{_seg(memory_id)}",
                json=body,
                parse=Memory.from_dict,
            )
        )

    def delete_memory(self, bank: str, memory_id: str) -> bool:
        return self._call(
            _Request("DELETE", f"/v1/banks/{_seg(bank)}/memories/{_seg(memory_id)}", parse=_deleted)
        )

    def delete_memories(
        self,
        bank: str,
        *,
        kind: Union[None, str, Sequence[str]] = None,
        user_id: Optional[str] = None,
        agent_id: Optional[str] = None,
        run_id: Optional[str] = None,
        document_id: Optional[str] = None,
        tag: Union[None, str, Sequence[str]] = None,
        all: bool = False,
    ) -> int:
        """``DELETE /v1/banks/{bank}/memories`` -- bulk delete by filter. Returns the count deleted.

        At least one filter is required unless ``all=True``.
        """
        params = _compact(
            kind=_csv(kind),
            user_id=user_id,
            agent_id=agent_id,
            run_id=run_id,
            document_id=document_id,
            tag=_csv(tag),
        )
        if not params and not all:
            raise ValueError("delete_memories requires at least one filter, or all=True")
        if all:
            params["all"] = "true"
        return self._call(
            _Request("DELETE", f"/v1/banks/{_seg(bank)}/memories", params=params, parse=_deleted)
        )

    delete_many = delete_memories

    def memory_history(self, bank: str, memory_id: str) -> list[HistoryEvent]:
        return self._call(
            _Request(
                "GET",
                f"/v1/banks/{_seg(bank)}/memories/{_seg(memory_id)}/history",
                parse=lambda d: [HistoryEvent.from_dict(e) for e in d.get("history", [])],
            )
        )

    # -- entities --------------------------------------------------------------

    def list_entities(
        self, bank: str, *, q: Optional[str] = None, limit: Optional[int] = None, offset: Optional[int] = None
    ) -> list[Entity]:
        return self._call(
            _Request(
                "GET",
                f"/v1/banks/{_seg(bank)}/entities",
                params=_compact(q=q, limit=limit, offset=offset),
                parse=lambda d: [Entity.from_dict(e) for e in d.get("entities", [])],
            )
        )

    def get_entity(self, bank: str, entity_id: str) -> EntityDetail:
        return self._call(
            _Request("GET", f"/v1/banks/{_seg(bank)}/entities/{_seg(entity_id)}", parse=EntityDetail.from_dict)
        )

    def entity_graph(self, bank: str, *, limit: Optional[int] = None) -> EntityGraph:
        return self._call(
            _Request(
                "GET", f"/v1/banks/{_seg(bank)}/graph", params=_compact(limit=limit), parse=EntityGraph.from_dict
            )
        )

    # -- documents -------------------------------------------------------------

    def list_documents(
        self, bank: str, *, limit: Optional[int] = None, offset: Optional[int] = None
    ) -> list[Document]:
        return self._call(
            _Request(
                "GET",
                f"/v1/banks/{_seg(bank)}/documents",
                params=_compact(limit=limit, offset=offset),
                parse=lambda d: [Document.from_dict(x) for x in d.get("documents", [])],
            )
        )

    def get_document(self, bank: str, document_id: str) -> DocumentDetail:
        return self._call(
            _Request(
                "GET", f"/v1/banks/{_seg(bank)}/documents/{_seg(document_id)}", parse=DocumentDetail.from_dict
            )
        )

    def delete_document(self, bank: str, document_id: str) -> bool:
        """Deletes the document and every memory derived from it."""
        return self._call(
            _Request("DELETE", f"/v1/banks/{_seg(bank)}/documents/{_seg(document_id)}", parse=_deleted)
        )

    # -- mental models -----------------------------------------------------------

    def list_mental_models(self, bank: str) -> list[MentalModel]:
        return self._call(
            _Request(
                "GET",
                f"/v1/banks/{_seg(bank)}/mental-models",
                parse=lambda d: [MentalModel.from_dict(m) for m in d.get("mental_models", [])],
            )
        )

    def create_mental_model(
        self,
        bank: str,
        name: str,
        question: str,
        *,
        auto_refresh: Optional[bool] = None,
        filter: Optional[FilterLike] = None,
    ) -> MentalModel:
        """``POST /v1/banks/{bank}/mental-models`` (content is generated synchronously)."""
        body = _compact(name=name, question=question, auto_refresh=auto_refresh, filter=_filter(filter))
        return self._call(
            _Request("POST", f"/v1/banks/{_seg(bank)}/mental-models", json=body, parse=MentalModel.from_dict)
        )

    def get_mental_model(self, bank: str, model_id: str) -> MentalModel:
        return self._call(
            _Request(
                "GET", f"/v1/banks/{_seg(bank)}/mental-models/{_seg(model_id)}", parse=MentalModel.from_dict
            )
        )

    def refresh_mental_model(self, bank: str, model_id: str) -> MentalModel:
        return self._call(
            _Request(
                "POST",
                f"/v1/banks/{_seg(bank)}/mental-models/{_seg(model_id)}/refresh",
                parse=MentalModel.from_dict,
            )
        )

    def delete_mental_model(self, bank: str, model_id: str) -> bool:
        return self._call(
            _Request("DELETE", f"/v1/banks/{_seg(bank)}/mental-models/{_seg(model_id)}", parse=_deleted)
        )

    # -- maintenance -------------------------------------------------------------

    def consolidate(self, bank: str) -> ConsolidationReport:
        """``POST /v1/banks/{bank}/consolidate`` -- fold new facts into observations."""
        return self._call(
            _Request("POST", f"/v1/banks/{_seg(bank)}/consolidate", parse=ConsolidationReport.from_dict)
        )

    def run_background(self) -> BackgroundReport:
        """``POST /v1/background/run`` -- one background-worker tick over all banks."""
        return self._call(_Request("POST", "/v1/background/run", parse=BackgroundReport.from_dict))


# ---------------------------------------------------------------------------
# transport
# ---------------------------------------------------------------------------


class _ClientBase(_Endpoints):
    def _setup(
        self,
        base_url: str,
        api_key: Optional[str],
        headers: Optional[Mapping[str, str]],
    ) -> dict[str, str]:
        self.base_url = base_url.rstrip("/")
        self.api_key = api_key if api_key is not None else os.environ.get("ENGRAM_API_KEY") or None
        h = {"Accept": "application/json", "User-Agent": f"engram-client-python/{__version__}"}
        if self.api_key:
            h["Authorization"] = f"Bearer {self.api_key}"
        if headers:
            h.update(headers)
        return h

    @staticmethod
    def _kwargs(req: _Request) -> dict[str, Any]:
        kw: dict[str, Any] = {}
        if req.params:
            kw["params"] = req.params
        if req.json is not None:
            kw["content"] = json.dumps(req.json).encode("utf-8")
            kw["headers"] = {"Content-Type": "application/json"}
        return kw

    @staticmethod
    def _handle(req: _Request, resp: httpx.Response) -> Any:
        text = resp.text
        data: Any = None
        if text:
            try:
                data = json.loads(text)
            except ValueError:
                data = None
        if resp.status_code >= 400:
            raise _errors.error_from_response(resp.status_code, data, text)
        if data is None and text:
            return text
        return req.parse(data if data is not None else {})

    @staticmethod
    def _transport_error(exc: httpx.HTTPError) -> _errors.EngramError:
        if isinstance(exc, httpx.TimeoutException):
            return _errors.EngramTimeoutError(0, None, str(exc) or "request timed out")
        return _errors.EngramConnectionError(0, None, str(exc) or type(exc).__name__)


class Engram(_ClientBase):
    """Synchronous engram client.

    >>> client = Engram("http://127.0.0.1:8888")
    >>> client.retain("default", "Alice joined Acme as CTO.")
    >>> client.recall("default", "Who is Acme's CTO?").memories
    """

    def __init__(
        self,
        base_url: str = DEFAULT_BASE_URL,
        api_key: Optional[str] = None,
        timeout: float = 120,
        *,
        headers: Optional[Mapping[str, str]] = None,
        transport: Optional[httpx.BaseTransport] = None,
        http_client: Optional[httpx.Client] = None,
    ) -> None:
        h = self._setup(base_url, api_key, headers)
        self.timeout = timeout
        self._owns_http = http_client is None
        self._http = http_client or httpx.Client(timeout=timeout, transport=transport)
        self._headers = h

    def _call(self, req: _Request) -> Any:
        kw = self._kwargs(req)
        headers = {**self._headers, **kw.pop("headers", {})}
        try:
            resp = self._http.request(req.method, self.base_url + req.path, headers=headers, **kw)
        except httpx.HTTPError as exc:
            raise self._transport_error(exc) from exc
        return self._handle(req, resp)

    def close(self) -> None:
        if self._owns_http:
            self._http.close()

    def __enter__(self) -> "Engram":
        return self

    def __exit__(self, *exc: Any) -> None:
        self.close()

    def __repr__(self) -> str:
        return f"Engram(base_url={self.base_url!r})"


class AsyncEngram(_ClientBase):
    """Asynchronous engram client. Same methods as :class:`Engram`; every call must be awaited."""

    def __init__(
        self,
        base_url: str = DEFAULT_BASE_URL,
        api_key: Optional[str] = None,
        timeout: float = 120,
        *,
        headers: Optional[Mapping[str, str]] = None,
        transport: Optional[httpx.AsyncBaseTransport] = None,
        http_client: Optional[httpx.AsyncClient] = None,
    ) -> None:
        h = self._setup(base_url, api_key, headers)
        self.timeout = timeout
        self._owns_http = http_client is None
        self._http = http_client or httpx.AsyncClient(timeout=timeout, transport=transport)
        self._headers = h

    async def _call(self, req: _Request) -> Any:  # type: ignore[override]
        kw = self._kwargs(req)
        headers = {**self._headers, **kw.pop("headers", {})}
        try:
            resp = await self._http.request(req.method, self.base_url + req.path, headers=headers, **kw)
        except httpx.HTTPError as exc:
            raise self._transport_error(exc) from exc
        return self._handle(req, resp)

    async def aclose(self) -> None:
        if self._owns_http:
            await self._http.aclose()

    async def __aenter__(self) -> "AsyncEngram":
        return self

    async def __aexit__(self, *exc: Any) -> None:
        await self.aclose()

    def __repr__(self) -> str:
        return f"AsyncEngram(base_url={self.base_url!r})"
