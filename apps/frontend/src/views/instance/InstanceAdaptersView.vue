<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { BridgeConfigureInput, BridgeHistoryEntry, InstanceBridge } from "@tsukimi/types";
import {
  RefreshCw,
  ShieldAlert,
  CheckCircle2,
  Download,
  RotateCw,
  Play,
  Power,
  PowerOff,
  Activity,
  RotateCcw,
  Unlink,
  Trash2,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, formatTimestamp, newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const { t, te, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const currentInstance = computed(() =>
  workspace.unifiedInstances.find((i) => i.id === instanceId.value) ?? null,
);
const isRunning = computed(() => currentInstance.value?.observedState === "running");

const bridge = shallowRef<InstanceBridge | null>(null);
const history = ref<BridgeHistoryEntry[]>([]);
const historyCursor = ref(0);
const historyHasMore = ref(false);
const loading = ref(false);
const submitting = ref(false);
const reconnecting = ref(false);
const error = ref<unknown>(null);

// Only destructive / rollback actions require ConfirmModal
const pendingConfirm = ref<"uninstall" | "revoke" | "rollback" | null>(null);

const isInstalled = computed(() => Boolean(bridge.value?.configuration.artifactSha256));
const isUpToDate = computed(
  () =>
    isInstalled.value &&
    Boolean(bridge.value?.configuration.version) &&
    bridge.value?.configuration.version === bridge.value?.bundledVersion,
);
const isConnectedLive = computed(
  () => bridge.value?.runtime?.fresh === true && bridge.value?.runtime?.state === "ready",
);
const needsReconnect = computed(
  () =>
    isInstalled.value &&
    bridge.value?.configuration.enabled === true &&
    !isConnectedLive.value,
);

function actionLabel(action: BridgeConfigureInput["action"]): string {
  switch (action) {
    case "install":
      return isInstalled.value
        ? isUpToDate.value
          ? t("adapters.actionReinstall")
          : t("adapters.actionUpdate", { version: bridge.value?.bundledVersion ?? "" })
        : t("adapters.actionInstall");
    case "enable":
      return t("adapters.actionEnable");
    case "disable":
      return t("adapters.actionDisable");
    case "monitoring":
      return t("adapters.advancedMonitoring");
    case "rollback":
      return t("adapters.actionRollback");
    case "revoke":
      return t("adapters.actionRevoke");
    case "uninstall":
      return t("adapters.actionUninstall");
    default:
      return action;
  }
}

async function loadData(): Promise<void> {
  if (!connection.hasCapability("bridge.configure")) return;
  loading.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const [b, hist] = await Promise.all([
      client.instanceBridge(instanceId.value),
      connection.hasCapability("bridge.history")
        ? client.instanceBridgeHistory(instanceId.value, { after: 0, limit: 30 })
        : Promise.resolve({ items: [], cursor: 0, hasMore: false }),
    ]);
    bridge.value = b;
    history.value = hist.items;
    historyCursor.value = hist.cursor;
    historyHasMore.value = hist.hasMore;
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function loadMoreHistory(): Promise<void> {
  if (!historyHasMore.value) return;
  try {
    const page = await connection
      .getClient()
      .instanceBridgeHistory(instanceId.value, { after: historyCursor.value, limit: 30 });
    history.value = [...history.value, ...page.items];
    historyCursor.value = page.cursor;
    historyHasMore.value = page.hasMore;
  } catch (err) {
    error.value = err;
  }
}

async function executeBridgeAction(
  action: BridgeConfigureInput["action"],
  extra?: { advancedMonitoring?: boolean },
): Promise<void> {
  if (!bridge.value || submitting.value) return;
  submitting.value = true;
  error.value = null;
  try {
    const body: BridgeConfigureInput = {
      revision: bridge.value.configuration.revision,
      action,
      confirmed: true,
      ...(extra?.advancedMonitoring !== undefined ? { advancedMonitoring: extra.advancedMonitoring } : {}),
    };
    const updated = await connection
      .getClient()
      .configureInstanceBridge(instanceId.value, body, newIdempotencyKey());
    bridge.value = { ...bridge.value, configuration: updated };
    pendingConfirm.value = null;
    toast.push("ok", actionLabel(action), currentInstance.value?.name);
    await loadData();
  } catch (err) {
    pendingConfirm.value = null;
    error.value = err;
  } finally {
    submitting.value = false;
  }
}

async function reconnectBridge(): Promise<void> {
  if (!connection.hasCapability("instance.lifecycle") || reconnecting.value) return;
  reconnecting.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const accepted = isRunning.value
      ? await client.restartInstance(instanceId.value, { confirmed: true }, newIdempotencyKey())
      : await client.startInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(currentInstance.value ? { instanceName: currentInstance.value.name } : {}),
    });
    const finished = await workspace.followTask(accepted.taskId);
    if (finished.state !== "succeeded" && finished.error) {
      error.value = finished.error;
    } else {
      toast.push(
        "ok",
        isRunning.value ? t("adapters.restartToReconnect") : t("adapters.startToConnect"),
        currentInstance.value?.name,
      );
      await loadData();
    }
  } catch (err) {
    error.value = err;
  } finally {
    reconnecting.value = false;
  }
}

watch([instanceId, () => workspace.instanceRevisions[instanceId.value]], () => {
  void loadData();
});

onMounted(() => {
  void loadData();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("adapters.title") }}</h2>
        <p class="page-subtitle">{{ t("adapters.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button type="button" class="btn btn-sm" :disabled="loading" @click="loadData">
          <RefreshCw :size="14" :class="{ spin: loading }" aria-hidden="true" />
          {{ t("adapters.refreshStatus") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="bridge.configure">
      <div v-if="bridge" class="stack">
        <!-- Reconnect prompt when Bridge is enabled but disconnected / stale -->
        <div v-if="needsReconnect" class="banner banner-warn">
          <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("adapters.reconnectHint") }}</span>
            <div class="banner-actions">
              <button type="button" class="btn btn-sm" :disabled="loading" @click="loadData">
                <RefreshCw :size="13" aria-hidden="true" />
                {{ t("adapters.refreshStatus") }}
              </button>
              <button
                v-if="connection.hasCapability('instance.lifecycle')"
                type="button"
                class="btn btn-sm btn-primary"
                :disabled="reconnecting"
                @click="reconnectBridge"
              >
                <RotateCw v-if="isRunning" :size="13" :class="{ spin: reconnecting }" aria-hidden="true" />
                <Play v-else :size="13" aria-hidden="true" />
                {{ isRunning ? t("adapters.restartToReconnect") : t("adapters.startToConnect") }}
              </button>
            </div>
          </div>
        </div>

        <div v-else-if="isConnectedLive" class="banner banner-ok">
          <CheckCircle2 :size="16" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("adapters.bridgeConnectedReady") }}</span>
          </div>
        </div>

        <!-- Bridge Lifecycle Card -->
        <section class="panel">
          <div class="panel-header">
            <div class="row-wrap">
              <h3 class="panel-title">Manager Bridge</h3>
              <span v-if="isInstalled" class="badge badge-ok">
                <CheckCircle2 :size="12" aria-hidden="true" />
                {{ t("adapters.alreadyInstalledBadge", { version: bridge.configuration.version ?? bridge.bundledVersion }) }}
              </span>
              <span v-else class="badge badge-warn">{{ t("adapters.notInstalled") }}</span>
            </div>
            <div class="row-wrap">
              <StatusBadge :status="bridge.configuration.enabled ? 'enabled' : 'disabled'" />
              <StatusBadge :status="bridge.runtime?.state ?? 'disconnected'" />
            </div>
          </div>

          <div class="panel-body stack">
            <div class="kv-grid">
              <span class="kv-key">{{ t("adapters.bridgeInstalled") }}</span>
              <span class="kv-val mono">
                {{ bridge.configuration.version ?? t("adapters.notInstalled") }}
                <span class="text-xs text-muted">({{ t("adapters.bridgeBundled") }}: v{{ bridge.bundledVersion }})</span>
              </span>
              <span class="kv-key">{{ t("adapters.bridgeListener") }}</span>
              <span class="kv-val">
                <StatusBadge :status="bridge.listenerAvailable ? 'available' : 'unavailable'" />
              </span>
              <span class="kv-key">{{ t("adapters.advancedMonitoring") }}</span>
              <span class="kv-val">
                <StatusBadge :status="bridge.configuration.advancedMonitoring ? 'enabled' : 'disabled'" />
              </span>
              <span v-if="bridge.lastErrorCode" class="kv-key">{{ t("setup.lastError") }}</span>
              <span v-if="bridge.lastErrorCode" class="kv-val text-danger">
                {{ te("errorCodes." + bridge.lastErrorCode) ? t("errorCodes." + bridge.lastErrorCode) : bridge.lastErrorCode }}
              </span>
            </div>

            <!-- Action Controls: NEVER show primary Install button if already installed & up-to-date! -->
            <div class="row-wrap">
              <UiTooltip
                v-if="!isInstalled"
                :text="isRunning ? t('adapters.disabledStopRequired') : undefined"
              >
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  :disabled="submitting || isRunning"
                  @click="executeBridgeAction('install')"
                >
                  <Download :size="13" aria-hidden="true" />
                  {{ t("adapters.actionInstall") }}
                </button>
              </UiTooltip>

              <UiTooltip
                v-else-if="!isUpToDate"
                :text="isRunning ? t('adapters.disabledStopRequired') : undefined"
              >
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  :disabled="submitting || isRunning"
                  @click="executeBridgeAction('install')"
                >
                  <Download :size="13" aria-hidden="true" />
                  {{ t("adapters.actionUpdate", { version: bridge.bundledVersion }) }}
                </button>
              </UiTooltip>

              <UiTooltip
                v-if="isInstalled && !bridge.configuration.enabled"
                :text="isRunning ? t('adapters.disabledStopRequired') : undefined"
              >
                <button
                  type="button"
                  class="btn btn-sm btn-primary"
                  :disabled="submitting || isRunning"
                  @click="executeBridgeAction('enable')"
                >
                  <Power :size="13" aria-hidden="true" />
                  {{ t("adapters.actionEnable") }}
                </button>
              </UiTooltip>

              <UiTooltip
                v-if="bridge.configuration.enabled"
                :text="isRunning ? t('adapters.disabledStopRequired') : undefined"
              >
                <button
                  type="button"
                  class="btn btn-sm"
                  :disabled="submitting || isRunning"
                  @click="executeBridgeAction('disable')"
                >
                  <PowerOff :size="13" aria-hidden="true" />
                  {{ t("adapters.actionDisable") }}
                </button>
              </UiTooltip>

              <UiTooltip :text="!isInstalled ? t('adapters.disabledNotInstalled') : isRunning ? t('adapters.disabledStopRequired') : undefined">
                <button
                  type="button"
                  class="btn btn-sm"
                  :disabled="submitting || isRunning || !isInstalled"
                  @click="executeBridgeAction('monitoring', { advancedMonitoring: !bridge.configuration.advancedMonitoring })"
                >
                  <Activity :size="13" aria-hidden="true" />
                  {{ t("adapters.advancedMonitoring") }}: {{ bridge.configuration.advancedMonitoring ? t("actions.disable") : t("actions.enable") }}
                </button>
              </UiTooltip>

              <UiTooltip
                v-if="isUpToDate"
                :text="isRunning ? t('adapters.disabledStopRequired') : undefined"
              >
                <button
                  type="button"
                  class="btn btn-sm btn-ghost"
                  :disabled="submitting || isRunning"
                  @click="executeBridgeAction('install')"
                >
                  <RefreshCw :size="13" aria-hidden="true" />
                  {{ t("adapters.actionReinstall") }}
                </button>
              </UiTooltip>

              <UiTooltip
                :text="!bridge.configuration.previousSha256 ? t('adapters.disabledNoRollback') : isRunning ? t('adapters.disabledStopRequired') : undefined"
              >
                <button
                  type="button"
                  class="btn btn-sm btn-ghost"
                  :disabled="submitting || isRunning || !bridge.configuration.previousSha256"
                  @click="pendingConfirm = 'rollback'"
                >
                  <RotateCcw :size="13" aria-hidden="true" />
                  {{ t("adapters.actionRollback") }}
                </button>
              </UiTooltip>

              <UiTooltip :text="!bridge.runtime?.fresh ? t('adapters.disabledNoSession') : undefined">
                <button
                  type="button"
                  class="btn btn-sm btn-danger"
                  :disabled="submitting || !bridge.runtime?.fresh"
                  @click="pendingConfirm = 'revoke'"
                >
                  <Unlink :size="13" aria-hidden="true" />
                  {{ t("adapters.actionRevoke") }}
                </button>
              </UiTooltip>

              <UiTooltip
                v-if="isInstalled"
                :text="isRunning ? t('adapters.disabledStopRequired') : undefined"
              >
                <button
                  type="button"
                  class="btn btn-sm btn-danger"
                  :disabled="submitting || isRunning"
                  @click="pendingConfirm = 'uninstall'"
                >
                  <Trash2 :size="13" aria-hidden="true" />
                  {{ t("adapters.actionUninstall") }}
                </button>
              </UiTooltip>
            </div>

            <details class="dev-accordion">
              <summary>{{ t("market.devDetails") }}</summary>
              <div class="dev-accordion-body kv-grid text-xs">
                <span class="kv-key">Artifact SHA-256</span>
                <span class="kv-val mono">{{ formatShortId(bridge.configuration.artifactSha256, 20) }}</span>
                <span class="kv-key">Revision / Capabilities</span>
                <span class="kv-val mono">
                  rev {{ bridge.configuration.revision }} · {{ bridge.runtime?.capabilities.join(", ") || "none" }}
                </span>
              </div>
            </details>
          </div>
        </section>

        <div class="banner banner-info">
          <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text text-xs">{{ t("adapters.notSandboxWarning") }}</span>
          </div>
        </div>

        <!-- Audited Account Adapters -->
        <section class="panel">
          <div class="panel-header">
            <h3 class="panel-title">{{ t("adapters.adaptersList") }}</h3>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ t("accounts.adapter") }}</th>
                  <th>{{ t("instances.framework") }}</th>
                  <th>{{ t("common.type") }}</th>
                  <th>{{ t("common.status") }}</th>
                  <th>{{ t("common.details") }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="adp in bridge.accountAdapters" :key="adp.id">
                  <td>
                    <div class="stack-sm" style="gap: 2px">
                      <span style="font-weight: 600">{{ adp.name }}</span>
                      <span class="text-xs text-muted mono">{{ adp.id }}</span>
                    </div>
                  </td>
                  <td><span class="badge badge-accent">{{ adp.framework }}</span></td>
                  <td class="mono text-xs">{{ adp.installation.type }}</td>
                  <td>
                    <div class="row-wrap">
                      <StatusBadge :status="adp.operations.observe" />
                    </div>
                  </td>
                  <td class="text-xs text-secondary">
                    <div>{{ adp.configuration.reason }}</div>
                    <div class="mono text-muted">{{ adp.source.repository }} · {{ formatShortId(adp.source.commit, 10) }}</div>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>

        <!-- Bridge History -->
        <section class="panel">
          <div class="panel-header">
            <h3 class="panel-title">{{ t("adapters.bridgeHistory") }}</h3>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>#</th>
                  <th>{{ t("common.time") }}</th>
                  <th>{{ t("common.type") }}</th>
                  <th>{{ t("overview.sessionId") }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-if="history.length === 0">
                  <td colspan="4" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
                </tr>
                <tr v-for="entry in history" :key="entry.seq">
                  <td class="mono tabular text-xs">#{{ entry.seq }}</td>
                  <td class="tabular text-xs">{{ formatTimestamp(entry.timestamp, locale) }}</td>
                  <td class="mono text-xs">{{ entry.kind }}</td>
                  <td class="mono text-xs">{{ formatShortId(entry.sessionId) }}</td>
                </tr>
              </tbody>
            </table>
          </div>
          <div v-if="historyHasMore" class="panel-footer">
            <button type="button" class="btn btn-sm" @click="loadMoreHistory">
              {{ t("actions.loadMore") }}
            </button>
          </div>
        </section>
      </div>
    </CapabilityGate>

    <ConfirmModal
      :open="pendingConfirm !== null"
      :title="pendingConfirm ? actionLabel(pendingConfirm) : ''"
      :scope="currentInstance?.name ?? instanceId"
      :danger="pendingConfirm === 'uninstall' || pendingConfirm === 'revoke'"
      :loading="submitting"
      @close="pendingConfirm = null"
      @confirm="pendingConfirm && executeBridgeAction(pendingConfirm)"
    />
  </div>
</template>
