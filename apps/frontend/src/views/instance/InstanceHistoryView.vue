<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { ResourceRollup, ResourceSample, RunHistoryEntry } from "@tsukimi/types";
import { RefreshCw } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import SparklineChart, { type ChartPoint } from "@/components/ui/SparklineChart.vue";
import { useConnectionStore } from "@/stores/connection";
import { formatBytes, formatDurationMs, formatTimestamp } from "@/utils/format";
import { formatEventTitle, formatRunClassification } from "@/utils/presentation";

const route = useRoute();
const { t, te, locale } = useI18n();
const connection = useConnectionStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const activeTab = ref<"runs" | "raw" | "hourly">("runs");
const runs = ref<RunHistoryEntry[]>([]);
const rawSamples = ref<ResourceSample[]>([]);
const hourlyRollups = ref<ResourceRollup[]>([]);
const runCursor = ref(0);
const runHasMore = ref(false);
const loading = ref(false);
const error = ref<unknown>(null);

const rawRssPoints = computed<ChartPoint[]>(() =>
  rawSamples.value.map((s) => ({ timestamp: s.timestamp, value: s.residentBytes })),
);
const hourlyRssPoints = computed<ChartPoint[]>(() =>
  hourlyRollups.value.map((r) => ({ timestamp: r.startAt, value: r.residentBytesAverage })),
);

async function loadHistory(): Promise<void> {
  loading.value = true;
  error.value = null;
  const client = connection.getClient();
  try {
    if (activeTab.value === "runs" && connection.hasCapability("monitor.runHistory")) {
      const page = await client.instanceRunHistory(instanceId.value, { after: 0, limit: 50 });
      runs.value = page.items;
      runCursor.value = page.cursor;
      runHasMore.value = page.hasMore;
    } else if (activeTab.value === "raw" && connection.hasCapability("monitor.history")) {
      const page = await client.instanceResourceHistory(instanceId.value, {
        after: 0,
        limit: 100,
        resolution: "raw",
      });
      if (page.resolution === "raw") rawSamples.value = page.items;
    } else if (activeTab.value === "hourly" && connection.hasCapability("monitor.history")) {
      const page = await client.instanceResourceHistory(instanceId.value, {
        after: 0,
        limit: 100,
        resolution: "hourly",
      });
      if (page.resolution === "hourly") hourlyRollups.value = page.items;
    }
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function loadMoreRuns(): Promise<void> {
  if (!runHasMore.value) return;
  const page = await connection
    .getClient()
    .instanceRunHistory(instanceId.value, { after: runCursor.value, limit: 50 });
  runs.value = [...runs.value, ...page.items];
  runCursor.value = page.cursor;
  runHasMore.value = page.hasMore;
}

watch([activeTab, instanceId], () => {
  void loadHistory();
});

onMounted(() => {
  void loadHistory();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("history.title") }}</h2>
        <p class="page-subtitle">{{ t("history.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button type="button" class="btn btn-sm" :disabled="loading" @click="loadHistory">
          <RefreshCw :size="13" :class="{ spin: loading }" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div class="tab-bar" role="tablist">
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'runs' }" @click="activeTab = 'runs'">
        {{ t("history.tabRuns") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'raw' }" @click="activeTab = 'raw'">
        {{ t("history.tabRaw") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'hourly' }" @click="activeTab = 'hourly'">
        {{ t("history.tabHourly") }}
      </button>
    </div>

    <section v-if="activeTab === 'runs'">
      <CapabilityGate capability="monitor.runHistory">
        <div class="panel">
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
                <tr v-if="runs.length === 0">
                  <td colspan="5" class="text-muted text-sm">{{ t("status.not_observed") }}</td>
                </tr>
                <tr v-for="item in runs" :key="item.seq">
                  <td class="tabular text-xs">{{ formatTimestamp(item.timestamp, locale) }}</td>
                  <td class="text-xs">{{ formatEventTitle(item.type, t, te) }}</td>
                  <td><span class="badge">{{ formatRunClassification(item.classification, t, te) }}</span></td>
                  <td class="mono text-xs">{{ item.exitCode ?? "—" }}</td>
                  <td class="mono text-xs text-secondary">{{ item.reason ?? "—" }}</td>
                </tr>
              </tbody>
            </table>
          </div>
          <div v-if="runHasMore" class="panel-footer">
            <button type="button" class="btn btn-sm" @click="loadMoreRuns">
              {{ t("actions.loadMore") }}
            </button>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <section v-else-if="activeTab === 'raw'" class="stack">
      <CapabilityGate capability="monitor.history">
        <div class="panel panel-body">
          <SparklineChart :points="rawRssPoints" :format-value="(v) => formatBytes(v)" />
        </div>
        <div class="panel">
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ t("common.time") }}</th>
                  <th>{{ t("common.rss") }}</th>
                  <th>{{ t("common.cpu") }}</th>
                  <th>{{ t("overview.processUptime") }}</th>
                  <th>{{ t("overview.redisMemory") }}</th>
                  <th>Bridge</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="s in rawSamples.slice().reverse()" :key="s.seq">
                  <td class="tabular text-xs">{{ formatTimestamp(s.timestamp, locale) }}</td>
                  <td class="tabular text-xs">{{ formatBytes(s.residentBytes) }}</td>
                  <td class="tabular text-xs">{{ s.cpuCores !== null ? s.cpuCores.toFixed(3) : "—" }}</td>
                  <td class="tabular text-xs">{{ formatDurationMs(s.processUptimeMs) }}</td>
                  <td class="tabular text-xs">{{ formatBytes(s.redisMemoryBytes) }}</td>
                  <td><StatusBadge :status="s.bridgeState" /></td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <section v-else class="stack">
      <CapabilityGate capability="monitor.history">
        <div class="panel panel-body">
          <SparklineChart :points="hourlyRssPoints" :format-value="(v) => formatBytes(v)" />
        </div>
        <div class="panel">
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ t("common.hourUtc") }}</th>
                  <th>{{ t("history.samples") }}</th>
                  <th>{{ t("common.rss") }} (Avg)</th>
                  <th>{{ t("common.rss") }} (Max)</th>
                  <th>{{ t("common.cpu") }} (Avg)</th>
                  <th>{{ t("common.cpu") }} (Max)</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="r in hourlyRollups.slice().reverse()" :key="r.seq">
                  <td class="tabular text-xs">{{ formatTimestamp(r.startAt, locale) }}</td>
                  <td class="tabular text-xs">{{ r.completeSamples }} / {{ r.samples }}</td>
                  <td class="tabular text-xs">{{ formatBytes(r.residentBytesAverage) }}</td>
                  <td class="tabular text-xs">{{ formatBytes(r.residentBytesMax) }}</td>
                  <td class="tabular text-xs">{{ r.cpuCoresAverage !== null ? r.cpuCoresAverage.toFixed(3) : "—" }}</td>
                  <td class="tabular text-xs">{{ r.cpuCoresMax !== null ? r.cpuCoresMax.toFixed(3) : "—" }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </CapabilityGate>
    </section>
  </div>
</template>
