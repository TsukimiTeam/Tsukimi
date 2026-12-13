import type { RuntimeManifest, Task } from "@tsukimi/types";
import type { UnifiedInstanceSummary } from "@/stores/workspace";
import type { TaskHint } from "@/stores/tasks";
import { localizedErrorText } from "./errors";

type TranslateFn = (key: string, params?: Record<string, unknown>) => string;
type ExistsFn = (key: string) => boolean;

export function formatTaskKind(kind: string, t: TranslateFn, te: ExistsFn): string {
  const normalized = `taskKinds.${kind.replaceAll(".", "_")}`;
  if (te(normalized)) return t(normalized);
  const direct = `taskKinds.${kind}`;
  if (te(direct)) return t(direct);
  return kind;
}

export function formatProviderName(provider: string, t: TranslateFn, te: ExistsFn): string {
  const map: Record<string, string> = {
    node: "environment.providerNode",
    git: "environment.providerGit",
    pnpm: "environment.providerPnpm",
    redis_windows: "environment.providerRedisWin",
    valkey: "environment.providerValkey",
    browser: "environment.providerBrowser",
    fonts: "environment.providerFonts",
    ffmpeg: "environment.providerFfmpeg",
  };
  const key = map[provider];
  if (key && te(key)) return t(key);
  return provider;
}

export function formatManifestLabel(
  manifestId: string,
  catalog: RuntimeManifest[],
  t?: TranslateFn,
  te?: ExistsFn,
): string {
  const hit = catalog.find((item) => item.id === manifestId);
  if (hit) {
    const providerName = t && te ? formatProviderName(hit.provider, t, te) : hit.provider;
    return `${providerName} ${hit.version}`;
  }
  const lower = manifestId.toLowerCase();
  const verMatch = manifestId.match(/(\d+\.\d+\.\d+(?:[.-][a-z0-9.]+)?)/i);
  const ver = verMatch?.[1] ?? "";
  if (lower.startsWith("node-") || lower.includes("nodejs")) {
    return ver ? `Node.js ${ver}` : "Node.js";
  }
  if (lower.startsWith("git-") || lower.includes("mingit")) {
    return ver ? `Git ${ver}` : "Git";
  }
  if (lower.startsWith("pnpm-")) {
    return ver ? `pnpm ${ver}` : "pnpm";
  }
  if (lower.startsWith("redis")) {
    return ver ? `Redis ${ver}` : "Redis";
  }
  if (lower.startsWith("valkey")) {
    return ver ? `Valkey ${ver}` : "Valkey";
  }
  if (lower.includes("chrome") || lower.includes("browser")) {
    return ver ? `Chrome ${ver}` : "Chrome";
  }
  return manifestId;
}

export interface ParsedTaskStage {
  label: string;
  phaseLabel: string;
  itemLabel?: string;
  stepText?: string;
}

export function parseTaskStage(
  stage: string | null | undefined,
  catalog: RuntimeManifest[],
  t: TranslateFn,
  te: ExistsFn,
): ParsedTaskStage | null {
  if (!stage) return null;

  // Format from backend: runtime:<index>/<total>:<manifestId>:<phase>
  const runtimeMatch = /^runtime:(\d+)\/(\d+):([^:]+):(.+)$/.exec(stage);
  if (runtimeMatch) {
    const stepText = `${runtimeMatch[1]}/${runtimeMatch[2]}`;
    const manifestId = runtimeMatch[3] ?? "";
    const rawPhase = (runtimeMatch[4] ?? "working").toLowerCase().replaceAll("-", "_");
    const phaseKey = `taskStages.${rawPhase === "complete" ? "download_complete" : rawPhase}`;
    const phaseLabel = te(phaseKey) ? t(phaseKey) : rawPhase;
    const itemLabel = formatManifestLabel(manifestId, catalog, t, te);
    const stepSuffix = runtimeMatch[2] && Number(runtimeMatch[2]) > 1 ? ` (${stepText})` : "";
    return {
      label: `${phaseLabel}：${itemLabel}${stepSuffix}`,
      phaseLabel,
      itemLabel,
      stepText,
    };
  }

  // Format from market sync: market.<cat>.attempt<n>
  const marketMatch = /^market\.([^.]+)\.attempt(\d+)$/.exec(stage);
  if (marketMatch) {
    const phaseLabel = te("taskKinds.market_sync") ? t("taskKinds.market_sync") : "Syncing";
    const attempt = marketMatch[2];
    return {
      label: `${phaseLabel} (${marketMatch[1]} #${attempt})`,
      phaseLabel,
    };
  }

  const normalized = stage.replaceAll(".", "_").replaceAll("-", "_");
  const key = `taskStages.${normalized}`;
  if (te(key)) {
    const phaseLabel = t(key);
    return { label: phaseLabel, phaseLabel };
  }
  const direct = `taskStages.${stage}`;
  if (te(direct)) {
    const phaseLabel = t(direct);
    return { label: phaseLabel, phaseLabel };
  }
  return { label: stage, phaseLabel: stage };
}

export interface TaskContext {
  instanceId?: string;
  instanceName?: string;
  targetLabel?: string;
  resourceLabel: string;
  parsedStage: ParsedTaskStage | null;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim().length > 0 ? value.trim() : undefined;
}

export function resolveTaskContext(
  task: Task,
  instances: UnifiedInstanceSummary[],
  catalog: RuntimeManifest[],
  hint: TaskHint | undefined,
  t: TranslateFn,
  te: ExistsFn,
): TaskContext {
  const parsedStage = parseTaskStage(task.progress.stage, catalog, t, te);
  const res = task.resource ?? "";

  let instanceId = hint?.instanceId;
  const instMatch = /^instance:([a-zA-Z0-9_-]+)$/.exec(res);
  if (instMatch?.[1]) {
    instanceId = instMatch[1];
  } else if (!instanceId && task.result) {
    instanceId = asString(task.result.instanceId);
  }

  const matchedInstance = instanceId
    ? instances.find((item) => item.id === instanceId)
    : undefined;

  const instanceName =
    matchedInstance?.name ??
    hint?.instanceName ??
    (task.result ? asString(task.result.name) ?? asString(task.result.instanceName) : undefined);

  // Determine the item currently being processed / installed
  let targetLabel = parsedStage?.itemLabel ?? hint?.targetLabel;
  if (!targetLabel && task.result) {
    const runtimeIds = task.result.runtimeIds;
    if (Array.isArray(runtimeIds) && runtimeIds.length > 0) {
      targetLabel = runtimeIds
        .filter((v): v is string => typeof v === "string")
        .map((id) => formatManifestLabel(id, catalog, t, te))
        .join("、");
    } else if (typeof task.result.manifestId === "string") {
      targetLabel = formatManifestLabel(task.result.manifestId, catalog, t, te);
    } else if (typeof task.result.pluginName === "string") {
      targetLabel = task.result.pluginName;
    } else if (typeof task.result.pluginId === "string") {
      targetLabel = task.result.pluginId;
    } else if (typeof task.result.path === "string") {
      targetLabel = task.result.path;
    }
  }

  let resourceLabel: string;
  if (instanceName) {
    resourceLabel = instanceName;
  } else if (res.startsWith("runtime")) {
    resourceLabel = te("tasks.resourceRuntime") ? t("tasks.resourceRuntime") : "Runtime";
  } else if (res.startsWith("market")) {
    resourceLabel = te("tasks.resourceMarket") ? t("tasks.resourceMarket") : "Market";
  } else if (res.startsWith("network")) {
    resourceLabel = te("tasks.resourceNetwork") ? t("tasks.resourceNetwork") : "Network";
  } else if (res.startsWith("instance:")) {
    resourceLabel = `${te("tasks.belongToInstance") ? t("tasks.belongToInstance") : "Instance"} ${res.slice(9, 17)}`;
  } else {
    resourceLabel = te("tasks.resourceSystem") ? t("tasks.resourceSystem") : res || "System";
  }

  return {
    ...(instanceId ? { instanceId } : {}),
    ...(instanceName ? { instanceName } : {}),
    ...(targetLabel ? { targetLabel } : {}),
    resourceLabel,
    parsedStage,
  };
}

export function formatEventTitle(eventType: string, t: TranslateFn, te: ExistsFn): string {
  const key = `eventNotices.${eventType.replaceAll(".", "_")}`;
  if (te(key)) return t(key);
  return eventType;
}

export function formatErrorSummary(
  code: string | null | undefined,
  rawMessage: string | null | undefined,
  t: TranslateFn,
  te: ExistsFn,
  detail?: unknown,
): string {
  if (code) {
    const localized = localizedErrorText(code, detail, t, te);
    if (localized) return localized;
  }
  if (rawMessage && rawMessage.trim().length > 0) {
    return rawMessage.trim();
  }
  if (code) return code;
  return te("errors.fallbackDescription") ? t("errors.fallbackDescription") : "Error";
}

export function formatRunClassification(
  classification: string | null | undefined,
  t: TranslateFn,
  te: ExistsFn,
): string {
  if (!classification) return "—";
  const normalized = classification.replaceAll(".", "_").replaceAll("-", "_").toLowerCase();
  const key = `runClassifications.${normalized}`;
  if (te(key)) return t(key);
  return classification;
}
