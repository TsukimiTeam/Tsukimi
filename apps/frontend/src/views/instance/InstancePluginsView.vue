<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  PluginAction,
  PluginChangePlan,
  PluginInventory,
  MarketChangePlan,
  Task,
} from "@tsukimi/types";
import { Puzzle, RefreshCw, Download, ShieldAlert, Store, Plug } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const currentInstance = computed(() =>
  workspace.unifiedInstances.find((i) => i.id === instanceId.value) ?? null,
);
const isRunning = computed(() => currentInstance.value?.observedState === "running");

const inventory = ref<PluginInventory | null>(null);
const scanning = ref(false);
const planning = ref(false);
const applying = ref(false);
const activePlan = shallowRef<PluginChangePlan | MarketChangePlan | null>(null);
const marketPlan = computed(() => activePlan.value !== null && "marketId" in activePlan.value.review);
const planScope = computed(() => {
  if (!activePlan.value) return undefined;
  return "marketId" in activePlan.value.review
    ? activePlan.value.review.marketId
    : `${activePlan.value.review.request.action} · ${activePlan.value.review.request.pluginId}`;
});
const uninstallPlan = computed(
  () =>
    activePlan.value !== null &&
    !("marketId" in activePlan.value.review) &&
    activePlan.value.review.request.action === "uninstall",
);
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
const chosenCatalogItem = computed(
  () => catalogItems.value.find((i) => i.id === selectedCatalogId.value) ?? null,
);

const catalogSelectOptions = computed<SelectOption[]>(() =>
  catalogItems.value.map((item) => ({
    value: item.id,
    label: item.name,
    badge: item.frameworks.join("/"),
  })),
);

const commitSelectOptions = computed<SelectOption[]>(() =>
  (chosenCatalogItem.value?.versions ?? []).map((ver) => ({
    value: ver.commit,
    label: `${ver.version ?? "unversioned"} · ${formatShortId(ver.commit, 12)}`,
  })),
);

function goToMarket(): void {
  void router.push({ path: "/market", query: { instance: instanceId.value } });
}

async function runScan(): Promise<void> {
  if (!connection.hasCapability("plugins.scan")) return;
  scanning.value = true;
  error.value = null;
  try {
    const accepted = await connection
      .getClient()
      .scanPlugins(instanceId.value, { confirmed: true }, newIdempotencyKey());
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(currentInstance.value ? { instanceName: currentInstance.value.name } : {}),
    });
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
  extra: { commit?: string; snapshotId?: string; directApply?: boolean } = {},
): Promise<void> {
  if (!canLifecycle.value) return;
  planning.value = true;
  error.value = null;
  activePlan.value = null;
  try {
    const isMarketId = /^[a-f0-9]{64}$/.test(pluginId);
    const accepted = isMarketId
      ? await connection.getClient().planMarketPluginChange(
          instanceId.value,
          {
            marketId: pluginId,
            action,
            ...(extra.snapshotId ? { snapshotId: extra.snapshotId } : {}),
            installDependencies: false,
            trustedOnly: false,
            confirmed: true,
            confirmedUnknownCompatibility: false,
          },
          newIdempotencyKey(),
        )
      : await connection.getClient().planPluginChange(
          instanceId.value,
          {
            pluginId,
            action,
            ...(extra.commit ? { commit: extra.commit } : {}),
            ...(extra.snapshotId ? { snapshotId: extra.snapshotId } : {}),
          },
          newIdempotencyKey(),
        );
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(currentInstance.value ? { instanceName: currentInstance.value.name } : {}),
      targetLabel: pluginId,
    });
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded" && finished.result) {
      const plan = finished.result as unknown as PluginChangePlan | MarketChangePlan;
      activePlan.value = plan;
      if (extra.directApply) {
        await confirmApplyPlan();
      }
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
    const accepted = marketPlan.value
      ? await connection
          .getClient()
          .applyMarketPluginChange(instanceId.value, { planId: activePlan.value.planId, confirmed: true }, newIdempotencyKey())
      : await connection
          .getClient()
          .applyPluginChange(instanceId.value, { planId: activePlan.value.planId, confirmed: true }, newIdempotencyKey());
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(currentInstance.value ? { instanceName: currentInstance.value.name } : {}),
    });
    activePlan.value = null;
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded") {
      toast.push("ok", t("taskKinds.instance_pluginApply"), currentInstance.value?.name);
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
  if (connection.hasCapability("plugins.scan")) {
    void runScan();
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
        <UiTooltip :text="t('plugins.openMarketHint')">
          <button type="button" class="btn btn-primary" @click="goToMarket">
            <Store :size="14" aria-hidden="true" />
            {{ t("plugins.openMarket") }}
          </button>
        </UiTooltip>
        <button
          v-if="connection.hasCapability('plugins.scan')"
          type="button"
          class="btn"
          :disabled="scanning"
          @click="runScan"
        >
          <RefreshCw :size="14" :class="{ spin: scanning }" aria-hidden="true" />
          {{ scanning ? t("actions.processing") : t("plugins.scanNow") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />
    <TaskProgressCard v-if="lastTask && lastTask.state !== 'succeeded'" :task="lastTask" compact />

    <!-- Quick Install from Built-in Reviewed Catalog -->
    <section v-if="canLifecycle && catalogItems.length > 0" class="panel panel-body stack">
      <div class="row-between">
        <h3 class="panel-title">{{ t("plugins.installFromCatalog") }}</h3>
        <button type="button" class="btn btn-sm btn-ghost" @click="goToMarket">
          <Store :size="13" aria-hidden="true" />
          {{ t("plugins.openMarket") }}
        </button>
      </div>
      <div class="row-wrap" style="align-items: flex-end">
        <div class="field" style="flex: 1; min-width: 200px">
          <label class="field-label" for="cat-plug">{{ t("common.name") }}</label>
          <UiSelect
            id="cat-plug"
            :model-value="selectedCatalogId"
            :options="catalogSelectOptions"
            @update:model-value="(val) => { selectedCatalogId = val; selectedCommit = chosenCatalogItem?.versions[0]?.commit ?? ''; }"
          />
        </div>
        <div class="field" style="flex: 1; min-width: 200px">
          <label class="field-label" for="cat-commit">{{ t("common.version") }}</label>
          <UiSelect id="cat-commit" v-model="selectedCommit" :options="commitSelectOptions" />
        </div>
        <UiTooltip :text="isRunning ? t('plugins.stopRequiredTooltip') : undefined">
          <button
            type="button"
            class="btn btn-soft"
            :disabled="planning || isRunning || !selectedCatalogId || !selectedCommit"
            @click="planChange(selectedCatalogId, 'install', { commit: selectedCommit })"
          >
            <Download :size="14" aria-hidden="true" />
            {{ t("actions.install") }}
          </button>
        </UiTooltip>
      </div>
    </section>

    <CapabilityGate capability="plugins.scan">
      <div v-if="!inventory && !scanning" class="panel">
        <EmptyState
          :icon="Puzzle"
          :title="t('plugins.emptyTitle')"
          :description="t('plugins.emptyDesc')"
        >
          <template #actions>
            <button type="button" class="btn btn-primary" @click="goToMarket">
              <Store :size="14" aria-hidden="true" />
              {{ t("plugins.openMarket") }}
            </button>
            <button type="button" class="btn" :disabled="scanning" @click="runScan">
              {{ t("plugins.scanNow") }}
            </button>
          </template>
        </EmptyState>
      </div>

      <div v-else-if="inventory" class="stack">
        <div v-if="!inventory.bridgeFresh" class="banner banner-info">
          <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("plugins.bridgeNotConnectedHint") }}</span>
            <div class="banner-actions">
              <button
                type="button"
                class="btn btn-sm"
                @click="router.push(`/instances/${instanceId}/adapters`)"
              >
                <Plug :size="13" aria-hidden="true" />
                {{ t("plugins.goToBridge") }}
              </button>
            </div>
          </div>
        </div>

        <div class="panel">
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ t("common.name") }}</th>
                  <th>{{ t("plugins.diskState") }}</th>
                  <th>{{ t("plugins.runtimeState") }}</th>
                  <th>{{ t("plugins.gitInfo") }}</th>
                  <th>{{ t("common.details") }}</th>
                  <th>{{ t("common.actions") }}</th>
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
                      <span v-if="p.managed" class="badge badge-accent">{{ t("environment.ownershipManaged") }}</span>
                      <span v-if="p.guobaSupportFile" class="badge badge-info">Guoba</span>
                    </div>
                  </td>
                  <td>
                    <div v-if="canLifecycle && p.managed" class="row-wrap">
                      <UiTooltip
                        v-if="p.state === 'disabled'"
                        :text="isRunning ? t('plugins.stopRequiredTooltip') : undefined"
                      >
                        <button
                          type="button"
                          class="btn btn-sm btn-soft"
                          :disabled="planning || applying || isRunning"
                          @click="planChange(p.id, 'enable', { directApply: true })"
                        >
                          {{ t("actions.enable") }}
                        </button>
                      </UiTooltip>
                      <UiTooltip
                        v-if="p.state === 'enabled'"
                        :text="isRunning ? t('plugins.stopRequiredTooltip') : undefined"
                      >
                        <button
                          type="button"
                          class="btn btn-sm"
                          :disabled="planning || applying || isRunning"
                          @click="planChange(p.id, 'disable', { directApply: true })"
                        >
                          {{ t("actions.disable") }}
                        </button>
                      </UiTooltip>
                      <UiTooltip
                        v-if="p.managed && p.snapshotId"
                        :text="isRunning ? t('plugins.stopRequiredTooltip') : undefined"
                      >
                        <button
                          type="button"
                          class="btn btn-sm"
                          :disabled="planning || applying || isRunning"
                          @click="planChange(p.id, 'rollback', { snapshotId: p.snapshotId })"
                        >
                          {{ t("actions.rollback") }}
                        </button>
                      </UiTooltip>
                      <UiTooltip
                        v-if="p.managed && p.state !== 'uninstalled'"
                        :text="isRunning ? t('plugins.stopRequiredTooltip') : p.dirty ? t('plugins.dirtyTreeTooltip') : undefined"
                      >
                        <button
                          type="button"
                          class="btn btn-sm btn-danger"
                          :disabled="planning || applying || isRunning || Boolean(p.dirty)"
                          @click="planChange(p.id, 'uninstall')"
                        >
                          {{ t("actions.uninstall") }}
                        </button>
                      </UiTooltip>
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
      :danger="uninstallPlan"
      :loading="applying"
      size="lg"
      @close="activePlan = null"
      @confirm="confirmApplyPlan"
    >
      <div v-if="activePlan" class="stack-sm">
        <details class="dev-accordion">
          <summary>{{ t("market.devDetails") }}</summary>
          <div class="dev-accordion-body">
            <pre class="code-block text-xs">{{ JSON.stringify(activePlan.review, null, 2) }}</pre>
          </div>
        </details>
      </div>
    </ConfirmModal>
  </div>
</template>
