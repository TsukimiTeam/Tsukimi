<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { ApiError } from "@tsukimi/sdk";
import type {
  ConfigDocument,
  ConfigDocumentBackup,
  ConfigDocumentPreview,
  FrameworkConfigProfile,
  GuobaChanges,
  GuobaConfig,
  GuobaForm,
  GuobaGrant,
  GuobaOption,
  GuobaTarget,
  GuobaValidation,
  InstanceBridge,
  PluginInventory,
} from "@tsukimi/types";
import {
  FileCode2,
  RefreshCw,
  ShieldAlert,
  History,
  RotateCcw,
  Eye,
  Save,
  Info,
  Plug,
  RotateCw,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import TextDiffViewer from "@/components/ui/TextDiffViewer.vue";
import GuobaDynamicForm from "@/components/config/GuobaDynamicForm.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiSplitButton, { type SplitAction } from "@/components/ui/UiSplitButton.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, formatTimestamp, newIdempotencyKey, utf8ByteLength } from "@/utils/format";

const route = useRoute();
const router = useRouter();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const currentInstance = computed(() =>
  workspace.unifiedInstances.find((i) => i.id === instanceId.value) ?? null,
);
const isRunning = computed(() => currentInstance.value?.observedState === "running");
const canLifecycle = computed(() => connection.hasCapability("instance.lifecycle"));

const activeTab = ref<"profile" | "guoba" | "offline">("profile");
const error = ref<unknown>(null);

// Tab 1: Framework Profile
const profile = ref<FrameworkConfigProfile | null>(null);
const profileCategory = ref<string>("all");
const profileLoading = ref(false);

const categories = computed(() =>
  Array.from(new Set((profile.value?.fields ?? []).map((f) => f.category))),
);

const filteredProfileFields = computed(() => {
  const fields = profile.value?.fields ?? [];
  if (profileCategory.value === "all") return fields;
  return fields.filter((f) => f.category === profileCategory.value);
});

// Tab 2: Guoba Dynamic Form
const bridge = shallowRef<InstanceBridge | null>(null);
const grants = ref<GuobaGrant[]>([]);
const scannedPlugins = ref<PluginInventory | null>(null);
const selectedGuobaPlugin = ref("");
const guobaForm = ref<GuobaForm | null>(null);
const guobaConfig = ref<GuobaConfig | null>(null);
const guobaValidation = ref<GuobaValidation | null>(null);
const guobaLoading = ref(false);
const guobaSaving = ref(false);
const guobaSaveUncertain = ref(false);
const reconnectingBridge = ref(false);
const pendingGuobaSave = ref<{ changes: GuobaChanges; hasSensitiveChanges: boolean; restartAfter?: boolean } | null>(null);

const grantDraft = ref<{ pluginId: string; sha256: string; enabled: boolean; allowSecrets: boolean } | null>(null);
const grantSubmitting = ref(false);

const isGuobaLive = computed(
  () =>
    bridge.value?.runtime?.fresh === true &&
    bridge.value.runtime.capabilities.includes("guoba.config"),
);

const guobaPluginOptions = computed<SelectOption[]>(() => [
  { value: "", label: t("common.select") },
  ...grants.value.map((g) => ({
    value: g.pluginId,
    label: g.pluginId,
    badge: g.allowSecrets ? "secrets" : undefined,
    badgeTone: g.allowSecrets ? ("warn" as const) : undefined,
  })),
]);

// Tab 3: Offline / Hot-Reload YAML/JSON/TOML Editor
const offlinePath = ref("config/config/bot.yaml");
const offlineDoc = ref<ConfigDocument | null>(null);
const offlineDraft = ref("");
const allowFormatChange = ref(false);
const offlinePreview = ref<ConfigDocumentPreview | null>(null);
const offlineHistory = ref<ConfigDocumentBackup[]>([]);
const offlineLoading = ref(false);
const offlineWriting = ref(false);
const pendingRestore = ref<ConfigDocumentBackup | null>(null);

const offlineBytes = computed(() => utf8ByteLength(offlineDraft.value));
const offlineOverLimit = computed(() => offlineBytes.value > 8192);
const offlineDirty = computed(
  () => offlineDoc.value !== null && offlineDraft.value !== offlineDoc.value.content,
);

const offlineSaveDisabledReason = computed(() => {
  if (!offlineDoc.value) return t("config.noFileLoadedTooltip");
  if (offlineOverLimit.value) return t("config.exceedsLimitTooltip");
  if (!offlineDirty.value) return t("config.noChangesTooltip");
  return undefined;
});

const offlineSplitActions = computed<SplitAction[]>(() => [
  {
    id: "hot",
    label: t("config.hotReloadWrite"),
    description: t("config.hotReloadDesc"),
    badge: locale.value === "zh-CN" ? "默认" : "Default",
  },
  {
    id: "stop",
    label: t("config.stopAndWrite"),
    description: t("config.stopAndWriteDesc"),
    disabled: !isRunning.value || !canLifecycle.value,
    disabledReason: !isRunning.value ? t("adapters.disabledRunningRequired") : t("capabilities.defaultUnsupported"),
  },
  {
    id: "restart",
    label: t("config.writeAndRestart"),
    description: t("config.writeAndRestartDesc"),
    disabled: !isRunning.value || !canLifecycle.value,
    disabledReason: !isRunning.value ? t("adapters.disabledRunningRequired") : t("capabilities.defaultUnsupported"),
  },
]);

watch([offlineDraft, allowFormatChange], () => {
  offlinePreview.value = null;
});

async function loadProfile(): Promise<void> {
  if (!connection.hasCapability("config.profile")) return;
  profileLoading.value = true;
  error.value = null;
  try {
    profile.value = await connection.getClient().frameworkConfigProfile(instanceId.value);
  } catch (err) {
    error.value = err;
  } finally {
    profileLoading.value = false;
  }
}

async function loadGuobaOverview(): Promise<void> {
  if (!connection.hasCapability("config.guoba")) return;
  guobaLoading.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const [b, g] = await Promise.all([
      client.instanceBridge(instanceId.value),
      client.guobaGrants(instanceId.value),
    ]);
    bridge.value = b;
    grants.value = g.items;
    if (!selectedGuobaPlugin.value && g.items[0]) {
      selectedGuobaPlugin.value = g.items[0].pluginId;
    }
  } catch (err) {
    error.value = err;
  } finally {
    guobaLoading.value = false;
  }
}

async function reconnectBridgeForGuoba(): Promise<void> {
  if (!canLifecycle.value || reconnectingBridge.value) return;
  reconnectingBridge.value = true;
  error.value = null;
  try {
    const accepted = isRunning.value
      ? await connection.getClient().restartInstance(instanceId.value, { confirmed: true }, newIdempotencyKey())
      : await connection.getClient().startInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
    toast.push("info", t("config.guobaReconnectBridge"), currentInstance.value?.name);
    await workspace.followTask(accepted.taskId);
    await loadGuobaOverview();
  } catch (err) {
    error.value = err;
  } finally {
    reconnectingBridge.value = false;
  }
}

async function scanPluginsForGuoba(): Promise<void> {
  if (!connection.hasCapability("plugins.scan")) return;
  guobaLoading.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().scanPlugins(instanceId.value, { confirmed: true }, newIdempotencyKey());
    const finished = await workspace.followTask(accepted.taskId);
    if (finished.state === "succeeded" && finished.result) {
      scannedPlugins.value = finished.result as unknown as PluginInventory;
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    guobaLoading.value = false;
  }
}

async function confirmGrantChange(payload: { confirmedSensitive: boolean }): Promise<void> {
  if (!grantDraft.value) return;
  grantSubmitting.value = true;
  error.value = null;
  try {
    await connection.getClient().setGuobaGrant(
      instanceId.value,
      {
        pluginId: grantDraft.value.pluginId,
        sha256: grantDraft.value.sha256,
        enabled: grantDraft.value.enabled,
        allowSecrets: grantDraft.value.allowSecrets,
        confirmed: true,
        confirmedSensitive: grantDraft.value.allowSecrets ? payload.confirmedSensitive : false,
      },
      newIdempotencyKey(),
    );
    grantDraft.value = null;
    toast.push("ok", t("config.guobaGrantsTitle"));
    await loadGuobaOverview();
  } catch (err) {
    error.value = err;
  } finally {
    grantSubmitting.value = false;
  }
}

async function loadSelectedGuobaForm(): Promise<void> {
  if (!selectedGuobaPlugin.value || !isGuobaLive.value) return;
  guobaLoading.value = true;
  guobaSaveUncertain.value = false;
  guobaValidation.value = null;
  error.value = null;
  try {
    const client = connection.getClient();
    const [form, cfg] = await Promise.all([
      client.guobaForm(instanceId.value, { pluginId: selectedGuobaPlugin.value }, newIdempotencyKey()),
      client.readGuobaConfig(instanceId.value, { pluginId: selectedGuobaPlugin.value }, newIdempotencyKey()),
    ]);
    guobaForm.value = form;
    guobaConfig.value = cfg;
  } catch (err) {
    error.value = err;
  } finally {
    guobaLoading.value = false;
  }
}

watch(selectedGuobaPlugin, (pluginId) => {
  if (pluginId && isGuobaLive.value) {
    void loadSelectedGuobaForm();
  }
});

async function resolveGuobaField(
  field: string,
  target: GuobaTarget,
  changes: GuobaChanges,
): Promise<boolean | GuobaOption[]> {
  const res = await connection.getClient().resolveGuobaField(
    instanceId.value,
    { pluginId: selectedGuobaPlugin.value, field, target, changes },
    newIdempotencyKey(),
  );
  return res.value;
}

async function validateGuoba(changes: GuobaChanges): Promise<void> {
  error.value = null;
  try {
    guobaValidation.value = await connection.getClient().validateGuobaConfig(
      instanceId.value,
      { pluginId: selectedGuobaPlugin.value, changes },
      newIdempotencyKey(),
    );
    if (guobaValidation.value.valid) {
      toast.push("ok", t("config.guobaValidate"));
    }
  } catch (err) {
    error.value = err;
  }
}

function handleGuobaSaveRequest(payload: { changes: GuobaChanges; hasSensitiveChanges: boolean; restartAfter?: boolean }): void {
  if (payload.hasSensitiveChanges) {
    pendingGuobaSave.value = payload;
  } else {
    pendingGuobaSave.value = payload;
    void executeGuobaSave({ confirmedSensitive: false });
  }
}

async function executeGuobaSave(consent: { confirmedSensitive: boolean }): Promise<void> {
  if (!pendingGuobaSave.value || !guobaConfig.value) return;
  const { changes, hasSensitiveChanges, restartAfter } = pendingGuobaSave.value;
  guobaSaving.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().saveGuobaConfig(
      instanceId.value,
      {
        pluginId: selectedGuobaPlugin.value,
        changes,
        revision: guobaConfig.value.revision,
        confirmed: true,
        confirmedSensitive: hasSensitiveChanges ? consent.confirmedSensitive : false,
      },
      newIdempotencyKey(),
    );
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(currentInstance.value ? { instanceName: currentInstance.value.name } : {}),
      targetLabel: selectedGuobaPlugin.value,
    });
    pendingGuobaSave.value = null;
    const finished = await workspace.followTask(accepted.taskId);
    if (finished.state === "succeeded") {
      toast.push("ok", t("config.guobaSave"), selectedGuobaPlugin.value);
      if (restartAfter && isRunning.value && canLifecycle.value) {
        const restartAccepted = await connection
          .getClient()
          .restartInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
        await workspace.followTask(restartAccepted.taskId);
        toast.push("ok", t("taskKinds.instance_restart"), currentInstance.value?.name);
      }
      await loadSelectedGuobaForm();
    } else if (finished.error) {
      if (finished.error.code === "GUOBA_SAVE_UNCERTAIN") {
        guobaSaveUncertain.value = true;
      }
      error.value = finished.error;
    }
  } catch (err) {
    if (err instanceof ApiError && err.body.code === "GUOBA_SAVE_UNCERTAIN") {
      guobaSaveUncertain.value = true;
    }
    error.value = err;
  } finally {
    guobaSaving.value = false;
  }
}

// Offline / Hot-Reload editor operations
function openOfflinePath(path: string): void {
  offlinePath.value = path;
  activeTab.value = "offline";
  void readOfflineFile();
}

async function readOfflineFile(): Promise<void> {
  if (!offlinePath.value.trim() || !connection.hasCapability("config.offline")) return;
  offlineLoading.value = true;
  offlinePreview.value = null;
  error.value = null;
  try {
    const client = connection.getClient();
    const [doc, hist] = await Promise.all([
      client.readConfigDocument(
        instanceId.value,
        { path: offlinePath.value.trim(), confirmedSensitive: true },
        newIdempotencyKey(),
      ),
      client.configDocumentHistory(
        instanceId.value,
        { path: offlinePath.value.trim(), confirmedSensitive: true },
        newIdempotencyKey(),
      ),
    ]);
    offlineDoc.value = doc;
    offlineDraft.value = doc.content;
    offlineHistory.value = hist.items;
  } catch (err) {
    error.value = err;
  } finally {
    offlineLoading.value = false;
  }
}

async function previewOfflineEdit(): Promise<void> {
  if (!offlineDoc.value || offlineOverLimit.value) return;
  offlineLoading.value = true;
  error.value = null;
  try {
    offlinePreview.value = await connection.getClient().previewConfigDocument(
      instanceId.value,
      {
        path: offlineDoc.value.path,
        confirmedSensitive: true,
        expectedSha256: offlineDoc.value.sha256,
        content: offlineDraft.value,
        allowFormatChange: allowFormatChange.value,
      },
      newIdempotencyKey(),
    );
  } catch (err) {
    error.value = err;
  } finally {
    offlineLoading.value = false;
  }
}

async function writeOffline(mode: "hot" | "stop" | "restart"): Promise<void> {
  if (!offlineDoc.value || offlineOverLimit.value || !offlineDirty.value || offlineWriting.value) return;
  offlineWriting.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    if (mode === "stop" && isRunning.value && canLifecycle.value) {
      const stopAccepted = await client.stopInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
      const stopDone = await workspace.followTask(stopAccepted.taskId);
      if (stopDone.state !== "succeeded") {
        throw stopDone.error ?? new Error(t("taskKinds.instance_stop"));
      }
    }

    const accepted = await client.writeConfigDocument(
      instanceId.value,
      {
        confirmed: true,
        edit: {
          path: offlineDoc.value.path,
          confirmedSensitive: true,
          expectedSha256: offlineDoc.value.sha256,
          content: offlineDraft.value,
          allowFormatChange: allowFormatChange.value,
        },
      },
      newIdempotencyKey(),
    );
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(currentInstance.value ? { instanceName: currentInstance.value.name } : {}),
      targetLabel: offlineDoc.value.path,
    });
    const finished = await workspace.followTask(accepted.taskId);
    if (finished.state !== "succeeded") {
      if (finished.error) error.value = finished.error;
      return;
    }

    if (mode === "restart" && isRunning.value && canLifecycle.value) {
      const restartAccepted = await client.restartInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
      workspace.setTaskHint?.(restartAccepted.taskId, {
        instanceId: instanceId.value,
        ...(currentInstance.value ? { instanceName: currentInstance.value.name } : {}),
      });
      await workspace.followTask(restartAccepted.taskId);
      toast.push("ok", t("config.writeAndRestart"), offlineDoc.value.path);
    } else if (mode === "stop") {
      toast.push("ok", t("config.stopAndWrite"), offlineDoc.value.path);
    } else {
      toast.push("ok", t("taskKinds.instance_configEdit"), offlineDoc.value.path);
    }
    await readOfflineFile();
  } catch (err) {
    error.value = err;
  } finally {
    offlineWriting.value = false;
  }
}

async function confirmOfflineRestore(): Promise<void> {
  if (!pendingRestore.value || !offlineDoc.value) return;
  offlineWriting.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().restoreConfigDocument(
      instanceId.value,
      {
        confirmed: true,
        confirmedSensitive: true,
        backupId: pendingRestore.value.backupId,
        expectedSha256: offlineDoc.value.sha256,
      },
      newIdempotencyKey(),
    );
    pendingRestore.value = null;
    const finished = await workspace.followTask(accepted.taskId);
    if (finished.state === "succeeded") {
      toast.push("ok", t("actions.restore"), offlineDoc.value.path);
      await readOfflineFile();
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    offlineWriting.value = false;
  }
}

watch(activeTab, (tab) => {
  if (tab === "profile" && !profile.value) void loadProfile();
  if (tab === "guoba") void loadGuobaOverview();
});

onMounted(() => {
  void loadProfile();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("config.title") }}</h2>
        <p class="page-subtitle">{{ t("config.subtitle") }}</p>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div class="tab-bar" role="tablist">
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'profile' }" @click="activeTab = 'profile'">
        {{ t("config.tabProfile") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'guoba' }" @click="activeTab = 'guoba'">
        {{ t("config.tabGuoba") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'offline' }" @click="activeTab = 'offline'">
        {{ t("config.tabOffline") }}
      </button>
    </div>

    <!-- Tab 1: Framework Profile -->
    <section v-if="activeTab === 'profile'" class="stack">
      <CapabilityGate capability="config.profile">
        <div class="row-between" style="flex-wrap: wrap">
          <div class="pill-tabs">
            <button
              type="button"
              class="pill-tab"
              :class="{ active: profileCategory === 'all' }"
              @click="profileCategory = 'all'"
            >
              {{ t("tasks.filterAll") }}
            </button>
            <button
              v-for="cat in categories"
              :key="cat"
              type="button"
              class="pill-tab"
              :class="{ active: profileCategory === cat }"
              @click="profileCategory = cat"
            >
              {{ cat }}
            </button>
          </div>
          <button type="button" class="btn btn-sm" :disabled="profileLoading" @click="loadProfile">
            <RefreshCw :size="13" :class="{ spin: profileLoading }" aria-hidden="true" />
            {{ t("actions.refresh") }}
          </button>
        </div>

        <div class="panel">
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ t("common.name") }}</th>
                  <th>{{ t("common.type") }}</th>
                  <th>{{ t("common.details") }}</th>
                  <th>{{ t("common.source") }}</th>
                  <th>{{ t("common.status") }}</th>
                  <th>{{ t("common.path") }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="field in filteredProfileFields" :key="`${field.path}:${field.key}`">
                  <td>
                    <div class="stack-sm" style="gap: 2px">
                      <span class="mono" style="font-weight: 600">{{ field.key }}</span>
                      <span class="text-xs text-muted">{{ field.description }}</span>
                    </div>
                  </td>
                  <td><span class="badge">{{ field.category }}</span></td>
                  <td class="mono text-xs">
                    <span v-if="field.sensitive" class="badge badge-warn">••••••••</span>
                    <span v-else>{{ field.value ?? field.default ?? "—" }}</span>
                  </td>
                  <td>
                    <StatusBadge
                      :status="field.source === 'override' ? 'available' : field.source === 'default' ? 'info' : 'unknown'"
                      :label="
                        field.source === 'override'
                          ? t('config.sourceOverride')
                          : field.source === 'default'
                            ? t('config.sourceDefault')
                            : t('config.sourceMissing')
                      "
                    />
                  </td>
                  <td class="text-xs text-secondary">
                    {{ field.activation === "restart_required" ? t("config.restartRequired") : t("config.activationUnknown") }}
                  </td>
                  <td>
                    <button
                      type="button"
                      class="btn btn-sm btn-ghost"
                      @click="openOfflinePath(field.path)"
                    >
                      <FileCode2 :size="13" aria-hidden="true" />
                      {{ field.path }}
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 2: Guoba Dynamic Form -->
    <section v-else-if="activeTab === 'guoba'" class="stack">
      <CapabilityGate capability="config.guoba">
        <div v-if="guobaSaveUncertain" class="banner banner-danger" role="alert">
          <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("config.guobaUncertainAlert") }}</span>
            <div class="banner-actions">
              <button type="button" class="btn btn-sm btn-primary" @click="loadSelectedGuobaForm">
                {{ t("config.guobaReadValues") }}
              </button>
            </div>
          </div>
        </div>

        <div v-if="!isGuobaLive" class="banner banner-warn">
          <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("errorCodes.GUOBA_OFFLINE") }}</span>
            <div class="banner-actions">
              <button type="button" class="btn btn-sm" @click="activeTab = 'offline'">
                {{ t("config.tabOffline") }}
              </button>
              <button
                type="button"
                class="btn btn-sm"
                @click="router.push(`/instances/${instanceId}/adapters`)"
              >
                <Plug :size="13" aria-hidden="true" />
                {{ t("config.guobaGoToBridge") }}
              </button>
              <button
                v-if="canLifecycle"
                type="button"
                class="btn btn-sm btn-primary"
                :disabled="reconnectingBridge"
                @click="reconnectBridgeForGuoba"
              >
                <RotateCw :size="13" :class="{ spin: reconnectingBridge }" aria-hidden="true" />
                {{ t("config.guobaReconnectBridge") }}
              </button>
            </div>
          </div>
        </div>

        <!-- Grants Panel -->
        <div class="panel">
          <div class="panel-header">
            <h3 class="panel-title">{{ t("config.guobaGrantsTitle") }}</h3>
            <button type="button" class="btn btn-sm" :disabled="guobaLoading" @click="scanPluginsForGuoba">
              {{ t("plugins.scanNow") }}
            </button>
          </div>
          <div class="panel-body stack">
            <div v-if="grants.length > 0" class="row-wrap">
              <div v-for="g in grants" :key="g.pluginId" class="panel-subtle panel-body row" style="padding: 8px 12px">
                <span class="mono" style="font-weight: 600">{{ g.pluginId }}</span>
                <span class="text-xs text-muted mono">{{ formatShortId(g.sha256, 10) }}</span>
                <span v-if="g.allowSecrets" class="badge badge-warn">secrets</span>
                <UiTooltip :text="isRunning ? t('adapters.disabledStopRequired') : undefined">
                  <button
                    type="button"
                    class="btn btn-sm btn-danger"
                    :disabled="isRunning"
                    @click="grantDraft = { pluginId: g.pluginId, sha256: g.sha256, enabled: false, allowSecrets: false }"
                  >
                    {{ t("actions.revoke") }}
                  </button>
                </UiTooltip>
              </div>
            </div>

            <div v-if="scannedPlugins" class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>{{ t("common.name") }}</th>
                    <th>{{ t("common.path") }}</th>
                    <th>SHA-256</th>
                    <th>{{ t("common.action") }}</th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="p in scannedPlugins.items.filter((entry) => entry.guobaSupportSha256 && entry.state === 'enabled' && entry.path.startsWith('plugins/'))"
                    :key="p.path"
                  >
                    <td class="mono">{{ p.id }}</td>
                    <td class="mono text-xs">{{ p.guobaSupportFile }}</td>
                    <td class="mono text-xs">{{ formatShortId(p.guobaSupportSha256, 14) }}</td>
                    <td>
                      <UiTooltip :text="isRunning ? t('adapters.disabledStopRequired') : undefined">
                        <button
                          type="button"
                          class="btn btn-sm btn-soft"
                          :disabled="isRunning"
                          @click="
                            grantDraft = {
                              pluginId: p.path.slice('plugins/'.length).split('/')[0]!,
                              sha256: p.guobaSupportSha256!,
                              enabled: true,
                              allowSecrets: false,
                            }
                          "
                        >
                          {{ t("actions.enable") }}
                        </button>
                      </UiTooltip>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </div>
        </div>

        <!-- Live Form Loader -->
        <div class="panel panel-body stack">
          <div class="row-wrap">
            <div style="min-width: 240px">
              <UiSelect
                v-model="selectedGuobaPlugin"
                :options="guobaPluginOptions"
                :placeholder="t('common.select')"
              />
            </div>
            <UiTooltip :text="!isGuobaLive ? t('errorCodes.GUOBA_OFFLINE') : !selectedGuobaPlugin ? t('common.select') : undefined">
              <button
                type="button"
                class="btn btn-primary btn-sm"
                :disabled="!isGuobaLive || !selectedGuobaPlugin || guobaLoading"
                @click="loadSelectedGuobaForm"
              >
                <RefreshCw :size="13" :class="{ spin: guobaLoading }" aria-hidden="true" />
                {{ t("config.guobaReadValues") }}
              </button>
            </UiTooltip>
          </div>

          <GuobaDynamicForm
            v-if="guobaForm && guobaConfig"
            :form="guobaForm"
            :config="guobaConfig"
            :disabled="!isGuobaLive"
            :saving="guobaSaving"
            :validation="guobaValidation"
            :resolve-field="resolveGuobaField"
            @validate="validateGuoba"
            @save="handleGuobaSaveRequest"
          />
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 3: Hot-Reload / Offline YAML/JSON/TOML Editor -->
    <section v-else class="stack">
      <CapabilityGate capability="config.offline">
        <div class="banner banner-info">
          <Info :size="15" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text text-xs">{{ t("config.hotReloadBanner") }}</span>
          </div>
        </div>

        <div class="panel panel-body stack">
          <div class="row-wrap" style="align-items: flex-end">
            <div class="field" style="flex: 1; min-width: 240px">
              <label class="field-label" for="offline-path">{{ t("config.offlinePathLabel") }}</label>
              <input
                id="offline-path"
                v-model="offlinePath"
                type="text"
                class="input mono"
                :placeholder="t('config.offlinePathPlaceholder')"
              />
            </div>
            <button
              type="button"
              class="btn btn-primary"
              :disabled="offlineLoading || !offlinePath.trim()"
              @click="readOfflineFile"
            >
              <Eye :size="14" aria-hidden="true" />
              {{ t("config.offlineReadBtn") }}
            </button>
          </div>

          <template v-if="offlineDoc">
            <div class="row-between text-xs text-muted mono">
              <span>
                {{
                  t("config.offlineFormatInfo", {
                    encoding: offlineDoc.format.encoding,
                    bom: offlineDoc.format.utf8Bom ? "UTF-8 BOM" : "None",
                    eol: offlineDoc.format.lineEndings.toUpperCase(),
                  })
                }}
              </span>
              <span :class="offlineOverLimit ? 'text-danger' : ''">
                {{ t("config.offlineByteLimit", { used: offlineBytes }) }} · SHA: {{ formatShortId(offlineDoc.sha256, 12) }}
              </span>
            </div>

            <textarea
              v-model="offlineDraft"
              class="textarea textarea-code"
              style="min-height: 320px"
              spellcheck="false"
            />

            <div class="row-between" style="flex-wrap: wrap">
              <label class="checkbox-row text-sm">
                <input v-model="allowFormatChange" type="checkbox" />
                <span>{{ t("config.offlineAllowFormatChange") }}</span>
              </label>

              <div class="row">
                <UiTooltip :text="offlineOverLimit ? t('config.exceedsLimitTooltip') : undefined">
                  <button
                    type="button"
                    class="btn btn-sm"
                    :disabled="offlineLoading || offlineOverLimit"
                    @click="previewOfflineEdit"
                  >
                    {{ t("config.offlinePreviewBtn") }}
                  </button>
                </UiTooltip>
                <UiSplitButton
                  :label="offlineWriting ? t('actions.saving') : t('config.offlineWriteBtn')"
                  size="sm"
                  :disabled="!offlineDirty || offlineOverLimit"
                  :disabled-reason="offlineSaveDisabledReason"
                  :loading="offlineWriting"
                  :actions="offlineSplitActions"
                  @click="writeOffline('hot')"
                  @action="(id) => writeOffline(id as 'hot' | 'stop' | 'restart')"
                >
                  <template #icon>
                    <Save :size="13" aria-hidden="true" />
                  </template>
                </UiSplitButton>
              </div>
            </div>

            <TextDiffViewer
              v-if="offlinePreview"
              :before="offlineDoc.content"
              :after="offlineDraft"
            />
          </template>
        </div>

        <!-- Backup History -->
        <div v-if="offlineDoc" class="panel">
          <div class="panel-header">
            <h3 class="panel-title">
              <History :size="15" aria-hidden="true" />
              {{ t("config.offlineHistoryTitle") }}
            </h3>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>ID</th>
                  <th>SHA-256</th>
                  <th>{{ t("common.status") }}</th>
                  <th>{{ t("common.time") }}</th>
                  <th>{{ t("common.action") }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-if="offlineHistory.length === 0">
                  <td colspan="5" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
                </tr>
                <tr v-for="b in offlineHistory" :key="b.backupId">
                  <td class="mono text-xs">{{ formatShortId(b.backupId, 12) }}</td>
                  <td class="mono text-xs">{{ formatShortId(b.sha256, 14) }}</td>
                  <td><StatusBadge :status="b.applied ? 'applied' : 'unknown'" /></td>
                  <td class="tabular text-xs">{{ formatTimestamp(b.createdAt, locale) }}</td>
                  <td>
                    <button
                      type="button"
                      class="btn btn-sm"
                      @click="pendingRestore = b"
                    >
                      <RotateCcw :size="13" aria-hidden="true" />
                      {{ t("actions.restore") }}
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <!-- Modals (only for security-sensitive grants, sensitive Guoba writes, and backup restore) -->
    <ConfirmModal
      :open="grantDraft !== null"
      :title="t('config.guobaGrantsTitle')"
      :scope="grantDraft ? `${grantDraft.pluginId} (${formatShortId(grantDraft.sha256, 14)})` : undefined"
      :require-sensitive-consent="grantDraft?.allowSecrets === true"
      :loading="grantSubmitting"
      @close="grantDraft = null"
      @confirm="confirmGrantChange"
    >
      <label v-if="grantDraft?.enabled" class="checkbox-row">
        <input v-model="grantDraft.allowSecrets" type="checkbox" />
        <span>{{ t("config.guobaAllowSecrets") }}</span>
      </label>
    </ConfirmModal>

    <ConfirmModal
      :open="pendingGuobaSave !== null && pendingGuobaSave.hasSensitiveChanges"
      :title="t('config.guobaSave')"
      :scope="selectedGuobaPlugin"
      require-sensitive-consent
      :loading="guobaSaving"
      @close="pendingGuobaSave = null"
      @confirm="executeGuobaSave"
    />

    <ConfirmModal
      :open="pendingRestore !== null"
      :title="t('actions.restore')"
      :scope="pendingRestore ? `${offlineDoc?.path} ← ${formatShortId(pendingRestore.backupId, 10)}` : undefined"
      danger
      :loading="offlineWriting"
      @close="pendingRestore = null"
      @confirm="confirmOfflineRestore"
    />
  </div>
</template>
