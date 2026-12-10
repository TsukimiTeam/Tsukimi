import { defineStore } from "pinia";
import { ref } from "vue";

export type NoticeTone = "ok" | "warn" | "danger" | "info";

export interface ToastNotice {
  id: string;
  tone: NoticeTone;
  title: string;
  message?: string;
}

export interface ActivityNotice {
  id: string;
  timestamp: number;
  tone: NoticeTone;
  title: string;
  detail?: string;
  instanceId?: string | null;
  taskId?: string | null;
  read: boolean;
}

export const useToastStore = defineStore("toast", () => {
  const toasts = ref<ToastNotice[]>([]);
  const notifications = ref<ActivityNotice[]>([]);

  function push(tone: NoticeTone, title: string, message?: string, durationMs = 4500): string {
    const id = crypto.randomUUID();
    const item: ToastNotice = message !== undefined ? { id, tone, title, message } : { id, tone, title };
    toasts.value = [...toasts.value.slice(-4), item];
    if (durationMs > 0) {
      setTimeout(() => dismiss(id), durationMs);
    }
    return id;
  }

  function dismiss(id: string): void {
    toasts.value = toasts.value.filter((item) => item.id !== id);
  }

  function recordActivity(entry: Omit<ActivityNotice, "id" | "read">): void {
    notifications.value = [
      { ...entry, id: crypto.randomUUID(), read: false },
      ...notifications.value.slice(0, 99),
    ];
  }

  function markAllRead(): void {
    notifications.value = notifications.value.map((n) => ({ ...n, read: true }));
  }

  function clearActivities(): void {
    notifications.value = [];
  }

  return {
    toasts,
    notifications,
    push,
    dismiss,
    recordActivity,
    markAllRead,
    clearActivities,
  };
});
