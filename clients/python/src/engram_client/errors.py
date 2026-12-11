"""Exception hierarchy mapped from engram's error envelope.

Non-2xx responses carry ``{"error": {"code": "...", "message": "..."}}``.
"""

from __future__ import annotations

from typing import Any, Optional

__all__ = [
    "EngramError",
    "InvalidRequestError",
    "AuthError",
    "NotFoundError",
    "ConflictError",
    "BlockedError",
    "UpstreamError",
    "ServerError",
    "EngramConnectionError",
    "EngramTimeoutError",
    "error_from_response",
]


class EngramError(Exception):
    """Base error. ``status`` is the HTTP status (0 for transport errors)."""

    default_code = "internal"

    def __init__(
        self,
        status: int,
        code: Optional[str] = None,
        message: str = "",
        body: Any = None,
    ) -> None:
        self.status = status
        self.code = code or self.default_code
        self.message = message
        self.body = body
        super().__init__(f"[{status} {self.code}] {message}" if status else f"[{self.code}] {message}")


class InvalidRequestError(EngramError):
    """400 ``invalid_request``."""

    default_code = "invalid_request"


class AuthError(EngramError):
    """401 ``unauthorized`` -- missing or wrong API key."""

    default_code = "unauthorized"


class NotFoundError(EngramError):
    """404 ``not_found``."""

    default_code = "not_found"


class ConflictError(EngramError):
    """409 ``conflict``."""

    default_code = "conflict"


class BlockedError(EngramError):
    """422 ``blocked`` -- content refused by memory defense (redaction mode ``block``)."""

    default_code = "blocked"


class UpstreamError(EngramError):
    """502 ``llm_error`` / ``embedding_error`` / ``rerank_error`` -- a model provider failed."""

    default_code = "llm_error"


class ServerError(EngramError):
    """Any other 5xx."""

    default_code = "internal"


class EngramConnectionError(EngramError):
    """The server could not be reached."""

    default_code = "connection_error"


class EngramTimeoutError(EngramConnectionError):
    """The request timed out."""

    default_code = "timeout"


_BY_CODE: dict[str, type[EngramError]] = {
    "invalid_request": InvalidRequestError,
    "unauthorized": AuthError,
    "not_found": NotFoundError,
    "conflict": ConflictError,
    "blocked": BlockedError,
    "llm_error": UpstreamError,
    "embedding_error": UpstreamError,
    "rerank_error": UpstreamError,
}

_BY_STATUS: dict[int, type[EngramError]] = {
    400: InvalidRequestError,
    401: AuthError,
    403: AuthError,
    404: NotFoundError,
    409: ConflictError,
    422: BlockedError,
    502: UpstreamError,
}


def error_from_response(status: int, body: Any, text: str = "") -> EngramError:
    """Build the most specific :class:`EngramError` for a non-2xx response."""
    code: Optional[str] = None
    message = text
    if isinstance(body, dict):
        err = body.get("error")
        if isinstance(err, dict):
            code = err.get("code") or None
            message = err.get("message") or message
        elif isinstance(err, str):
            message = err
        elif isinstance(body.get("message"), str):
            message = body["message"]
    cls = _BY_CODE.get(code or "") or _BY_STATUS.get(status)
    if cls is None:
        cls = ServerError if status >= 500 else EngramError
    if not message:
        message = f"HTTP {status}"
    return cls(status, code, message, body)
