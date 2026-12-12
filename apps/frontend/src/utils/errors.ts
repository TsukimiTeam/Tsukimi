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

export function describeError(error: unknown, t: TranslateFn, te: ExistsFn): PresentedError {
  if (error instanceof ApiError) {
    const code = error.body.code || "API_ERROR";
    const key = `errorCodes.${code}`;
    const localized = te(key) ? t(key) : null;
    const needsAuth = error.status === 401 || code === "unauthenticated" || code === "csrf_denied";
    const needsResync =
      code === "RESYNC_REQUIRED" ||
      code === "invalid_cursor" ||
      code === "SETTINGS_CONFLICT" ||
      code === "REVISION_CONFLICT" ||
      code === "FILE_CONFLICT" ||
      code === "GUOBA_CONFLICT" ||
      code === "REMOTE_ACCOUNT_CHANGED";

    return {
      code,
      title: localized ?? t("errors.apiFailedTitle", { status: error.status }),
      description: localized && (code === "BRIDGE_FRAMEWORK_UNSUPPORTED" || code === "BRIDGE_NODE_UNSUPPORTED")
        ? ""
        : localized
        ? error.body.message && error.body.message !== localized
          ? error.body.message
          : ""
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
    const taskErr = error as { code: string; message: string; retryable?: boolean };
    const key = `errorCodes.${taskErr.code}`;
    const localized = te(key) ? t(key) : null;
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
