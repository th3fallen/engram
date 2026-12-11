"""Typed response models for the engram REST API.

Every model is a plain dataclass built *leniently* from the wire JSON: unknown
fields are ignored, missing fields fall back to defaults, and the original
dictionary is kept in ``raw`` so nothing the server sends is lost.

Timestamps are kept as RFC 3339 strings exactly as the server sends them.
"""

from __future__ import annotations

import dataclasses
import types as _pytypes
import typing
from dataclasses import dataclass, field
from typing import Any, ClassVar, Literal, Optional, TypeVar, Union

__all__ = [
    "MemoryKind",
    "MemoryEvent",
    "Strategy",
    "Budget",
    "RedactionMode",
    "Model",
    "Disposition",
    "Bank",
    "BankStats",
    "BankWithStats",
    "Evidence",
    "Memory",
    "MemoryList",
    "HistoryEvent",
    "Entity",
    "RelatedEntity",
    "EntityDetail",
    "GraphNode",
    "GraphEdge",
    "EntityGraph",
    "Document",
    "DocumentDetail",
    "MentalModel",
    "RetainedMemory",
    "RedactionHit",
    "RetainResponse",
    "StrategyHit",
    "RecallHit",
    "TimeRange",
    "RecallResponse",
    "ReflectResponse",
    "ConsolidationReport",
    "BackgroundReport",
    "MemoryFilter",
]

MemoryKind = Literal["world", "experience", "observation", "opinion"]
MemoryEvent = Literal["ADD", "UPDATE", "DELETE", "NONE"]
Strategy = Literal["semantic", "keyword", "graph", "temporal"]
Budget = Literal["low", "mid", "high"]
RedactionMode = Literal["off", "redact", "block"]

M = TypeVar("M", bound="Model")


def _unwrap_optional(tp: Any) -> Any:
    origin = typing.get_origin(tp)
    if origin is Union or origin is _pytypes.UnionType:
        args = [a for a in typing.get_args(tp) if a is not type(None)]
        if len(args) == 1:
            return args[0]
    return tp


def _is_model(tp: Any) -> bool:
    return isinstance(tp, type) and issubclass(tp, Model)


def _convert(tp: Any, value: Any) -> Any:
    if value is None:
        return None
    tp = _unwrap_optional(tp)
    if _is_model(tp):
        return tp.from_dict(value) if isinstance(value, dict) else value
    origin = typing.get_origin(tp)
    if origin is list:
        (inner,) = typing.get_args(tp) or (Any,)
        inner = _unwrap_optional(inner)
        if _is_model(inner) and isinstance(value, list):
            return [inner.from_dict(v) if isinstance(v, dict) else v for v in value]
    return value


@dataclass
class Model:
    """Base class: lenient construction from JSON dicts."""

    _hints_cache: ClassVar[dict[type, dict[str, Any]]] = {}

    @classmethod
    def _hints(cls) -> dict[str, Any]:
        cached = Model._hints_cache.get(cls)
        if cached is None:
            cached = typing.get_type_hints(cls, globalns=globals())
            Model._hints_cache[cls] = cached
        return cached

    @classmethod
    def from_dict(cls: type[M], data: Any) -> M:
        if isinstance(data, cls):
            return data
        if not isinstance(data, dict):
            raise TypeError(f"cannot build {cls.__name__} from {type(data).__name__}")
        hints = cls._hints()
        kwargs: dict[str, Any] = {}
        for f in dataclasses.fields(cls):
            if f.name == "raw" or not f.init:
                continue
            if f.name in data:
                kwargs[f.name] = _convert(hints.get(f.name, Any), data[f.name])
        obj = cls(**kwargs)
        obj.raw = data  # type: ignore[attr-defined]
        return obj

    def to_dict(self) -> dict[str, Any]:
        """Plain-dict view (drops ``raw``)."""
        out = dataclasses.asdict(self)
        _strip_raw(out)
        return out


def _strip_raw(obj: Any) -> None:
    if isinstance(obj, dict):
        obj.pop("raw", None)
        for v in obj.values():
            _strip_raw(v)
    elif isinstance(obj, list):
        for v in obj:
            _strip_raw(v)


def _raw() -> Any:
    return field(default_factory=dict, repr=False, compare=False)


# ---------------------------------------------------------------------------
# Banks
# ---------------------------------------------------------------------------


@dataclass
class Disposition(Model):
    skepticism: int = 3
    literalism: int = 3
    empathy: int = 3
    raw: dict[str, Any] = _raw()


@dataclass
class Bank(Model):
    id: str = ""
    name: str = ""
    background: str = ""
    disposition: Disposition = field(default_factory=Disposition)
    metadata: dict[str, Any] = field(default_factory=dict)
    created_at: Optional[str] = None
    updated_at: Optional[str] = None
    raw: dict[str, Any] = _raw()


@dataclass
class BankStats(Model):
    memories_by_kind: dict[str, int] = field(default_factory=dict)
    total_memories: int = 0
    entities: int = 0
    documents: int = 0
    links: int = 0
    mental_models: int = 0
    unconsolidated: int = 0
    raw: dict[str, Any] = _raw()


@dataclass
class BankWithStats(Model):
    bank: Bank = field(default_factory=Bank)
    stats: BankStats = field(default_factory=BankStats)
    raw: dict[str, Any] = _raw()


# ---------------------------------------------------------------------------
# Memories
# ---------------------------------------------------------------------------


@dataclass
class Evidence(Model):
    memory_id: str = ""
    quote: str = ""
    raw: dict[str, Any] = _raw()


@dataclass
class Memory(Model):
    id: str = ""
    bank_id: str = ""
    kind: str = "world"
    text: str = ""
    context: Optional[str] = None
    user_id: Optional[str] = None
    agent_id: Optional[str] = None
    run_id: Optional[str] = None
    document_id: Optional[str] = None
    occurred_start: Optional[str] = None
    occurred_end: Optional[str] = None
    mentioned_at: Optional[str] = None
    confidence: Optional[float] = None
    proof_count: int = 1
    evidence: list[Evidence] = field(default_factory=list)
    entities: list[str] = field(default_factory=list)
    tags: list[str] = field(default_factory=list)
    metadata: dict[str, Any] = field(default_factory=dict)
    consolidated: bool = False
    created_at: Optional[str] = None
    updated_at: Optional[str] = None
    raw: dict[str, Any] = _raw()


@dataclass
class MemoryList(Model):
    memories: list[Memory] = field(default_factory=list)
    total: int = 0
    raw: dict[str, Any] = _raw()


@dataclass
class HistoryEvent(Model):
    id: str = ""
    bank_id: str = ""
    memory_id: str = ""
    action: str = "ADD"
    old_text: Optional[str] = None
    new_text: Optional[str] = None
    actor: Optional[str] = None
    created_at: Optional[str] = None
    raw: dict[str, Any] = _raw()


# ---------------------------------------------------------------------------
# Entities & graph
# ---------------------------------------------------------------------------


@dataclass
class Entity(Model):
    id: str = ""
    bank_id: str = ""
    name: str = ""
    entity_type: str = "other"
    aliases: list[str] = field(default_factory=list)
    mention_count: int = 0
    first_seen: Optional[str] = None
    last_seen: Optional[str] = None
    metadata: dict[str, Any] = field(default_factory=dict)
    raw: dict[str, Any] = _raw()


@dataclass
class RelatedEntity(Model):
    entity: Entity = field(default_factory=Entity)
    count: int = 0
    raw: dict[str, Any] = _raw()


@dataclass
class EntityDetail(Model):
    entity: Entity = field(default_factory=Entity)
    memories: list[Memory] = field(default_factory=list)
    related: list[RelatedEntity] = field(default_factory=list)
    raw: dict[str, Any] = _raw()


@dataclass
class GraphNode(Model):
    id: str = ""
    label: str = ""
    entity_type: str = "other"
    count: int = 0
    raw: dict[str, Any] = _raw()


@dataclass
class GraphEdge(Model):
    source: str = ""
    target: str = ""
    weight: int = 0
    raw: dict[str, Any] = _raw()


@dataclass
class EntityGraph(Model):
    nodes: list[GraphNode] = field(default_factory=list)
    edges: list[GraphEdge] = field(default_factory=list)
    raw: dict[str, Any] = _raw()


# ---------------------------------------------------------------------------
# Documents
# ---------------------------------------------------------------------------


@dataclass
class Document(Model):
    id: str = ""
    bank_id: str = ""
    content: str = ""
    context: Optional[str] = None
    metadata: dict[str, Any] = field(default_factory=dict)
    created_at: Optional[str] = None
    updated_at: Optional[str] = None
    raw: dict[str, Any] = _raw()


@dataclass
class DocumentDetail(Model):
    document: Document = field(default_factory=Document)
    memories: list[Memory] = field(default_factory=list)
    raw: dict[str, Any] = _raw()


# ---------------------------------------------------------------------------
# Mental models
# ---------------------------------------------------------------------------


@dataclass
class MentalModel(Model):
    id: str = ""
    bank_id: str = ""
    name: str = ""
    question: str = ""
    content: str = ""
    source_ids: list[str] = field(default_factory=list)
    auto_refresh: bool = False
    stale: bool = False
    filter: dict[str, Any] = field(default_factory=dict)
    last_refreshed_at: Optional[str] = None
    created_at: Optional[str] = None
    updated_at: Optional[str] = None
    raw: dict[str, Any] = _raw()


# ---------------------------------------------------------------------------
# Retain / recall / reflect
# ---------------------------------------------------------------------------


@dataclass
class RetainedMemory(Model):
    id: str = ""
    text: str = ""
    kind: str = "world"
    event: str = "ADD"
    previous_text: Optional[str] = None
    entities: list[str] = field(default_factory=list)
    occurred_start: Optional[str] = None
    occurred_end: Optional[str] = None
    raw: dict[str, Any] = _raw()


@dataclass
class RedactionHit(Model):
    kind: str = ""
    count: int = 0
    raw: dict[str, Any] = _raw()


@dataclass
class RetainResponse(Model):
    bank_id: str = ""
    document_id: Optional[str] = None
    memories: list[RetainedMemory] = field(default_factory=list)
    entities: list[str] = field(default_factory=list)
    redactions: list[RedactionHit] = field(default_factory=list)
    raw: dict[str, Any] = _raw()


@dataclass
class StrategyHit(Model):
    strategy: str = ""
    rank: int = 0
    score: float = 0.0
    raw: dict[str, Any] = _raw()


@dataclass
class RecallHit(Model):
    memory: Memory = field(default_factory=Memory)
    score: float = 0.0
    sources: list[StrategyHit] = field(default_factory=list)
    raw: dict[str, Any] = _raw()


@dataclass
class TimeRange(Model):
    start: Optional[str] = None
    end: Optional[str] = None
    expression: Optional[str] = None
    raw: dict[str, Any] = _raw()


@dataclass
class RecallResponse(Model):
    results: list[RecallHit] = field(default_factory=list)
    entities: list[Entity] = field(default_factory=list)
    time_range: Optional[TimeRange] = None
    total_tokens: int = 0
    trace: Any = None
    raw: dict[str, Any] = _raw()

    @property
    def memories(self) -> list[Memory]:
        """The recalled memories, best first."""
        return [hit.memory for hit in self.results]


@dataclass
class ReflectResponse(Model):
    answer: str = ""
    structured: Any = None
    sources: list[Memory] = field(default_factory=list)
    opinions: list[Memory] = field(default_factory=list)
    mental_models: list[str] = field(default_factory=list)
    queries: list[str] = field(default_factory=list)
    raw: dict[str, Any] = _raw()


# ---------------------------------------------------------------------------
# Maintenance
# ---------------------------------------------------------------------------


@dataclass
class ConsolidationReport(Model):
    bank_id: str = ""
    processed: int = 0
    created: int = 0
    updated: int = 0
    unchanged: int = 0
    raw: dict[str, Any] = _raw()


@dataclass
class BackgroundReport(Model):
    consolidation: list[ConsolidationReport] = field(default_factory=list)
    refreshed_models: list[str] = field(default_factory=list)
    raw: dict[str, Any] = _raw()


# ---------------------------------------------------------------------------
# Request helper
# ---------------------------------------------------------------------------


@dataclass
class MemoryFilter:
    """Conjunctive memory filter (every set field must match).

    Plain dicts are accepted everywhere a filter is; this class is a typed convenience.
    """

    kinds: Optional[list[str]] = None
    user_id: Optional[str] = None
    agent_id: Optional[str] = None
    run_id: Optional[str] = None
    document_id: Optional[str] = None
    tags: Optional[list[str]] = None
    metadata: Optional[dict[str, Any]] = None
    time_start: Any = None
    time_end: Any = None
    consolidated: Optional[bool] = None
    ids: Optional[list[str]] = None

    def to_dict(self) -> dict[str, Any]:
        return {k: v for k, v in dataclasses.asdict(self).items() if v is not None}
