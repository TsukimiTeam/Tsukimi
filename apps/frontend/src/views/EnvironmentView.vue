<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  ManifestProvider,
  Runtime,
  RuntimeBinding,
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
  Link2,
  ShieldAlert,
  CheckCircle2,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import { useToastStore } from "@/stores/toast";
import { formatBytes, formatShortId, formatTimestamp, newIdempotencyKey } from "@/utils/format";

const router = useRouter();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const activeTab = ref<"installed" | "catalog" | "bindings" | "platform" | "offline" | "existing">("installed");
const loading = ref(false);
const error = ref<unknown>(null);

// Catalog multi-select & plan review
const selectedManifestIds = ref<string[]>([]);
const planLoading = ref(false);
const currentPlan = ref<RuntimePlan | null>(null);
const installSubmitting = ref(false);

// Runtime action modal
const runtimeAction = ref<{
  runtime: Runtime;
  kind: "health" | "repair" | "uninstall" | "export";
} | null>(null);
const actionSubmitting = ref(false);

// Bindings editor
const providers: readonly ManifestProvider[] = [
  "node",
  "git",
  "pnpm",
  "redis_windows",
  "valkey",
  "browser",
  "fonts",
  "ffmpeg",
];
const bindingDraft = ref<Record<string, string>>({});
const bindingsSaving = ref(false);

// Offline import
const importManifestId = ref("");
const importFileName = ref("");
const importSubmitting = ref(false);

// External registration (local IPC only)
const regProvider = ref<ManifestProvider>("node");
const regOwnership = ref<"system" | "custom">("system");
const regExecutablePath = ref("");
const regSubmitting = ref(false);

const canInstall = computed(() => connection.hasCapability("runtime.install"));
const canRegister = computed(() => connection.hasCapability("runtime.register"));

function providerLabel(provider: string): string {
  switch (provider) {
    case "node":
      return t("environment.providerNode");
    case "git":
      return t("environment.providerGit");
    case "pnpm":
      return t("environment.providerPnpm");
    case "redis_windows":
      return t("environment.providerRedisWin");
    case "valkey":
      return t("environment.providerValkey");
    case "browser":
      return t("environment.providerBrowser");
    case "fonts":
      return t("environment.providerFonts");
    case "ffmpeg":
      return t("environment.providerFfmpeg");
    default:
      return provider;
  }
}

function runtimeHealthState(rt: Runtime): string {
  if (!rt.health) return "unknown";
  return rt.health.healthy === true ? "healthy" : "unhealthy";
}

function runtimeObservedVersion(rt: Runtime): string | null {
  if (!rt.health) return null;
  return typeof rt.health.observedVersion === "string" ? rt.health.observedVersion : null;
}

function syncBindingsDraft(): void {
  const draft: Record<string, string> = {};
  for (const p of providers) {
    const existing = workspace.runtimeBindings?.bindings.find((b) => b.provider === p);
    draft[p] = existing?.runtimeId ?? "";
  }
  bindingDraft.value = draft;
}

async function refreshAll(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    await workspace.loadRuntimesBundle();
    syncBindingsDraft();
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

function toggleManifest(id: string): void {
  if (selectedManifestIds.value.includes(id)) {
    selectedManifestIds.value = selectedManifestIds.value.filter((item) => item !== id);
  } else if (selectedManifestIds.value.length < 16) {
    selectedManifestIds.value = [...selectedManifestIds.value, id];
  }
}

async function buildPlan(): Promise<void> {
  if (selectedManifestIds.value.length === 0) return;
  planLoading.value = true;
  error.value = null;
  try {
    currentPlan.value = await connection
      .getClient()
      .planRuntimes({ manifestIds: [...selectedManifestIds.value] }, newIdempotencyKey());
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
    const accepted = await connection
      .getClient()
      .installRuntimes(
        { manifestIds: [...currentPlan.value.manifestIds], confirmed: true },
        newIdempotencyKey(),
      );
    currentPlan.value = null;
    selectedManifestIds.value = [];
    toast.push("info", t("taskKinds.runtime.install"), `Task #${accepted.taskId.slice(0, 8)}`);
    void workspace.refreshSingleTask(accepted.taskId);
    void router.push("/downloads");
  } catch (err) {
    error.value = err;
  } finally {
    installSubmitting.value = false;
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
      current.kind === "health"
        ? await client.checkRuntimeHealth(current.runtime.id, { confirmed: true }, key)
        : current.kind === "repair"
          ? await client.repairRuntime(current.runtime.id, { confirmed: true }, key)
          : current.kind === "uninstall"
            ? await client.uninstallRuntime(current.runtime.id, { confirmed: true }, key)
            : await client.exportRuntime(current.runtime.id, { confirmed: true }, key);
    runtimeAction.value = null;
    toast.push("info", t(`taskKinds.runtime.${current.kind}`), `Task #${accepted.taskId.slice(0, 8)}`);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    error.value = err;
  } finally {
    actionSubmitting.value = false;
  }
}

async function saveBindings(): Promise<void> {
  bindingsSaving.value = true;
  error.value = null;
  try {
    const bindings: RuntimeBinding[] = [];
    for (const p of providers) {
      const runtimeId = bindingDraft.value[p];
      if (runtimeId) {
        bindings.push({ provider: p, runtimeId });
      }
    }
    const updated = await connection
      .getClient()
      .updateRuntimeBindings({ bindings }, newIdempotencyKey());
    workspace.runtimeBindings = updated;
    syncBindingsDraft();
    toast.push("ok", t("environment.bindingsTitle"));
  } catch (err) {
    error.value = err;
  } finally {
    bindingsSaving.value = false;
  }
}

async function submitOfflineImport(): Promise<void> {
  if (!importManifestId.value || !importFileName.value.trim()) return;
  importSubmitting.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().importRuntime(
      {
        manifestId: importManifestId.value,
        fileName: importFileName.value.trim(),
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    toast.push("info", t("taskKinds.runtime.import"), `Task #${accepted.taskId.slice(0, 8)}`);
    void workspace.refreshSingleTask(accepted.taskId);
    void router.push("/downloads");
  } catch (err) {
    error.value = err;
  } finally {
    importSubmitting.value = false;
  }
}

async function submitExternalRegister(): Promise<void> {
  if (!regExecutablePath.value.trim()) return;
  regSubmitting.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().registerRuntime(
      {
        provider: regProvider.value,
        ownership: regOwnership.value,
        executablePath: regExecutablePath.value.trim(),
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    const task = await workspace.followTask(accepted.taskId);
    if (task.state !== "succeeded") throw task.error ?? new Error(t("existingEnvironment.verificationFailed"));
    await refreshAll();
    regExecutablePath.value = "";
    toast.push("ok", t("taskKinds.runtime.register"), t("existingEnvironment.registered"));
  } catch (err) {
    error.value = err;
  } finally {
    regSubmitting.value = false;
  }
}

function prefillCandidate(provider: ManifestProvider, path: string | null): void {
  if (!path) return;
  regProvider.value = provider;
  regOwnership.value = "system";
  regExecutablePath.value = path;
  activeTab.value = "existing";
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
        <button type="button" class="btn" :disabled="loading" @click="refreshAll">
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" @open-network="router.push('/settings')" />

    <div class="banner banner-info">
      <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("environment.valkeyNotice") }}</span>
      </div>
    </div>

    <div class="tab-bar" role="tablist">
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'existing' }" @click="activeTab = 'existing'">
        {{ t("existingEnvironment.title") }}
      </button>
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'installed' }"
        @click="activeTab = 'installed'"
      >
        {{ t("environment.tabInstalled") }} ({{ workspace.runtimes.length }})
      </button>
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'catalog' }"
        @click="activeTab = 'catalog'"
      >
        {{ t("environment.tabCatalog") }} ({{ workspace.runtimeCatalog.length }})
      </button>
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'bindings' }"
        @click="activeTab = 'bindings'"
      >
        {{ t("environment.tabBindings") }}
      </button>
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'platform' }"
        @click="activeTab = 'platform'"
      >
        {{ t("environment.tabPlatform") }}
      </button>
      <button
        type="button"
        role="tab"
        class="tab-item"
        :class="{ active: activeTab === 'offline' }"
        @click="activeTab = 'offline'"
      >
        {{ t("environment.tabOffline") }}
      </button>
    </div>

    <!-- Tab 1: Installed Runtimes -->
    <section v-if="activeTab === 'installed'" class="stack">
      <CapabilityGate capability="runtime.inventory">
        <div class="panel">
          <EmptyState
            v-if="workspace.runtimes.length === 0"
            :icon="HardDrive"
            :title="t('environment.tabInstalled')"
            :description="t('existingEnvironment.inventoryEmpty')"
          >
            <template #actions>
              <button type="button" class="btn btn-primary" @click="activeTab = 'existing'">{{ t("existingEnvironment.title") }}</button>
              <button type="button" class="btn" @click="activeTab = 'catalog'">
                {{ t("environment.tabCatalog") }}
              </button>
            </template>
          </EmptyState>
          <div v-else class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Provider</th>
                  <th>Version</th>
                  <th>Ownership</th>
                  <th>Health</th>
                  <th>References</th>
                  <th>Location</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="rt in workspace.runtimes" :key="rt.id">
                  <td>
                    <div class="stack-sm" style="gap: 2px">
                      <span style="font-weight: 600">{{ providerLabel(rt.provider) }}</span>
                      <span class="text-xs text-muted mono">#{{ formatShortId(rt.id) }}</span>
                    </div>
                  </td>
                  <td class="mono">
                    {{ rt.version }}
                    <div v-if="runtimeObservedVersion(rt)" class="text-xs text-muted">
                      obs: {{ runtimeObservedVersion(rt) }}
                    </div>
                  </td>
                  <td>
                    <span class="badge">
                      {{
                        rt.ownership === "managed"
                          ? t("environment.ownershipManaged")
                          : rt.ownership === "system"
                            ? t("environment.ownershipSystem")
                            : t("environment.ownershipCustom")
                      }}
                    </span>
                  </td>
                  <td>
                    <StatusBadge :status="runtimeHealthState(rt)" />
                  </td>
                  <td class="tabular">
                    <span class="badge" :class="rt.references > 0 ? 'badge-accent' : ''">
                      {{ t("environment.referencesCount", { n: rt.references }) }}
                    </span>
                  </td>
                  <td class="mono text-xs text-secondary" style="max-width: 240px; word-break: break-all">
                    {{ rt.location }}
                    <div class="text-muted">{{ formatTimestamp(rt.createdAt, locale) }}</div>
                  </td>
                  <td>
                    <div class="row-wrap">
                      <button
                        type="button"
                        class="btn btn-sm"
                        :disabled="rt.ownership !== 'managed' && !canRegister"
                        :title="t('environment.healthCheck')"
                        @click="runtimeAction = { runtime: rt, kind: 'health' }"
                      >
                        <HeartPulse :size="13" aria-hidden="true" />
                      </button>
                      <button
                        v-if="rt.ownership === 'managed'"
                        type="button"
                        class="btn btn-sm"
                        :disabled="!canInstall || rt.references > 0"
                        :title="t('actions.repair')"
                        @click="runtimeAction = { runtime: rt, kind: 'repair' }"
                      >
                        <Wrench :size="13" aria-hidden="true" />
                      </button>
                      <button
                        v-if="rt.ownership === 'managed'"
                        type="button"
                        class="btn btn-sm"
                        :disabled="!canInstall"
                        :title="t('environment.exportArchive')"
                        @click="runtimeAction = { runtime: rt, kind: 'export' }"
                      >
                        <PackageOpen :size="13" aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        class="btn btn-sm btn-danger"
                        :disabled="!canInstall || rt.references > 0"
                        :title="t('actions.uninstall')"
                        @click="runtimeAction = { runtime: rt, kind: 'uninstall' }"
                      >
                        <Trash2 :size="13" aria-hidden="true" />
                      </button>
                    </div>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 2: Reviewed Catalog -->
    <section v-else-if="activeTab === 'catalog'" class="stack">
      <CapabilityGate capability="runtime.install">
        <div class="row-between panel panel-body">
          <div class="stack-sm" style="gap: 2px">
            <span style="font-weight: 600">
              {{ t("environment.tabCatalog") }} · {{ selectedManifestIds.length }} / 16
            </span>
            <span class="text-xs text-muted">
              {{ t("market.noRedist") }}
            </span>
          </div>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="selectedManifestIds.length === 0 || planLoading"
            @click="buildPlan"
          >
            <Download :size="14" aria-hidden="true" />
            {{ planLoading ? t("actions.processing") : t("environment.planInstall") }}
          </button>
        </div>

        <div class="grid-2">
          <label
            v-for="item in workspace.runtimeCatalog"
            :key="item.id"
            class="panel panel-body stack-sm catalog-card"
            :class="{ selected: selectedManifestIds.includes(item.id) }"
          >
            <div class="row-between">
              <div class="row">
                <input
                  type="checkbox"
                  :checked="selectedManifestIds.includes(item.id)"
                  @change="toggleManifest(item.id)"
                />
                <span style="font-weight: 600">{{ providerLabel(item.provider) }}</span>
                <span class="badge badge-accent mono">{{ item.version }}</span>
              </div>
              <span class="badge mono">{{ item.target.os }}/{{ item.target.arch }}</span>
            </div>
            <div class="kv-grid text-xs">
              <span class="kv-key">Manifest ID</span>
              <span class="kv-val mono">{{ item.id }}</span>
              <span class="kv-key">{{ t("environment.downloadSize") }}</span>
              <span class="kv-val tabular">{{ formatBytes(item.archiveBytes) }} → {{ formatBytes(item.expandedBytes) }}</span>
              <span class="kv-key">SHA-256</span>
              <span class="kv-val mono">{{ formatShortId(item.integrity.sha256, 16) }}</span>
              <span class="kv-key">{{ t("market.license") }}</span>
              <span class="kv-val">{{ item.license.summary }}</span>
            </div>
          </label>
        </div>
      </CapabilityGate>

      <!-- Honest degradation cards for fonts, unix managed, system install, custom root -->
      <div class="grid-2">
        <CapabilityGate capability="runtime.fonts" :title="t('environment.providerFonts')" />
        <CapabilityGate capability="runtime.systemInstall" :title="t('welcome.strategySystem')" />
        <CapabilityGate capability="runtime.customRoot" :title="t('welcome.runtimeRootLabel')" />
        <CapabilityGate capability="runtime.unixManaged" :title="t('environment.providerValkey')" />
      </div>
    </section>

    <!-- Tab 3: Global Default Bindings -->
    <section v-else-if="activeTab === 'bindings'" class="stack">
      <CapabilityGate capability="runtime.bindings">
        <div class="panel">
          <div class="panel-header">
            <div>
              <h2 class="panel-title">
                <Link2 :size="15" aria-hidden="true" />
                {{ t("environment.bindingsTitle") }}
              </h2>
              <p class="text-xs text-muted" style="margin: 3px 0 0">
                {{ t("environment.bindingsHint") }}
              </p>
            </div>
            <button
              type="button"
              class="btn btn-primary btn-sm"
              :disabled="bindingsSaving"
              @click="saveBindings"
            >
              {{ bindingsSaving ? t("actions.saving") : t("actions.save") }}
            </button>
          </div>
          <div class="panel-body stack">
            <div v-for="p in providers" :key="p" class="kv-grid" style="align-items: center">
              <label class="field-label" :for="`bind-${p}`">{{ providerLabel(p) }}</label>
              <select :id="`bind-${p}`" v-model="bindingDraft[p]" class="select">
                <option value="">—</option>
                <option
                  v-for="rt in workspace.runtimes.filter((r) => r.provider === p)"
                  :key="rt.id"
                  :value="rt.id"
                >
                  {{ rt.version }} ({{ rt.ownership }}) · #{{ formatShortId(rt.id) }}
                </option>
              </select>
            </div>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 4: Platform Detection -->
    <section v-else-if="activeTab === 'platform'" class="stack">
      <CapabilityGate capability="runtime.detect">
        <div v-if="workspace.platformReport" class="stack">
          <div class="grid-3">
            <div class="metric-tile">
              <span class="metric-label">OS / Arch</span>
              <span class="metric-value mono">{{ workspace.platformReport.os }} / {{ workspace.platformReport.arch }}</span>
              <span class="metric-meta mono">ABI: {{ workspace.platformReport.abi }}</span>
            </div>
            <div class="metric-tile">
              <span class="metric-label">Kernel / libc</span>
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
                    <th>Provider</th>
                    <th>Version</th>
                    <th>Status</th>
                    <th>Path</th>
                    <th>Action</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="(item, idx) in workspace.platformReport.systemCandidates" :key="idx">
                    <td class="mono">{{ item.provider }}</td>
                    <td class="mono">{{ item.version ?? "—" }}</td>
                    <td><StatusBadge :status="item.status" /></td>
                    <td class="mono text-xs">{{ item.path ?? item.reason ?? "—" }}</td>
                    <td>
                      <button
                        v-if="item.path && canRegister"
                        type="button"
                        class="btn btn-sm"
                        @click="prefillCandidate(item.provider, item.path)"
                      >
                        {{ t("actions.import") }}
                      </button>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>

          <div v-if="workspace.platformReport.limitations.length > 0" class="panel panel-body stack-sm">
            <span class="field-label">Platform Limitations</span>
            <ul style="margin: 0; padding-left: 18px" class="text-sm text-secondary">
              <li v-for="lim in workspace.platformReport.limitations" :key="lim">{{ lim }}</li>
            </ul>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 5: Offline Import & External Registration -->
    <section v-else-if="activeTab === 'offline'" class="stack">
      <div class="panel panel-body stack">
        <h2 class="panel-title">{{ t("environment.importInboxTitle") }}</h2>
        <p class="text-xs text-secondary" style="margin: 0">{{ t("environment.importInboxHint") }}</p>
        <CapabilityGate capability="runtime.install">
          <div class="field">
            <label class="field-label" for="imp-manifest">Manifest</label>
            <select id="imp-manifest" v-model="importManifestId" class="select">
              <option v-for="m in workspace.runtimeCatalog" :key="m.id" :value="m.id">
                {{ m.id }} ({{ m.version }})
              </option>
            </select>
          </div>
          <div class="field">
            <label class="field-label" for="imp-file">Inbox Filename (&lt;sha256&gt;.archive)</label>
            <input id="imp-file" v-model="importFileName" type="text" class="input mono" />
          </div>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="importSubmitting || !importManifestId || !importFileName.trim()"
            @click="submitOfflineImport"
          >
            {{ importSubmitting ? t("actions.processing") : t("actions.import") }}
          </button>
        </CapabilityGate>
      </div>
    </section>

    <section v-else-if="activeTab === 'existing'" class="stack">
      <p class="text-sm text-secondary">{{ t("existingEnvironment.hint") }}</p>
      <div v-for="candidate in workspace.platformReport?.systemCandidates.filter((c) => c.path && ['git', 'node', 'browser', 'ffmpeg', 'redis_windows', 'valkey'].includes(c.provider)) ?? []" :key="candidate.path!" class="panel panel-body stack-sm">
        <span class="field-label">{{ providerLabel(candidate.provider) }}</span>
        <span class="mono text-xs">{{ candidate.path }}</span>
        <button type="button" class="btn btn-sm" :disabled="regSubmitting" @click="prefillCandidate(candidate.provider, candidate.path); submitExternalRegister()">{{ t("existingEnvironment.useDetected") }}</button>
      </div>
      <div class="panel panel-body stack">
        <h2 class="panel-title">{{ t("environment.registerExternalTitle") }}</h2>
        <p class="text-xs text-secondary" style="margin: 0">{{ t("environment.registerExternalHint") }}</p>
        <p class="text-xs text-secondary">{{ t("existingEnvironment.verifyHint") }}</p>
        <CapabilityGate capability="runtime.register">
          <div class="grid-2">
            <div class="field">
              <label class="field-label" for="reg-provider">Provider</label>
              <select id="reg-provider" v-model="regProvider" class="select">
                <option v-for="p in providers" :key="p" :value="p">{{ providerLabel(p) }}</option>
              </select>
            </div>
            <div class="field">
              <label class="field-label" for="reg-ownership">Ownership</label>
              <select id="reg-ownership" v-model="regOwnership" class="select">
                <option value="system">{{ t("environment.ownershipSystem") }}</option>
                <option value="custom">{{ t("environment.ownershipCustom") }}</option>
              </select>
            </div>
          </div>
          <div class="field">
            <label class="field-label" for="reg-exec">{{ t("environment.executablePath") }}</label>
            <input
              id="reg-exec"
              v-model="regExecutablePath"
              type="text"
              class="input mono"
              placeholder="C:\Program Files\nodejs\node.exe"
            />
            <NativePathButton kind="file" @selected="regExecutablePath = $event" />
          </div>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="regSubmitting || !regExecutablePath.trim()"
            @click="submitExternalRegister"
          >
            {{ regSubmitting ? t("actions.processing") : t("existingEnvironment.verifyUse") }}
          </button>
        </CapabilityGate>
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
          <span class="kv-key">Manifests</span>
          <span class="kv-val mono">{{ currentPlan.manifestIds.join(", ") }}</span>
          <span class="kv-key">{{ t("environment.downloadSize") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.downloadBytes) }}</span>
          <span class="kv-key">{{ t("environment.expandedSize") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.expandedBytes) }}</span>
          <span class="kv-key">{{ t("environment.requiredSpace") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.requiredBytes) }}</span>
          <span class="kv-key">{{ t("environment.availableSpace") }}</span>
          <span class="kv-val tabular">{{ formatBytes(currentPlan.availableBytes) }}</span>
          <span class="kv-key">{{ t("environment.targetRoot") }}</span>
          <span class="kv-val mono">{{ currentPlan.runtimeRoot }} ({{ currentPlan.installStrategy }})</span>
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

    <!-- Runtime Action Modal -->
    <ConfirmModal
      :open="runtimeAction !== null"
      :title="runtimeAction ? t(`taskKinds.runtime.${runtimeAction.kind}`) : ''"
      :scope="runtimeAction ? `${runtimeAction.runtime.provider} ${runtimeAction.runtime.version} (${runtimeAction.runtime.ownership})` : undefined"
      :impact="
        runtimeAction?.kind === 'uninstall'
          ? runtimeAction.runtime.ownership === 'managed'
            ? 'Removes managed runtime directory after verifying zero references.'
            : 'Removes Tsukimi registration only; external files on disk are never deleted.'
          : undefined
      "
      :danger="runtimeAction?.kind === 'uninstall'"
      :loading="actionSubmitting"
      @close="runtimeAction = null"
      @confirm="confirmRuntimeAction"
    />
  </div>
</template>

<style scoped>
.catalog-card {
  cursor: pointer;
  transition: border-color var(--duration-fast) var(--ease-standard),
    background var(--duration-fast) var(--ease-standard);
}

.catalog-card:hover {
  border-color: var(--border-strong);
}

.catalog-card.selected {
  border-color: var(--accent);
  background: var(--accent-soft);
}
</style>
