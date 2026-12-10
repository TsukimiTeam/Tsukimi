<script setup lang="ts">
import { computed, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  ArrowLeft,
  Play,
  Square,
  RotateCw,
  Activity,
  Terminal,
  Users,
  Link2,
  Puzzle,
  Package,
  SlidersHorizontal,
  Database,
  FolderOpen,
  GitBranch,
  History,
  Archive,
  CalendarClock,
  Stethoscope,
  Settings,
} from "lucide-vue-next";
import RouteViewport from "./RouteViewport.vue";
import { useOperationScope } from "@/composables/useOperationScope";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import { useWorkspaceStore } from "@/stores/workspace";
import { useConnectionStore } from "@/stores/connection";
import { useToastStore } from "@/stores/toast";
import { newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const workspace = useWorkspaceStore();
const connection = useConnectionStore();
const toast = useToastStore();
const operation = useOperationScope();

const instanceId = computed(() => String(route.params.id ?? ""));
const summary = computed(() =>
  workspace.unifiedInstances.find((item) => item.id === instanceId.value) ?? null,
);

const canLifecycle = computed(() => connection.hasCapability("instance.lifecycle"));
const actionError = ref<unknown>(null);
const actionBusy = ref(false);
const pendingAction = ref<"start" | "stop" | "restart" | null>(null);

const canStart = computed(() => {
  if (!canLifecycle.value || !summary.value) return false;
  const s = summary.value.observedState;
  return s === "stopped" || s === "failed" || s === "unknown";
});

const canStop = computed(() => {
  if (!canLifecycle.value || !summary.value) return false;
  const s = summary.value.observedState;
  return s === "running" || s === "starting" || s === "backoff";
});

const canRestart = computed(() => {
  if (!canLifecycle.value || !summary.value) return false;
  return summary.value.observedState === "running";
});

const tabs = computed(() => {
  const base = `/instances/${instanceId.value}`;
  const list = [
    { to: base, label: t("instanceTabs.overview"), icon: Activity, remoteAllowed: true },
    { to: `${base}/terminal`, label: t("instanceTabs.terminal"), icon: Terminal, remoteAllowed: false },
    { to: `${base}/accounts`, label: t("instanceTabs.accounts"), icon: Users, remoteAllowed: false },
    { to: `${base}/adapters`, label: t("instanceTabs.adapters"), icon: Link2, remoteAllowed: false },
    { to: `${base}/plugins`, label: t("instanceTabs.plugins"), icon: Puzzle, remoteAllowed: false },
    { to: `${base}/dependencies`, label: t("instanceTabs.dependencies"), icon: Package, remoteAllowed: false },
    { to: `${base}/config`, label: t("instanceTabs.config"), icon: SlidersHorizontal, remoteAllowed: false },
    { to: `${base}/database`, label: t("instanceTabs.database"), icon: Database, remoteAllowed: false },
    {
      to: `${base}/files`,
      label: t("instanceTabs.files"),
      icon: FolderOpen,
      remoteAllowed: connection.kind === "web-remote-https" && connection.hasCapability("remote.files"),
    },
    { to: `${base}/versions`, label: t("instanceTabs.versions"), icon: GitBranch, remoteAllowed: false },
    { to: `${base}/history`, label: t("instanceTabs.history"), icon: History, remoteAllowed: false },
    { to: `${base}/backups`, label: t("instanceTabs.backups"), icon: Archive, remoteAllowed: false },
    { to: `${base}/schedules`, label: t("instanceTabs.schedules"), icon: CalendarClock, remoteAllowed: false },
    { to: `${base}/diagnostics`, label: t("instanceTabs.diagnostics"), icon: Stethoscope, remoteAllowed: false },
    { to: `${base}/settings`, label: t("instanceTabs.settings"), icon: Settings, remoteAllowed: false },
  ];
  return connection.isRemote ? list.filter((item) => item.remoteAllowed) : list;
});

const primaryTabs = computed(() => tabs.value.filter(tab => ["", "terminal", "accounts", "plugins", "config"].some(
  suffix => tab.to === `/instances/${instanceId.value}${suffix ? `/${suffix}` : ""}`,
)));
const moreTabs = computed(() => tabs.value.filter(tab => !primaryTabs.value.includes(tab)));

async function runLifecycleAction(): Promise<void> {
  const action = pendingAction.value;
  if (actionBusy.value || !action || !summary.value) return;
  actionBusy.value = true;
  actionError.value = null;
  try {
    const client = connection.getClient();
    const key = newIdempotencyKey();
    const accepted =
      action === "start"
        ? await client.startInstance(summary.value.id, { confirmed: true }, key)
        : action === "stop"
          ? await client.stopInstance(summary.value.id, { confirmed: true }, key)
          : await client.restartInstance(summary.value.id, { confirmed: true }, key);
    operation.assertCurrent();
    pendingAction.value = null;
    toast.push("info", t(`taskKinds.instance.${action}`), `Task #${accepted.taskId.slice(0, 8)}`);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    actionError.value = err;
  } finally {
    actionBusy.value = false;
  }
}
</script>

<template>
  <div class="instance-workspace">
    <div class="instance-top-bar">
      <div class="instance-header-inner">
        <div class="row-between" style="flex-wrap: wrap">
          <div class="row" style="min-width: 0; gap: 10px">
            <button
              type="button"
              class="btn btn-icon btn-ghost btn-sm"
              :aria-label="t('actions.back')"
              @click="router.push('/instances')"
            >
              <ArrowLeft :size="16" aria-hidden="true" />
            </button>
            <div class="stack-sm" style="gap: 2px; min-width: 0">
              <div class="row-wrap">
                <h1 class="instance-name truncate">
                  {{ summary?.name ?? instanceId.slice(0, 8) }}
                </h1>
                <span v-if="summary" class="badge badge-accent">{{ summary.framework }}</span>
              </div>
              <div v-if="summary" class="row-wrap text-xs text-muted">
                <span>{{ t("instances.desiredState") }}:</span>
                <StatusBadge :status="summary.desiredState" />
                <span>{{ t("instances.observedState") }}:</span>
                <StatusBadge :status="summary.observedState" />
                <span>{{ t("instances.bridgeState") }}:</span>
                <StatusBadge :status="summary.bridgeConnectivity" />
              </div>
            </div>
          </div>

          <div v-if="canLifecycle && summary" class="row-wrap">
            <button
              type="button"
              class="btn btn-sm btn-primary"
              :disabled="!canStart || actionBusy"
              @click="pendingAction = 'start'"
            >
              <Play :size="13" aria-hidden="true" />
              {{ t("actions.start") }}
            </button>
            <button
              type="button"
              class="btn btn-sm"
              :disabled="!canRestart || actionBusy"
              @click="pendingAction = 'restart'"
            >
              <RotateCw :size="13" aria-hidden="true" />
              {{ t("actions.restart") }}
            </button>
            <button
              type="button"
              class="btn btn-sm btn-danger"
              :disabled="!canStop || actionBusy"
              @click="pendingAction = 'stop'"
            >
              <Square :size="13" aria-hidden="true" />
              {{ t("actions.stop") }}
            </button>
          </div>
        </div>

        <ErrorBanner
          v-if="actionError"
          :error="actionError"
          style="margin-top: 10px"
          @open-network="router.push('/settings')"
        />

        <nav class="tab-bar instance-tabs" :aria-label="t('shell.instanceSections')">
          <RouterLink
            v-for="tab in primaryTabs"
            :key="tab.to"
            :to="tab.to"
            class="tab-item"
            :class="{ active: route.path === tab.to }"
            :aria-current="route.path === tab.to ? 'page' : undefined"
          >
            <component :is="tab.icon" :size="14" aria-hidden="true" />
            <span>{{ tab.label }}</span>
          </RouterLink>
          <label v-if="moreTabs.length" class="row instance-more">
            <span class="sr-only">{{ t("shell.more") }}</span>
            <select class="select" :value="moreTabs.some(tab => tab.to === route.path) ? route.path : ''" @change="router.push(($event.target as HTMLSelectElement).value)">
              <option disabled value="">{{ t("shell.more") }}</option>
              <option v-for="tab in moreTabs" :key="tab.to" :value="tab.to">{{ tab.label }}</option>
            </select>
          </label>
        </nav>
      </div>
    </div>

    <div v-if="workspace.snapshotLoaded && !summary" class="page-shell">
      <EmptyState
        :title="t('errorCodes.NOT_FOUND') || 'Instance not found'"
        :description="instanceId"
      >
        <template #actions>
          <button type="button" class="btn btn-primary" @click="router.push('/instances')">
            {{ t("nav.instances") }}
          </button>
        </template>
      </EmptyState>
    </div>

    <RouteViewport v-else :depth="1" />

    <ConfirmModal
      :open="pendingAction !== null"
      :title="pendingAction ? t(`taskKinds.instance.${pendingAction}`) : ''"
      :scope="summary ? `${summary.name} (${summary.id.slice(0, 8)})` : instanceId"
      :impact="
        pendingAction === 'stop'
          ? t('overview.bridgeOfflineHint')
          : pendingAction === 'start'
            ? t('overview.startBlockNotice')
            : undefined
      "
      :danger="pendingAction === 'stop'"
      :loading="actionBusy"
      @close="pendingAction = null"
      @confirm="runLifecycleAction"
    />
  </div>
</template>

<style scoped>
.instance-workspace {
  display: flex;
  flex-direction: column;
  min-height: 100%;
}

.instance-top-bar {
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-subtle);
  position: sticky;
  top: 0;
  z-index: var(--z-sticky);
}

.instance-header-inner {
  max-width: var(--content-max-width);
  margin: 0 auto;
  padding: 14px var(--space-6) 0;
}

.instance-name {
  margin: 0;
  font-size: 17px;
  font-weight: 650;
  color: var(--text-primary);
}

.instance-more { margin-left: auto; padding: 4px 0; }
.instance-more .select { min-width: 130px; }

.instance-tabs {
  margin-top: 10px;
  border-bottom: none;
  flex-wrap: wrap;
  row-gap: 2px;
}

@media (max-width: 720px) {
  .instance-header-inner {
    padding: 12px var(--space-4) 0;
  }

  .instance-more { margin-left: auto; padding: 4px 0; }
.instance-more .select { min-width: 130px; }

.instance-tabs {
    flex-wrap: nowrap;
  }
}
</style>
