<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { ApiError } from "@tsukimi/sdk";
import type {
  InstanceBridge,
  InstanceMetrics,
  InstanceProcess,
  InstanceRedisStatus,
  ResourceSample,
  RunHistoryEntry,
} from "@tsukimi/types";
import { FolderOpen, RefreshCw, Info, Plug, RotateCw } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import SparklineChart, { type ChartPoint } from "@/components/ui/SparklineChart.vue";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";
import { useWorkspaceStore } from "@/stores/workspace";
import { desktopAction } from "@/transport/tauri";
import { formatBytes, formatDurationMs, formatShortId, formatTimestamp, newIdempotencyKey } from "@/utils/format";
import { formatEventTitle, formatRunClassification } from "@/utils/presentation";

const route = useRoute();
const router = useRouter();
const { t, te, locale } = useI18n();
const connection = useConnectionStore();
const toast = useToastStore();
const workspace = useWorkspaceStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const summary = computed(() =>
  workspace.unifiedInstances.find((item) => item.id === instanceId.value) ?? null,
);

const processInfo = ref<InstanceProcess | null>(null);
const liveMetrics = ref<InstanceMetrics | null>(null);
const prevMetrics = ref<InstanceMetrics | null>(null);
const bridgeInfo = shallowRef<InstanceBridge | null>(null);
const redisStatus = ref<InstanceRedisStatus | null>(null);
const rawSamples = ref<ResourceSample[]>([]);
const runHistory = ref<RunHistoryEntry[]>([]);
const loading = ref(false);
const reconnectingBridge = ref(false);
const error = ref<unknown>(null);
const openingProject = ref(false);

let pollTimer: ReturnType<typeof setInterval> | null = null;
let activeController: AbortController | null = null;

async function openProject(): Promise<void> {
  openingProject.value = true;
  try {
    await desktopAction({ operation: "openProject", instanceId: instanceId.value });
  } catch {
    toast.push("danger", t("desktop.operationFailed"));
  } finally {
    openingProject.value = false;
  }
}

async function restartToReconnectBridge(): Promise<void> {
  if (!connection.hasCapability("instance.lifecycle") || reconnectingBridge.value) return;
  reconnectingBridge.value = true;
  error.value = null;
  try {
    const accepted = await connection
      .getClient()
      .restartInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(summary.value ? { instanceName: summary.value.name } : {}),
    });
    toast.push("info", t("adapters.restartToReconnect"), summary.value?.name);
    await workspace.followTask(accepted.taskId);
    await fetchOverview();
  } catch (err) {
    error.value = err;
  } finally {
    reconnectingBridge.value = false;
  }
}

const bridgeFreshnessStatus = computed(() => {
  if (!bridgeInfo.value) return summary.value?.bridgeConnectivity ?? "unavailable";
  if (!bridgeInfo.value.configuration.enabled) return "disabled";
  return bridgeInfo.value.runtime?.fresh ? "fresh" : "disconnected";
});

const liveCpuPercent = computed<number | null>(() => {
  const cur = liveMetrics.value;
  const prev = prevMetrics.value;
  if (cur && prev && cur.sessionId === prev.sessionId) {
    const wallDelta = cur.sampleAt - prev.sampleAt;
    const cpuDelta = cur.cpuTimeMs - prev.cpuTimeMs;
    if (wallDelta > 0 && cpuDelta >= 0) {
      return (cpuDelta / wallDelta) * 100;
    }
  }
  const latestSample = rawSamples.value.at(-1);
  if (latestSample && latestSample.cpuCores !== null) {
    return latestSample.cpuCores * 100;
  }
  return null;
});

const longestAccountObservedMs = computed<number | null>(() => {
  const runtime = bridgeInfo.value?.runtime;
  if (!runtime || !runtime.fresh || runtime.accountsObservedSince.length === 0) return null;
  const now = Date.now();
  const earliest = Math.min(...runtime.accountsObservedSince.map((a) => a.observedSince));
  return Math.max(0, now - earliest);
});

const runStats = computed(() => {
  let restarts = 0;
  let abnormal = 0;
  let recoveries = 0;
  for (const item of runHistory.value) {
    if (
      item.classification === "manual_restart_started" ||
      item.classification === "scheduled_restart_started" ||
      item.classification === "framework_restart_intent"
    ) {
      restarts++;
    } else if (item.classification === "abnormal_exit" || item.classification === "start_failed") {
      abnormal++;
    } else if (item.classification === "automatic_recovery") {
      recoveries++;
    }
  }
  return { restarts, abnormal, recoveries };
});

const rssTrendPoints = computed<ChartPoint[]>(() =>
  rawSamples.value.map((s) => ({
    timestamp: s.timestamp,
    value: s.residentBytes,
  })),
);

const cpuTrendPoints = computed<ChartPoint[]>(() =>
  rawSamples.value.map((s) => ({
    timestamp: s.timestamp,
    value: s.cpuCores !== null ? s.cpuCores * 100 : null,
  })),
);

async function fetchOverview(): Promise<void> {
  if (!instanceId.value || connection.isRemote || !connection.isLocalIpc) return;
  if (activeController) activeController.abort();
  const controller = new AbortController();
  activeController = controller;
  loading.value = true;
  error.value = null;

  const client = connection.getClient(controller.signal);
  try {
    const tasks: Promise<void>[] = [];

    if (connection.hasCapability("instance.lifecycle")) {
      tasks.push(
        client.instanceProcess(instanceId.value).then((proc) => {
          processInfo.value = proc;
        }),
      );
    }

    if (connection.hasCapability("instance.metrics")) {
      tasks.push(
        client
          .instanceMetrics(instanceId.value)
          .then((m) => {
            if (liveMetrics.value && liveMetrics.value.sessionId === m.sessionId && m.sampleAt > liveMetrics.value.sampleAt) {
              prevMetrics.value = liveMetrics.value;
            } else if (!liveMetrics.value || liveMetrics.value.sessionId !== m.sessionId) {
              prevMetrics.value = null;
            }
            liveMetrics.value = m;
          })
          .catch((err: unknown) => {
            if (err instanceof ApiError && (err.status === 409 || err.body.code === "SESSION_NOT_ACTIVE")) {
              liveMetrics.value = null;
              prevMetrics.value = null;
              return;
            }
            throw err;
          }),
      );
    }

    if (connection.hasCapability("bridge.configure") || connection.hasCapability("bridge.session")) {
      tasks.push(
        client
          .instanceBridge(instanceId.value)
          .then((b) => {
            bridgeInfo.value = b;
          })
          .catch(() => undefined),
      );
    }

    if (connection.hasCapability("database.redisRead")) {
      tasks.push(
        client
          .instanceRedisStatus(instanceId.value)
          .then((r) => {
            redisStatus.value = r;
          })
          .catch(() => undefined),
      );
    }

    if (connection.hasCapability("monitor.history")) {
      tasks.push(
        client
          .instanceResourceHistory(instanceId.value, { resolution: "raw", limit: 48 })
          .then((page) => {
            if (page.resolution === "raw") {
              rawSamples.value = page.items;
            }
          })
          .catch(() => undefined),
      );
    }

    if (connection.hasCapability("monitor.runHistory")) {
      tasks.push(
        client
          .instanceRunHistory(instanceId.value, { limit: 30 })
          .then((page) => {
            runHistory.value = page.items;
          })
          .catch(() => undefined),
      );
    }

    await Promise.all(tasks);
  } catch (err) {
    if (!controller.signal.aborted) {
      error.value = err;
    }
  } finally {
    if (!controller.signal.aborted) {
      loading.value = false;
    }
  }
}

watch([instanceId, () => workspace.instanceRevisions[instanceId.value]], () => {
  void fetchOverview();
});

onMounted(() => {
  void fetchOverview();
  if (connection.isLocalIpc && connection.kind !== "custom-test") {
    pollTimer = setInterval(() => {
      void fetchOverview();
    }, 5000);
  }
});

onBeforeUnmount(() => {
  if (pollTimer) clearInterval(pollTimer);
  activeController?.abort();
});
</script>

<template>
  <div class="page-shell">
    <div class="row-between">
      <h2 class="panel-title">{{ t("instanceTabs.overview") }}</h2>
      <div class="row-wrap">
        <button
          v-if="summary && connection.isLocalIpc && connection.desktopFeatures?.openDirectories"
          type="button"
          class="btn btn-sm"
          :disabled="openingProject"
          @click="openProject"
        >
          <FolderOpen :size="13" aria-hidden="true" />
          {{ t("desktop.openProject") }}
        </button>
        <button type="button" class="btn btn-sm" :disabled="loading" @click="fetchOverview">
          <RefreshCw :size="13" :class="{ spin: loading }" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </div>

    <ErrorBanner v-if="error" :error="error" />

    <div v-if="!connection.isLocalIpc && summary" class="banner banner-info">
      <Info :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">
          {{ t("capabilityReasons.requires_authenticated_current_user_ipc") }}
        </span>
      </div>
    </div>

    <!-- Real KPI Cards -->
    <section class="grid-4">
      <div class="metric-tile">
        <span class="metric-label">{{ t("overview.processUptime") }}</span>
        <span class="metric-value">
          {{ liveMetrics ? formatDurationMs(liveMetrics.uptimeMs) : "—" }}
        </span>
        <span class="metric-meta">
          <StatusBadge :status="processInfo?.state ?? summary?.observedState ?? 'unknown'" />
        </span>
      </div>

      <div class="metric-tile">
        <span class="metric-label">{{ t("overview.cpuUsage") }}</span>
        <span class="metric-value">
          {{ liveCpuPercent !== null ? `${liveCpuPercent.toFixed(1)}%` : "—" }}
        </span>
        <span class="metric-meta tabular">
          {{ liveMetrics ? `累计: ${liveMetrics.cpuTimeMs} ms` : t("status.not_observed") }}
        </span>
      </div>

      <div class="metric-tile">
        <span class="metric-label">{{ t("overview.rssMemory") }}</span>
        <span class="metric-value">
          {{ liveMetrics ? formatBytes(liveMetrics.residentBytes) : "—" }}
        </span>
        <span class="metric-meta">
          {{
            bridgeInfo?.runtime?.fresh && bridgeInfo.runtime.snapshot?.metrics
              ? `${t("overview.nodeHeap")}: ${formatBytes(bridgeInfo.runtime.snapshot.metrics.heapUsedBytes)}`
              : `${t("overview.nodeHeap")}: —`
          }}
        </span>
      </div>

      <div class="metric-tile">
        <span class="metric-label">{{ t("overview.accountObserved") }}</span>
        <span class="metric-value">
          {{ longestAccountObservedMs !== null ? formatDurationMs(longestAccountObservedMs) : "—" }}
        </span>
        <span class="metric-meta">
          <StatusBadge :status="bridgeFreshnessStatus" />
        </span>
      </div>
    </section>

    <!-- Process & Bridge Details -->
    <div v-if="connection.isLocalIpc" class="grid-2">
      <section class="panel">
        <div class="panel-header">
          <h3 class="panel-title">{{ t("overview.processCard") }}</h3>
          <StatusBadge :status="processInfo?.state ?? 'unknown'" />
        </div>
        <div class="panel-body stack">
          <div class="kv-grid">
            <span class="kv-key">{{ t("overview.pid") }}</span>
            <span class="kv-val mono tabular">{{ processInfo?.process?.pid ?? "—" }}</span>
            <span class="kv-key">{{ t("overview.sessionId") }}</span>
            <span class="kv-val mono">{{ formatShortId(processInfo?.sessionId, 16) }}</span>
            <span class="kv-key">{{ t("overview.generation") }}</span>
            <span class="kv-val tabular">{{ processInfo?.generation ?? "—" }}</span>
            <span class="kv-key">{{ t("overview.exitCode") }}</span>
            <span class="kv-val mono">{{ processInfo?.exitCode ?? "—" }}</span>
            <span class="kv-key">{{ t("overview.reason") }}</span>
            <span class="kv-val mono">{{ processInfo?.reason ?? "—" }}</span>
            <template v-if="processInfo?.frameworkPhase">
              <span class="kv-key">{{ t("overview.frameworkPhase") }}</span>
              <span class="kv-val">{{ t(`overview.frameworkStates.${processInfo.frameworkPhase}`) }}</span>
            </template>
            <span class="kv-key">{{ t("overview.restartAt") }}</span>
            <span class="kv-val tabular">{{ formatTimestamp(processInfo?.restartAt, locale) }}</span>
          </div>
          <div v-if="liveMetrics && !liveMetrics.complete" class="text-xs text-warn">
            {{ t("overview.metricsIncomplete") }} {{ liveMetrics.limitations.join(", ") }}
          </div>
          <div v-else-if="!liveMetrics" class="text-xs text-muted">
            {{ t("overview.noSessionMetrics") }}
          </div>
        </div>
      </section>

      <section class="panel">
        <div class="panel-header">
          <h3 class="panel-title">{{ t("overview.bridgeCard") }}</h3>
          <StatusBadge :status="bridgeFreshnessStatus" />
        </div>
        <div class="panel-body stack">
          <div class="kv-grid">
            <span class="kv-key">{{ t("adapters.bridgeEnabled") }}</span>
            <span class="kv-val">
              <StatusBadge :status="bridgeInfo?.configuration.enabled ? 'enabled' : 'disabled'" />
            </span>
            <span class="kv-key">{{ t("common.status") }}</span>
            <span class="kv-val">
              <StatusBadge :status="bridgeFreshnessStatus" />
            </span>
            <span class="kv-key">{{ t("overview.redisCard") }}</span>
            <span class="kv-val row-wrap">
              <StatusBadge :status="redisStatus?.state ?? 'unknown'" />
              <span v-if="redisStatus?.info" class="text-xs text-muted tabular">
                {{ formatBytes(redisStatus.info.memory.usedBytes) }} · :{{ redisStatus.info.port }}
              </span>
            </span>
            <span class="kv-key">{{ t("instanceTabs.plugins") }}</span>
            <span class="kv-val tabular">
              {{
                bridgeInfo?.runtime?.fresh && bridgeInfo.runtime.snapshot
                  ? `${bridgeInfo.runtime.snapshot.plugins.filter((p) => p.status === "loaded").length} / ${bridgeInfo.runtime.snapshot.plugins.length}`
                  : "—"
              }}
            </span>
            <span class="kv-key">{{ t("instanceTabs.accounts") }}</span>
            <span class="kv-val tabular">
              {{
                bridgeInfo?.runtime?.fresh && bridgeInfo.runtime.snapshot
                  ? `${bridgeInfo.runtime.snapshot.accounts.filter((a) => a.state === "online").length} / ${bridgeInfo.runtime.snapshot.accounts.length}`
                  : "—"
              }}
            </span>
          </div>

          <div class="row-wrap">
            <button
              type="button"
              class="btn btn-sm"
              @click="router.push(`/instances/${instanceId}/adapters`)"
            >
              <Plug :size="13" aria-hidden="true" />
              {{ t("config.guobaGoToBridge") }}
            </button>
            <button
              v-if="bridgeInfo?.configuration.enabled && !bridgeInfo?.runtime?.fresh && summary?.observedState === 'running'"
              type="button"
              class="btn btn-sm btn-soft"
              :disabled="reconnectingBridge"
              @click="restartToReconnectBridge"
            >
              <RotateCw :size="13" :class="{ spin: reconnectingBridge }" aria-hidden="true" />
              {{ t("adapters.restartToReconnect") }}
            </button>
          </div>

          <p class="text-xs text-muted" style="margin: 0">
            {{ t("overview.bridgeOfflineHint") }}
          </p>
        </div>
      </section>
    </div>

    <!-- Resource Trends -->
    <section v-if="connection.isLocalIpc" class="panel">
      <div class="panel-header">
        <h3 class="panel-title">{{ t("overview.trendsCard") }}</h3>
        <span class="text-xs text-muted tabular">{{ rawSamples.length }} {{ t("common.samples") }}</span>
      </div>
      <div class="panel-body grid-2">
        <div class="stack-sm">
          <span class="text-xs text-muted">{{ t("overview.rssMemory") }}</span>
          <SparklineChart
            :points="rssTrendPoints"
            :format-value="(v) => formatBytes(v)"
            :empty-label="t('overview.noSessionMetrics')"
          />
        </div>
        <div class="stack-sm">
          <span class="text-xs text-muted">{{ t("overview.cpuUsage") }}</span>
          <SparklineChart
            :points="cpuTrendPoints"
            unit="%"
            color="var(--status-ok)"
            :empty-label="t('overview.noSessionMetrics')"
          />
        </div>
      </div>
    </section>

    <!-- Restart / Crash / Recovery Summary -->
    <section v-if="connection.isLocalIpc" class="panel">
      <div class="panel-header">
        <h3 class="panel-title">{{ t("overview.recentRunsCard") }}</h3>
        <div class="row-wrap text-xs tabular">
          <span class="badge badge-info">{{ t("overview.normalRestarts") }}: {{ runStats.restarts }}</span>
          <span class="badge badge-danger">{{ t("overview.abnormalExits") }}: {{ runStats.abnormal }}</span>
          <span class="badge badge-warn">{{ t("overview.recoveries") }}: {{ runStats.recoveries }}</span>
        </div>
      </div>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>{{ t("common.time") }}</th>
              <th>{{ t("common.type") }}</th>
              <th>{{ t("history.classification") }}</th>
              <th>{{ t("common.exitCode") }}</th>
              <th>{{ t("common.reason") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-if="runHistory.length === 0">
              <td colspan="5" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
            </tr>
            <tr v-for="entry in runHistory.slice(0, 10)" :key="entry.seq">
              <td class="tabular text-xs">{{ formatTimestamp(entry.timestamp, locale) }}</td>
              <td class="text-xs">{{ formatEventTitle(entry.type, t, te) }}</td>
              <td><span class="badge">{{ formatRunClassification(entry.classification, t, te) }}</span></td>
              <td class="mono text-xs">{{ entry.exitCode ?? "—" }}</td>
              <td class="mono text-xs text-secondary">{{ entry.reason ?? "—" }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  </div>
</template>
