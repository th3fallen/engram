from __future__ import annotations

import json
from typing import Any, Callable, Optional

import httpx
import pytest

from engram_client import AsyncEngram, Engram

TS = "2026-12-09T10:00:00Z"
MID = "0193a1b2-0000-7000-8000-000000000001"
EID = "0193a1b2-0000-7000-8000-0000000000e1"

BANK = {
    "id": "default",
    "name": "default",
    "background": "I am a coding assistant for Acme.",
    "disposition": {"skepticism": 4, "literalism": 3, "empathy": 2},
    "metadata": {},
    "created_at": TS,
    "updated_at": TS,
    "some_future_field": 1,
}

MEMORY = {
    "id": MID,
    "bank_id": "default",
    "kind": "world",
    "text": "Alice is the CTO of Acme.",
    "context": "onboarding call",
    "user_id": "u1",
    "document_id": "call-17",
    "occurred_start": "2026-12-07T00:00:00Z",
    "occurred_end": "2026-12-07T00:00:00Z",
    "mentioned_at": TS,
    "proof_count": 1,
    "evidence": [{"memory_id": MID, "quote": "CTO"}],
    "entities": ["Alice", "Acme"],
    "tags": ["onboarding"],
    "metadata": {"source": "zoom"},
    "consolidated": True,
    "created_at": TS,
    "updated_at": TS,
    "unknown": "ignored",
}

ENTITY = {
    "id": EID,
    "bank_id": "default",
    "name": "Alice",
    "entity_type": "person",
    "aliases": ["Al"],
    "mention_count": 3,
    "first_seen": TS,
    "last_seen": TS,
    "metadata": {},
}

DOCUMENT = {
    "id": "call-17",
    "bank_id": "default",
    "content": "Alice joined Acme.",
    "context": None,
    "metadata": {},
    "created_at": TS,
    "updated_at": TS,
}

MENTAL_MODEL = {
    "id": MID,
    "bank_id": "default",
    "name": "food",
    "question": "What does the user like to eat?",
    "content": "Vegetarian.",
    "source_ids": [MID],
    "auto_refresh": True,
    "stale": False,
    "filter": {"user_id": "u1"},
    "last_refreshed_at": TS,
    "created_at": TS,
    "updated_at": TS,
}

RETAIN_RESPONSE = {
    "bank_id": "default",
    "document_id": "call-17",
    "memories": [
        {
            "id": MID,
            "text": "Alice joined Acme as CTO on 2026-12-07.",
            "kind": "world",
            "event": "ADD",
            "entities": ["Alice", "Acme"],
            "occurred_start": "2026-12-07T00:00:00Z",
        }
    ],
    "entities": ["Alice", "Acme"],
    "redactions": [{"kind": "openai_api_key", "count": 1}],
}

RECALL_RESPONSE = {
    "results": [
        {
            "memory": MEMORY,
            "score": 0.91,
            "sources": [{"strategy": "semantic", "rank": 1, "score": 0.83}],
        }
    ],
    "entities": [ENTITY],
    "time_range": {"start": TS, "end": TS, "expression": "last week"},
    "total_tokens": 312,
}


class Recorder:
    """httpx.MockTransport handler: records requests, answers with a canned response."""

    def __init__(self) -> None:
        self.requests: list[httpx.Request] = []
        self.status = 200
        self.response: Any = {}
        self.handler: Optional[Callable[[httpx.Request], httpx.Response]] = None

    def reply(self, body: Any, status: int = 200) -> "Recorder":
        self.response, self.status = body, status
        return self

    def __call__(self, request: httpx.Request) -> httpx.Response:
        self.requests.append(request)
        if self.handler is not None:
            return self.handler(request)
        if isinstance(self.response, (bytes, str)):
            return httpx.Response(self.status, content=self.response)
        return httpx.Response(self.status, json=self.response)

    @property
    def last(self) -> httpx.Request:
        return self.requests[-1]

    def last_json(self) -> Any:
        content = self.last.content
        return json.loads(content) if content else None


@pytest.fixture
def rec() -> Recorder:
    return Recorder()


@pytest.fixture
def client(rec: Recorder) -> Engram:
    return Engram("http://engram.test", api_key="sekret", transport=httpx.MockTransport(rec))


@pytest.fixture
def aclient(rec: Recorder) -> AsyncEngram:
    return AsyncEngram("http://engram.test", api_key="sekret", transport=httpx.MockTransport(rec))
