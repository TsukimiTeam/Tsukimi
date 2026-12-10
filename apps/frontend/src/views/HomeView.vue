<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  FolderPlus,
  FolderInput,
  Cpu,
  Compass,
  ArrowRight,
  Boxes,
  Info,
  RefreshCw,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatBytes, formatShortId, newIdempotencyKey } from "@/utils/format";

const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();

const runningCount = computed(
  () => workspace.unifiedInstances.filter((i) => i.observedState === "running").length,
);

const canCreateOrImport = computed(
  () =>
    connection.hasCapability("instance.plan") ||
    connection.hasCapability("instances.register"),
);

const canImport = computed(() => connection.hasCapability("instance.import"));

async function cancelTask(taskId: string): Promise<void> {
  try {
    const updated = await connection.getClient().cancelTask(taskId, {}, newIdempotencyKey());
    workspace.upsertTask(updated);
  } catch {
    // Task view shows detailed error if needed
  }
}

onMounted(() => {
  if (!connection.isRemote && (connection.hasCapability("runtime.inventory") || connection.hasCapability("runtime.detect"))) {
    void workspace.loadRuntimesBundle().catch(() => undefined);
  }
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("home.greeting") }}</h1>
        <p class="page-subtitle">{{ t("home.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button
          v-if="canCreateOrImport"
          type="button"
          class="btn btn-primary"
          @click="router.push('/instances/new')"
        >
          <FolderPlus :size="15" aria-hidden="true" />
          {{ t("home.quickNewInstance") }}
        </button>
        <button
          v-if="canImport"
          type="button"
          class="btn"
          @click="router.push('/instances/import')"
        >
          <FolderInput :size="15" aria-hidden="true" />
          {{ t("home.quickImportInstance") }}
        </button>
        <button
          v-if="!connection.isRemote"
          type="button"
          class="btn"
          @click="router.push('/environment')"
        >
          <Cpu :size="15" aria-hidden="true" />
          {{ t("home.quickEnvironment") }}
        </button>
        <button
          v-if="!connection.isRemote && !connection.isReadOnly"
          type="button"
          class="btn btn-ghost"
          @click="router.push('/welcome')"
        >
          <Compass :size="15" aria-hidden="true" />
          {{ t("home.quickWizard") }}
        </button>
      </div>
    </header>

    <!-- Context notices -->
    <ErrorBanner
      v-if="connection.lastError"
      :error="connection.lastError"
      @retry="connection.bootstrapConnection()"
      @resync="connection.resyncNow()"
      @relogin="router.push('/login')"
      @open-network="router.push('/settings')"
    />

    <div v-if="connection.isRemote" class="banner banner-info">
      <Info :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">
          {{ t("home.remoteNotice", { hostId: formatShortId(connection.activeHostId, 12) }) }}
        </span>
      </div>
    </div>

    <div v-else-if="connection.role === 'viewer'" class="banner banner-info">
      <Info :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-text">{{ t("home.viewerNotice") }}</span>
      </div>
    </div>

    <!-- Real KPI Strip -->
    <section class="grid-4" aria-label="Overview Metrics">
      <div class="metric-tile">
        <span class="metric-label">{{ t("home.statInstances") }}</span>
        <span class="metric-value">
          {{ workspace.snapshotLoaded ? workspace.unifiedInstances.length : "—" }}
        </span>
      </div>
      <div class="metric-tile">
        <span class="metric-label">{{ t("home.statRunning") }}</span>
        <span class="metric-value">
          {{ workspace.snapshotLoaded ? runningCount : "—" }}
        </span>
      </div>
      <div class="metric-tile">
        <span class="metric-label">{{ t("home.statTasks") }}</span>
        <span class="metric-value">
          {{ connection.isRemote ? "—" : workspace.snapshotLoaded ? workspace.activeTasks.length : "—" }}
        </span>
      </div>
      <div class="metric-tile">
        <span class="metric-label">{{ t("home.statRuntimes") }}</span>
        <span class="metric-value">
          {{ connection.hasCapability("runtime.inventory") ? workspace.runtimes.length : "—" }}
        </span>
      </div>
    </section>

    <div class="grid-2">
      <!-- Instances Summary -->
      <section class="panel">
        <div class="panel-header">
          <h2 class="panel-title">{{ t("home.recentInstances") }}</h2>
          <button type="button" class="btn btn-sm btn-ghost" @click="router.push('/instances')">
            {{ t("home.viewAllInstances") }}
            <ArrowRight :size="13" aria-hidden="true" />
          </button>
        </div>
        <div class="panel-body">
          <div v-if="!workspace.snapshotLoaded" class="stack-sm">
            <div class="skeleton" style="height: 48px" />
            <div class="skeleton" style="height: 48px" />
          </div>
          <EmptyState
            v-else-if="workspace.unifiedInstances.length === 0"
            :icon="Boxes"
            :title="t('home.noInstancesTitle')"
            :description="t('home.noInstancesDesc')"
          >
            <template v-if="canCreateOrImport" #actions>
              <button type="button" class="btn btn-sm btn-primary" @click="router.push('/instances/new')">
                {{ t("home.quickNewInstance") }}
              </button>
              <button v-if="canImport" type="button" class="btn btn-sm" @click="router.push('/instances/import')">
                {{ t("home.quickImportInstance") }}
              </button>
            </template>
          </EmptyState>
          <div v-else class="stack-sm">
            <button
              v-for="inst in workspace.unifiedInstances.slice(0, 6)"
              :key="inst.id"
              type="button"
              class="instance-mini-row"
              @click="router.push(`/instances/${inst.id}`)"
            >
              <div class="stack-sm" style="gap: 3px; min-width: 0; flex: 1">
                <div class="row-wrap">
                  <span class="truncate" style="font-weight: 600">{{ inst.name }}</span>
                  <span class="badge">{{ inst.framework }}</span>
                </div>
                <span class="text-xs text-muted mono truncate">
                  {{ inst.projectPath || t("instances.hiddenPath") }}
                </span>
              </div>
              <div class="row">
                <StatusBadge :status="inst.observedState" />
                <StatusBadge :status="inst.bridgeConnectivity" />
              </div>
            </button>
          </div>
        </div>
      </section>

      <!-- Active Tasks & Environment -->
      <div class="stack">
        <section v-if="!connection.isRemote" class="panel">
          <div class="panel-header">
            <h2 class="panel-title">{{ t("home.activeTasksTitle") }}</h2>
            <button type="button" class="btn btn-sm btn-ghost" @click="router.push('/downloads')">
              {{ t("home.viewAllTasks") }}
              <ArrowRight :size="13" aria-hidden="true" />
            </button>
          </div>
          <div class="panel-body stack-sm">
            <p v-if="workspace.activeTasks.length === 0" class="text-sm text-muted" style="margin: 0">
              {{ t("home.noActiveTasks") }}
            </p>
            <TaskProgressCard
              v-for="task in workspace.activeTasks.slice(0, 3)"
              :key="task.id"
              :task="task"
              :can-cancel="connection.hasCapability('tasks.cancel')"
              compact
              @cancel="cancelTask"
              @open-network="router.push('/settings')"
            />
          </div>
        </section>

        <section class="panel">
          <div class="panel-header">
            <h2 class="panel-title">{{ t("home.envSummaryTitle") }}</h2>
            <button
              type="button"
              class="btn btn-sm btn-ghost"
              @click="connection.resyncNow()"
            >
              <RefreshCw :size="13" aria-hidden="true" />
              {{ t("actions.refresh") }}
            </button>
          </div>
          <div class="panel-body">
            <div class="kv-grid">
              <span class="kv-key">{{ t("updates.currentVersion") }}</span>
              <span class="kv-val mono">{{ connection.version ?? "—" }}</span>
              <span class="kv-key">{{ t("updates.protocolVersion") }}</span>
              <span class="kv-val mono">v{{ connection.protocolVersion }}</span>
              <template v-if="workspace.platformReport">
                <span class="kv-key">{{ t("welcome.detectPlatform") }}</span>
                <span class="kv-val mono">
                  {{ workspace.platformReport.os }} / {{ workspace.platformReport.arch }} ({{ workspace.platformReport.abi }})
                </span>
                <span class="kv-key">{{ t("welcome.detectSpace") }}</span>
                <span class="kv-val tabular">{{ formatBytes(workspace.platformReport.availableBytes) }}</span>
              </template>
            </div>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>

<style scoped>
.instance-mini-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  width: 100%;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
  text-align: left;
  transition: background var(--duration-fast) var(--ease-standard),
    border-color var(--duration-fast) var(--ease-standard);
}

.instance-mini-row:hover {
  background: var(--bg-surface-hover);
  border-color: var(--border-strong);
}
</style>
