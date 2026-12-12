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
import { formatTaskKind, resolveTaskContext } from "@/utils/presentation";

const router = useRouter();
const { t, te } = useI18n();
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

const counts = computed(() => {
  const all = workspace.sortedTasks.length;
  let active = 0;
  let failed = 0;
  let done = 0;
  for (const task of workspace.sortedTasks) {
    if (["pending", "running", "paused", "cancel_requested"].includes(task.state)) active += 1;
    else if (["failed", "cancelled", "interrupted"].includes(task.state)) failed += 1;
    else if (task.state === "succeeded") done += 1;
  }
  return { all, active, failed, done };
});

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
    const kindText = formatTaskKind(task.kind, t, te).toLowerCase();
    const ctx = resolveTaskContext(
      task,
      workspace.unifiedInstances,
      workspace.runtimeCatalog,
      workspace.taskHints[task.id],
      t,
      te,
    );
    return (
      kindText.includes(q) ||
      task.kind.toLowerCase().includes(q) ||
      ctx.resourceLabel.toLowerCase().includes(q) ||
      (ctx.instanceName?.toLowerCase().includes(q) ?? false) ||
      (ctx.targetLabel?.toLowerCase().includes(q) ?? false) ||
      (ctx.parsedStage?.label.toLowerCase().includes(q) ?? false) ||
      task.id.toLowerCase().includes(q)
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
    toast.push("info", t("tasks.cancelRequestedNotice"), formatTaskKind(updated.kind, t, te));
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
    error.value = err;
  } finally {
    busyId.value = null;
  }
}

onMounted(() => {
  void refreshPage(0);
  if (workspace.runtimeCatalog.length === 0 && connection.hasCapability("runtime.inventory")) {
    void workspace.loadRuntimesBundle().catch(() => {});
  }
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
          <RefreshCw :size="14" :class="{ spin: loadingMore }" aria-hidden="true" />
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
      <div class="pill-tabs" role="tablist">
        <button
          v-for="tab in ([
            { id: 'all', label: 'tasks.filterAll', count: counts.all },
            { id: 'active', label: 'tasks.filterActive', count: counts.active },
            { id: 'failed', label: 'tasks.filterFailed', count: counts.failed },
            { id: 'done', label: 'tasks.filterDone', count: counts.done },
          ] as const)"
          :key="tab.id"
          type="button"
          class="pill-tab"
          :class="{ active: filter === tab.id }"
          @click="filter = tab.id"
        >
          <span>{{ t(tab.label) }}</span>
          <span class="pill-tab-count">{{ tab.count }}</span>
        </button>
      </div>
      <input
        v-model="search"
        type="search"
        class="input"
        style="max-width: 300px"
        :placeholder="t('tasks.searchPlaceholder')"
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
        @open-instance="(id) => router.push(`/instances/${id}`)"
      />

      <div v-if="hasMore" class="row" style="justify-content: center">
        <button type="button" class="btn" :disabled="loadingMore" @click="refreshPage(pageCursor)">
          {{ t("actions.loadMore") }}
        </button>
      </div>
    </div>
  </div>
</template>
