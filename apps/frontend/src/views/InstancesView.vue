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
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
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
const pendingAction = ref<{ instance: UnifiedInstanceSummary; action: "start" | "stop" | "restart" } | null>(null);
const busy = ref(false);
const error = ref<unknown>(null);

const canLifecycle = computed(() => connection.hasCapability("instance.lifecycle"));
const canCreate = computed(
  () => connection.hasCapability("instance.plan") || connection.hasCapability("instances.register"),
);
const canImport = computed(() => connection.hasCapability("instance.import"));

const frameworks = computed(() =>
  Array.from(new Set(workspace.unifiedInstances.map((i) => i.framework))).sort(),
);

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

async function runAction(): Promise<void> {
  const current = pendingAction.value;
  if (!current) return;
  busy.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const key = newIdempotencyKey();
    const accepted =
      current.action === "start"
        ? await client.startInstance(current.instance.id, { confirmed: true }, key)
        : current.action === "stop"
          ? await client.stopInstance(current.instance.id, { confirmed: true }, key)
          : await client.restartInstance(current.instance.id, { confirmed: true }, key);
    pendingAction.value = null;
    toast.push("info", t(`taskKinds.instance.${current.action}`), `Task #${accepted.taskId.slice(0, 8)}`);
    void workspace.refreshSingleTask(accepted.taskId);
  } catch (err) {
    error.value = err;
  } finally {
    busy.value = false;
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
      <select v-model="frameworkFilter" class="select" style="width: 160px">
        <option value="all">{{ t("instances.allFrameworks") }}</option>
        <option v-for="fw in frameworks" :key="fw" :value="fw">{{ fw }}</option>
      </select>
      <select v-model="stateFilter" class="select" style="width: 160px">
        <option value="all">{{ t("instances.allStates") }}</option>
        <option value="running">{{ t("status.running") }}</option>
        <option value="stopped">{{ t("status.stopped") }}</option>
        <option value="starting">{{ t("status.starting") }}</option>
        <option value="backoff">{{ t("status.backoff") }}</option>
        <option value="failed">{{ t("status.failed") }}</option>
        <option value="unknown">{{ t("status.unknown") }}</option>
      </select>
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
        class="panel panel-body instance-row"
      >
        <div class="stack-sm" style="flex: 1; min-width: 0">
          <div class="row-wrap">
            <RouterLink :to="`/instances/${inst.id}`" class="instance-link">
              {{ inst.name }}
            </RouterLink>
            <span class="badge badge-accent">{{ inst.framework }}</span>
            <span class="text-xs text-muted mono">#{{ inst.id.slice(0, 8) }}</span>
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
            <button
              type="button"
              class="btn btn-sm"
              :disabled="!['stopped', 'failed', 'unknown'].includes(inst.observedState)"
              :title="t('actions.start')"
              @click="pendingAction = { instance: inst, action: 'start' }"
            >
              <Play :size="13" aria-hidden="true" />
            </button>
            <button
              type="button"
              class="btn btn-sm"
              :disabled="inst.observedState !== 'running'"
              :title="t('actions.restart')"
              @click="pendingAction = { instance: inst, action: 'restart' }"
            >
              <RotateCw :size="13" aria-hidden="true" />
            </button>
            <button
              type="button"
              class="btn btn-sm btn-danger"
              :disabled="!['running', 'starting', 'backoff'].includes(inst.observedState)"
              :title="t('actions.stop')"
              @click="pendingAction = { instance: inst, action: 'stop' }"
            >
              <Square :size="13" aria-hidden="true" />
            </button>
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

    <ConfirmModal
      :open="pendingAction !== null"
      :title="pendingAction ? t(`taskKinds.instance.${pendingAction.action}`) : ''"
      :scope="pendingAction ? `${pendingAction.instance.name} (${pendingAction.instance.id.slice(0, 8)})` : undefined"
      :danger="pendingAction?.action === 'stop'"
      :loading="busy"
      @close="pendingAction = null"
      @confirm="runAction"
    />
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
