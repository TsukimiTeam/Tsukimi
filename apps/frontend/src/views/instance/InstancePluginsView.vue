<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  PluginAction,
  PluginChangePlan,
  PluginInventory,
  MarketChangePlan,
  Task,
} from "@tsukimi/types";
import { Puzzle, RefreshCw, Download, ShieldAlert } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const inventory = ref<PluginInventory | null>(null);
const scanning = ref(false);
const planning = ref(false);
const applying = ref(false);
const activePlan = shallowRef<PluginChangePlan | MarketChangePlan | null>(null);
const marketPlan = computed(() => activePlan.value !== null && "marketId" in activePlan.value.review);
const planScope = computed(() => {
  if (!activePlan.value) return undefined;
  return "marketId" in activePlan.value.review ? activePlan.value.review.marketId : `${activePlan.value.review.request.action} · ${activePlan.value.review.request.pluginId}`;
});
const uninstallPlan = computed(() => activePlan.value !== null && !("marketId" in activePlan.value.review) && activePlan.value.review.request.action === "uninstall");
const lastTask = shallowRef<Task | null>(null);
const error = ref<unknown>(null);

const selectedCatalogId = ref(
  typeof route.query.catalogPlugin === "string" ? route.query.catalogPlugin : "",
);
const selectedCommit = ref("");

const canLifecycle = computed(() => connection.hasCapability("plugins.lifecycle"));
const catalogItems = computed(() =>
  (workspace.pluginCatalog?.items ?? []).filter((item) => item.checkoutAvailable),
);
const chosenCatalogItem = computed(() =>
  catalogItems.value.find((i) => i.id === selectedCatalogId.value) ?? null,
);

async function runScan(): Promise<void> {
  if (!connection.hasCapability("plugins.scan")) return;
  scanning.value = true;
  error.value = null;
  try {
    const accepted = await connection
      .getClient()
      .scanPlugins(instanceId.value, { confirmed: true }, newIdempotencyKey());
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded" && finished.result) {
      inventory.value = finished.result as unknown as PluginInventory;
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    scanning.value = false;
  }
}

async function planChange(
  pluginId: string,
  action: PluginAction,
  extra: { commit?: string; snapshotId?: string } = {},
): Promise<void> {
  if (!canLifecycle.value) return;
  planning.value = true;
  error.value = null;
  activePlan.value = null;
  try {
    const accepted = /^[a-f0-9]{64}$/.test(pluginId) ? await connection.getClient().planMarketPluginChange(instanceId.value, {
      marketId: pluginId, action, ...(extra.snapshotId ? { snapshotId: extra.snapshotId } : {}), installDependencies: false,
      trustedOnly: false, confirmed: true, confirmedUnknownCompatibility: false,
    }, newIdempotencyKey()) : await connection.getClient().planPluginChange(
      instanceId.value,
      {
        pluginId,
        action,
        ...(extra.commit ? { commit: extra.commit } : {}),
        ...(extra.snapshotId ? { snapshotId: extra.snapshotId } : {}),
      },
      newIdempotencyKey(),
    );
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded" && finished.result) {
      activePlan.value = finished.result as unknown as PluginChangePlan | MarketChangePlan;
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    planning.value = false;
  }
}

async function confirmApplyPlan(): Promise<void> {
  if (!activePlan.value) return;
  applying.value = true;
  error.value = null;
  try {
    const accepted = marketPlan.value ? await connection.getClient().applyMarketPluginChange(instanceId.value,
      { planId: activePlan.value.planId, confirmed: true }, newIdempotencyKey()) : await connection.getClient().applyPluginChange(
      instanceId.value,
      { planId: activePlan.value.planId, confirmed: true },
      newIdempotencyKey(),
    );
    activePlan.value = null;
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded") {
      toast.push("ok", t("taskKinds.instance.pluginApply"));
      await runScan();
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    applying.value = false;
  }
}

onMounted(async () => {
  if (connection.hasCapability("plugins.catalog")) {
    await workspace.loadPluginCatalog().catch(() => undefined);
    if (!selectedCatalogId.value && catalogItems.value[0]) {
      selectedCatalogId.value = catalogItems.value[0].id;
    }
    if (chosenCatalogItem.value?.versions[0]) {
      selectedCommit.value = chosenCatalogItem.value.versions[0].commit;
    }
  }
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("plugins.title") }}</h2>
        <p class="page-subtitle">{{ t("plugins.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <button
          v-if="connection.hasCapability('plugins.scan')"
          type="button"
          class="btn btn-primary"
          :disabled="scanning"
          @click="runScan"
        >
          <RefreshCw :size="14" aria-hidden="true" />
          {{ scanning ? t("actions.processing") : t("plugins.scanNow") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />
    <TaskProgressCard v-if="lastTask" :task="lastTask" compact />

    <!-- Install from Reviewed Catalog -->
    <section v-if="canLifecycle && catalogItems.length > 0" class="panel panel-body stack">
      <h3 class="panel-title">{{ t("plugins.installFromCatalog") }}</h3>
      <div class="row-wrap" style="align-items: flex-end">
        <div class="field" style="flex: 1; min-width: 200px">
          <label class="field-label" for="cat-plug">Plugin</label>
          <select
            id="cat-plug"
            v-model="selectedCatalogId"
            class="select"
            @change="selectedCommit = chosenCatalogItem?.versions[0]?.commit ?? ''"
          >
            <option v-for="item in catalogItems" :key="item.id" :value="item.id">
              {{ item.name }} ({{ item.frameworks.join("/") }})
            </option>
          </select>
        </div>
        <div class="field" style="flex: 1; min-width: 200px">
          <label class="field-label" for="cat-commit">Pinned Commit</label>
          <select id="cat-commit" v-model="selectedCommit" class="select mono">
            <option
              v-for="ver in chosenCatalogItem?.versions ?? []"
              :key="ver.commit"
              :value="ver.commit"
            >
              {{ ver.version ?? "unversioned" }} · {{ formatShortId(ver.commit, 12) }}
            </option>
          </select>
        </div>
        <button
          type="button"
          class="btn btn-primary"
          :disabled="planning || !selectedCatalogId || !selectedCommit"
          @click="planChange(selectedCatalogId, 'install', { commit: selectedCommit })"
        >
          <Download :size="14" aria-hidden="true" />
          {{ t("actions.preview") }}
        </button>
      </div>
    </section>

    <CapabilityGate capability="plugins.scan">
      <div v-if="!inventory" class="panel">
        <EmptyState
          :icon="Puzzle"
          :title="t('plugins.emptyTitle')"
          :description="t('plugins.emptyDesc')"
        >
          <template #actions>
            <button type="button" class="btn btn-primary" :disabled="scanning" @click="runScan">
              {{ t("plugins.scanNow") }}
            </button>
          </template>
        </EmptyState>
      </div>

      <div v-else class="stack">
        <div v-if="!inventory.bridgeFresh" class="banner banner-info">
          <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">
              Bridge runtime snapshot is not fresh; runtime loaded states reflect not_observed/unknown rather than live memory.
            </span>
          </div>
        </div>

        <div class="panel">
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Plugin</th>
                  <th>{{ t("plugins.diskState") }}</th>
                  <th>{{ t("plugins.runtimeState") }}</th>
                  <th>{{ t("plugins.gitInfo") }}</th>
                  <th>Flags</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="p in inventory.items" :key="`${p.id}:${p.path}`">
                  <td>
                    <div class="stack-sm" style="gap: 2px">
                      <span style="font-weight: 600">{{ p.id }}</span>
                      <span class="text-xs text-muted mono">{{ p.path }} · {{ p.version ?? "—" }}</span>
                    </div>
                  </td>
                  <td><StatusBadge :status="p.state" /></td>
                  <td><StatusBadge :status="p.runtimeState" /></td>
                  <td class="mono text-xs">
                    {{ p.branch ?? "—" }} · {{ formatShortId(p.sha256 ?? p.commit, 10) }}
                    <div v-if="p.dirty" class="text-warn">{{ t("plugins.dirtyWarning") }}</div>
                  </td>
                  <td>
                    <div class="row-wrap">
                      <span v-if="p.managed" class="badge badge-accent">managed</span>
                      <span v-if="p.guobaSupportFile" class="badge badge-info">Guoba</span>
                    </div>
                  </td>
                  <td>
                    <div v-if="canLifecycle && p.managed" class="row-wrap">
                      <button
                        v-if="p.state === 'disabled'"
                        type="button"
                        class="btn btn-sm"
                        :disabled="planning"
                        @click="planChange(p.id, 'enable')"
                      >
                        {{ t("actions.enable") }}
                      </button>
                      <button
                        v-if="p.state === 'enabled'"
                        type="button"
                        class="btn btn-sm"
                        :disabled="planning"
                        @click="planChange(p.id, 'disable')"
                      >
                        {{ t("actions.disable") }}
                      </button>
                      <button
                        v-if="p.managed && p.snapshotId"
                        type="button"
                        class="btn btn-sm"
                        :disabled="planning"
                        @click="planChange(p.id, 'rollback', { snapshotId: p.snapshotId })"
                      >
                        {{ t("actions.rollback") }}
                      </button>
                      <button
                        v-if="p.managed && p.state !== 'uninstalled'"
                        type="button"
                        class="btn btn-sm btn-danger"
                        :disabled="planning"
                        @click="planChange(p.id, 'uninstall')"
                      >
                        {{ t("actions.uninstall") }}
                      </button>
                    </div>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </CapabilityGate>

    <ConfirmModal
      :open="activePlan !== null"
      :title="t('plugins.planReviewTitle')"
      :scope="planScope"
      :impact="`${t('plugins.scriptsNotExecuted')} · ${t('plugins.dataRetainedNotice')}`"
      :danger="marketPlan || uninstallPlan"
      :loading="applying"
      size="lg"
      @close="activePlan = null"
      @confirm="confirmApplyPlan"
    >
      <div v-if="activePlan" class="stack-sm">
        <pre class="code-block text-xs">{{ JSON.stringify(activePlan.review, null, 2) }}</pre>
      </div>
    </ConfirmModal>
  </div>
</template>
