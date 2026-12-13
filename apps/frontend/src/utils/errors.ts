import {
  ApiError,
  DesktopRemoteError,
  EventSyncError,
  RequestAbortedError,
  TransportError,
} from "@tsukimi/sdk";

export interface PresentedError {
  code: string;
  title: string;
  description: string;
  status: number | null;
  requestId: string | null;
  retryable: boolean;
  dispatched: boolean;
  needsAuth: boolean;
  needsResync: boolean;
  suggestedActions: string[];
}

type TranslateFn = (key: string, named?: Record<string, unknown>) => string;
type ExistsFn = (key: string) => boolean;

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return value && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : undefined;
}

function translatedCode(code: string, t: TranslateFn, te: ExistsFn): string | null {
  const key = `errorCodes.${code}`;
  return te(key) ? t(key) : null;
}

function translatedCause(code: string, detail: unknown, t: TranslateFn, te: ExistsFn): string | null {
  const fields = asRecord(detail);
  const kind = fields?.kind;
  if (typeof kind !== "string") return null;

  let key: string;
  if (code === "NETWORK_ERROR") {
    key = `errorDetails.network.${kind}`;
  } else if (code === "RUNTIME_IO") {
    const reason = kind === "NotFound" && fields?.operation === "open_archive" ? "archiveNotFound" : kind;
    key = `errorDetails.runtime.${reason}`;
  } else {
    return null;
  }
  return te(key) ? t(key) : null;
}

function translatedDetail(code: string, detail: unknown, t: TranslateFn, te: ExistsFn): string | null {
  if (code !== "MARKET_SYNC_INCOMPLETE") return translatedCause(code, detail, t, te);

  const failures = asRecord(asRecord(detail)?.failures);
  const summary = translatedCode(code, t, te);
  if (!failures || !summary) return null;

  const reasons = new Set<string>();
  for (const entry of Object.values(failures)) {
    const failure = asRecord(entry);
    if (typeof failure?.code !== "string") continue;
    const reason = translatedCause(failure.code, failure.detail, t, te) ?? translatedCode(failure.code, t, te);
    if (reason && reason !== summary) reasons.add(reason);
  }
  return reasons.size ? [summary, ...reasons].join(" ") : null;
}

export function localizedErrorText(
  code: string,
  detail: unknown,
  t: TranslateFn,
  te: ExistsFn,
): string | null {
  return translatedDetail(code, detail, t, te) ?? translatedCode(code, t, te);
}

export function describeError(error: unknown, t: TranslateFn, te: ExistsFn): PresentedError {
  if (error instanceof ApiError) {
    const code = error.body.code || "API_ERROR";
    const detailed = translatedDetail(code, error.body.detail, t, te);
    const localized = detailed ?? translatedCode(code, t, te);
    const needsAuth = error.status === 401 || code === "unauthenticated" || code === "csrf_denied";
    const needsResync =
      code === "RESYNC_REQUIRED" ||
      code === "invalid_cursor" ||
      code === "SETTINGS_CONFLICT" ||
      code === "REVISION_CONFLICT" ||
      code === "FILE_CONFLICT" ||
      code === "GUOBA_CONFLICT" ||
      code === "REMOTE_ACCOUNT_CHANGED";
    const showResponseMessage = !detailed &&
      code !== "BRIDGE_FRAMEWORK_UNSUPPORTED" && code !== "BRIDGE_NODE_UNSUPPORTED";

    return {
      code,
      title: localized ?? t("errors.apiFailedTitle", { status: error.status }),
      description: localized
        ? showResponseMessage && error.body.message !== localized ? error.body.message || "" : ""
        : error.body.message || t("errors.fallbackDescription"),
      status: error.status,
      requestId: error.body.requestId || null,
      retryable: error.body.retryable,
      dispatched: false,
      needsAuth,
      needsResync,
      suggestedActions: [...error.body.suggestedActions],
    };
  }

  if (error instanceof RequestAbortedError) {
    const code = error.reason === "timeout" ? "REQUEST_TIMEOUT" : "REQUEST_ABORTED";
    return {
      code,
      title: error.reason === "timeout" ? t("errors.timeoutTitle") : t("errors.abortedTitle"),
      description: error.dispatched ? t("errors.dispatchedWarning") : t("errors.notDispatchedInfo"),
      status: null,
      requestId: null,
      retryable: !error.dispatched && error.reason === "timeout",
      dispatched: error.dispatched,
      needsAuth: false,
      needsResync: error.dispatched,
      suggestedActions: error.dispatched ? ["refresh"] : ["retry"],
    };
  }

  if (error instanceof DesktopRemoteError) {
    const key = `errorCodes.${error.code}`;
    const localized = te(key) ? t(key) : null;
    return {
      code: error.code,
      title: localized ?? t("errors.remoteDesktopTitle"),
      description: localized ?? error.code,
      status: error.status,
      requestId: null,
      retryable: error.retryable,
      dispatched: false,
      needsAuth: error.status === 401 || error.code === "REMOTE_AUTHENTICATION_REQUIRED",
      needsResync: error.code === "REMOTE_RESYNC_REQUIRED",
      suggestedActions: [],
    };
  }

  if (error instanceof EventSyncError) {
    const key = `errorCodes.${error.code}`;
    const localized = te(key) ? t(key) : error.message;
    return {
      code: error.code,
      title: t("errors.eventSyncTitle"),
      description: localized,
      status: null,
      requestId: null,
      retryable: false,
      dispatched: false,
      needsAuth: error.code === "EVENT_SCOPE_CHANGED",
      needsResync: true,
      suggestedActions: ["resync"],
    };
  }

  if (error instanceof TransportError) {
    const key = `errorCodes.${error.code}`;
    const localized = te(key) ? t(key) : null;
    return {
      code: error.code,
      title: localized ?? t("errors.transportTitle"),
      description: localized ?? error.message,
      status: null,
      requestId: null,
      retryable: error.retryable,
      dispatched: false,
      needsAuth: error.code === "AUTH_CONTEXT_CHANGED" || error.code === "INVALID_SESSION",
      needsResync: error.code === "REMOTE_HOST_MISMATCH",
      suggestedActions: error.retryable ? ["reconnect"] : [],
    };
  }

  if (error && typeof error === "object" && "code" in error && "message" in error) {
    const taskErr = error as { code: string; message: string; detail?: unknown; retryable?: boolean };
    const localized = localizedErrorText(taskErr.code, taskErr.detail, t, te);
    return {
      code: taskErr.code,
      title: localized ?? t("errors.taskFailedTitle"),
      description: localized ?? taskErr.message,
      status: null,
      requestId: null,
      retryable: Boolean(taskErr.retryable),
      dispatched: false,
      needsAuth: false,
      needsResync: false,
      suggestedActions: [],
    };
  }

  return {
    code: "CLIENT_ERROR",
    title: t("errors.unexpectedTitle"),
    description: error instanceof Error ? error.message : t("errors.fallbackDescription"),
    status: null,
    requestId: null,
    retryable: false,
    dispatched: false,
    needsAuth: false,
    needsResync: false,
    suggestedActions: [],
  };
}

export function formatSanitizedDiagnostic(info: PresentedError): string {
  return JSON.stringify(
    {
      code: info.code,
      message: info.title,
      status: info.status,
      requestId: info.requestId,
      retryable: info.retryable,
      dispatched: info.dispatched,
      suggestedActions: info.suggestedActions,
      timestamp: new Date().toISOString(),
    },
    null,
    2,
  );
}
