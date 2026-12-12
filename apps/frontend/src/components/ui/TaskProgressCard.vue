<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { Task } from "@tsukimi/types";
import { RotateCcw, Square, Wifi, ChevronDown, ChevronUp } from "lucide-vue-next";
import { ref } from "vue";
import StatusBadge from "./StatusBadge.vue";
import { formatBytes, formatEta, formatShortId, formatSpeed, formatTimestamp } from "@/utils/format";

const NON_RETRYABLE_KINDS = new Set<Task["kind"]>([
  "instance.start",
  "instance.stop",
  "instance.restart",
  "instance.forget",
  "instance.autoStart",
  "instance.configEdit",
  "instance.guobaSave",
  "instance.sqliteRestore",
  "instance.snapshotRestore",
  "instance.scheduledRestart",
  "instance.scheduledSqliteBackup",
]);

const props = withDefaults(
  defineProps<{
    task: Task;
    canCancel?: boolean;
    canRetry?: boolean;
    busy?: boolean;
    compact?: boolean;
  }>(),
  {
    canCancel: false,
    canRetry: false,
    busy: false,
    compact: false,
  },
);

const emit = defineEmits<{
  cancel: [taskId: string];
  retry: [taskId: string];
  openNetwork: [];
}>();

const { t, te, locale } = useI18n();
const showDetails = ref(false);

const isActive = computed(() =>
  props.task.state === "pending" ||
  props.task.state === "running" ||
  props.task.state === "paused" ||
  props.task.state === "cancel_requested",
);

const isTerminalRetryableState = computed(() =>
  props.task.state === "failed" ||
  props.task.state === "cancelled" ||
  props.task.state === "interrupted",
);

const allowRetry = computed(() => {
  if (!props.canRetry || !isTerminalRetryableState.value) return false;
  if (NON_RETRYABLE_KINDS.has(props.task.kind)) return false;
  if (props.task.error && props.task.error.retryable === false) return false;
  return true;
});

const determinatePercent = computed<number | null>(() => {
  const p = props.task.progress;
  if (typeof p.totalBytes === "number" && p.totalBytes > 0 && typeof p.bytes === "number") {
    return Math.max(0, Math.min(100, (p.bytes / p.totalBytes) * 100));
  }
  if (p.totalBytes === null) {
    return null;
  }
  if (p.unit !== "bytes" && p.total > 0) {
    return Math.max(0, Math.min(100, (p.completed / p.total) * 100));
  }
  return null;
});

const remainingBytes = computed<number | null>(() => {
  const p = props.task.progress;
  if (typeof p.totalBytes === "number" && typeof p.bytes === "number" && p.totalBytes >= p.bytes) {
    return p.totalBytes - p.bytes;
  }
  return null;
});

const kindLabel = computed(() => {
  const normalized = `taskKinds.${props.task.kind.replaceAll(".", "_")}`;
  const original = `taskKinds.${props.task.kind}`;
  return te(normalized) ? t(normalized) : te(original) ? t(original) : props.task.kind;
});

const stageLabel = computed(() => {
  const stage = props.task.progress.stage;
  if (!stage) return null;
  const key = `taskStages.${stage}`;
  return te(key) ? t(key) : stage;
});

const isNetworkFailure = computed(() => {
  const code = props.task.error?.code?.toUpperCase() ?? "";
  return (
    code.includes("NETWORK") ||
    code.includes("PROXY") ||
    code.includes("DOWNLOAD") ||
    code.includes("MIRROR") ||
    code.includes("TLS") ||
    code.includes("DNS") ||
    code.includes("TIMEOUT") ||
    code.includes("HTTP")
  );
});

const hasCheckpointResult = computed(
  () => props.task.result !== null && Object.keys(props.task.result).length > 0,
);
</script>

<template>
  <article class="panel task-card">
    <div class="task-card-head">
      <div class="stack-sm" style="min-width: 0; flex: 1">
        <div class="row-wrap">
          <span class="task-kind">{{ kindLabel }}</span>
          <StatusBadge :status="task.state" />
          <span v-if="stageLabel" class="badge">{{ stageLabel }}</span>
          <span class="text-xs text-muted mono">#{{ formatShortId(task.id) }}</span>
          <span v-if="task.attempt > 1" class="text-xs text-muted tabular">
            {{ t("tasks.attempt", { n: task.attempt }) }}
          </span>
        </div>
        <div class="row-wrap text-xs text-muted tabular">
          <span>{{ t("tasks.resource") }}: <code class="mono">{{ task.resource }}</code></span>
          <span>·</span>
          <span>{{ formatTimestamp(task.updatedAt, locale) }}</span>
        </div>
      </div>

      <div class="row">
        <button
          v-if="isActive && canCancel && task.state !== 'cancel_requested'"
          type="button"
          class="btn btn-sm"
          :disabled="busy"
          @click="emit('cancel', task.id)"
        >
          <Square :size="12" aria-hidden="true" />
          {{ t("actions.cancel") }}
        </button>
        <button
          v-if="allowRetry"
          type="button"
          class="btn btn-sm btn-soft"
          :disabled="busy"
          @click="emit('retry', task.id)"
        >
          <RotateCcw :size="12" aria-hidden="true" />
          {{ t("actions.retry") }}
        </button>
      </div>
    </div>

    <!-- Real Progress Bar: determinate ONLY when total is genuinely known -->
    <div v-if="isActive || task.progress.bytes !== undefined" class="stack-sm">
      <div class="progress-track" role="progressbar" :aria-valuenow="determinatePercent ?? undefined" aria-valuemin="0" aria-valuemax="100">
        <div
          v-if="determinatePercent !== null"
          class="progress-fill"
          :style="{ width: `${determinatePercent.toFixed(1)}%` }"
        />
        <div v-else-if="isActive" class="progress-fill-indeterminate" />
      </div>

      <div class="row-between text-xs text-secondary tabular">
        <div class="row-wrap">
          <span v-if="determinatePercent !== null">{{ determinatePercent.toFixed(1) }}%</span>
          <span v-else-if="isActive">{{ t("tasks.indeterminateProgress") }}</span>
          <span v-if="task.progress.bytes !== undefined">
            {{ formatBytes(task.progress.bytes) }}
            <template v-if="task.progress.totalBytes">
              / {{ formatBytes(task.progress.totalBytes) }}
            </template>
          </span>
          <span v-if="remainingBytes !== null">
            ({{ t("tasks.remaining", { size: formatBytes(remainingBytes) }) }})
          </span>
          <span v-if="task.progress.unit !== 'bytes' && task.progress.total > 0">
            {{ task.progress.completed }} / {{ task.progress.total }} {{ task.progress.unit }}
          </span>
        </div>
        <div class="row-wrap">
          <span v-if="task.progress.speedBytesPerSecond">
            {{ formatSpeed(task.progress.speedBytesPerSecond) }}
          </span>
          <span v-if="task.progress.etaSeconds">
            ETA {{ formatEta(task.progress.etaSeconds) }}
          </span>
        </div>
      </div>
    </div>

    <!-- Error & Actionable Recovery -->
    <div v-if="task.error" class="banner banner-danger">
      <div class="banner-body">
        <div class="row-wrap">
          <span class="banner-title">{{ te('errorCodes.' + task.error.code) ? t('errorCodes.' + task.error.code) : task.error.message }}</span>
          <code class="text-xs text-muted">{{ task.error.code }}</code>
        </div>
        <div v-if="isNetworkFailure" class="banner-actions">
          <button type="button" class="btn btn-sm" @click="emit('openNetwork')">
            <Wifi :size="13" aria-hidden="true" />
            {{ t("tasks.troubleshootNetwork") }}
          </button>
        </div>
      </div>
    </div>

    <!-- Committed checkpoint notice -->
    <div v-if="!compact && (hasCheckpointResult || task.error?.diagnostics)" class="stack-sm">
      <button
        type="button"
        class="btn btn-sm btn-ghost"
        style="align-self: flex-start"
        :aria-expanded="showDetails"
        @click="showDetails = !showDetails"
      >
        <ChevronUp v-if="showDetails" :size="13" aria-hidden="true" />
        <ChevronDown v-else :size="13" aria-hidden="true" />
        {{ t("tasks.inspectReceipt") }}
      </button>
      <pre v-if="showDetails" class="code-block text-xs">{{
        JSON.stringify(
          {
            result: task.result,
            diagnostics: task.error?.diagnostics ?? null,
          },
          null,
          2,
        )
      }}</pre>
    </div>
  </article>
</template>

<style scoped>
.task-card {
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.task-card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.task-kind {
  font-weight: 600;
  color: var(--text-primary);
}
</style>
