<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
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
  ChevronDown,
  MoreHorizontal,
} from "lucide-vue-next";
import RouteViewport from "./RouteViewport.vue";
import { useOperationScope } from "@/composables/useOperationScope";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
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

// Custom animated "More" tabs popover (replaces ugly native <select>)
const moreOpen = ref(false);
const moreTriggerRef = ref<HTMLButtonElement | null>(null);
const moreMenuRef = ref<HTMLElement | null>(null);
const moreMenuStyle = ref<Record<string, string>>({});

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

const primaryTabs = computed(() =>
  tabs.value.filter((tab) =>
    ["", "terminal", "accounts", "adapters", "plugins", "config"].some(
      (suffix) => tab.to === `/instances/${instanceId.value}${suffix ? `/${suffix}` : ""}`,
    ),
  ),
);
const moreTabs = computed(() => tabs.value.filter((tab) => !primaryTabs.value.includes(tab)));
const activeMoreTab = computed(() => moreTabs.value.find((tab) => tab.to === route.path) ?? null);

function updateMorePosition(): void {
  const btn = moreTriggerRef.value;
  if (!btn) return;
  const rect = btn.getBoundingClientRect();
  const vw = window.innerWidth || 1280;
  const menuW = 210;
  const left = Math.max(8, Math.min(vw - menuW - 8, rect.right - menuW));
  moreMenuStyle.value = {
    top: `${Math.round(rect.bottom + 6)}px`,
    left: `${Math.round(left)}px`,
    minWidth: `${menuW}px`,
  };
}

function toggleMore(): void {
  moreOpen.value = !moreOpen.value;
  if (moreOpen.value) void nextTick(updateMorePosition);
}

function goMoreTab(to: string): void {
  moreOpen.value = false;
  void router.push(to);
}

function onOutsideClick(event: MouseEvent): void {
  if (!moreOpen.value) return;
  const target = event.target as HTMLElement | null;
  if (!target) return;
  if (moreTriggerRef.value?.contains(target) || moreMenuRef.value?.contains(target)) return;
  moreOpen.value = false;
}

watch(moreOpen, (isOpen) => {
  if (isOpen) {
    window.addEventListener("mousedown", onOutsideClick, true);
    window.addEventListener("resize", updateMorePosition);
  } else {
    window.removeEventListener("mousedown", onOutsideClick, true);
    window.removeEventListener("resize", updateMorePosition);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("mousedown", onOutsideClick, true);
  window.removeEventListener("resize", updateMorePosition);
});

async function runLifecycleAction(action: "start" | "stop" | "restart"): Promise<void> {
  if (actionBusy.value || !summary.value) return;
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
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: summary.value.id,
      instanceName: summary.value.name,
    });
    toast.push("info", t(`taskKinds.instance_${action}`), summary.value.name);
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
            <UiTooltip :text="!canStart ? `${t('instances.observedState')}: ${t('status.' + summary.observedState)}` : undefined">
              <button
                type="button"
                class="btn btn-sm btn-primary"
                :disabled="!canStart || actionBusy"
                @click="runLifecycleAction('start')"
              >
                <Play :size="13" aria-hidden="true" />
                {{ t("actions.start") }}
              </button>
            </UiTooltip>
            <UiTooltip :text="!canRestart ? t('adapters.disabledRunningRequired') : undefined">
              <button
                type="button"
                class="btn btn-sm"
                :disabled="!canRestart || actionBusy"
                @click="runLifecycleAction('restart')"
              >
                <RotateCw :size="13" aria-hidden="true" />
                {{ t("actions.restart") }}
              </button>
            </UiTooltip>
            <UiTooltip :text="!canStop ? t('adapters.disabledRunningRequired') : undefined">
              <button
                type="button"
                class="btn btn-sm btn-danger"
                :disabled="!canStop || actionBusy"
                @click="runLifecycleAction('stop')"
              >
                <Square :size="13" aria-hidden="true" />
                {{ t("actions.stop") }}
              </button>
            </UiTooltip>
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

          <div v-if="moreTabs.length" class="instance-more">
            <button
              ref="moreTriggerRef"
              type="button"
              class="tab-item"
              :class="{ active: activeMoreTab !== null || moreOpen }"
              :aria-expanded="moreOpen"
              aria-haspopup="menu"
              @click="toggleMore"
            >
              <component :is="activeMoreTab?.icon ?? MoreHorizontal" :size="14" aria-hidden="true" />
              <span>{{ activeMoreTab?.label ?? t("shell.more") }}</span>
              <ChevronDown
                :size="13"
                class="ui-select-chevron"
                :style="moreOpen ? 'transform: rotate(180deg)' : ''"
                aria-hidden="true"
              />
            </button>

            <Teleport to="body">
              <Transition name="popover">
                <div
                  v-if="moreOpen"
                  ref="moreMenuRef"
                  class="ui-split-menu"
                  :style="moreMenuStyle"
                  role="menu"
                >
                  <button
                    v-for="tab in moreTabs"
                    :key="tab.to"
                    type="button"
                    role="menuitem"
                    class="ui-select-option"
                    :class="{ 'is-selected': route.path === tab.to }"
                    @click="goMoreTab(tab.to)"
                  >
                    <span class="ui-select-option-line">
                      <component :is="tab.icon" :size="14" aria-hidden="true" />
                      <span>{{ tab.label }}</span>
                    </span>
                  </button>
                </div>
              </Transition>
            </Teleport>
          </div>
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
  </div>
</template>

<style scoped>
.instance-workspace {
  display: flex;
  flex-direction: column;
  min-height: 100%;
}

.instance-top-bar {
  background: var(--bg-glass);
  backdrop-filter: blur(10px);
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

.instance-more {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
}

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
  .instance-tabs {
    flex-wrap: nowrap;
  }
}
</style>
