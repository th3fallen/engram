/** Error hierarchy mapped from engram's `{"error": {"code", "message"}}` envelope. */

export class EngramError extends Error {
  /** HTTP status (0 for network errors / timeouts). */
  readonly status: number;
  /** Machine-readable code, e.g. `not_found`, `blocked`, `llm_error`. */
  readonly code: string;
  /** Parsed response body, if any. */
  readonly body: unknown;

  constructor(status: number, code: string, message: string, body?: unknown) {
    super(message);
    this.name = new.target.name;
    this.status = status;
    this.code = code;
    this.body = body;
  }
}

/** 400 `invalid_request` */
export class InvalidRequestError extends EngramError {}
/** 401 `unauthorized` -- missing or wrong API key */
export class AuthError extends EngramError {}
/** 404 `not_found` */
export class NotFoundError extends EngramError {}
/** 409 `conflict` */
export class ConflictError extends EngramError {}
/** 422 `blocked` -- refused by memory defense */
export class BlockedError extends EngramError {}
/** 502 `llm_error` / `embedding_error` / `rerank_error` */
export class UpstreamError extends EngramError {}
/** Any other 5xx */
export class ServerError extends EngramError {}
/** Network failure (status 0) */
export class EngramConnectionError extends EngramError {}
/** Request exceeded `timeoutMs` (status 0) */
export class EngramTimeoutError extends EngramConnectionError {}

type ErrorCtor = new (status: number, code: string, message: string, body?: unknown) => EngramError;

const BY_CODE: Record<string, ErrorCtor> = {
  invalid_request: InvalidRequestError,
  unauthorized: AuthError,
  not_found: NotFoundError,
  conflict: ConflictError,
  blocked: BlockedError,
  llm_error: UpstreamError,
  embedding_error: UpstreamError,
  rerank_error: UpstreamError,
};

const BY_STATUS: Record<number, [ErrorCtor, string]> = {
  400: [InvalidRequestError, "invalid_request"],
  401: [AuthError, "unauthorized"],
  403: [AuthError, "unauthorized"],
  404: [NotFoundError, "not_found"],
  409: [ConflictError, "conflict"],
  422: [BlockedError, "blocked"],
  502: [UpstreamError, "llm_error"],
};

/** Build the most specific error for a non-2xx response. */
export function errorFromResponse(status: number, body: unknown, text = ""): EngramError {
  let code: string | undefined;
  let message = text;
  if (body && typeof body === "object") {
    const err = (body as { error?: unknown }).error;
    if (err && typeof err === "object") {
      const e = err as { code?: unknown; message?: unknown };
      if (typeof e.code === "string" && e.code) code = e.code;
      if (typeof e.message === "string" && e.message) message = e.message;
    } else if (typeof err === "string") {
      message = err;
    } else if (typeof (body as { message?: unknown }).message === "string") {
      message = (body as { message: string }).message;
    }
  }
  const byStatus = BY_STATUS[status];
  const ctor: ErrorCtor =
    (code !== undefined ? BY_CODE[code] : undefined) ??
    byStatus?.[0] ??
    (status >= 500 ? ServerError : EngramError);
  const finalCode = code ?? byStatus?.[1] ?? (status >= 500 ? "internal" : "http_error");
  return new ctor(status, finalCode, message || `HTTP ${status}`, body);
}
