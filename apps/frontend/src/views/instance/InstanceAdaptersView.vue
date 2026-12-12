<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { BridgeConfigureInput, BridgeHistoryEntry, InstanceBridge } from "@tsukimi/types";
import { RefreshCw, ShieldAlert } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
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
const bridge = shallowRef<InstanceBridge | null>(null);
const history = ref<BridgeHistoryEntry[]>([]);
const historyCursor = ref(0);
const historyHasMore = ref(false);
const loading = ref(false);
const error = ref<unknown>(null);

const pendingAction = ref<{ action: BridgeConfigureInput["action"]; advancedMonitoring?: boolean } | null>(null);
const submitting = ref(false);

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

async function runBridgeAction(): Promise<void> {
  if (!pendingAction.value || !bridge.value) return;
  submitting.value = true;
  error.value = null;
  try {
    const body: BridgeConfigureInput = {
      revision: bridge.value.configuration.revision,
      action: pendingAction.value.action,
      confirmed: true,
      ...(pendingAction.value.advancedMonitoring !== undefined
        ? { advancedMonitoring: pendingAction.value.advancedMonitoring }
        : {}),
    };
    const updated = await connection
      .getClient()
      .configureInstanceBridge(instanceId.value, body, newIdempotencyKey());
    bridge.value = { ...bridge.value, configuration: updated };
    pendingAction.value = null;
    toast.push("ok", `Bridge: ${body.action}`);
    await loadData();
  } catch (err) {
    pendingAction.value = null;
    error.value = err;
  } finally {
    submitting.value = false;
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
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div class="banner banner-info">
      <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("adapters.notSandboxWarning") }}</span>
      </div>
    </div>

    <CapabilityGate capability="bridge.configure">
      <div v-if="bridge" class="stack">
        <!-- Bridge Lifecycle Card -->
        <section class="panel">
          <div class="panel-header">
            <h3 class="panel-title">Manager Bridge</h3>
            <div class="row-wrap">
              <StatusBadge :status="bridge.configuration.enabled ? 'enabled' : 'disabled'" />
              <StatusBadge :status="bridge.runtime?.state ?? 'unavailable'" />
            </div>
          </div>
          <div class="panel-body stack">
            <div class="kv-grid">
              <span class="kv-key">{{ t("adapters.bridgeInstalled") }}</span>
              <span class="kv-val mono">
                {{ bridge.configuration.version ?? "Not installed" }}
                (bundled: {{ bridge.bundledVersion }})
              </span>
              <span class="kv-key">Artifact SHA-256</span>
              <span class="kv-val mono">{{ formatShortId(bridge.configuration.artifactSha256, 16) }}</span>
              <span class="kv-key">{{ t("adapters.bridgeListener") }}</span>
              <span class="kv-val">
                <StatusBadge :status="bridge.listenerAvailable ? 'available' : 'unavailable'" />
              </span>
              <span class="kv-key">{{ t("adapters.advancedMonitoring") }}</span>
              <span class="kv-val">
                <StatusBadge :status="bridge.configuration.advancedMonitoring ? 'enabled' : 'disabled'" />
              </span>
              <span class="kv-key">Revision / Capabilities</span>
              <span class="kv-val mono text-xs">
                rev {{ bridge.configuration.revision }} ·
                {{ bridge.runtime?.capabilities.join(", ") || "none" }}
              </span>
              <span v-if="bridge.lastErrorCode" class="kv-key">{{ t("setup.lastError") }}</span>
              <span v-if="bridge.lastErrorCode" class="kv-val text-danger">
                {{ te('errorCodes.' + bridge.lastErrorCode) ? t('errorCodes.' + bridge.lastErrorCode) : bridge.lastErrorCode }}
              </span>
            </div>

            <div class="row-wrap">
              <button
                type="button"
                class="btn btn-sm btn-primary"
                @click="pendingAction = { action: 'install' }"
              >
                {{ t("adapters.actionInstall") }}
              </button>
              <button
                type="button"
                class="btn btn-sm"
                :disabled="bridge.configuration.enabled || !bridge.configuration.artifactSha256"
                @click="pendingAction = { action: 'enable' }"
              >
                {{ t("adapters.actionEnable") }}
              </button>
              <button
                type="button"
                class="btn btn-sm"
                :disabled="!bridge.configuration.enabled"
                @click="pendingAction = { action: 'disable' }"
              >
                {{ t("adapters.actionDisable") }}
              </button>
              <button
                type="button"
                class="btn btn-sm"
                @click="
                  pendingAction = {
                    action: 'monitoring',
                    advancedMonitoring: !bridge.configuration.advancedMonitoring,
                  }
                "
              >
                {{ t("adapters.advancedMonitoring") }}:
                {{ bridge.configuration.advancedMonitoring ? t("actions.disable") : t("actions.enable") }}
              </button>
              <button
                type="button"
                class="btn btn-sm"
                :disabled="!bridge.configuration.previousSha256"
                @click="pendingAction = { action: 'rollback' }"
              >
                {{ t("adapters.actionRollback") }}
              </button>
              <button
                type="button"
                class="btn btn-sm btn-danger"
                @click="pendingAction = { action: 'revoke' }"
              >
                {{ t("adapters.actionRevoke") }}
              </button>
              <button
                type="button"
                class="btn btn-sm btn-danger"
                :disabled="!bridge.configuration.artifactSha256"
                @click="pendingAction = { action: 'uninstall' }"
              >
                {{ t("adapters.actionUninstall") }}
              </button>
            </div>
          </div>
        </section>

        <!-- Audited Account Adapters -->
        <section class="panel">
          <div class="panel-header">
            <h3 class="panel-title">{{ t("adapters.adaptersList") }}</h3>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Adapter</th>
                  <th>Framework</th>
                  <th>Install Type</th>
                  <th>Config Status</th>
                  <th>Operations</th>
                  <th>Upstream Evidence</th>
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
                    <div class="stack-sm" style="gap: 2px">
                      <StatusBadge :status="adp.configuration.status === 'external' ? 'info' : 'unsupported'" :label="adp.configuration.status" />
                      <span class="text-xs text-muted">{{ adp.configuration.reason }}</span>
                    </div>
                  </td>
                  <td>
                    <div class="row-wrap">
                      <StatusBadge :status="adp.operations.observe" :label="`observe: ${adp.operations.observe}`" />
                      <StatusBadge status="unsupported" label="login/scan/verify" />
                    </div>
                  </td>
                  <td class="text-xs mono text-secondary">
                    {{ adp.source.repository }}
                    <div class="text-muted">{{ formatShortId(adp.source.commit, 10) }} · {{ adp.source.licenseEvidence }}</div>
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
                  <th>Seq</th>
                  <th>Time</th>
                  <th>Kind</th>
                  <th>Session</th>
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
      :open="pendingAction !== null"
      :title="pendingAction ? `Bridge: ${pendingAction.action}` : ''"
      :scope="instanceId"
      :danger="pendingAction?.action === 'uninstall' || pendingAction?.action === 'revoke'"
      :loading="submitting"
      @close="pendingAction = null"
      @confirm="runBridgeAction"
    />
  </div>
</template>
