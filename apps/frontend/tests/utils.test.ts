import { describe, expect, it } from "vitest";
import {
  ApiError,
  DesktopRemoteError,
  EventSyncError,
  RequestAbortedError,
  TransportError,
} from "@tsukimi/sdk";
import {
  formatBytes,
  formatDurationMs,
  formatEta,
  formatSpeed,
  maskIdentifier,
  utf8ByteLength,
} from "@/utils/format";
import {
  chunkUtf8Text,
  validateArtifactOverrideUrl,
  validateOrdinaryEnvKey,
  validatePassword,
  validateProxyUrl,
  validateRemoteUsername,
  validateRootPreference,
} from "@/utils/validation";
import { decodeHexSafe, utf8ToHex } from "@/utils/hex";
import { computeLineDiff } from "@/utils/diff";
import { describeError, formatSanitizedDiagnostic } from "@/utils/errors";
import { formatErrorSummary } from "@/utils/presentation";
import { i18n } from "@/i18n";
import { en } from "@/i18n/en";
import { zhCN } from "@/i18n/zh-CN";

const t = (key: string) => key;
const te = (key: string) => key.startsWith("errorCodes.");

describe("Formatting utilities (honest null handling)", () => {
  it("never fabricates zeros for null or invalid metrics", () => {
    expect(formatBytes(null)).toBe("—");
    expect(formatBytes(undefined)).toBe("—");
    expect(formatBytes(-5)).toBe("—");
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1536)).toBe("1.50 KiB");
    expect(formatSpeed(null)).toBe("—");
    expect(formatSpeed(2048)).toBe("2.00 KiB/s");
    expect(formatEta(null)).toBe("—");
    expect(formatEta(125)).toBe("2m 5s");
    expect(formatDurationMs(null)).toBe("—");
    expect(formatDurationMs(3665_000)).toBe("1h 1m 5s");
    expect(maskIdentifier("1234567890")).toBe("12••••••90");
    expect(maskIdentifier("abc")).toBe("••••");
  });
});

describe("Contract-aligned client validators", () => {
  it("validates RootPreference accurately", () => {
    expect(validateRootPreference(null)).toBeNull();
    expect(validateRootPreference("月见/运行环境")).toBeNull();
    expect(validateRootPreference("D:\\Tsukimi\\runtimes")).toBeNull();
    expect(validateRootPreference("../escape")).toBe("invalid_segment");
    expect(validateRootPreference("foo/CON.txt")).toBe("reserved_device_name");
    expect(validateRootPreference("\\\\server\\share")).toBe("unc_or_device_path");
    expect(validateRootPreference("bad<name>")).toBe("forbidden_chars");
    expect(validateRootPreference("a".repeat(4097))).toBe("exceeds_4096_bytes");
  });

  it("validates proxy URLs and artifact override URLs", () => {
    expect(validateProxyUrl("http://127.0.0.1:7890")).toBeNull();
    expect(validateProxyUrl("socks5h://127.0.0.1:1080")).toBeNull();
    expect(validateProxyUrl("http://user:pass@127.0.0.1:7890")).toBe("userinfo_forbidden");
    expect(validateProxyUrl("http://127.0.0.1:7890/path")).toBe("path_forbidden");
    expect(validateProxyUrl("ftp://127.0.0.1:21")).toBe("unsupported_scheme");

    expect(validateArtifactOverrideUrl("https://mirror.example.com/node.zip")).toBeNull();
    expect(validateArtifactOverrideUrl("http://mirror.example.com/node.zip")).toBe("https_required");
    expect(validateArtifactOverrideUrl("https://mirror.example.com/node.zip?token=1")).toBe("query_or_fragment_forbidden");
  });

  it("enforces ordinary environment keys, usernames, and password bounds", () => {
    expect(validateOrdinaryEnvKey("NODE_ENV")).toBeNull();
    expect(validateOrdinaryEnvKey("TZ")).toBeNull();
    expect(validateOrdinaryEnvKey("PATH")).toBe("reserved_env_key");
    expect(validateOrdinaryEnvKey("NODE_OPTIONS")).toBe("reserved_env_key");
    expect(validateOrdinaryEnvKey("LD_PRELOAD")).toBe("reserved_env_key");
    expect(validateOrdinaryEnvKey("TSUKIMI_INTERNAL")).toBe("reserved_env_key");
    expect(validateOrdinaryEnvKey("BOT_API_SECRET")).toBe("credential_env_key");
    expect(validateOrdinaryEnvKey("DB_PASSWORD")).toBe("credential_env_key");

    expect(validateRemoteUsername("ops-viewer_1")).toBeNull();
    expect(validateRemoteUsername("admin")).toBe("reserved_admin");
    expect(validateRemoteUsername("ab")).toBe("length_3_48");
    expect(validateRemoteUsername("BadUser")).toBe("lowercase_alnum_dash_underscore");

    expect(validatePassword("a-secure-12-char-pass")).toBeNull();
    expect(validatePassword("short")).toBe("min_12_chars");
  });

  it("chunks UTF-8 terminal input strictly <= 4096 bytes without splitting multibyte chars", () => {
    const sample = "月见测试🚀".repeat(600);
    const chunks = chunkUtf8Text(sample, 4096);
    expect(chunks.length).toBeGreaterThan(1);
    for (const chunk of chunks) {
      expect(utf8ByteLength(chunk)).toBeLessThanOrEqual(4096);
    }
    expect(chunks.join("")).toBe(sample);
  });
});

describe("Hex decoding and line diff", () => {
  it("decodes valid UTF-8 hex and flags binary payloads safely", () => {
    const hex = utf8ToHex("月见:redis:key");
    const decoded = decodeHexSafe(hex);
    expect(decoded.isUtf8).toBe(true);
    expect(decoded.text).toBe("月见:redis:key");

    const binary = decodeHexSafe("fffe0001");
    expect(binary.isUtf8).toBe(false);
    expect(binary.text).toBeNull();
  });

  it("computes accurate line diffs", () => {
    const diff = computeLineDiff("a: 1\nb: 2\nc: 3", "a: 1\nb: 9\nc: 3\nd: 4");
    expect(diff.filter((l) => l.kind === "del").map((l) => l.text)).toEqual(["b: 2"]);
    expect(diff.filter((l) => l.kind === "add").map((l) => l.text)).toEqual(["b: 9", "d: 4"]);
  });
});

describe("Structured error presentation", () => {
  it("maps ApiError, RequestAbortedError, DesktopRemoteError, EventSyncError, TransportError", () => {
    const apiErr = new ApiError(409, {
      code: "GUOBA_SAVE_UNCERTAIN",
      message: "Uncertain save",
      detail: { secretPath: "should-not-leak" },
      retryable: false,
      suggestedActions: ["refresh"],
      requestId: "req-123",
    });
    const presented = describeError(apiErr, t, te);
    expect(presented.code).toBe("GUOBA_SAVE_UNCERTAIN");
    expect(presented.requestId).toBe("req-123");
    const diag = formatSanitizedDiagnostic(presented);
    expect(diag).toContain("req-123");
    expect(diag).not.toContain("should-not-leak");

    const abortedDispatched = describeError(new RequestAbortedError("timeout", true), t, te);
    expect(abortedDispatched.dispatched).toBe(true);
    expect(abortedDispatched.retryable).toBe(false);

    const remote401 = describeError(new DesktopRemoteError("REMOTE_AUTHENTICATION_REQUIRED", 401, false), t, te);
    expect(remote401.needsAuth).toBe(true);

    const syncErr = describeError(new EventSyncError("EVENT_SCOPE_CHANGED", "scope"), t, te);
    expect(syncErr.needsAuth).toBe(true);

    const transportErr = describeError(new TransportError("TRANSPORT_UNAVAILABLE", "down", true), t, te);
    expect(transportErr.retryable).toBe(true);
  });

  it("keeps zh-CN and en dictionaries aligned for errorCodes", () => {
    expect(Object.keys(zhCN.errorCodes).sort()).toEqual(Object.keys(en.errorCodes).sort());
    expect(Object.keys(zhCN.errorDetails.network).sort()).toEqual(Object.keys(en.errorDetails.network).sort());
    expect(Object.keys(zhCN.errorDetails.runtime).sort()).toEqual(Object.keys(en.errorDetails.runtime).sort());
  });

  it("describes an existing missing-file task and a new missing-archive task", () => {
    const tZh = (key: string) => i18n.global.t(key, {}, { locale: "zh-CN" });
    const teZh = (key: string) => i18n.global.te(key, "zh-CN");
    const error = {
      code: "RUNTIME_IO",
      message: "Runtime filesystem or process operation failed",
      detail: { kind: "NotFound", osCode: 2, path: "private-path" },
    };
    expect(formatErrorSummary(error.code, error.message, tZh, teZh, error.detail))
      .toBe("找不到运行环境所需的文件或目录。");

    const info = describeError({
      ...error, detail: { ...error.detail, operation: "open_archive" },
    }, tZh, teZh);
    expect(info.title).toBe("找不到要读取的安装包。");
    expect(formatSanitizedDiagnostic(info)).toContain(info.title);
    expect(formatSanitizedDiagnostic(info)).not.toContain("private-path");
  });

  it("shows a download timeout in API errors and an upstream 404 in market tasks", () => {
    const tEn = (key: string) => i18n.global.t(key, {}, { locale: "en" });
    const teEn = (key: string) => i18n.global.te(key, "en");
    const apiError = new ApiError(502, {
      code: "NETWORK_ERROR",
      message: "The source request failed",
      detail: { kind: "timeout" },
      retryable: true,
      suggestedActions: [],
      requestId: "req-timeout",
    });
    const timeout = describeError(apiError, tEn, teEn);
    expect(timeout.title).toBe(en.errorDetails.network.timeout);
    expect(timeout.description).toBe("");

    const detail = {
      failures: {
        "registry.json": { code: "NETWORK_ERROR", detail: { kind: "notFound", url: "private-url" } },
      },
    };
    const marketError = formatErrorSummary("MARKET_SYNC_INCOMPLETE", "Sync failed", tEn, teEn, detail);
    expect(marketError).toBe(`${en.errorCodes.MARKET_SYNC_INCOMPLETE} ${en.errorDetails.network.notFound}`);
    expect(marketError).not.toContain("private-url");
    expect(formatErrorSummary("NETWORK_ERROR", "Unknown failure", tEn, teEn, { kind: "futureKind" }))
      .toBe(en.errorCodes.NETWORK_ERROR);
  });
});
