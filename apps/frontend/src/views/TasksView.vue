<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { Download, Info, RefreshCw } from "lucide-vue-next";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { newIdempotencyKey } from "@/utils/format";

const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const filter = ref<"all" | "active" | "failed" | "done">("all");
const search = ref("");
const busyId = ref<string | null>(null);
const loadingMore = ref(false);
const pageCursor = ref<number>(0);
const hasMore = ref(false);
const error = ref<unknown>(null);

const canCancel = computed(() => connection.hasCapability("tasks.cancel"));
const canRetry = computed(() => connection.hasCapability("tasks.retry"));

const filteredTasks = computed(() => {
  const q = search.value.trim().toLowerCase();
  return workspace.sortedTasks.filter((task) => {
    if (filter.value === "active") {
      if (!["pending", "running", "paused", "cancel_requested"].includes(task.state)) return false;
    } else if (filter.value === "failed") {
      if (!["failed", "cancelled", "interrupted"].includes(task.state)) return false;
    } else if (filter.value === "done") {
      if (task.state !== "succeeded") return false;
    }
    if (!q) return true;
    return (
      task.kind.toLowerCase().includes(q) ||
      task.id.toLowerCase().includes(q) ||
      task.resource.toLowerCase().includes(q)
    );
  });
});

async function refreshPage(after = 0): Promise<void> {
  if (!connection.hasCapability("tasks.read")) return;
  loadingMore.value = true;
  error.value = null;
  try {
    const page = await connection.getClient().tasks({ after, limit: 50 });
    for (const item of page.items) {
      workspace.upsertTask(item);
    }
    pageCursor.value = page.cursor;
    hasMore.value = page.hasMore;
  } catch (err) {
    error.value = err;
  } finally {
    loadingMore.value = false;
  }
}

async function handleCancel(taskId: string): Promise<void> {
  busyId.value = taskId;
  error.value = null;
  try {
    const updated = await connection.getClient().cancelTask(taskId, {}, newIdempotencyKey());
    workspace.upsertTask(updated);
    toast.push("info", t("status.cancel_requested"), `#${taskId.slice(0, 8)}`);
  } catch (err) {
    error.value = err;
  } finally {
    busyId.value = null;
  }
}

async function handleRetry(taskId: string): Promise<void> {
  busyId.value = taskId;
  error.value = null;
  try {
    const accepted = await connection.getClient().retryTask(taskId, {}, newIdempotencyKey());
    toast.push("info", t("actions.retry"), `Task #${accepted.taskId.slice(0, 8)}`);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    error.value = err;
  } finally {
    busyId.value = null;
  }
}

onMounted(() => {
  void refreshPage(0);
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("tasks.title") }}</h1>
        <p class="page-subtitle">{{ t("tasks.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button type="button" class="btn" :disabled="loadingMore" @click="refreshPage(0)">
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
      </div>
    </header>

    <div class="banner banner-info">
      <Info :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("tasks.pauseNotice") }}</span>
      </div>
    </div>

    <ErrorBanner v-if="error" :error="error" @open-network="router.push('/settings')" />

    <div class="row-between" style="flex-wrap: wrap">
      <div class="row-wrap" role="tablist">
        <button
          v-for="tab in ([
            { id: 'all', label: 'tasks.filterAll' },
            { id: 'active', label: 'tasks.filterActive' },
            { id: 'failed', label: 'tasks.filterFailed' },
            { id: 'done', label: 'tasks.filterDone' },
          ] as const)"
          :key="tab.id"
          type="button"
          class="btn btn-sm"
          :class="filter === tab.id ? 'btn-primary' : ''"
          @click="filter = tab.id"
        >
          {{ t(tab.label) }}
        </button>
      </div>
      <input
        v-model="search"
        type="search"
        class="input"
        style="max-width: 280px"
        :placeholder="t('actions.search')"
      />
    </div>

    <div v-if="filteredTasks.length === 0" class="panel">
      <EmptyState
        :icon="Download"
        :title="t('tasks.emptyTitle')"
        :description="t('tasks.emptyDesc')"
      />
    </div>

    <div v-else class="stack">
      <TaskProgressCard
        v-for="task in filteredTasks"
        :key="task.id"
        :task="task"
        :can-cancel="canCancel"
        :can-retry="canRetry"
        :busy="busyId === task.id"
        @cancel="handleCancel"
        @retry="handleRetry"
        @open-network="router.push('/settings')"
      />

      <div v-if="hasMore" class="row" style="justify-content: center">
        <button type="button" class="btn" :disabled="loadingMore" @click="refreshPage(pageCursor)">
          {{ t("actions.loadMore") }}
        </button>
      </div>
    </div>
  </div>
</template>
