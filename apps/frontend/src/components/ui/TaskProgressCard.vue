<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { Task } from "@tsukimi/types";
import { RotateCcw, Square, Wifi, ChevronDown, ChevronUp, Server, Package } from "lucide-vue-next";
import StatusBadge from "./StatusBadge.vue";
import UiTooltip from "./UiTooltip.vue";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatBytes, formatEta, formatSpeed, formatTimestamp } from "@/utils/format";
import { formatErrorSummary, formatTaskKind, resolveTaskContext } from "@/utils/presentation";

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
  openInstance: [instanceId: string];
}>();

const { t, te, locale } = useI18n();
const workspace = useWorkspaceStore();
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

const kindLabel = computed(() => formatTaskKind(props.task.kind, t, te));

const taskCtx = computed(() =>
  resolveTaskContext(
    props.task,
    workspace.unifiedInstances,
    workspace.runtimeCatalog,
    workspace.taskHints[props.task.id],
    t,
    te,
  ),
);

const errorMessage = computed(() =>
  props.task.error
    ? formatErrorSummary(props.task.error.code, props.task.error.message, t, te, props.task.error.detail)
    : null,
);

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
          <span v-if="taskCtx.parsedStage" class="badge badge-info">
            {{ taskCtx.parsedStage.label }}
          </span>
          <span v-if="task.attempt > 1" class="text-xs text-muted tabular">
            {{ t("tasks.attempt", { n: task.attempt }) }}
          </span>
        </div>

        <div class="row-wrap text-xs text-secondary">
          <button
            v-if="taskCtx.instanceId"
            type="button"
            class="task-instance-chip"
            @click="emit('openInstance', taskCtx.instanceId)"
          >
            <Server :size="11" aria-hidden="true" />
            <span>{{ taskCtx.instanceName ?? taskCtx.resourceLabel }}</span>
          </button>
          <span v-else class="badge">
            {{ taskCtx.resourceLabel }}
          </span>

          <span
            v-if="taskCtx.targetLabel && taskCtx.targetLabel !== taskCtx.instanceName"
            class="badge badge-accent"
          >
            <Package :size="11" aria-hidden="true" />
            {{ taskCtx.targetLabel }}
          </span>

          <span class="text-muted tabular">{{ formatTimestamp(task.updatedAt, locale) }}</span>
        </div>
      </div>

      <div class="row">
        <UiTooltip :text="busy ? t('actions.processing') : undefined">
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
        </UiTooltip>
        <UiTooltip :text="busy ? t('actions.processing') : undefined">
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
        </UiTooltip>
      </div>
    </div>

    <!-- Real Progress Bar: determinate ONLY when total is genuinely known -->
    <div v-if="isActive || task.progress.bytes !== undefined" class="stack-sm">
      <div
        class="progress-track"
        role="progressbar"
        :aria-valuenow="determinatePercent ?? undefined"
        aria-valuemin="0"
        aria-valuemax="100"
      >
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
            {{ task.progress.completed }} / {{ task.progress.total }}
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
          <span class="banner-title">{{ errorMessage }}</span>
          <code v-if="task.error.code && errorMessage !== task.error.code" class="text-xs text-muted">{{ task.error.code }}</code>
        </div>
        <div v-if="isNetworkFailure" class="banner-actions">
          <button type="button" class="btn btn-sm" @click="emit('openNetwork')">
            <Wifi :size="13" aria-hidden="true" />
            {{ t("tasks.troubleshootNetwork") }}
          </button>
        </div>
      </div>
    </div>

    <!-- Collapsible developer receipt -->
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
            id: task.id,
            kind: task.kind,
            resource: task.resource,
            errorCode: task.error?.code ?? null,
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

.task-instance-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  min-height: 22px;
  border-radius: var(--radius-xs);
  border: 1px solid var(--border-default);
  background: var(--bg-surface-subtle);
  color: var(--text-primary);
  font-size: 11.5px;
  font-weight: 500;
  transition: border-color var(--duration-fast) var(--ease-standard),
    background var(--duration-fast) var(--ease-standard),
    color var(--duration-fast) var(--ease-standard);
}

.task-instance-chip:hover {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent);
}
</style>
