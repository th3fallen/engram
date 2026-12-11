from __future__ import annotations

import httpx
import pytest

from engram_client import Engram, NotFoundError
from engram_client.mem0 import AsyncMemory, AsyncMemoryClient, Memory, MemoryClient

from .conftest import Recorder

M0 = {
    "id": "m1",
    "memory": "Likes Rust",
    "hash": "abc",
    "metadata": {},
    "user_id": "alice",
    "created_at": "2026-12-09T10:00:00Z",
    "updated_at": "2026-12-09T10:00:00Z",
}


@pytest.fixture
def mem(rec: Recorder) -> Memory:
    return MemoryClient(host="http://engram.test", api_key="k", transport=httpx.MockTransport(rec))


def test_alias() -> None:
    assert MemoryClient is Memory and AsyncMemoryClient is AsyncMemory


def test_add(mem: Memory, rec: Recorder) -> None:
    rec.reply({"results": [{"id": "m1", "memory": "Likes Rust", "event": "ADD"}]})
    out = mem.add([{"role": "user", "content": "I like Rust"}], user_id="alice", metadata={"s": 1})
    assert out["results"][0]["event"] == "ADD"
    assert rec.last.method == "POST" and rec.last.url.path == "/memories"
    assert rec.last.headers["authorization"] == "Bearer k"
    assert rec.last_json() == {
        "messages": [{"role": "user", "content": "I like Rust"}],
        "user_id": "alice",
        "metadata": {"s": 1},
        "infer": True,
    }


def test_add_string_and_flags(mem: Memory, rec: Recorder) -> None:
    rec.reply({"results": []})
    mem.add("I like Rust", agent_id="bot", run_id="r1", infer=False)
    assert rec.last_json() == {
        "messages": [{"role": "user", "content": "I like Rust"}],
        "agent_id": "bot",
        "run_id": "r1",
        "infer": False,
    }


def test_search(mem: Memory, rec: Recorder) -> None:
    rec.reply({"results": [{**M0, "score": 0.8}]})
    out = mem.search("what language?", user_id="alice", limit=3, filters={"category": "x"})
    assert out["results"][0]["score"] == 0.8
    assert rec.last.method == "POST" and rec.last.url.path == "/search"
    assert rec.last_json() == {"query": "what language?", "user_id": "alice", "limit": 3, "filters": {"category": "x"}}
    mem.search("q", top_k=2)
    assert rec.last_json() == {"query": "q", "limit": 2}


def test_get_get_all(mem: Memory, rec: Recorder) -> None:
    rec.reply(M0)
    assert mem.get("m1")["memory"] == "Likes Rust"
    assert rec.last.method == "GET" and rec.last.url.path == "/memories/m1"
    rec.reply({"results": [M0]})
    assert mem.get_all(user_id="alice", limit=10)["results"][0]["id"] == "m1"
    assert rec.last.url.path == "/memories"
    assert dict(rec.last.url.params) == {"user_id": "alice", "limit": "10"}


def test_update_delete_history_reset(mem: Memory, rec: Recorder) -> None:
    rec.reply({"message": "Memory updated successfully!"})
    assert mem.update("m1", "Loves Rust")["message"].startswith("Memory updated")
    assert rec.last.method == "PUT" and rec.last.url.path == "/memories/m1"
    assert rec.last_json() == {"text": "Loves Rust"}

    rec.reply({"message": "Memory deleted successfully"})
    mem.delete("m1")
    assert rec.last.method == "DELETE" and rec.last.url.path == "/memories/m1"

    rec.reply({"message": "All relevant memories deleted"})
    mem.delete_all(user_id="alice")
    assert rec.last.method == "DELETE" and rec.last.url.path == "/memories"
    assert dict(rec.last.url.params) == {"user_id": "alice"}

    rec.reply([{"id": "h", "memory_id": "m1", "old_memory": None, "new_memory": "x", "event": "ADD",
                "created_at": "t"}])
    hist = mem.history("m1")
    assert hist[0]["event"] == "ADD" and rec.last.url.path == "/memories/m1/history"

    rec.reply({"message": "All memories reset"})
    mem.reset()
    assert rec.last.method == "POST" and rec.last.url.path == "/reset"


def test_delete_all_requires_filter(mem: Memory, rec: Recorder) -> None:
    with pytest.raises(ValueError):
        mem.delete_all()
    assert rec.requests == []


def test_bank_id_routing(rec: Recorder) -> None:
    m = Memory(bank_id="team", client=Engram("http://x", transport=httpx.MockTransport(rec)))
    rec.reply({"results": []})
    m.add("hi", user_id="u")
    assert rec.last.url.params["bank_id"] == "team" and rec.last_json()["bank_id"] == "team"
    m.get_all(user_id="u")
    assert dict(rec.last.url.params) == {"bank_id": "team", "user_id": "u"}
    m.search("q")
    assert rec.last_json()["bank_id"] == "team"


def test_from_config(rec: Recorder) -> None:
    m = Memory.from_config({"engram": {"base_url": "http://cfg.test", "bank_id": "b"}})
    assert m.bank_id == "b" and m._client.base_url == "http://cfg.test"
    m.close()


def test_errors_propagate(mem: Memory, rec: Recorder) -> None:
    rec.reply({"error": {"code": "not_found", "message": "memory m9 not found"}}, 404)
    with pytest.raises(NotFoundError):
        mem.get("m9")


async def test_async_facade(rec: Recorder) -> None:
    async with AsyncMemory(host="http://engram.test", transport=httpx.MockTransport(rec)) as m:
        rec.reply({"results": [{"id": "m1", "memory": "x", "event": "ADD"}]})
        out = await m.add("hello", user_id="u")
        assert out["results"][0]["id"] == "m1"
        assert rec.last.url.path == "/memories"
        rec.reply({"results": []})
        await m.search("q", user_id="u")
        assert rec.last.url.path == "/search"
        rec.reply({"message": "ok"})
        await m.update("m1", "y")
        await m.delete("m1")
        await m.delete_all(run_id="r")
        await m.reset()
        rec.reply([])
        assert await m.history("m1") == []
        assert [r.method for r in rec.requests] == ["POST", "POST", "PUT", "DELETE", "DELETE", "POST", "GET"]
