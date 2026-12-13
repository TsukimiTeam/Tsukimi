<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  ManifestProvider,
  Runtime,
  RuntimeBinding,
  RuntimeManifest,
  RuntimePlan,
} from "@tsukimi/types";
import {
  RefreshCw,
  Download,
  HeartPulse,
  Wrench,
  Trash2,
  PackageOpen,
  HardDrive,
  CheckCircle2,
  Sparkles,
  PlusCircle,
  Cpu,
  FolderPlus,
  Info,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatBytes, formatShortId, formatTimestamp, newIdempotencyKey } from "@/utils/format";
import { formatManifestLabel, formatProviderName, formatTaskKind } from "@/utils/presentation";

const router = useRouter();
const { t, te, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const activeTab = ref<"overview" | "manual" | "platform">("overview");
const loading = ref(false);
const error = ref<unknown>(null);

// Per-provider selected manifest version in Overview cards
const selectedVersionByProvider = ref<Record<string, string>>({});
const planLoading = ref(false);
const currentPlan = ref<RuntimePlan | null>(null);
const installSubmitting = ref(false);

// Destructive / repair modal (health & export execute directly without modal friction!)
const runtimeAction = ref<{
  runtime: Runtime;
  kind: "repair" | "uninstall";
} | null>(null);
const actionSubmitting = ref(false);
const busyRuntimeId = ref<string | null>(null);

// Bindings saving state
const bindingsSaving = ref<string | null>(null);

// Quick verify & add local candidate state
const verifyingPath = ref<string | null>(null);

// Offline import
const importManifestId = ref("");
const importFileName = ref("");
const importSubmitting = ref(false);

// Manual local registration (local IPC only)
const regProvider = ref<ManifestProvider>("node");
const regOwnership = ref<"system" | "custom">("system");
const regExecutablePath = ref("");
const regSubmitting = ref(false);

const coreProviders: readonly ManifestProvider[] = [
  "node",
  "git",
  "pnpm",
  "redis_windows",
  "browser",
];
const optionalProviders: readonly ManifestProvider[] = [
  "valkey",
  "ffmpeg",
  "fonts",
];
const allProviders: readonly ManifestProvider[] = [...coreProviders, ...optionalProviders];

const canInstall = computed(() => connection.hasCapability("runtime.install"));
const canRegister = computed(() => connection.hasCapability("runtime.register"));
const canBind = computed(() => connection.hasCapability("runtime.bindings"));

function providerLabel(provider: string): string {
  return formatProviderName(provider, t, te);
}

function ownershipLabel(ownership: Runtime["ownership"]): string {
  if (ownership === "managed") return t("environment.ownershipManaged");
  if (ownership === "system") return t("environment.ownershipSystem");
  return t("environment.ownershipCustom");
}

function normalizePath(p: string | null | undefined): string {
  if (!p) return "";
  return p.trim().replace(/^\\\\\?\\/, "").replaceAll("/", "\\").toLowerCase();
}

function runtimeHealthState(rt: Runtime): string {
  if (!rt.health) return "unknown";
  return rt.health.healthy === true ? "healthy" : "unhealthy";
}

function runtimeObservedVersion(rt: Runtime): string | null {
  if (!rt.health) return null;
  return typeof rt.health.observedVersion === "string" ? rt.health.observedVersion : null;
}

function runtimesFor(provider: ManifestProvider): Runtime[] {
  return workspace.runtimes.filter((r) => r.provider === provider);
}

function catalogFor(provider: ManifestProvider): RuntimeManifest[] {
  return workspace.runtimeCatalog.filter((m) => m.provider === provider);
}

function isRecommendedManifest(manifest: RuntimeManifest, list: RuntimeManifest[]): boolean {
  return list[0]?.id === manifest.id;
}

function candidatesFor(provider: ManifestProvider) {
  const list = workspace.platformReport?.systemCandidates ?? [];
  return list.filter((c) => c.provider === provider && Boolean(c.path));
}

function matchedRuntimeForCandidate(provider: ManifestProvider, path: string | null): Runtime | undefined {
  const target = normalizePath(path);
  if (!target) return undefined;
  return workspace.runtimes.find(
    (rt) => rt.provider === provider && normalizePath(rt.location) === target,
  );
}

function boundRuntimeId(provider: ManifestProvider): string {
  return workspace.runtimeBindings?.bindings.find((b) => b.provider === provider)?.runtimeId ?? "";
}

function bindingOptions(provider: ManifestProvider): SelectOption[] {
  const list = runtimesFor(provider);
  const opts: SelectOption[] = [
    { value: "", label: t("environment.notBound") },
  ];
  for (const rt of list) {
    opts.push({
      value: rt.id,
      label: `${rt.version}`,
      badge: ownershipLabel(rt.ownership),
      badgeTone: rt.ownership === "managed" ? "accent" : "info",
      description: rt.location,
    });
  }
  return opts;
}

function catalogOptions(provider: ManifestProvider): SelectOption[] {
  const list = catalogFor(provider);
  return list.map((m) => {
    const installed = runtimesFor(provider).some(
      (rt) => rt.ownership === "managed" && rt.version === m.version,
    );
    const recommended = isRecommendedManifest(m, list);
    return {
      value: m.id,
      label: `${m.version}${recommended && provider === "node" ? " (LTS)" : ""}`,
      badge: installed
        ? t("environment.alreadyAdded")
        : recommended
          ? t("environment.recommendedLts")
          : undefined,
      badgeTone: installed ? "ok" : "accent",
      description: `${formatBytes(m.archiveBytes)} → ${formatBytes(m.expandedBytes)} · ${m.target.os}/${m.target.arch}`,
    };
  });
}

const displayedProviders = computed<ManifestProvider[]>(() => {
  const list: ManifestProvider[] = [...coreProviders];
  for (const p of optionalProviders) {
    if (
      runtimesFor(p).length > 0 ||
      catalogFor(p).length > 0 ||
      candidatesFor(p).length > 0
    ) {
      list.push(p);
    }
  }
  return list;
});

const missingRecommendedManifests = computed<RuntimeManifest[]>(() => {
  const result: RuntimeManifest[] = [];
  for (const p of coreProviders) {
    const hasHealthy = runtimesFor(p).some((r) => r.health?.healthy === true);
    if (hasHealthy) continue;
    const recommended = catalogFor(p)[0];
    if (recommended) result.push(recommended);
  }
  return result;
});

const stats = computed(() => {
  const managedCount = workspace.runtimes.filter((r) => r.ownership === "managed").length;
  const localCount = workspace.runtimes.filter((r) => r.ownership !== "managed").length;
  const readyCore = coreProviders.filter((p) =>
    runtimesFor(p).some((r) => r.health?.healthy === true),
  ).length;
  return { managedCount, localCount, readyCore, totalCore: coreProviders.length };
});

const providerSelectOptions = computed<SelectOption[]>(() =>
  allProviders.map((p) => ({ value: p, label: providerLabel(p) })),
);

const ownershipSelectOptions = computed<SelectOption[]>(() => [
  { value: "system", label: t("environment.ownershipSystem") },
  { value: "custom", label: t("environment.ownershipCustom") },
]);

const offlineCatalogOptions = computed<SelectOption[]>(() =>
  workspace.runtimeCatalog.map((m) => ({
    value: m.id,
    label: `${providerLabel(m.provider)} ${m.version}`,
    description: m.id,
  })),
);

function syncDefaultVersionSelections(): void {
  const next: Record<string, string> = { ...selectedVersionByProvider.value };
  for (const p of allProviders) {
    const list = catalogFor(p);
    if (list.length > 0 && (!next[p] || !list.some((m) => m.id === next[p]))) {
      next[p] = list[0]!.id;
    }
  }
  selectedVersionByProvider.value = next;
}

async function refreshAll(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    await workspace.loadRuntimesBundle();
    syncDefaultVersionSelections();
    if (!importManifestId.value && workspace.runtimeCatalog[0]) {
      importManifestId.value = workspace.runtimeCatalog[0].id;
      importFileName.value = `${workspace.runtimeCatalog[0].integrity.sha256}.archive`;
    }
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function openInstallPlan(manifestIds: string[]): Promise<void> {
  if (manifestIds.length === 0 || planLoading.value) return;
  planLoading.value = true;
  error.value = null;
  try {
    currentPlan.value = await connection
      .getClient()
      .planRuntimes({ manifestIds }, newIdempotencyKey());
  } catch (err) {
    error.value = err;
  } finally {
    planLoading.value = false;
  }
}

async function confirmInstallPlan(): Promise<void> {
  if (!currentPlan.value) return;
  installSubmitting.value = true;
  error.value = null;
  try {
    const ids = [...currentPlan.value.manifestIds];
    const itemsLabel = ids
      .map((id) => formatManifestLabel(id, workspace.runtimeCatalog, t, te))
      .join("、");
    const accepted = await connection
      .getClient()
      .installRuntimes({ manifestIds: ids, confirmed: true }, newIdempotencyKey());
    workspace.setTaskHint(accepted.taskId, { targetLabel: itemsLabel });
    currentPlan.value = null;
    toast.push("info", t("taskKinds.runtime_install"), itemsLabel);
    void workspace.refreshSingleTask(accepted.taskId);
    void router.push("/downloads");
  } catch (err) {
    error.value = err;
  } finally {
    installSubmitting.value = false;
  }
}

async function runDirectAction(rt: Runtime, kind: "health" | "export"): Promise<void> {
  busyRuntimeId.value = rt.id;
  error.value = null;
  try {
    const client = connection.getClient();
    const key = newIdempotencyKey();
    const accepted =
      kind === "health"
        ? await client.checkRuntimeHealth(rt.id, { confirmed: true }, key)
        : await client.exportRuntime(rt.id, { confirmed: true }, key);
    const label = `${providerLabel(rt.provider)} ${rt.version}`;
    workspace.setTaskHint(accepted.taskId, { targetLabel: label });
    toast.push("info", formatTaskKind(`runtime.${kind}`, t, te), label);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    error.value = err;
  } finally {
    busyRuntimeId.value = null;
  }
}

async function confirmRuntimeAction(): Promise<void> {
  const current = runtimeAction.value;
  if (!current) return;
  actionSubmitting.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const key = newIdempotencyKey();
    const accepted =
      current.kind === "repair"
        ? await client.repairRuntime(current.runtime.id, { confirmed: true }, key)
        : await client.uninstallRuntime(current.runtime.id, { confirmed: true }, key);
    const label = `${providerLabel(current.runtime.provider)} ${current.runtime.version}`;
    workspace.setTaskHint(accepted.taskId, { targetLabel: label });
    runtimeAction.value = null;
    toast.push("info", formatTaskKind(`runtime.${current.kind}`, t, te), label);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    error.value = err;
  } finally {
    actionSubmitting.value = false;
  }
}

async function updateBinding(provider: ManifestProvider, runtimeId: string): Promise<void> {
  if (!canBind.value) return;
  bindingsSaving.value = provider;
  error.value = null;
  try {
    const nextBindings: RuntimeBinding[] = [];
    for (const p of allProviders) {
      const id = p === provider ? runtimeId : boundRuntimeId(p);
      if (id) nextBindings.push({ provider: p, runtimeId: id });
    }
    const updated = await connection
      .getClient()
      .updateRuntimeBindings({ bindings: nextBindings }, newIdempotencyKey());
    workspace.runtimeBindings = updated;
    const rt = workspace.runtimes.find((r) => r.id === runtimeId);
    toast.push(
      "ok",
      t("environment.defaultBinding"),
      rt ? `${providerLabel(provider)} → ${rt.version}` : `${providerLabel(provider)} → ${t("environment.notBound")}`,
    );
  } catch (err) {
    error.value = err;
  } finally {
    bindingsSaving.value = null;
  }
}

async function verifyAndAddLocal(
  provider: ManifestProvider,
  executablePath: string,
  ownership: "system" | "custom" = "system",
): Promise<void> {
  const trimmed = executablePath.trim();
  if (!trimmed || verifyingPath.value || regSubmitting.value) return;
  verifyingPath.value = trimmed;
  regSubmitting.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().registerRuntime(
      {
        provider,
        ownership,
        executablePath: trimmed,
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    workspace.setTaskHint(accepted.taskId, {
      targetLabel: `${providerLabel(provider)} (${trimmed})`,
    });
    const task = await workspace.followTask(accepted.taskId);
    if (task.state !== "succeeded") {
      throw task.error ?? new Error(t("existingEnvironment.verificationFailed"));
    }
    await refreshAll();
    const newId = (task.result as Record<string, unknown> | null)?.runtimeId;
    if (typeof newId === "string" && canBind.value && !boundRuntimeId(provider)) {
      await updateBinding(provider, newId);
    }
    if (ownership === "custom" || trimmed === regExecutablePath.value.trim()) {
      regExecutablePath.value = "";
    }
    toast.push("ok", providerLabel(provider), t("environment.verifyAndAddSuccess"));
  } catch (err) {
    error.value = err;
  } finally {
    verifyingPath.value = null;
    regSubmitting.value = false;
  }
}

async function submitOfflineImport(): Promise<void> {
  if (!importManifestId.value || !importFileName.value.trim()) return;
  importSubmitting.value = true;
  error.value = null;
  try {
    const label = formatManifestLabel(importManifestId.value, workspace.runtimeCatalog, t, te);
    const accepted = await connection.getClient().importRuntime(
      {
        manifestId: importManifestId.value,
        fileName: importFileName.value.trim(),
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    workspace.setTaskHint(accepted.taskId, { targetLabel: label });
    toast.push("info", t("taskKinds.runtime_import"), label);
    void workspace.refreshSingleTask(accepted.taskId);
    void router.push("/downloads");
  } catch (err) {
    error.value = err;
  } finally {
    importSubmitting.value = false;
  }
}

watch(importManifestId, (id) => {
  const found = workspace.runtimeCatalog.find((m) => m.id === id);
  if (found) {
    importFileName.value = `${found.integrity.sha256}.archive`;
  }
});

watch(
  () => workspace.runtimeRevision,
  () => {
    void refreshAll();
  },
);

onMounted(() => {
  void refreshAll();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("environment.title") }}</h1>
        <p class="page-subtitle">{{ t("environment.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <UiTooltip
          v-if="canInstall && missingRecommendedManifests.length > 0"
          :text="missingRecommendedManifests.map((m) => `${providerLabel(m.provider)} ${m.version}`).join(' · ')"
        >
          <button
            type="button"
            class="btn btn-primary"
            :disabled="planLoading || loading"
            @click="openInstallPlan(missingRecommendedManifests.map((m) => m.id))"
          >
            <Sparkles :size="14" aria-hidden="true" />
            {{ t("environment.installRecommended") }} ({{ missingRecommendedManifests.length }})
          </button>
        </UiTooltip>
        <button type="button" class="btn" :disabled="loading" @click="refreshAll">
          <RefreshCw :size="14" :class="{ spin: loading }" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" @open-network="router.push('/settings')" />

    <!-- Summary KPI strip -->
    <div class="grid-4">
      <div class="metric-tile">
        <span class="metric-label">{{ t("status.ready") }}</span>
        <span class="metric-value tabular">{{ stats.readyCore }} / {{ stats.totalCore }}</span>
        <span class="metric-meta">Node / Git / pnpm / Redis / Chrome</span>
      </div>
      <div class="metric-tile">
        <span class="metric-label">{{ t("environment.ownershipManaged") }}</span>
        <span class="metric-value tabular">{{ stats.managedCount }}</span>
        <span class="metric-meta">Tsukimi 隔离管理</span>
      </div>
      <div class="metric-tile">
        <span class="metric-label">{{ t("environment.localRegistered") }}</span>
        <span class="metric-value tabular">{{ stats.localCount }}</span>
        <span class="metric-meta">{{ t("environment.ownershipSystem") }} / {{ t("environment.ownershipCustom") }}</span>
      </div>
      <div class="metric-tile">
        <span class="metric-label">{{ t("welcome.detectSpace") }}</span>
        <span class="metric-value tabular">
          {{ workspace.platformReport ? formatBytes(workspace.platformReport.availableBytes) : "—" }}
        </span>
        <span class="metric-meta mono">
          {{ workspace.platformReport ? `${workspace.platformReport.os} / ${workspace.platformReport.arch}` : "—" }}
        </span>
      </div>
    </div>

    <!-- Clean 3-tab navigation -->
    <div class="tab-bar" role="tablist">
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'overview' }"
        @click="activeTab = 'overview'"
      >
        <Cpu :size="14" aria-hidden="true" />
        {{ t("environment.tabOverview") }}
      </button>
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'manual' }"
        @click="activeTab = 'manual'"
      >
        <FolderPlus :size="14" aria-hidden="true" />
        {{ t("environment.tabManual") }}
      </button>
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'platform' }"
        @click="activeTab = 'platform'"
      >
        <Info :size="14" aria-hidden="true" />
        {{ t("environment.tabPlatform") }}
      </button>
    </div>

    <!-- Tab 1: Unified Environment Overview -->
    <section v-if="activeTab === 'overview'" class="stack">
      <CapabilityGate capability="runtime.inventory">
        <div class="env-provider-grid">
          <article
            v-for="p in displayedProviders"
            :key="p"
            class="panel env-provider-card"
          >
            <!-- Provider header + inline global default selector -->
            <div class="panel-header">
              <div class="row-wrap">
                <h2 class="panel-title">{{ providerLabel(p) }}</h2>
                <StatusBadge
                  :status="runtimesFor(p).some((r) => r.health?.healthy === true) ? 'ready' : 'unavailable'"
                  :label="runtimesFor(p).some((r) => r.health?.healthy === true) ? t('status.ready') : t('setup.missing')"
                />
              </div>

              <div v-if="canBind && runtimesFor(p).length > 0" class="env-binding-box">
                <span class="text-xs text-muted">{{ t("environment.defaultBinding") }}</span>
                <div style="min-width: 190px">
                  <UiSelect
                    :model-value="boundRuntimeId(p)"
                    :options="bindingOptions(p)"
                    size="sm"
                    :disabled="bindingsSaving === p"
                    :placeholder="t('environment.notBound')"
                    @update:model-value="(val) => updateBinding(p, val)"
                  />
                </div>
              </div>
            </div>

            <div class="panel-body stack">
              <!-- Installed & Added versions (unified managed + local) -->
              <div v-if="runtimesFor(p).length > 0" class="stack-sm">
                <div class="text-xs text-muted" style="font-weight: 600">
                  {{ t("environment.managedInstalled") }}
                </div>
                <div
                  v-for="rt in runtimesFor(p)"
                  :key="rt.id"
                  class="env-runtime-row"
                >
                  <div class="stack-sm" style="gap: 3px; min-width: 0; flex: 1">
                    <div class="row-wrap">
                      <span class="mono" style="font-weight: 600">{{ rt.version }}</span>
                      <span
                        class="badge"
                        :class="rt.ownership === 'managed' ? 'badge-accent' : 'badge-info'"
                      >
                        {{ ownershipLabel(rt.ownership) }}
                      </span>
                      <StatusBadge :status="runtimeHealthState(rt)" />
                      <span v-if="boundRuntimeId(p) === rt.id" class="badge badge-ok">
                        {{ t("environment.defaultBinding") }}
                      </span>
                      <span v-if="rt.references > 0" class="badge">
                        {{ t("environment.referencesCount", { n: rt.references }) }}
                      </span>
                    </div>
                    <div class="text-xs text-muted mono truncate" :title="rt.location">
                      {{ rt.location }}
                      <template v-if="runtimeObservedVersion(rt) && runtimeObservedVersion(rt) !== rt.version">
                        · {{ runtimeObservedVersion(rt) }}
                      </template>
                    </div>
                  </div>

                  <div class="row">
                    <UiTooltip
                      :text="rt.ownership !== 'managed' && !canRegister ? t('capabilities.defaultUnsupported') : t('environment.healthCheck')"
                    >
                      <button
                        type="button"
                        class="btn btn-sm btn-ghost"
                        :disabled="busyRuntimeId === rt.id || (rt.ownership !== 'managed' && !canRegister)"
                        :aria-label="t('environment.healthCheck')"
                        @click="runDirectAction(rt, 'health')"
                      >
                        <HeartPulse :size="14" aria-hidden="true" />
                      </button>
                    </UiTooltip>

                    <UiTooltip
                      v-if="rt.ownership === 'managed'"
                      :text="rt.references > 0 ? t('environment.inUseTooltip', { n: rt.references }) : !canInstall ? t('capabilities.defaultUnsupported') : t('actions.repair')"
                    >
                      <button
                        type="button"
                        class="btn btn-sm btn-ghost"
                        :disabled="!canInstall || rt.references > 0"
                        :aria-label="t('actions.repair')"
                        @click="runtimeAction = { runtime: rt, kind: 'repair' }"
                      >
                        <Wrench :size="14" aria-hidden="true" />
                      </button>
                    </UiTooltip>

                    <UiTooltip
                      v-if="rt.ownership === 'managed'"
                      :text="!canInstall ? t('capabilities.defaultUnsupported') : t('environment.exportArchive')"
                    >
                      <button
                        type="button"
                        class="btn btn-sm btn-ghost"
                        :disabled="!canInstall || busyRuntimeId === rt.id"
                        :aria-label="t('environment.exportArchive')"
                        @click="runDirectAction(rt, 'export')"
                      >
                        <PackageOpen :size="14" aria-hidden="true" />
                      </button>
                    </UiTooltip>

                    <UiTooltip
                      :text="rt.references > 0 ? t('environment.inUseTooltip', { n: rt.references }) : !canInstall ? t('capabilities.defaultUnsupported') : t('actions.uninstall')"
                    >
                      <button
                        type="button"
                        class="btn btn-sm btn-ghost text-danger"
                        :disabled="!canInstall || rt.references > 0"
                        :aria-label="t('actions.uninstall')"
                        @click="runtimeAction = { runtime: rt, kind: 'uninstall' }"
                      >
                        <Trash2 :size="14" aria-hidden="true" />
                      </button>
                    </UiTooltip>
                  </div>
                </div>
              </div>

              <!-- Detected local environments for this provider -->
              <div v-if="candidatesFor(p).length > 0" class="stack-sm">
                <div class="text-xs text-muted" style="font-weight: 600">
                  {{ t("environment.detectedLocal") }}
                </div>
                <div
                  v-for="cand in candidatesFor(p)"
                  :key="cand.path!"
                  class="env-candidate-row"
                >
                  <div class="stack-sm" style="gap: 2px; min-width: 0; flex: 1">
                    <div class="row-wrap">
                      <span class="mono text-xs truncate" :title="cand.path!">{{ cand.path }}</span>
                      <span v-if="cand.version" class="badge mono">{{ cand.version }}</span>
                    </div>
                  </div>
                  <span
                    v-if="matchedRuntimeForCandidate(p, cand.path)"
                    class="badge badge-ok"
                  >
                    <CheckCircle2 :size="12" aria-hidden="true" />
                    {{ t("environment.alreadyAdded") }}
                  </span>
                  <UiTooltip
                    v-else
                    :text="!canRegister ? t('capabilities.defaultUnsupported') : undefined"
                  >
                    <button
                      type="button"
                      class="btn btn-sm btn-soft"
                      :disabled="!canRegister || verifyingPath !== null"
                      @click="verifyAndAddLocal(p, cand.path!, 'system')"
                    >
                      <PlusCircle :size="13" aria-hidden="true" />
                      {{ verifyingPath === cand.path ? t("actions.processing") : t("environment.oneClickVerifyAdd") }}
                    </button>
                  </UiTooltip>
                </div>
              </div>

              <!-- Managed version installer (select version or install recommended default) -->
              <div v-if="catalogFor(p).length > 0" class="env-install-row">
                <div style="flex: 1; min-width: 180px">
                  <UiSelect
                    :model-value="selectedVersionByProvider[p] ?? catalogFor(p)[0]?.id ?? ''"
                    :options="catalogOptions(p)"
                    size="sm"
                    :disabled="!canInstall || planLoading"
                    :disabled-reason="!canInstall ? t('capabilities.defaultUnsupported') : undefined"
                    :placeholder="t('environment.selectVersion')"
                    @update:model-value="(val) => { selectedVersionByProvider[p] = val; }"
                  />
                </div>
                <UiTooltip :text="!canInstall ? t('capabilities.defaultUnsupported') : undefined">
                  <button
                    type="button"
                    class="btn btn-sm btn-primary"
                    :disabled="!canInstall || planLoading || !selectedVersionByProvider[p]"
                    @click="openInstallPlan([selectedVersionByProvider[p]!])"
                  >
                    <Download :size="13" aria-hidden="true" />
                    {{ t("environment.planInstall") }}
                  </button>
                </UiTooltip>
              </div>
              <div v-else-if="runtimesFor(p).length === 0" class="text-xs text-muted">
                {{ t("environment.noVersionsInCatalog") }}
              </div>
            </div>
          </article>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 2: Manual Local Add & Offline Import -->
    <section v-else-if="activeTab === 'manual'" class="grid-2">
      <div class="panel panel-body stack">
        <div class="stack-sm" style="gap: 4px">
          <h2 class="panel-title">{{ t("environment.registerExternalTitle") }}</h2>
          <p class="text-xs text-secondary" style="margin: 0">{{ t("environment.registerExternalHint") }}</p>
        </div>

        <CapabilityGate capability="runtime.register">
          <div class="grid-2">
            <div class="field">
              <label class="field-label" for="reg-provider">{{ t("common.provider") }}</label>
              <UiSelect
                id="reg-provider"
                v-model="regProvider"
                :options="providerSelectOptions"
              />
            </div>
            <div class="field">
              <label class="field-label" for="reg-ownership">{{ t("common.ownership") }}</label>
              <UiSelect
                id="reg-ownership"
                v-model="regOwnership"
                :options="ownershipSelectOptions"
              />
            </div>
          </div>

          <div class="field">
            <div class="row-between">
              <label class="field-label" for="reg-exec">{{ t("environment.executablePath") }}</label>
              <NativePathButton kind="file" @selected="regExecutablePath = $event" />
            </div>
            <input
              id="reg-exec"
              v-model="regExecutablePath"
              type="text"
              class="input mono"
              placeholder="C:\Program Files\nodejs\node.exe"
            />
          </div>

          <div>
            <UiTooltip :text="!regExecutablePath.trim() ? t('environment.executablePath') : undefined">
              <button
                type="button"
                class="btn btn-primary"
                :disabled="regSubmitting || !regExecutablePath.trim()"
                @click="verifyAndAddLocal(regProvider, regExecutablePath, regOwnership)"
              >
                <PlusCircle :size="14" aria-hidden="true" />
                {{ regSubmitting ? t("actions.processing") : t("environment.oneClickVerifyAdd") }}
              </button>
            </UiTooltip>
          </div>
        </CapabilityGate>

        <!-- Show already added local runtimes right here -->
        <template v-if="workspace.runtimes.some((r) => r.ownership !== 'managed')">
          <hr class="divider" />
          <div class="stack-sm">
            <span class="field-label">{{ t("environment.localRegistered") }}</span>
            <div
              v-for="rt in workspace.runtimes.filter((r) => r.ownership !== 'managed')"
              :key="rt.id"
              class="env-candidate-row"
            >
              <div class="stack-sm" style="gap: 2px; min-width: 0; flex: 1">
                <div class="row-wrap">
                  <span style="font-weight: 600">{{ providerLabel(rt.provider) }}</span>
                  <span class="badge mono">{{ rt.version }}</span>
                  <StatusBadge :status="runtimeHealthState(rt)" />
                </div>
                <span class="mono text-xs text-muted truncate" :title="rt.location">{{ rt.location }}</span>
              </div>
              <span class="badge badge-ok">
                <CheckCircle2 :size="12" aria-hidden="true" />
                {{ t("environment.alreadyAdded") }}
              </span>
            </div>
          </div>
        </template>
      </div>

      <div class="panel panel-body stack">
        <div class="stack-sm" style="gap: 4px">
          <h2 class="panel-title">{{ t("environment.importInboxTitle") }}</h2>
          <p class="text-xs text-secondary" style="margin: 0">{{ t("environment.importInboxHint") }}</p>
        </div>
        <CapabilityGate capability="runtime.install">
          <div class="field">
            <label class="field-label" for="imp-manifest">{{ t("common.version") }}</label>
            <UiSelect
              id="imp-manifest"
              v-model="importManifestId"
              :options="offlineCatalogOptions"
            />
          </div>
          <div class="field">
            <label class="field-label" for="imp-file">Inbox 文件名 (&lt;sha256&gt;.archive)</label>
            <input id="imp-file" v-model="importFileName" type="text" class="input mono" />
          </div>
          <div>
            <UiTooltip :text="!importManifestId || !importFileName.trim() ? t('environment.importInboxHint') : undefined">
              <button
                type="button"
                class="btn btn-primary"
                :disabled="importSubmitting || !importManifestId || !importFileName.trim()"
                @click="submitOfflineImport"
              >
                <HardDrive :size="14" aria-hidden="true" />
                {{ importSubmitting ? t("actions.processing") : t("actions.import") }}
              </button>
            </UiTooltip>
          </div>
        </CapabilityGate>
      </div>
    </section>

    <!-- Tab 3: Platform Details & Support Matrix -->
    <section v-else-if="activeTab === 'platform'" class="stack">
      <div class="banner banner-info">
        <Info :size="16" class="banner-icon" aria-hidden="true" />
        <div class="banner-body">
          <span class="banner-text">{{ t("environment.valkeyNotice") }}</span>
        </div>
      </div>

      <CapabilityGate capability="runtime.detect">
        <div v-if="workspace.platformReport" class="stack">
          <div class="grid-3">
            <div class="metric-tile">
              <span class="metric-label">{{ t("welcome.detectPlatform") }}</span>
              <span class="metric-value mono">{{ workspace.platformReport.os }} / {{ workspace.platformReport.arch }}</span>
              <span class="metric-meta mono">ABI: {{ workspace.platformReport.abi }}</span>
            </div>
            <div class="metric-tile">
              <span class="metric-label">{{ t("about.kernel") }}</span>
              <span class="metric-value mono">{{ workspace.platformReport.kernel }}</span>
              <span class="metric-meta mono">{{ workspace.platformReport.libcVersion ?? "N/A" }}</span>
            </div>
            <div class="metric-tile">
              <span class="metric-label">{{ t("welcome.detectSpace") }}</span>
              <span class="metric-value tabular">{{ formatBytes(workspace.platformReport.availableBytes) }}</span>
              <span class="metric-meta">
                <StatusBadge :status="workspace.platformReport.writable ? 'ok' : 'failed'" />
              </span>
            </div>
          </div>

          <div class="panel">
            <div class="panel-header">
              <h2 class="panel-title">{{ t("welcome.detectCandidates") }}</h2>
            </div>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>{{ t("common.provider") }}</th>
                    <th>{{ t("common.version") }}</th>
                    <th>{{ t("common.status") }}</th>
                    <th>{{ t("common.path") }}</th>
                    <th>{{ t("common.action") }}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="(item, idx) in workspace.platformReport.systemCandidates" :key="idx">
                    <td>{{ providerLabel(item.provider) }}</td>
                    <td class="mono">{{ item.version ?? "—" }}</td>
                    <td><StatusBadge :status="item.status" /></td>
                    <td class="mono text-xs">{{ item.path ?? item.reason ?? "—" }}</td>
                    <td>
                      <span
                        v-if="item.path && matchedRuntimeForCandidate(item.provider, item.path)"
                        class="badge badge-ok"
                      >
                        <CheckCircle2 :size="12" aria-hidden="true" />
                        {{ t("environment.alreadyAdded") }}
                      </span>
                      <button
                        v-else-if="item.path && canRegister"
                        type="button"
                        class="btn btn-sm btn-soft"
                        :disabled="verifyingPath !== null"
                        @click="verifyAndAddLocal(item.provider, item.path, 'system')"
                      >
                        {{ verifyingPath === item.path ? t("actions.processing") : t("environment.oneClickVerifyAdd") }}
                      </button>
                      <span v-else class="text-xs text-muted">—</span>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>

          <div v-if="workspace.platformReport.limitations.length > 0" class="panel panel-body stack-sm">
            <span class="field-label">{{ t("about.colReason") }}</span>
            <ul style="margin: 0; padding-left: 18px" class="text-sm text-secondary">
              <li v-for="lim in workspace.platformReport.limitations" :key="lim">{{ lim }}</li>
            </ul>
          </div>
        </div>
      </CapabilityGate>

      <div class="grid-2">
        <CapabilityGate capability="runtime.fonts" :title="t('environment.providerFonts')" />
        <CapabilityGate capability="runtime.systemInstall" :title="t('environment.systemInstall')" />
        <CapabilityGate capability="runtime.customRoot" :title="t('welcome.runtimeRootLabel')" />
        <CapabilityGate capability="runtime.unixManaged" :title="t('environment.providerValkey')" />
      </div>
    </section>

    <!-- Install Plan Review Modal -->
    <ConfirmModal
      :open="currentPlan !== null"
      :title="t('environment.planReviewTitle')"
      :loading="installSubmitting"
      :confirm-label="t('actions.install')"
      size="lg"
      @close="currentPlan = null"
      @confirm="confirmInstallPlan"
    >
      <div v-if="currentPlan" class="stack">
        <div class="kv-grid">
          <span class="kv-key">{{ t("common.target") }}</span>
          <span class="kv-val">
            {{ currentPlan.manifestIds.map((id) => formatManifestLabel(id, workspace.runtimeCatalog, t, te)).join("、") }}
          </span>
          <span class="kv-key">{{ t("environment.downloadSize") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.downloadBytes) }}</span>
          <span class="kv-key">{{ t("environment.expandedSize") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.expandedBytes) }}</span>
          <span class="kv-key">{{ t("environment.requiredSpace") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.requiredBytes) }}</span>
          <span class="kv-key">{{ t("environment.availableSpace") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.availableBytes) }}</span>
          <span class="kv-key">{{ t("environment.targetRoot") }}</span>
          <span class="kv-val mono text-xs">{{ currentPlan.runtimeRoot }}</span>
        </div>
        <div v-if="currentPlan.warnings.length > 0" class="banner banner-warn">
          <div class="banner-body">
            <span v-for="w in currentPlan.warnings" :key="w" class="banner-text">{{ w }}</span>
          </div>
        </div>
        <div v-else class="row text-xs text-ok">
          <CheckCircle2 :size="14" aria-hidden="true" />
          <span>{{ t("status.ok") }}</span>
        </div>
      </div>
    </ConfirmModal>

    <!-- Repair / Uninstall confirmation modal (destructive/mutating only) -->
    <ConfirmModal
      :open="runtimeAction !== null"
      :title="runtimeAction ? formatTaskKind(`runtime.${runtimeAction.kind}`, t, te) : ''"
      :scope="runtimeAction ? `${providerLabel(runtimeAction.runtime.provider)} ${runtimeAction.runtime.version} (#${formatShortId(runtimeAction.runtime.id)})` : undefined"
      :impact="runtimeAction?.kind === 'uninstall' ? t('environment.registerExternalHint') : undefined"
      :danger="runtimeAction?.kind === 'uninstall'"
      :loading="actionSubmitting"
      @close="runtimeAction = null"
      @confirm="confirmRuntimeAction"
    >
      <p v-if="runtimeAction" class="text-xs text-muted mono" style="margin: 0">
        {{ runtimeAction.runtime.location }} · {{ formatTimestamp(runtimeAction.runtime.createdAt, locale) }}
      </p>
    </ConfirmModal>
  </div>
</template>

<style scoped>
.env-provider-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-4);
}

@media (max-width: 960px) {
  .env-provider-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}

.env-provider-card {
  display: flex;
  flex-direction: column;
}

.env-binding-box {
  display: flex;
  align-items: center;
  gap: 8px;
}

.env-runtime-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 11px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
}

.env-candidate-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 11px;
  border-radius: var(--radius-sm);
  border: 1px dashed var(--border-default);
  background: var(--bg-inset);
}

.env-install-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--border-subtle);
}
</style>
