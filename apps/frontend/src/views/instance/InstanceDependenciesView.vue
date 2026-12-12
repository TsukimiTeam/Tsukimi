<script setup lang="ts">
import { computed, ref, shallowRef } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { DependencyChangePlan, DependencyMode, Task } from "@tsukimi/types";
import { Package, CheckCircle2 } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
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
const mode = ref<DependencyMode>("offline");
const packagePath = ref("");
const planning = ref(false);
const applying = ref(false);
const plan = ref<DependencyChangePlan | null>(null);
const lastTask = shallowRef<Task | null>(null);
const showApplyConfirm = ref(false);
const error = ref<unknown>(null);

async function runPlan(): Promise<void> {
  planning.value = true;
  error.value = null;
  plan.value = null;
  try {
    const accepted = await connection.getClient().planDependencies(
      instanceId.value,
      {
        mode: mode.value,
        ...(packagePath.value.trim() ? { packagePath: packagePath.value.trim() } : {}),
      },
      newIdempotencyKey(),
    );
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded" && finished.result) {
      plan.value = finished.result as unknown as DependencyChangePlan;
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    planning.value = false;
  }
}

async function confirmApply(): Promise<void> {
  if (!plan.value) return;
  applying.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().applyDependencies(
      instanceId.value,
      { planId: plan.value.planId, confirmed: true },
      newIdempotencyKey(),
    );
    showApplyConfirm.value = false;
    const finished = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        lastTask.value = tk;
      },
    });
    if (finished.state === "succeeded") {
      toast.push("ok", t("taskKinds.instance.dependencyApply"));
      plan.value = null;
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    applying.value = false;
  }
}
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("dependencies.title") }}</h2>
        <p class="page-subtitle">{{ t("dependencies.subtitle") }}</p>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="dependencies.plan">
      <div class="panel panel-body stack">
        <p class="field-hint">{{ t("setup.maintenanceTools") }}</p>
        <div class="grid-2">
          <div class="field">
            <label class="field-label" for="dep-mode">{{ t("dependencies.modeLabel") }}</label>
            <select id="dep-mode" v-model="mode" class="select">
              <option value="offline">{{ t("dependencies.modeOffline") }}</option>
              <option value="officialRegistry">{{ t("dependencies.modeOfficial") }}</option>
            </select>
          </div>
          <div class="field">
            <label class="field-label" for="dep-pkg">{{ t("dependencies.packagePathLabel") }}</label>
            <input
              id="dep-pkg"
              v-model="packagePath"
              type="text"
              class="input mono"
              :placeholder="t('dependencies.packagePathPlaceholder')"
            />
          </div>
        </div>

        <div>
          <button type="button" class="btn btn-primary" :disabled="planning" @click="runPlan">
            <Package :size="14" aria-hidden="true" />
            {{ planning ? t("actions.processing") : t("dependencies.planBtn") }}
          </button>
        </div>
      </div>

      <TaskProgressCard v-if="lastTask" :task="lastTask" />

      <div v-if="plan" class="panel panel-body stack">
        <h3 class="panel-title">{{ t("dependencies.reviewTitle") }}</h3>
        <div class="kv-grid">
          <span class="kv-key">{{ t("dependencies.scope") }}</span>
          <span class="kv-val mono">{{ plan.review.scope }} ({{ plan.review.mode }})</span>
          <span class="kv-key">Node / pnpm</span>
          <span class="kv-val mono">{{ plan.review.nodeVersion }} / {{ plan.review.pnpmVersion }}</span>
          <span class="kv-key">{{ t("dependencies.lockSha") }}</span>
          <span class="kv-val mono">{{ formatShortId(plan.review.lockfileSha256, 20) }}</span>
          <span class="kv-key">{{ t("dependencies.registryPackages") }}</span>
          <span class="kv-val tabular">{{ plan.review.registryPackages }}</span>
        </div>

        <div v-if="plan.review.lifecycleScripts.length > 0" class="banner banner-warn">
          <div class="banner-body">
            <span class="banner-title">{{ t("dependencies.lifecycleScripts") }}</span>
            <span class="mono text-xs">{{ plan.review.lifecycleScripts.join(", ") }}</span>
          </div>
        </div>

        <div v-if="plan.review.warnings.length > 0" class="banner banner-warn">
          <div class="banner-body">
            <span v-for="w in plan.review.warnings" :key="w" class="banner-text">{{ w }}</span>
          </div>
        </div>

        <div>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="applying || !connection.hasCapability('dependencies.apply')"
            @click="showApplyConfirm = true"
          >
            <CheckCircle2 :size="14" aria-hidden="true" />
            {{ t("dependencies.applyBtn") }}
          </button>
        </div>
      </div>
    </CapabilityGate>

    <!-- Honest capability degradations -->
    <div class="grid-3">
      <CapabilityGate capability="dependencies.scripts" compact />
      <CapabilityGate capability="dependencies.relock" compact />
      <CapabilityGate capability="dependencies.proxy" compact />
    </div>

    <ConfirmModal
      :open="showApplyConfirm"
      :title="t('dependencies.applyBtn')"
      :scope="plan ? `${plan.review.scope} · ${plan.review.mode}` : instanceId"
      :impact="t('setup.dependencyImpact')"
      :loading="applying"
      @close="showApplyConfirm = false"
      @confirm="confirmApply"
    />
  </div>
</template>
