<script setup lang="ts">
import { useDialogFocus } from "@/composables/useDialogFocus";
import { ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { X, Trash2, Server, ListChecks } from "lucide-vue-next";
import { useToastStore, type ActivityNotice } from "@/stores/toast";
import { useWorkspaceStore } from "@/stores/workspace";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import { formatTimestamp } from "@/utils/format";
import { formatErrorSummary, formatEventTitle, formatTaskKind, resolveTaskContext } from "@/utils/presentation";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

const panel = ref<HTMLElement | null>(null);
useDialogFocus(() => props.open, panel, () => emit("close"));

const router = useRouter();
const { t, te, locale } = useI18n();
const toast = useToastStore();
const workspace = useWorkspaceStore();

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      toast.markAllRead();
    }
  },
);

function displayTitle(item: ActivityNotice): string {
  return formatEventTitle(item.title, t, te);
}

function displayMeta(item: ActivityNotice): {
  instanceId?: string;
  instanceName?: string;
  taskLabel?: string;
  detailText?: string;
} {
  const matchedTask = item.taskId ? workspace.tasks.find((tk) => tk.id === item.taskId) : undefined;
  const ctx = matchedTask
    ? resolveTaskContext(
        matchedTask,
        workspace.unifiedInstances,
        workspace.runtimeCatalog,
        workspace.taskHints[matchedTask.id],
        t,
        te,
      )
    : undefined;
  const instId = item.instanceId ?? ctx?.instanceId;
  const instName =
    (instId ? workspace.unifiedInstances.find((i) => i.id === instId)?.name : undefined) ??
    ctx?.instanceName;
  const taskLabel = matchedTask ? formatTaskKind(matchedTask.kind, t, te) : undefined;

  let detailText = item.detail;
  if (!detailText && matchedTask?.error) {
    detailText = formatErrorSummary(matchedTask.error.code, matchedTask.error.message, t, te);
  } else if (
    matchedTask?.error &&
    detailText &&
    !detailText.includes(matchedTask.error.message) &&
    !detailText.includes(formatErrorSummary(matchedTask.error.code, matchedTask.error.message, t, te))
  ) {
    detailText = `${detailText} · ${formatErrorSummary(matchedTask.error.code, matchedTask.error.message, t, te)}`;
  }

  return {
    ...(instId ? { instanceId: instId } : {}),
    ...(instName ? { instanceName: instName } : {}),
    ...(taskLabel ? { taskLabel } : {}),
    ...(detailText ? { detailText } : {}),
  };
}

function goInstance(instanceId: string): void {
  emit("close");
  void router.push(`/instances/${instanceId}`);
}

function goTasks(): void {
  emit("close");
  void router.push("/downloads");
}
</script>

<template>
  <Teleport to="body">
    <Transition name="drawer">
      <div v-if="open" class="drawer-backdrop" role="presentation" @click.self="emit('close')">
        <aside
          ref="panel"
          tabindex="-1"
          class="drawer-panel"
          role="dialog"
          aria-modal="true"
          :aria-label="t('notifications.title')"
        >
          <div class="drawer-header">
            <h2 class="modal-title">{{ t("notifications.title") }}</h2>
            <div class="row">
              <button
                v-if="toast.notifications.length > 0"
                type="button"
                class="btn btn-sm btn-ghost"
                @click="toast.clearActivities()"
              >
                <Trash2 :size="13" aria-hidden="true" />
                {{ t("notifications.clearAll") }}
              </button>
              <button
                type="button"
                class="btn btn-icon btn-ghost btn-sm"
                :aria-label="t('actions.close')"
                @click="emit('close')"
              >
                <X :size="16" aria-hidden="true" />
              </button>
            </div>
          </div>

          <div class="drawer-body">
            <div v-if="toast.notifications.length === 0" class="empty-state">
              <p class="text-sm text-muted">{{ t("notifications.empty") }}</p>
            </div>
            <div
              v-for="item in toast.notifications"
              :key="item.id"
              class="notif-row"
            >
              <div class="row-between">
                <StatusBadge :tone="item.tone" :label="displayTitle(item)" />
                <span class="text-xs text-muted tabular">{{ formatTimestamp(item.timestamp, locale) }}</span>
              </div>
              <p v-if="displayMeta(item).detailText" class="notif-detail">
                {{ displayMeta(item).detailText }}
              </p>
              <div v-if="displayMeta(item).instanceId || item.taskId" class="row-wrap">
                <button
                  v-if="displayMeta(item).instanceId"
                  type="button"
                  class="btn btn-sm btn-ghost notif-link"
                  @click="goInstance(displayMeta(item).instanceId!)"
                >
                  <Server :size="12" aria-hidden="true" />
                  {{ displayMeta(item).instanceName ?? t("common.openInstance") }}
                </button>
                <button
                  v-if="item.taskId"
                  type="button"
                  class="btn btn-sm btn-ghost notif-link"
                  @click="goTasks"
                >
                  <ListChecks :size="12" aria-hidden="true" />
                  {{ displayMeta(item).taskLabel ?? t("common.viewTasks") }}
                </button>
              </div>
            </div>
          </div>
        </aside>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.drawer-backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-drawer);
  background: var(--bg-overlay);
  backdrop-filter: blur(4px);
  display: flex;
  justify-content: flex-end;
}

.drawer-panel {
  width: min(420px, 100vw);
  height: 100%;
  background: var(--bg-surface);
  border-left: 1px solid var(--border-default);
  display: flex;
  flex-direction: column;
  box-shadow: var(--shadow-lg);
}

.drawer-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.drawer-body {
  flex: 1;
  overflow-y: auto;
  padding: 12px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.notif-row {
  padding: 11px 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.notif-detail {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.45;
  word-break: break-word;
}

.notif-link {
  min-height: 24px;
  padding: 0 7px;
  font-size: 11.5px;
}
</style>
