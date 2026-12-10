import type { JsonValue, RemoteEventPage, RemoteHost, RemoteSnapshot } from "@tsukimi/types";
import { dispatchRequest, RequestAbortedError, requireActiveSignal } from "./transport.js";
import type { ApiRequest, RequestOptions, Transport } from "./transport.js";

export interface DesktopRemoteCredentials {
  username?: string;
  password: string;
  readOnly?: boolean;
}

export interface DesktopRemoteRegistration {
  name: string;
  origin: string;
  hostId: string | null;
  role: RemoteHost["role"] | null;
  status: "disconnected" | "connected" | "offline" | "authenticationRequired"
    | "identityMismatch" | "incompatibleProtocol" | "resyncRequired" | "busy";
}

export interface DesktopRemoteCursor {
  readonly host: string;
  readonly hostId: string;
  readonly position: number;
}

export type DesktopRemoteAction = { operation: "list" }
  | { operation: "login"; host: string; credentials: DesktopRemoteCredentials }
  | { operation: "probe" | "host" | "snapshot" | "logout" | "disconnect"; host: string }
  | { operation: "events"; host: string; hostId: string; after: number; limit: number };

export type DesktopRemoteInvoke = (command: "remote_host_request", args: { action: DesktopRemoteAction }) => Promise<JsonValue>;

export class DesktopRemoteError extends Error {
  constructor(readonly code: string, readonly status: number | null = null, readonly retryable = false) {
    super(code);
    this.name = "DesktopRemoteError";
  }
}

function remoteError(cause: unknown): DesktopRemoteError {
  const error = cause as Partial<DesktopRemoteError> | null;
  if (error && typeof error.code === "string" && /^(?:REMOTE_[A-Z_]+|LOCAL_WINDOW_NOT_AUTHORIZED)$/.test(error.code)
    && (error.status === null || typeof error.status === "number" && Number.isInteger(error.status) && error.status >= 400 && error.status <= 599)
    && typeof error.retryable === "boolean") {
    return new DesktopRemoteError(error.code, error.status, error.retryable);
  }
  return new DesktopRemoteError("REMOTE_DESKTOP_UNAVAILABLE");
}

async function call<Response>(invoke: DesktopRemoteInvoke, action: DesktopRemoteAction): Promise<Response> {
  try {
    return await invoke("remote_host_request", { action }) as Response;
  } catch (error) {
    throw remoteError(error);
  }
}

export async function listDesktopRemoteHosts(invoke: DesktopRemoteInvoke, options?: RequestOptions): Promise<DesktopRemoteRegistration[]> {
  const result = await dispatchRequest(() => call<{ items: DesktopRemoteRegistration[] }>(invoke, { operation: "list" }), options);
  if (!Array.isArray(result?.items)) throw new DesktopRemoteError("REMOTE_INVALID_RESPONSE");
  return result.items;
}

function position(value: number): boolean {
  return Number.isSafeInteger(value) && value >= 0;
}

function parsePage(path: string): { after?: number; limit: number } | undefined {
  const prefix = "/api/v1/remote/events";
  if (path === prefix) return { limit: 50 };
  if (!path.startsWith(`${prefix}?`)) return undefined;
  const values = new Map<string, number>();
  for (const pair of path.slice(prefix.length + 1).split("&")) {
    const parts = /^(after|limit)=(0|[1-9][0-9]*)$/.exec(pair);
    const key = parts?.[1];
    const value = Number(parts?.[2]);
    if (key === undefined || !position(value) || values.has(key)) throw new DesktopRemoteError("REMOTE_INVALID_CURSOR");
    values.set(key, value);
  }
  const after = values.get("after");
  const limit = values.get("limit") ?? 50;
  return after === undefined ? { limit } : { after, limit };
}

export class DesktopRemoteTransport implements Transport {
  readonly #invoke: DesktopRemoteInvoke;
  readonly #name: string;
  #hostId: string | undefined;
  #cursor: DesktopRemoteCursor | undefined;
  #pending = false;
  #sessionRevision = 0;

  constructor(invoke: DesktopRemoteInvoke, host: string) {
    if (!/^[a-z0-9_-]{1,48}$/.test(host)) throw new DesktopRemoteError("REMOTE_HOST_NOT_REGISTERED");
    this.#invoke = invoke;
    this.#name = host;
  }

  get cursor(): DesktopRemoteCursor | undefined {
    return this.#cursor;
  }

  get sessionRevision(): number {
    return this.#sessionRevision;
  }

  private async execute<Response>(operation: DesktopRemoteAction, accept: (result: Response) => Response, options?: RequestOptions): Promise<Response> {
    requireActiveSignal(options?.signal);
    if (this.#pending) throw new DesktopRemoteError("REMOTE_HOST_BUSY", null, true);
    try {
      return await dispatchRequest(async (signal) => {
        this.#pending = true;
        if (["login", "logout", "disconnect"].includes(operation.operation)) {
          this.#sessionRevision++;
          this.#cursor = undefined;
        }
        try {
          const result = await call<Response>(this.#invoke, operation);
          if (signal?.aborted) throw new RequestAbortedError("aborted", true);
          return accept(result);
        } catch (error) {
          if (error instanceof DesktopRemoteError) {
            if (error.status === 401 || error.status === 403 || ["REMOTE_HOST_MISMATCH", "REMOTE_AUTHENTICATION_REQUIRED",
              "REMOTE_PERMISSION_DENIED", "REMOTE_INVALID_RESPONSE", "REMOTE_INCOMPATIBLE_PROTOCOL",
              "REMOTE_REDIRECT_DENIED"].includes(error.code)) {
              this.#sessionRevision++;
              this.#cursor = undefined;
            }
            if (error.code === "REMOTE_RESYNC_REQUIRED") this.#cursor = undefined;
          }
          throw error;
        } finally {
          this.#pending = false;
        }
      }, options);
    } catch (error) {
      if (error instanceof RequestAbortedError && error.dispatched && ["snapshot", "events"].includes(operation.operation)) this.#cursor = undefined;
      throw error;
    }
  }

  private identity(result: { hostId: string }): string {
    if (!result || typeof result.hostId !== "string" || !/^[0-9a-f]{32}$/.test(result.hostId)) {
      throw new DesktopRemoteError("REMOTE_INVALID_RESPONSE");
    }
    if (this.#hostId !== undefined && result.hostId !== this.#hostId) throw new DesktopRemoteError("REMOTE_HOST_MISMATCH");
    return result.hostId;
  }

  private acceptHost(info: RemoteHost): RemoteHost {
    const hostId = this.identity(info);
    if (info.protocolVersion !== 1) throw new DesktopRemoteError("REMOTE_INCOMPATIBLE_PROTOCOL");
    this.#hostId = hostId;
    return info;
  }

  async login(credentials: DesktopRemoteCredentials, options?: RequestOptions): Promise<RemoteHost> {
    return this.execute({ operation: "login", host: this.#name, credentials }, (info: RemoteHost) => this.acceptHost(info), options);
  }

  async probe(options?: RequestOptions): Promise<{ observedHostId: string; authenticated: false }> {
    return this.execute({ operation: "probe", host: this.#name }, (result) => result, options);
  }

  async disconnect(options?: RequestOptions): Promise<{ disconnected: true; serverRevocation: "notAttempted" }> {
    return this.execute({ operation: "disconnect", host: this.#name }, (result) => result, options);
  }

  async poll(cursor: DesktopRemoteCursor, limit = 50, options?: RequestOptions): Promise<RemoteEventPage> {
    requireActiveSignal(options?.signal);
    if (cursor.host !== this.#name || cursor.hostId !== this.#hostId) throw new DesktopRemoteError("REMOTE_CURSOR_HOST_MISMATCH");
    if (!position(cursor.position) || !Number.isInteger(limit) || limit < 1 || limit > 100) throw new DesktopRemoteError("REMOTE_INVALID_CURSOR");
    if (cursor.position !== this.#cursor?.position) throw new DesktopRemoteError("REMOTE_RESYNC_REQUIRED", null, true);
    return this.execute({ operation: "events", host: this.#name, hostId: cursor.hostId, after: cursor.position, limit }, (page: RemoteEventPage) => {
      const hostId = this.identity(page);
      if (!position(page.cursor) || page.cursor < cursor.position || typeof page.hasMore !== "boolean"
        || page.hasMore && page.cursor === cursor.position || !Array.isArray(page.items) || page.items.length > limit) {
        throw new DesktopRemoteError("REMOTE_INVALID_RESPONSE");
      }
      let previous = cursor.position;
      for (const event of page.items) {
        if (!event || !position(event.seq) || event.seq <= previous || event.seq > page.cursor) {
          throw new DesktopRemoteError("REMOTE_INVALID_RESPONSE");
        }
        if (event.hostId !== hostId) throw new DesktopRemoteError("REMOTE_HOST_MISMATCH");
        previous = event.seq;
      }
      this.#cursor = Object.freeze({ host: this.#name, hostId, position: page.cursor });
      return page;
    }, options);
  }

  async request<Response>(request: ApiRequest, options?: RequestOptions): Promise<Response> {
    requireActiveSignal(options?.signal);
    if (request.idempotencyKey === undefined && request.method === "GET" && request.body === undefined) {
      if (request.path === "/api/v1/remote/host") {
        return await this.execute({ operation: "host", host: this.#name }, (info: RemoteHost) => this.acceptHost(info), options) as Response;
      }
      if (["/api/v1/remote/snapshot", "/api/v1/remote/instances"].includes(request.path)) {
        return await this.execute({ operation: "snapshot", host: this.#name }, (snapshot: RemoteSnapshot) => {
          const hostId = this.identity(snapshot);
          if (!position(snapshot.cursor) || !Array.isArray(snapshot.items) || snapshot.items.length > 256) {
            throw new DesktopRemoteError("REMOTE_INVALID_RESPONSE");
          }
          this.#hostId = hostId;
          this.#cursor = Object.freeze({ host: this.#name, hostId, position: snapshot.cursor });
          return snapshot;
        }, options) as Response;
      }
      const page = parsePage(request.path);
      if (page) {
        if (!this.#cursor || page.after !== undefined && page.after !== this.#cursor.position) {
          throw new DesktopRemoteError("REMOTE_RESYNC_REQUIRED", null, true);
        }
        return await this.poll(this.#cursor, page.limit, options) as Response;
      }
    }
    if (request.idempotencyKey === undefined && request.method === "POST" && request.path === "/api/v1/auth/logout"
      && (request.body === undefined || request.body !== null && typeof request.body === "object"
        && !Array.isArray(request.body) && Object.keys(request.body).length === 0)) {
      return this.execute({ operation: "logout", host: this.#name }, (result: Response) => result, options);
    }
    throw new DesktopRemoteError("REMOTE_OPERATION_UNSUPPORTED");
  }
}
