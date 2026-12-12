<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { X, ArrowRight } from "lucide-vue-next";
import { useDialogFocus } from "@/composables/useDialogFocus";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { newIdempotencyKey } from "@/utils/format";
import { formatTaskKind } from "@/utils/presentation";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();
const { t, te } = useI18n();
const router = useRouter();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();
const panel = ref<HTMLElement | null>(null);
const busyId = ref<string | null>(null);

useDialogFocus(() => props.open, panel, () => emit("close"));

const canCancel = computed(() => connection.hasCapability("tasks.cancel"));
const canRetry = computed(() => connection.hasCapability("tasks.retry"));

const recentFinished = computed(() =>
  workspace.sortedTasks
    .filter((task) => !["pending", "running", "paused", "cancel_requested"].includes(task.state))
    .slice(0, 6),
);

function openTasks(): void {
  emit("close");
  void router.push("/downloads");
}

function openInstance(instanceId: string): void {
  emit("close");
  void router.push(`/instances/${instanceId}`);
}

async function handleCancel(taskId: string): Promise<void> {
  busyId.value = taskId;
  try {
    const updated = await connection.getClient().cancelTask(taskId, {}, newIdempotencyKey());
    workspace.upsertTask(updated);
    toast.push("info", t("tasks.cancelRequestedNotice"), formatTaskKind(updated.kind, t, te));
  } catch (err) {
    toast.push("danger", t("errors.taskFailedTitle"), err instanceof Error ? err.message : String(err));
  } finally {
    busyId.value = null;
  }
}

async function handleRetry(taskId: string): Promise<void> {
  busyId.value = taskId;
  try {
    const original = workspace.tasks.find((item) => item.id === taskId);
    const accepted = await connection.getClient().retryTask(taskId, {}, newIdempotencyKey());
    if (original && workspace.taskHints[original.id]) {
      workspace.setTaskHint(accepted.taskId, workspace.taskHints[original.id]!);
    }
    toast.push(
      "info",
      t("tasks.retryQueuedNotice"),
      original ? formatTaskKind(original.kind, t, te) : undefined,
    );
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    toast.push("danger", t("errors.taskFailedTitle"), err instanceof Error ? err.message : String(err));
  } finally {
    busyId.value = null;
  }
}
</script>

<template>
  <Teleport to="body">
    <Transition name="drawer">
      <div v-if="open" class="tasks-backdrop" @click.self="emit('close')">
        <aside
          ref="panel"
          class="drawer-panel tasks-panel"
          tabindex="-1"
          role="dialog"
          aria-modal="true"
          :aria-label="t('shell.tasks')"
        >
          <header class="row-between">
            <h2 class="panel-title">{{ t("shell.tasks") }}</h2>
            <button
              type="button"
              class="btn btn-icon btn-ghost btn-sm"
              :aria-label="t('actions.close')"
              @click="emit('close')"
            >
              <X :size="17" aria-hidden="true" />
            </button>
          </header>
          <p class="text-secondary text-sm" style="margin: 6px 0 0">{{ t("shell.taskHint") }}</p>

          <div class="tasks-list stack">
            <p v-if="!workspace.activeTasks.length" class="text-muted text-sm">
              {{ t("home.noActiveTasks") }}
            </p>
            <TaskProgressCard
              v-for="task in workspace.activeTasks"
              :key="task.id"
              :task="task"
              compact
              :can-cancel="canCancel"
              :can-retry="canRetry"
              :busy="busyId === task.id"
              @cancel="handleCancel"
              @retry="handleRetry"
              @open-network="emit('close'); router.push('/settings')"
              @open-instance="openInstance"
            />

            <template v-if="recentFinished.length > 0">
              <hr class="divider" />
              <div class="text-xs text-muted" style="font-weight: 600">
                {{ t("tasks.recentCompleted") }}
              </div>
              <TaskProgressCard
                v-for="task in recentFinished"
                :key="task.id"
                :task="task"
                compact
                :can-cancel="canCancel"
                :can-retry="canRetry"
                :busy="busyId === task.id"
                @cancel="handleCancel"
                @retry="handleRetry"
                @open-network="emit('close'); router.push('/settings')"
                @open-instance="openInstance"
              />
            </template>
          </div>

          <button type="button" class="btn btn-soft" @click="openTasks">
            {{ t("home.viewAllTasks") }}
            <ArrowRight :size="15" aria-hidden="true" />
          </button>
        </aside>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.tasks-backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-drawer);
  background: var(--bg-overlay);
  backdrop-filter: blur(4px);
  display: flex;
  justify-content: flex-end;
}

.tasks-panel {
  width: min(460px, 100vw);
  background: var(--bg-surface);
  border-left: 1px solid var(--border-default);
  box-shadow: var(--shadow-lg);
  padding: 18px 20px;
  display: flex;
  flex-direction: column;
}

.tasks-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 12px 0;
}
</style>
