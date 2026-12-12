<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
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
  Store,
  Play,
  Square,
  RotateCw,
  Activity,
  ListChecks,
  CheckCircle2,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore, type UnifiedInstanceSummary } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatBytes, formatShortId, newIdempotencyKey } from "@/utils/format";

const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const busyInstanceId = ref<string | null>(null);
const actionError = ref<unknown>(null);

const runningCount = computed(
  () => workspace.unifiedInstances.filter((i) => i.observedState === "running").length,
);

const healthyRuntimeCount = computed(
  () => workspace.runtimes.filter((r) => r.health?.healthy === true).length,
);

const canCreateOrImport = computed(
  () =>
    connection.hasCapability("instance.plan") ||
    connection.hasCapability("instances.register"),
);
const canImport = computed(() => connection.hasCapability("instance.import"));
const canLifecycle = computed(() => connection.hasCapability("instance.lifecycle"));

async function quickLifecycle(
  inst: UnifiedInstanceSummary,
  action: "start" | "stop" | "restart",
): Promise<void> {
  if (!canLifecycle.value || busyInstanceId.value) return;
  busyInstanceId.value = inst.id;
  actionError.value = null;
  try {
    const client = connection.getClient();
    const key = newIdempotencyKey();
    const accepted =
      action === "start"
        ? await client.startInstance(inst.id, { confirmed: true }, key)
        : action === "stop"
          ? await client.stopInstance(inst.id, { confirmed: true }, key)
          : await client.restartInstance(inst.id, { confirmed: true }, key);
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: inst.id,
      instanceName: inst.name,
    });
    toast.push("info", t(`taskKinds.instance_${action}`), inst.name);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    actionError.value = err;
  } finally {
    busyInstanceId.value = null;
  }
}

async function cancelTask(taskId: string): Promise<void> {
  try {
    const updated = await connection.getClient().cancelTask(taskId, {}, newIdempotencyKey());
    workspace.upsertTask(updated);
  } catch {
    // Task center shows details if needed
  }
}

onMounted(() => {
  if (
    !connection.isRemote &&
    (connection.hasCapability("runtime.inventory") || connection.hasCapability("runtime.detect"))
  ) {
    void workspace.loadRuntimesBundle().catch(() => undefined);
  }
});
</script>

<template>
  <div class="page-shell">
    <!-- Hero Header -->
    <header class="home-hero panel">
      <div class="page-header-main">
        <h1 class="page-title home-title">{{ t("home.greeting") }}</h1>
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
          @click="router.push('/market')"
        >
          <Store :size="15" aria-hidden="true" />
          {{ t("home.quickMarket") }}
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
      v-if="connection.lastError || actionError"
      :error="actionError ?? connection.lastError"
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
      <button type="button" class="metric-tile home-kpi" @click="router.push('/instances')">
        <span class="metric-label">
          <span>{{ t("home.statInstances") }}</span>
          <Boxes :size="15" class="text-muted" aria-hidden="true" />
        </span>
        <span class="metric-value">
          {{ workspace.snapshotLoaded ? workspace.unifiedInstances.length : "—" }}
        </span>
      </button>

      <button type="button" class="metric-tile home-kpi" @click="router.push('/instances')">
        <span class="metric-label">
          <span>{{ t("home.statRunning") }}</span>
          <Activity :size="15" :class="runningCount > 0 ? 'text-ok' : 'text-muted'" aria-hidden="true" />
        </span>
        <span class="metric-value" :class="runningCount > 0 ? 'text-ok' : ''">
          {{ workspace.snapshotLoaded ? runningCount : "—" }}
        </span>
      </button>

      <button type="button" class="metric-tile home-kpi" @click="router.push('/downloads')">
        <span class="metric-label">
          <span>{{ t("home.statTasks") }}</span>
          <ListChecks :size="15" class="text-muted" aria-hidden="true" />
        </span>
        <span class="metric-value">
          {{ connection.isRemote ? "—" : workspace.snapshotLoaded ? workspace.activeTasks.length : "—" }}
        </span>
      </button>

      <button type="button" class="metric-tile home-kpi" @click="router.push('/environment')">
        <span class="metric-label">
          <span>{{ t("home.statRuntimes") }}</span>
          <CheckCircle2 :size="15" class="text-muted" aria-hidden="true" />
        </span>
        <span class="metric-value">
          {{ connection.hasCapability("runtime.inventory") ? healthyRuntimeCount : "—" }}
        </span>
      </button>
    </section>

    <div class="grid-2">
      <!-- Instances Summary with inline quick controls -->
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
            <div class="skeleton" style="height: 60px" />
            <div class="skeleton" style="height: 60px" />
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
            <div
              v-for="inst in workspace.unifiedInstances.slice(0, 6)"
              :key="inst.id"
              class="instance-home-card"
            >
              <div class="instance-home-main" @click="router.push(`/instances/${inst.id}`)">
                <div class="row-wrap">
                  <span class="truncate" style="font-weight: 600">{{ inst.name }}</span>
                  <span class="badge badge-accent">{{ inst.framework }}</span>
                </div>
                <span class="text-xs text-muted mono truncate">
                  {{ inst.projectPath || t("instances.hiddenPath") }}
                </span>
                <div class="row-wrap text-xs text-muted" style="margin-top: 2px">
                  <span class="row" style="gap: 4px">
                    <span>{{ t("instances.observedState") }}:</span>
                    <StatusBadge :status="inst.observedState" />
                  </span>
                  <span class="row" style="gap: 4px">
                    <span>Bridge:</span>
                    <StatusBadge :status="inst.bridgeConnectivity" />
                  </span>
                </div>
              </div>

              <div v-if="canLifecycle" class="row" style="flex-shrink: 0">
                <UiTooltip
                  v-if="['stopped', 'failed', 'unknown'].includes(inst.observedState)"
                  :text="t('actions.start')"
                >
                  <button
                    type="button"
                    class="btn btn-sm btn-soft btn-icon"
                    :disabled="busyInstanceId !== null"
                    :aria-label="`${t('actions.start')} ${inst.name}`"
                    @click.stop="quickLifecycle(inst, 'start')"
                  >
                    <Play :size="13" aria-hidden="true" />
                  </button>
                </UiTooltip>
                <UiTooltip
                  v-if="inst.observedState === 'running'"
                  :text="t('actions.restart')"
                >
                  <button
                    type="button"
                    class="btn btn-sm btn-icon"
                    :disabled="busyInstanceId !== null"
                    :aria-label="`${t('actions.restart')} ${inst.name}`"
                    @click.stop="quickLifecycle(inst, 'restart')"
                  >
                    <RotateCw :size="13" aria-hidden="true" />
                  </button>
                </UiTooltip>
                <UiTooltip
                  v-if="['running', 'starting', 'backoff'].includes(inst.observedState)"
                  :text="t('actions.stop')"
                >
                  <button
                    type="button"
                    class="btn btn-sm btn-danger btn-icon"
                    :disabled="busyInstanceId !== null"
                    :aria-label="`${t('actions.stop')} ${inst.name}`"
                    @click.stop="quickLifecycle(inst, 'stop')"
                  >
                    <Square :size="12" aria-hidden="true" />
                  </button>
                </UiTooltip>
              </div>
            </div>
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
              @open-instance="(id) => router.push(`/instances/${id}`)"
            />
          </div>
        </section>

        <section class="panel">
          <div class="panel-header">
            <h2 class="panel-title">{{ t("home.envSummaryTitle") }}</h2>
            <div class="row">
              <button
                v-if="!connection.isRemote"
                type="button"
                class="btn btn-sm btn-ghost"
                @click="router.push('/environment')"
              >
                {{ t("home.quickEnvironment") }}
                <ArrowRight :size="13" aria-hidden="true" />
              </button>
              <button
                type="button"
                class="btn btn-sm btn-ghost btn-icon"
                :aria-label="t('actions.refresh')"
                @click="connection.resyncNow()"
              >
                <RefreshCw :size="13" aria-hidden="true" />
              </button>
            </div>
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
.home-hero {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
  flex-wrap: wrap;
  padding: 20px 22px;
  background: linear-gradient(135deg, var(--bg-surface) 0%, var(--bg-surface-subtle) 100%);
}

.home-title {
  font-size: 22px;
}

.home-kpi {
  text-align: left;
  width: 100%;
  cursor: pointer;
}

.home-kpi:hover {
  transform: translateY(-2px);
}

.instance-home-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 11px 13px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
  transition: background var(--duration-fast) var(--ease-standard),
    border-color var(--duration-fast) var(--ease-standard),
    transform var(--duration-fast) var(--ease-spring);
}

.instance-home-card:hover {
  background: var(--bg-surface-hover);
  border-color: var(--border-strong);
}

.instance-home-main {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
  flex: 1;
  cursor: pointer;
}
</style>
