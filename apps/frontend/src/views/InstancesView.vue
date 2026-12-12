<script setup lang="ts">
import { computed, ref } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  Boxes,
  FolderPlus,
  FolderInput,
  Play,
  Square,
  RotateCw,
  ArrowRight,
  RefreshCw,
} from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore, type UnifiedInstanceSummary } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatTimestamp, newIdempotencyKey } from "@/utils/format";

const router = useRouter();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const search = ref("");
const frameworkFilter = ref("all");
const stateFilter = ref("all");
const busyId = ref<string | null>(null);
const error = ref<unknown>(null);

const canLifecycle = computed(() => connection.hasCapability("instance.lifecycle"));
const canCreate = computed(
  () => connection.hasCapability("instance.plan") || connection.hasCapability("instances.register"),
);
const canImport = computed(() => connection.hasCapability("instance.import"));

const frameworks = computed(() =>
  Array.from(new Set(workspace.unifiedInstances.map((i) => i.framework))).sort(),
);

const frameworkOptions = computed<SelectOption[]>(() => [
  { value: "all", label: t("instances.allFrameworks") },
  ...frameworks.value.map((fw) => ({ value: fw, label: fw })),
]);

const stateOptions = computed<SelectOption[]>(() => [
  { value: "all", label: t("instances.allStates") },
  { value: "running", label: t("status.running") },
  { value: "stopped", label: t("status.stopped") },
  { value: "starting", label: t("status.starting") },
  { value: "backoff", label: t("status.backoff") },
  { value: "failed", label: t("status.failed") },
  { value: "unknown", label: t("status.unknown") },
]);

const filtered = computed(() => {
  const q = search.value.trim().toLowerCase();
  return workspace.unifiedInstances.filter((inst) => {
    if (frameworkFilter.value !== "all" && inst.framework !== frameworkFilter.value) return false;
    if (stateFilter.value !== "all" && inst.observedState !== stateFilter.value) return false;
    if (!q) return true;
    return (
      inst.name.toLowerCase().includes(q) ||
      inst.framework.toLowerCase().includes(q) ||
      inst.projectPath.toLowerCase().includes(q) ||
      inst.id.includes(q)
    );
  });
});

async function runAction(
  instance: UnifiedInstanceSummary,
  action: "start" | "stop" | "restart",
): Promise<void> {
  if (busyId.value) return;
  busyId.value = instance.id;
  error.value = null;
  try {
    const client = connection.getClient();
    const key = newIdempotencyKey();
    const accepted =
      action === "start"
        ? await client.startInstance(instance.id, { confirmed: true }, key)
        : action === "stop"
          ? await client.stopInstance(instance.id, { confirmed: true }, key)
          : await client.restartInstance(instance.id, { confirmed: true }, key);
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instance.id,
      instanceName: instance.name,
    });
    toast.push("info", t(`taskKinds.instance_${action}`), instance.name);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    error.value = err;
  } finally {
    busyId.value = null;
  }
}
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("instances.title") }}</h1>
        <p class="page-subtitle">{{ t("instances.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button type="button" class="btn" @click="connection.resyncNow()">
          <RefreshCw :size="14" aria-hidden="true" />
          {{ t("actions.refresh") }}
        </button>
        <button v-if="canImport" type="button" class="btn" @click="router.push('/instances/import')">
          <FolderInput :size="14" aria-hidden="true" />
          {{ t("home.quickImportInstance") }}
        </button>
        <button v-if="canCreate" type="button" class="btn btn-primary" @click="router.push('/instances/new')">
          <FolderPlus :size="14" aria-hidden="true" />
          {{ t("home.quickNewInstance") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div class="panel panel-body row-wrap">
      <input
        v-model="search"
        type="search"
        class="input"
        style="flex: 1; min-width: 220px"
        :placeholder="t('instances.searchPlaceholder')"
      />
      <div style="width: 170px">
        <UiSelect v-model="frameworkFilter" :options="frameworkOptions" size="sm" />
      </div>
      <div style="width: 165px">
        <UiSelect v-model="stateFilter" :options="stateOptions" size="sm" />
      </div>
    </div>

    <div v-if="filtered.length === 0" class="panel">
      <EmptyState
        :icon="Boxes"
        :title="t('home.noInstancesTitle')"
        :description="t('home.noInstancesDesc')"
      >
        <template v-if="canCreate" #actions>
          <button type="button" class="btn btn-primary" @click="router.push('/instances/new')">
            {{ t("home.quickNewInstance") }}
          </button>
          <button v-if="canImport" type="button" class="btn" @click="router.push('/instances/import')">
            {{ t("home.quickImportInstance") }}
          </button>
        </template>
      </EmptyState>
    </div>

    <div v-else class="stack">
      <article
        v-for="inst in filtered"
        :key="inst.id"
        class="panel panel-interactive panel-body instance-row"
      >
        <div class="stack-sm" style="flex: 1; min-width: 0">
          <div class="row-wrap">
            <RouterLink :to="`/instances/${inst.id}`" class="instance-link">
              {{ inst.name }}
            </RouterLink>
            <span class="badge badge-accent">{{ inst.framework }}</span>
          </div>
          <div class="text-xs text-muted mono truncate">
            {{ inst.projectPath || t("instances.hiddenPath") }}
          </div>
          <div class="row-wrap text-xs text-secondary">
            <span>{{ t("instances.desiredState") }}:</span>
            <StatusBadge :status="inst.desiredState" />
            <span>{{ t("instances.observedState") }}:</span>
            <StatusBadge :status="inst.observedState" />
            <span>{{ t("instances.bridgeState") }}:</span>
            <StatusBadge :status="inst.bridgeConnectivity" />
            <span class="text-muted tabular">
              · {{ t("instances.createdAt") }}: {{ formatTimestamp(inst.createdAt, locale) }}
            </span>
          </div>
        </div>

        <div class="row-wrap">
          <template v-if="canLifecycle">
            <UiTooltip
              :text="!['stopped', 'failed', 'unknown'].includes(inst.observedState) ? `${t('instances.observedState')}: ${t('status.' + inst.observedState)}` : t('actions.start')"
            >
              <button
                type="button"
                class="btn btn-sm"
                :disabled="busyId !== null || !['stopped', 'failed', 'unknown'].includes(inst.observedState)"
                :aria-label="t('actions.start')"
                @click="runAction(inst, 'start')"
              >
                <Play :size="13" aria-hidden="true" />
              </button>
            </UiTooltip>
            <UiTooltip
              :text="inst.observedState !== 'running' ? t('adapters.disabledRunningRequired') : t('actions.restart')"
            >
              <button
                type="button"
                class="btn btn-sm"
                :disabled="busyId !== null || inst.observedState !== 'running'"
                :aria-label="t('actions.restart')"
                @click="runAction(inst, 'restart')"
              >
                <RotateCw :size="13" aria-hidden="true" />
              </button>
            </UiTooltip>
            <UiTooltip
              :text="!['running', 'starting', 'backoff'].includes(inst.observedState) ? t('adapters.disabledRunningRequired') : t('actions.stop')"
            >
              <button
                type="button"
                class="btn btn-sm btn-danger"
                :disabled="busyId !== null || !['running', 'starting', 'backoff'].includes(inst.observedState)"
                :aria-label="t('actions.stop')"
                @click="runAction(inst, 'stop')"
              >
                <Square :size="13" aria-hidden="true" />
              </button>
            </UiTooltip>
          </template>
          <button
            type="button"
            class="btn btn-sm btn-primary"
            @click="router.push(`/instances/${inst.id}`)"
          >
            {{ t("instances.openWorkspace") }}
            <ArrowRight :size="13" aria-hidden="true" />
          </button>
        </div>
      </article>
    </div>
  </div>
</template>

<style scoped>
.instance-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
}

.instance-link {
  font-size: 15px;
  font-weight: 650;
  color: var(--text-primary);
}

.instance-link:hover {
  color: var(--accent);
}
</style>
