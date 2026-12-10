import type { ApiErrorBody, JsonValue, Session } from "@tsukimi/types";

export interface ApiRequest {
  method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  path: string;
  body?: unknown;
  idempotencyKey?: string;
}

export interface RequestOptions {
  readonly signal?: AbortSignal;
}

export interface Transport {
  readonly sessionRevision?: number | undefined;
  request<Result>(request: ApiRequest, options?: RequestOptions): Promise<Result>;
}

export class RequestAbortedError extends Error {
  constructor(readonly reason: "aborted" | "timeout", readonly dispatched: boolean) {
    super(dispatched ? "Stopped waiting for a dispatched request; the server outcome is unknown" : "Request was not dispatched");
    this.name = reason === "timeout" ? "TimeoutError" : "AbortError";
  }
}

export class TransportError extends Error {
  constructor(readonly code: string, message: string, readonly retryable = false) {
    super(message);
    this.name = "TransportError";
  }
}

export function requireActiveSignal(signal: AbortSignal | undefined): void {
  if (signal?.aborted) throw new RequestAbortedError("aborted", false);
}

export async function dispatchRequest<Result>(
  operation: (signal: AbortSignal | undefined) => Promise<Result>,
  options?: RequestOptions,
  timeoutMs?: number,
): Promise<Result> {
  const caller = options?.signal;
  requireActiveSignal(caller);
  if (!caller && timeoutMs === undefined) return operation(undefined);
  return new Promise((resolve, reject) => {
    const controller = new AbortController();
    let finished = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const settle = () => {
      if (finished) return false;
      finished = true;
      if (timer !== undefined) clearTimeout(timer);
      caller?.removeEventListener("abort", abandon);
      return true;
    };
    const stop = (reason: RequestAbortedError["reason"]) => {
      if (!settle()) return;
      controller.abort();
      reject(new RequestAbortedError(reason, true));
    };
    const abandon = () => stop("aborted");
    caller?.addEventListener("abort", abandon, { once: true });
    if (timeoutMs !== undefined) timer = setTimeout(() => stop("timeout"), timeoutMs);
    try {
      operation(controller.signal).then(
        (result) => { if (settle()) resolve(result); },
        (error: unknown) => { if (settle()) reject(error); },
      );
    } catch (error) {
      if (settle()) reject(error);
    }
  });
}

export function withRequestOptions(transport: Transport, defaults: RequestOptions): Transport {
  const defaultSignal = defaults.signal;
  return {
    get sessionRevision() { return transport.sessionRevision; },
    async request<Result>(request: ApiRequest, options?: RequestOptions): Promise<Result> {
      const signal = options?.signal && defaultSignal && options.signal !== defaultSignal
        ? AbortSignal.any([defaultSignal, options.signal]) : options?.signal ?? defaultSignal;
      requireActiveSignal(signal);
      return transport.request<Result>(request, signal ? { signal } : undefined);
    },
  };
}

export class ApiError extends Error {
  readonly status: number;
  readonly body: ApiErrorBody;

  constructor(status: number, body: ApiErrorBody) {
    super(body.message);
    this.name = "ApiError";
    this.status = status;
    this.body = body;
  }
}

export function withQuery(route: string, query: Record<string, string | number | undefined>): string {
  const values = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (typeof value === "number" && (!Number.isSafeInteger(value) || value < 0)) throw new TypeError("Query integers must be nonnegative and safely representable");
    if (value !== undefined) values.append(key, String(value));
  }
  return values.size ? `${route}?${values.toString()}` : route;
}

function route(request: ApiRequest): void {
  if (!["GET", "POST", "PUT", "PATCH", "DELETE"].includes(request.method)
    || typeof request.path !== "string" || request.path.length > 2048
    || !/^\/api\/v1\/[a-z][a-z0-9_/-]*(?:\?[^#]*)?$/i.test(request.path)
    || /[^!-~]/.test(request.path)) {
    throw new TypeError("API path must remain inside /api/v1");
  }
}

export function serviceOrigin(value: string): string {
  const parsed = new URL(value);
  const reviewed = value.endsWith("/") ? value.slice(0, -1) : value;
  if (!["http:", "https:"].includes(parsed.protocol) || parsed.username || parsed.password
    || parsed.search || parsed.hash || parsed.pathname !== "/" || reviewed !== parsed.origin || parsed.port === "0") {
    throw new TypeError("Expected an exact HTTP(S) origin without credentials");
  }
  if (parsed.protocol === "http:" && !["localhost", "[::1]"].includes(parsed.hostname) && !/^127(?:\.[0-9]+){3}$/.test(parsed.hostname)) {
    throw new TypeError("Plain HTTP is restricted to loopback");
  }
  return parsed.origin;
}

function decodeError(status: number, value: unknown): ApiError {
  const body = value as Partial<ApiErrorBody> | null;
  if (body && typeof body.code === "string" && typeof body.message === "string"
    && typeof body.requestId === "string" && typeof body.retryable === "boolean"
    && Array.isArray(body.suggestedActions) && body.suggestedActions.every((item) => typeof item === "string")
    && Object.hasOwn(body, "detail")) {
    return new ApiError(status, body as ApiErrorBody);
  }
  return new ApiError(status, { code: "INVALID_ERROR_RESPONSE", message: "The server returned an invalid error response",
    detail: null, retryable: false, suggestedActions: ["reconnect"], requestId: "unknown" });
}

export interface HttpOptions {
  baseUrl: string;
  fetch?: typeof globalThis.fetch;
  timeoutMs?: number;
  origin?: string;
  cookie?: string;
  csrfToken?: string;
  onSession?: (session: Session) => void;
}

const HOST_ID = /^[a-f0-9]{32}$/;
const HTTP_LIMIT = 8 * 1024 * 1024;
const JSON_FORMAT = /^application\/json(?:\s*;|$)/i;

async function readJson(response: Response, signal: AbortSignal | undefined): Promise<unknown> {
  const stream = response.body;
  if (!stream) throw new TransportError("INVALID_RESPONSE", "Expected a JSON API response");
  const reader = stream.getReader();
  const cancel = () => { void reader.cancel().catch(() => undefined); };
  signal?.addEventListener("abort", cancel, { once: true });
  try {
    if (!JSON_FORMAT.test(response.headers.get("content-type") ?? "")) throw new SyntaxError();
    if (Number(response.headers.get("content-length")) > HTTP_LIMIT) throw new RangeError();
    const decoder = new TextDecoder("utf-8", { fatal: true });
    let remaining = HTTP_LIMIT;
    let text = "";
    for (;;) {
      const result = await reader.read().catch(() => {
        throw new TransportError("TRANSPORT_UNAVAILABLE", "The response could not be read", true);
      });
      if (result.done) break;
      remaining -= result.value.byteLength;
      if (remaining < 0) throw new RangeError();
      text += decoder.decode(result.value, { stream: true });
    }
    return JSON.parse(text + decoder.decode()) as unknown;
  } catch (error) {
    cancel();
    if (error instanceof RangeError) throw new TransportError("HTTP_RESPONSE_LIMIT", "The API response exceeded the SDK byte limit");
    if (error instanceof SyntaxError || error instanceof TypeError) throw new TransportError("INVALID_RESPONSE", "Expected a JSON API response");
    if (error instanceof TransportError) throw error;
    throw new TransportError("TRANSPORT_UNAVAILABLE", "The response could not be read", true);
  } finally {
    signal?.removeEventListener("abort", cancel);
    reader.releaseLock();
  }
}

function cookiePair(value: string, name: string): boolean {
  return value.startsWith(`${name}=`) && /^[A-Za-z0-9_-]{1,512}$/.test(value.slice(name.length + 1));
}

function receivedCookie(headers: Headers, name: string, secure: boolean): string {
  const values = headers.getSetCookie();
  const [pair, ...attributes] = (values.length === 1 ? values[0] ?? "" : "").split(";").map((value) => value.trim());
  const flags = attributes.map((value) => value.toLowerCase());
  if (!pair || !cookiePair(pair, name) || new Set(flags.map((value) => value.split("=", 1)[0])).size !== flags.length
    || !flags.includes("httponly") || !flags.includes("samesite=strict") || !flags.includes(secure ? "path=/" : "path=/api/v1")
    || secure && !flags.includes("secure") || flags.some((value) => value.startsWith("domain="))) {
    throw new TransportError("INVALID_SESSION", "The server did not issue the expected session cookie");
  }
  return pair;
}

export class HttpTransport implements Transport {
  readonly #origin: string;
  readonly #browser: boolean;
  readonly #timeout: number;
  readonly #onSession: HttpOptions["onSession"];
  readonly #send: typeof globalThis.fetch;
  #csrfToken: string | undefined;
  #cookie: string | undefined;
  #remoteHostId: string | undefined;
  #role: Session["role"] | undefined;
  #negotiated = false;
  #sessionRevision = 0;
  #authPending = false;

  constructor(options: HttpOptions) {
    this.#origin = serviceOrigin(options.baseUrl);
    if (options.origin !== undefined && options.origin !== this.#origin) throw new TypeError("Expected exact matching Origin");
    if (globalThis.location && globalThis.location.origin !== this.#origin) throw new TypeError("Expected the current browser origin");
    this.#browser = !!globalThis.location;
    this.#timeout = options.timeoutMs ?? 15000;
    if (!Number.isSafeInteger(this.#timeout) || this.#timeout < 1 || this.#timeout > 120000) throw new TypeError("Expected a bounded HTTP timeout");
    this.#send = options.fetch ?? globalThis.fetch.bind(globalThis);
    this.#onSession = options.onSession;
    this.#csrfToken = options.csrfToken;
    if (options.cookie !== undefined) {
      if (this.#browser) throw new TypeError("Browser sessions must use the same-origin cookie managed by the browser");
      if (this.#origin.startsWith("https:")) {
        const identity = /^__Host-tsukimi_([a-f0-9]{32})=/.exec(options.cookie)?.[1];
        if (!identity || !cookiePair(options.cookie, `__Host-tsukimi_${identity}`)) throw new TypeError("Expected a host-bound HTTPS session cookie");
        this.#remoteHostId = identity;
      } else if (!cookiePair(options.cookie, "tsukimi_session")) {
        throw new TypeError("Expected a local session cookie");
      }
      this.#cookie = options.cookie;
    }
  }

  get sessionRevision(): number {
    return this.#sessionRevision;
  }

  private clearSession(): void {
    this.#cookie = undefined;
    this.#csrfToken = undefined;
    this.#role = undefined;
    this.#negotiated = false;
    this.#sessionRevision++;
  }

  async request<Result>(request: ApiRequest, options?: RequestOptions): Promise<Result> {
    requireActiveSignal(options?.signal);
    route(request);
    const { method, path, idempotencyKey } = request;
    const body = request.body === undefined ? undefined : JSON.stringify(request.body);
    const discovery = path === "/api/v1/remote/host";
    const remote = path.startsWith("/api/v1/remote/");
    const secure = this.#origin.startsWith("https://");
    const login = path === "/api/v1/auth/login" || path === "/api/v1/auth/setup";
    const logout = path === "/api/v1/auth/logout";
    const resume = method === "GET" && path === "/api/v1/auth/session";
    const auth = login || logout || resume;
    if (remote && !secure) throw new TypeError("Remote management requires HTTPS");
    if (this.#authPending) throw new TransportError("AUTH_TRANSITION_PENDING", "Wait for the current authentication operation", true);
    const remoteHost = this.#remoteHostId;
    const headers = new Headers({ Accept: "application/json", "X-Tsukimi-Protocol": "1" });
    if (remote && !discovery) {
      if (!this.#negotiated || !remoteHost) throw new TransportError("REMOTE_HOST_NOT_NEGOTIATED", "Negotiate the remote host before making scoped requests");
      headers.set("X-Tsukimi-Host-Id", remoteHost);
    }
    if (!this.#browser) headers.set("Origin", this.#origin);
    if (!login && this.#cookie !== undefined) headers.set("Cookie", this.#cookie);
    if (!login && method !== "GET" && this.#csrfToken !== undefined) headers.set("X-CSRF-Token", this.#csrfToken);
    if (body !== undefined) headers.set("Content-Type", "application/json");
    if (idempotencyKey !== undefined) headers.set("Idempotency-Key", idempotencyKey);
    return dispatchRequest(async (signal) => {
      if (auth) {
        this.#authPending = true;
        if (login) this.clearSession();
        if (logout) this.#sessionRevision++;
      }
      const revision = this.#sessionRevision;
      try {
        let response: Response;
        try {
          response = await this.#send(new URL(path, this.#origin), {
            method, headers, credentials: "same-origin", redirect: "manual", cache: "no-store",
            ...(signal ? { signal } : {}), ...(body !== undefined ? { body } : {}),
          });
        } catch {
          throw new TransportError("TRANSPORT_UNAVAILABLE", "API fetch failed", true);
        }
        if (response.type === "opaqueredirect" || response.redirected || response.status >= 300 && response.status < 400
          || response.url && new URL(response.url).origin !== this.#origin) {
          void response.body?.cancel().catch(() => undefined);
          throw new TransportError("HTTP_REDIRECT_DENIED", "Unexpected API response origin or redirect");
        }
        const responseHost = response.headers.get("X-Tsukimi-Host-Id");
        const checkContext = () => {
          if (signal?.aborted) throw new RequestAbortedError("aborted", true);
          if (revision !== this.#sessionRevision) throw new TransportError("AUTH_CONTEXT_CHANGED", "The authentication context changed");
        };
        if (signal?.aborted || revision !== this.#sessionRevision) void response.body?.cancel().catch(() => undefined);
        checkContext();
        if (secure && (remote || auth || this.#remoteHostId !== undefined)
          && (!responseHost || !HOST_ID.test(responseHost) || this.#remoteHostId !== undefined && this.#remoteHostId !== responseHost)) {
          void response.body?.cancel().catch(() => undefined);
          this.clearSession();
          throw new TransportError("REMOTE_HOST_MISMATCH", "Remote host identity changed or is invalid");
        }
        let value: unknown;
        try { value = await readJson(response, signal); } catch (error) {
          checkContext();
          if (response.ok || error instanceof TransportError && error.code !== "INVALID_RESPONSE") throw error;
          value = null;
        }
        checkContext();
        if (!response.ok) {
          if (response.status === 401 && !login) this.clearSession();
          throw decodeError(response.status, value);
        }
        if (remote) {
          const metadata = value as { hostId?: unknown; protocolVersion?: unknown; role?: unknown } | null;
          if (metadata?.hostId !== responseHost || this.#remoteHostId !== undefined && this.#remoteHostId !== responseHost) {
            this.clearSession();
            throw new TransportError("REMOTE_HOST_MISMATCH", "Remote host identity changed or is invalid");
          }
          if (discovery) {
            if (metadata?.protocolVersion !== 1) throw new TransportError("REMOTE_INCOMPATIBLE_PROTOCOL", "Unsupported remote protocol version");
            if (this.#role !== undefined && metadata.role !== this.#role) {
              this.clearSession();
              throw new TransportError("AUTH_CONTEXT_CHANGED", "The authentication role changed");
            }
            this.#remoteHostId = responseHost ?? undefined;
            this.#negotiated = true;
          }
        }
        if (logout) this.clearSession();
        if (login || resume) {
          const session = value as Session | null;
          if (!session || typeof session.csrfToken !== "string" || !/^[A-Za-z0-9_-]{1,512}$/.test(session.csrfToken)
            || !Number.isSafeInteger(session.expiresAt) || session.expiresAt < 1 || !["admin", "operator", "viewer"].includes(session.role)) {
            throw new TransportError("INVALID_SESSION", "Invalid session response");
          }
          if (login && !this.#browser) {
            this.#cookie = receivedCookie(response.headers, secure ? `__Host-tsukimi_${responseHost}` : "tsukimi_session", secure);
          }
          if (resume && (this.#csrfToken !== session.csrfToken || this.#role !== session.role)) {
            this.#sessionRevision++;
            this.#negotiated = false;
          }
          this.#csrfToken = session.csrfToken;
          this.#role = session.role;
          if (secure) this.#remoteHostId = responseHost ?? undefined;
          this.#onSession?.(session);
        }
        return value as Result;
      } finally {
        if (auth) this.#authPending = false;
      }
    }, options, this.#timeout);
  }
}

export interface DesktopResponse {
  status: number;
  body: JsonValue;
}

export type DesktopInvoke = (command: "api_request", args: { request: ApiRequest }) => Promise<DesktopResponse>;

export class DesktopTransport implements Transport {
  constructor(private readonly invoke: DesktopInvoke) {}

  async request<Result>(request: ApiRequest, options?: RequestOptions): Promise<Result> {
    requireActiveSignal(options?.signal);
    route(request);
    const { method, path, body, idempotencyKey } = request;
    const wire: ApiRequest = { method, path, ...(body !== undefined ? { body } : {}), ...(idempotencyKey !== undefined ? { idempotencyKey } : {}) };
    return dispatchRequest(async () => {
      let response: DesktopResponse;
      try { response = await this.invoke("api_request", { request: wire }); } catch (error) {
        if (error === "LOCAL_WINDOW_NOT_AUTHORIZED") throw new TransportError(error, "The current window cannot access local IPC");
        throw new TransportError("LOCAL_API_UNAVAILABLE", "The local API transport is unavailable", true);
      }
      if (!response || !Number.isInteger(response.status) || response.status < 200 || response.status > 599 || !Object.hasOwn(response, "body")) {
        throw new TransportError("INVALID_RESPONSE", "Invalid local API response envelope");
      }
      if (response.status >= 300) throw decodeError(response.status, response.body);
      return response.body as Result;
    }, options);
  }
}
