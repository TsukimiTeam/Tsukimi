<script setup lang="ts">
import { useDialogFocus } from "@/composables/useDialogFocus";
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { X, Trash2 } from "lucide-vue-next";
import { useToastStore } from "@/stores/toast";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import { formatShortId, formatTimestamp } from "@/utils/format";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

const panel = ref<HTMLElement | null>(null);
useDialogFocus(() => props.open, panel, () => emit("close"));

const { t, locale } = useI18n();
const toast = useToastStore();

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      toast.markAllRead();
    }
  },
);
</script>

<template>
  <Teleport to="body">
    <Transition name="drawer">
      <div v-if="open" class="drawer-backdrop" role="presentation" @click.self="emit('close')">
        <aside ref="panel" tabindex="-1" class="drawer-panel" role="dialog" aria-modal="true" :aria-label="t('notifications.title')">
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
                <StatusBadge :tone="item.tone" :label="item.title" />
                <span class="text-xs text-muted tabular">{{ formatTimestamp(item.timestamp, locale) }}</span>
              </div>
              <div v-if="item.instanceId || item.taskId" class="row-wrap text-xs text-muted mono">
                <span v-if="item.instanceId">instance:{{ formatShortId(item.instanceId) }}</span>
                <span v-if="item.taskId">task:{{ formatShortId(item.taskId) }}</span>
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
  display: flex;
  justify-content: flex-end;
}

.drawer-panel {
  width: min(400px, 100vw);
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
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
</style>
