<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { X, ArrowRight } from "lucide-vue-next";
import { useDialogFocus } from "@/composables/useDialogFocus";
import { useWorkspaceStore } from "@/stores/workspace";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();
const { t } = useI18n();
const router = useRouter();
const workspace = useWorkspaceStore();
const panel = ref<HTMLElement | null>(null);
useDialogFocus(() => props.open, panel, () => emit("close"));
function openTasks(): void { emit("close"); void router.push("/downloads"); }
</script>
<template>
  <Teleport to="body">
    <Transition name="drawer">
      <div v-if="open" class="tasks-backdrop" @click.self="emit('close')">
        <aside ref="panel" class="drawer-panel tasks-panel" tabindex="-1" role="dialog" aria-modal="true" :aria-label="t('shell.tasks')">
          <header class="row-between"><h2 class="panel-title">{{ t("shell.tasks") }}</h2><button class="btn btn-icon btn-ghost" :aria-label="t('actions.close')" @click="emit('close')"><X :size="18" /></button></header>
          <p class="text-secondary text-sm">{{ t("shell.taskHint") }}</p>
          <div class="tasks-list stack">
            <p v-if="!workspace.activeTasks.length" class="text-muted">{{ t("home.noActiveTasks") }}</p>
            <TaskProgressCard v-for="task in workspace.activeTasks" :key="task.id" :task="task" @open-network="emit('close'); router.push('/settings')" />
          </div>
          <button class="btn" @click="openTasks">{{ t("home.viewAllTasks") }}<ArrowRight :size="16" /></button>
        </aside>
      </div>
    </Transition>
  </Teleport>
</template>
<style scoped>
.tasks-backdrop { position: fixed; inset: 0; z-index: var(--z-drawer); background: var(--bg-overlay); display: flex; justify-content: flex-end; }
.tasks-panel { width: min(440px, 100vw); background: var(--bg-surface); border-left: 1px solid var(--border-default); box-shadow: var(--shadow-lg); padding: 20px; display: flex; flex-direction: column; }
.tasks-list { flex: 1; min-height: 0; overflow-y: auto; padding: 12px 0; }
</style>
