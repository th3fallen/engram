from __future__ import annotations

import datetime as dt
import inspect
from dataclasses import dataclass
from typing import Any, Callable, Optional

import httpx
import pytest

import engram_client as ec
from engram_client import AsyncEngram, Engram

from .conftest import (
    BANK,
    DOCUMENT,
    EID,
    ENTITY,
    MEMORY,
    MENTAL_MODEL,
    MID,
    RECALL_RESPONSE,
    RETAIN_RESPONSE,
    TS,
    Recorder,
)


@dataclass
class Case:
    name: str
    call: Callable[[Any], Any]
    method: str
    path: str
    response: Any
    check: Callable[[Any], None]
    body: Any = None
    params: Optional[dict[str, str]] = None


def _is(cls: type) -> Callable[[Any], None]:
    def check(r: Any) -> None:
        assert isinstance(r, cls), r

    return check


def _check_bank(r: Any) -> None:
    assert isinstance(r, ec.Bank)
    assert r.id == "default"
    assert r.disposition.skepticism == 4
    assert r.raw["some_future_field"] == 1


def _check_memory(r: Any) -> None:
    assert isinstance(r, ec.Memory)
    assert r.id == MID and r.kind == "world" and r.user_id == "u1"
    assert r.evidence[0].quote == "CTO" and isinstance(r.evidence[0], ec.Evidence)
    assert r.entities == ["Alice", "Acme"] and r.consolidated is True
    assert r.agent_id is None and r.confidence is None
    assert not hasattr(r, "unknown")


def _check_recall(r: Any) -> None:
    assert isinstance(r, ec.RecallResponse)
    assert r.results[0].score == pytest.approx(0.91)
    assert r.results[0].sources[0].strategy == "semantic"
    _check_memory(r.results[0].memory)
    assert r.memories[0].text == "Alice is the CTO of Acme."
    assert r.entities[0].name == "Alice"
    assert r.time_range is not None and r.time_range.expression == "last week"
    assert r.total_tokens == 312 and r.trace is None


def _check_retain(r: Any) -> None:
    assert isinstance(r, ec.RetainResponse)
    assert r.document_id == "call-17"
    assert r.memories[0].event == "ADD" and r.memories[0].previous_text is None
    assert r.redactions[0].kind == "openai_api_key" and r.redactions[0].count == 1


CASES: list[Case] = [
    Case("health", lambda c: c.health(), "GET", "/health", {"status": "ok", "version": "0.1.0"},
         lambda r: r == {"status": "ok", "version": "0.1.0"}),
    Case("config", lambda c: c.config(), "GET", "/v1/config", {"server": {"api_key": "***"}},
         lambda r: r["server"]["api_key"] == "***"),
    # banks
    Case("list_banks", lambda c: c.list_banks(), "GET", "/v1/banks", {"banks": [BANK]},
         lambda r: _check_bank(r[0])),
    Case("create_bank",
         lambda c: c.create_bank("default", name="Default", background="bg",
                                 disposition={"skepticism": 4, "literalism": 3, "empathy": 2}),
         "POST", "/v1/banks", BANK, _check_bank,
         body={"id": "default", "name": "Default", "background": "bg",
               "disposition": {"skepticism": 4, "literalism": 3, "empathy": 2}}),
    Case("get_bank", lambda c: c.get_bank("my bank"), "GET", "/v1/banks/my%20bank",
         {"bank": BANK, "stats": {"memories_by_kind": {"world": 2}, "total_memories": 2, "entities": 1,
                                  "documents": 1, "links": 0, "mental_models": 0, "unconsolidated": 2}},
         lambda r: (isinstance(r, ec.BankWithStats) and r.stats.memories_by_kind == {"world": 2}
                    and r.stats.unconsolidated == 2 and r.bank.name == "default") or pytest.fail(str(r))),
    Case("upsert_bank", lambda c: c.upsert_bank("default", metadata={"team": "x"}), "PUT", "/v1/banks/default",
         BANK, _check_bank, body={"metadata": {"team": "x"}}),
    Case("update_bank", lambda c: c.update_bank("default", name="N"), "PATCH", "/v1/banks/default",
         BANK, _check_bank, body={"name": "N"}),
    Case("delete_bank", lambda c: c.delete_bank("default"), "DELETE", "/v1/banks/default", {"deleted": True},
         lambda r: r is True or pytest.fail(str(r))),
    # retain / recall / reflect
    Case("retain",
         lambda c: c.retain("default", "Alice joined Acme as CTO.", context="onboarding call",
                            timestamp=dt.datetime(2026, 12, 9, 10, 0, tzinfo=dt.timezone.utc),
                            document_id="call-17", user_id="u1", metadata={"source": "zoom"},
                            tags=["onboarding"], infer=True, redaction="redact"),
         "POST", "/v1/banks/default/retain", RETAIN_RESPONSE, _check_retain,
         body={"content": "Alice joined Acme as CTO.", "context": "onboarding call", "timestamp": TS,
               "document_id": "call-17", "user_id": "u1", "metadata": {"source": "zoom"},
               "tags": ["onboarding"], "infer": True, "redaction": "redact"}),
    Case("retain_messages",
         lambda c: c.retain("default", messages=[{"role": "user", "content": "hi"}], infer=False, kind="experience"),
         "POST", "/v1/banks/default/retain", RETAIN_RESPONSE, _check_retain,
         body={"messages": [{"role": "user", "content": "hi"}], "infer": False, "kind": "experience"}),
    Case("retain_batch",
         lambda c: c.retain_batch("default", [{"content": "a"}, {"content": "b", "tags": ["t"]}]),
         "POST", "/v1/banks/default/retain/batch", {"results": [RETAIN_RESPONSE, RETAIN_RESPONSE]},
         lambda r: (len(r) == 2 and _check_retain(r[1])) is None or pytest.fail(),
         body={"items": [{"content": "a"}, {"content": "b", "tags": ["t"]}]}),
    Case("recall",
         lambda c: c.recall("default", "What did Alice do last week?", top_k=10, max_tokens=2048,
                            kinds=["world", "observation"], filter=ec.MemoryFilter(user_id="u1", tags=["x"]),
                            strategies=["semantic", "keyword"], rerank=True, budget="mid",
                            reference_time=dt.date(2026, 12, 9), include_entities=True, trace=False),
         "POST", "/v1/banks/default/recall", RECALL_RESPONSE, _check_recall,
         body={"query": "What did Alice do last week?", "top_k": 10, "max_tokens": 2048,
               "kinds": ["world", "observation"], "filter": {"user_id": "u1", "tags": ["x"]},
               "strategies": ["semantic", "keyword"], "rerank": True, "budget": "mid",
               "reference_time": "2026-12-09T00:00:00Z", "include_entities": True, "trace": False}),
    Case("recall_minimal", lambda c: c.recall("default", "q"), "POST", "/v1/banks/default/recall",
         {"results": [], "total_tokens": 0}, lambda r: r.results == [] and r.time_range is None or pytest.fail(),
         body={"query": "q"}),
    Case("reflect",
         lambda c: c.reflect("default", "Should we invite Alice?", context="guild", filter={"user_id": "u1"},
                             max_tokens=6000, max_iterations=3, save_opinions=True,
                             response_schema={"type": "object"}, budget="high"),
         "POST", "/v1/banks/default/reflect",
         {"answer": "Yes", "structured": {"ok": True}, "sources": [MEMORY], "opinions": [MEMORY],
          "mental_models": [MID], "queries": ["Alice Rust"]},
         lambda r: (isinstance(r, ec.ReflectResponse) and r.answer == "Yes" and r.structured == {"ok": True}
                    and r.sources[0].id == MID and r.opinions[0].text and r.mental_models == [MID]
                    and r.queries == ["Alice Rust"]) or pytest.fail(str(r)),
         body={"query": "Should we invite Alice?", "context": "guild", "filter": {"user_id": "u1"},
               "max_tokens": 6000, "max_iterations": 3, "save_opinions": True,
               "response_schema": {"type": "object"}, "budget": "high"}),
    # memories
    Case("list_memories",
         lambda c: c.list_memories("default", kind=["world", "opinion"], user_id="u1", tag="a", q="alice",
                                   limit=5, offset=10),
         "GET", "/v1/banks/default/memories", {"memories": [MEMORY], "total": 7},
         lambda r: (r.total == 7 and _check_memory(r.memories[0])) is None or pytest.fail(),
         params={"kind": "world,opinion", "user_id": "u1", "tag": "a", "q": "alice", "limit": "5", "offset": "10"}),
    Case("get_memory", lambda c: c.get_memory("default", MID), "GET", f"/v1/banks/default/memories/{MID}",
         MEMORY, _check_memory),
    Case("update_memory",
         lambda c: c.update_memory("default", MID, text="new", tags=["a"], occurred_start="2026-01-01T00:00:00Z"),
         "PATCH", f"/v1/banks/default/memories/{MID}", MEMORY, _check_memory,
         body={"text": "new", "tags": ["a"], "occurred_start": "2026-01-01T00:00:00Z"}),
    Case("delete_memory", lambda c: c.delete_memory("default", MID), "DELETE",
         f"/v1/banks/default/memories/{MID}", {"deleted": True}, lambda r: r is True or pytest.fail()),
    Case("delete_memories", lambda c: c.delete_memories("default", user_id="u1", kind="world"), "DELETE",
         "/v1/banks/default/memories", {"deleted": 4}, lambda r: r == 4 or pytest.fail(),
         params={"user_id": "u1", "kind": "world"}),
    Case("delete_memories_all", lambda c: c.delete_many("default", all=True), "DELETE",
         "/v1/banks/default/memories", {"deleted": 9}, lambda r: r == 9 or pytest.fail(),
         params={"all": "true"}),
    Case("memory_history", lambda c: c.memory_history("default", MID), "GET",
         f"/v1/banks/default/memories/{MID}/history",
         {"history": [{"id": MID, "bank_id": "default", "memory_id": MID, "action": "UPDATE",
                       "old_text": "a", "new_text": "b", "actor": "api", "created_at": TS}]},
         lambda r: (isinstance(r[0], ec.HistoryEvent) and r[0].action == "UPDATE" and r[0].old_text == "a")
         or pytest.fail()),
    # entities
    Case("list_entities", lambda c: c.list_entities("default", q="ali", limit=3, offset=1), "GET",
         "/v1/banks/default/entities", {"entities": [ENTITY]},
         lambda r: (r[0].name == "Alice" and r[0].aliases == ["Al"]) or pytest.fail(),
         params={"q": "ali", "limit": "3", "offset": "1"}),
    Case("get_entity", lambda c: c.get_entity("default", EID), "GET", f"/v1/banks/default/entities/{EID}",
         {"entity": ENTITY, "memories": [MEMORY], "related": [{"entity": ENTITY, "count": 2}]},
         lambda r: (isinstance(r, ec.EntityDetail) and r.related[0].count == 2
                    and r.related[0].entity.entity_type == "person" and r.memories[0].id == MID) or pytest.fail()),
    Case("entity_graph", lambda c: c.entity_graph("default", limit=100), "GET", "/v1/banks/default/graph",
         {"nodes": [{"id": EID, "label": "Alice", "entity_type": "person", "count": 3}],
          "edges": [{"source": EID, "target": EID, "weight": 2}]},
         lambda r: (r.nodes[0].label == "Alice" and r.edges[0].weight == 2) or pytest.fail(),
         params={"limit": "100"}),
    # documents
    Case("list_documents", lambda c: c.list_documents("default", limit=2), "GET", "/v1/banks/default/documents",
         {"documents": [DOCUMENT]}, lambda r: (r[0].id == "call-17" and r[0].context is None) or pytest.fail(),
         params={"limit": "2"}),
    Case("get_document", lambda c: c.get_document("default", "call/17"), "GET",
         "/v1/banks/default/documents/call%2F17", {"document": DOCUMENT, "memories": [MEMORY]},
         lambda r: (isinstance(r, ec.DocumentDetail) and r.document.content and r.memories[0].id == MID)
         or pytest.fail()),
    Case("delete_document", lambda c: c.delete_document("default", "call-17"), "DELETE",
         "/v1/banks/default/documents/call-17", {"deleted": True}, lambda r: r is True or pytest.fail()),
    # mental models
    Case("list_mental_models", lambda c: c.list_mental_models("default"), "GET", "/v1/banks/default/mental-models",
         {"mental_models": [MENTAL_MODEL]}, lambda r: (r[0].name == "food" and r[0].auto_refresh) or pytest.fail()),
    Case("create_mental_model",
         lambda c: c.create_mental_model("default", "food", "What does the user like to eat?", auto_refresh=True,
                                         filter={"user_id": "u1"}),
         "POST", "/v1/banks/default/mental-models", MENTAL_MODEL,
         lambda r: (isinstance(r, ec.MentalModel) and r.content == "Vegetarian." and r.filter == {"user_id": "u1"})
         or pytest.fail(),
         body={"name": "food", "question": "What does the user like to eat?", "auto_refresh": True,
               "filter": {"user_id": "u1"}}),
    Case("get_mental_model", lambda c: c.get_mental_model("default", MID), "GET",
         f"/v1/banks/default/mental-models/{MID}", MENTAL_MODEL, lambda r: r.source_ids == [MID] or pytest.fail()),
    Case("refresh_mental_model", lambda c: c.refresh_mental_model("default", MID), "POST",
         f"/v1/banks/default/mental-models/{MID}/refresh", MENTAL_MODEL,
         lambda r: r.last_refreshed_at == TS or pytest.fail()),
    Case("delete_mental_model", lambda c: c.delete_mental_model("default", MID), "DELETE",
         f"/v1/banks/default/mental-models/{MID}", {"deleted": True}, lambda r: r is True or pytest.fail()),
    # maintenance
    Case("consolidate", lambda c: c.consolidate("default"), "POST", "/v1/banks/default/consolidate",
         {"bank_id": "default", "processed": 5, "created": 2, "updated": 1, "unchanged": 2},
         lambda r: (isinstance(r, ec.ConsolidationReport) and r.processed == 5 and r.created == 2) or pytest.fail()),
    Case("run_background", lambda c: c.run_background(), "POST", "/v1/background/run",
         {"consolidation": [{"bank_id": "default", "processed": 1, "created": 1, "updated": 0, "unchanged": 0}],
          "refreshed_models": [MID]},
         lambda r: (r.consolidation[0].bank_id == "default" and r.refreshed_models == [MID]) or pytest.fail()),
]


def _verify(rec: Recorder, case: Case, result: Any) -> None:
    req = rec.last
    assert req.method == case.method
    assert req.url.raw_path.decode().split("?")[0] == case.path
    assert req.headers["authorization"] == "Bearer sekret"
    if case.body is None:
        assert rec.last_json() is None
    else:
        assert req.headers["content-type"] == "application/json"
        assert rec.last_json() == case.body
    assert dict(req.url.params) == (case.params or {})
    case.check(result)


@pytest.mark.parametrize("case", CASES, ids=lambda c: c.name)
def test_sync_endpoints(case: Case, client: Engram, rec: Recorder) -> None:
    rec.reply(case.response)
    _verify(rec, case, case.call(client))


@pytest.mark.parametrize("case", CASES, ids=lambda c: c.name)
async def test_async_endpoints(case: Case, aclient: AsyncEngram, rec: Recorder) -> None:
    rec.reply(case.response)
    pending = case.call(aclient)
    assert inspect.isawaitable(pending)
    _verify(rec, case, await pending)


def test_every_public_method_is_covered() -> None:
    public = {n for n in dir(Engram) if not n.startswith("_") and callable(getattr(Engram, n))}
    public -= {"close", "delete_many"}
    called = set()
    for case in CASES:
        called.add(case.name.removesuffix("_minimal").removesuffix("_messages").removesuffix("_all"))
    assert public <= called, public - called


# ---------------------------------------------------------------------------
# errors & transport
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("status", "code", "cls"),
    [
        (404, "not_found", ec.NotFoundError),
        (400, "invalid_request", ec.InvalidRequestError),
        (409, "conflict", ec.ConflictError),
        (422, "blocked", ec.BlockedError),
        (401, "unauthorized", ec.AuthError),
        (502, "llm_error", ec.UpstreamError),
        (502, "embedding_error", ec.UpstreamError),
        (502, "rerank_error", ec.UpstreamError),
        (500, "internal", ec.ServerError),
        (503, "storage", ec.ServerError),
    ],
)
def test_error_mapping(status: int, code: str, cls: type, client: Engram, rec: Recorder) -> None:
    rec.reply({"error": {"code": code, "message": f"boom {code}"}}, status)
    with pytest.raises(cls) as info:
        client.get_bank("x")
    err = info.value
    assert isinstance(err, ec.EngramError)
    assert err.status == status and err.code == code and err.message == f"boom {code}"
    assert code in str(err)


def test_error_without_json_body(client: Engram, rec: Recorder) -> None:
    rec.reply("upstream exploded", 502)
    with pytest.raises(ec.UpstreamError) as info:
        client.health()
    assert info.value.code == "llm_error" and info.value.message == "upstream exploded"

    rec.reply(b"", 404)
    with pytest.raises(ec.NotFoundError) as info2:
        client.health()
    assert info2.value.message == "HTTP 404"


async def test_async_error_mapping(aclient: AsyncEngram, rec: Recorder) -> None:
    rec.reply({"error": {"code": "blocked", "message": "secret detected"}}, 422)
    with pytest.raises(ec.BlockedError):
        await aclient.retain("b", "AKIA...")


def test_connection_errors() -> None:
    def boom(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("refused", request=request)

    def slow(request: httpx.Request) -> httpx.Response:
        raise httpx.ReadTimeout("too slow", request=request)

    with pytest.raises(ec.EngramConnectionError) as info:
        Engram(transport=httpx.MockTransport(boom)).health()
    assert info.value.status == 0
    with pytest.raises(ec.EngramTimeoutError):
        Engram(transport=httpx.MockTransport(slow)).health()


def test_no_api_key_sends_no_auth(rec: Recorder, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("ENGRAM_API_KEY", raising=False)
    rec.reply({"status": "ok"})
    c = Engram("http://h:1/", transport=httpx.MockTransport(rec))
    c.health()
    assert "authorization" not in rec.last.headers
    assert str(rec.last.url) == "http://h:1/health"


def test_api_key_from_env(rec: Recorder, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("ENGRAM_API_KEY", "envkey")
    rec.reply({"status": "ok"})
    with Engram(transport=httpx.MockTransport(rec)) as c:
        c.health()
    assert rec.last.headers["authorization"] == "Bearer envkey"
    assert str(rec.last.url).startswith("http://127.0.0.1:8888/")


def test_validation_errors_are_local(client: Engram, rec: Recorder) -> None:
    with pytest.raises(ValueError):
        client.retain("b")
    with pytest.raises(ValueError):
        client.delete_memories("b")
    assert rec.requests == []


def test_naive_datetime_is_utc(client: Engram, rec: Recorder) -> None:
    rec.reply(RETAIN_RESPONSE)
    client.retain("b", "x", timestamp=dt.datetime(2026, 1, 2, 3, 4, 5))
    assert rec.last_json()["timestamp"] == "2026-01-02T03:04:05Z"


def test_models_roundtrip() -> None:
    m = ec.Memory.from_dict(MEMORY)
    d = m.to_dict()
    assert "raw" not in d and d["evidence"][0]["quote"] == "CTO"
    assert ec.Memory.from_dict({}).proof_count == 1  # lenient: defaults for missing fields
