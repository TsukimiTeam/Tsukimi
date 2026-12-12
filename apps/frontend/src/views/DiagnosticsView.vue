<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { DiagnosticReport, InstanceDiagnostics } from "@tsukimi/types";
import { Stethoscope, Download, Wrench, RefreshCw, Copy, ShieldAlert } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatTimestamp, newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const routeInstanceId = computed(() => (typeof route.params.id === "string" ? route.params.id : null));
const selectedInstanceId = ref(routeInstanceId.value ?? "");
const effectiveInstanceId = computed(() => routeInstanceId.value ?? selectedInstanceId.value);

const instanceOptions = computed<SelectOption[]>(() => [
  { value: "", label: t("actions.selectInstance") },
  ...workspace.unifiedInstances.map((inst) => ({
    value: inst.id,
    label: inst.name,
    badge: inst.framework,
  })),
]);

const diagnostics = ref<InstanceDiagnostics | null>(null);
const exportedReport = ref<DiagnosticReport | null>(null);
const loading = ref(false);
const repairing = ref(false);
const showRepairConfirm = ref(false);
const error = ref<unknown>(null);

async function loadDiagnostics(): Promise<void> {
  if (!effectiveInstanceId.value || !connection.hasCapability("diagnostics.inspect")) return;
  loading.value = true;
  error.value = null;
  try {
    diagnostics.value = await connection.getClient().instanceDiagnostics(effectiveInstanceId.value);
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function runExport(): Promise<void> {
  if (!effectiveInstanceId.value || !connection.hasCapability("diagnostics.export")) return;
  loading.value = true;
  error.value = null;
  try {
    exportedReport.value = await connection.getClient().exportInstanceDiagnostics(effectiveInstanceId.value);
    toast.push("ok", t("diagnostics.exportReport"));
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function copyExported(): Promise<void> {
  if (!exportedReport.value) return;
  try {
    await navigator.clipboard.writeText(JSON.stringify(exportedReport.value, null, 2));
    toast.push("ok", t("actions.copied"));
  } catch {
    // Ignore clipboard error
  }
}

async function confirmRepair(): Promise<void> {
  if (!effectiveInstanceId.value || !diagnostics.value?.repairPlan) return;
  repairing.value = true;
  error.value = null;
  try {
    const plan = diagnostics.value.repairPlan;
    const receipt = await connection.getClient().applyDiagnosticRepair(
      effectiveInstanceId.value,
      {
        expectedRevision: plan.expectedRevision,
        expiresAt: plan.expiresAt,
        token: plan.token,
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    showRepairConfirm.value = false;
    toast.push("ok", t("diagnostics.applyRepair"), `端口 → ${receipt.port}`);
    await loadDiagnostics();
  } catch (err) {
    error.value = err;
  } finally {
    repairing.value = false;
  }
}

watch(effectiveInstanceId, () => {
  diagnostics.value = null;
  exportedReport.value = null;
  void loadDiagnostics();
});

onMounted(() => {
  if (!selectedInstanceId.value && workspace.unifiedInstances[0]) {
    selectedInstanceId.value = workspace.unifiedInstances[0].id;
  }
  void loadDiagnostics();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("diagnostics.title") }}</h1>
        <p class="page-subtitle">{{ t("diagnostics.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <div v-if="!routeInstanceId" style="width: 220px">
          <UiSelect
            v-model="selectedInstanceId"
            :options="instanceOptions"
            size="sm"
            :placeholder="t('actions.selectInstance')"
          />
        </div>
        <UiTooltip :text="!effectiveInstanceId ? t('actions.selectInstance') : undefined">
          <button type="button" class="btn" :disabled="!effectiveInstanceId || loading" @click="loadDiagnostics">
            <RefreshCw :size="14" :class="{ spin: loading }" aria-hidden="true" />
            {{ t("actions.refresh") }}
          </button>
        </UiTooltip>
        <UiTooltip :text="!effectiveInstanceId ? t('actions.selectInstance') : undefined">
          <button
            v-if="connection.hasCapability('diagnostics.export')"
            type="button"
            class="btn btn-primary"
            :disabled="!effectiveInstanceId || loading"
            @click="runExport"
          >
            <Download :size="14" aria-hidden="true" />
            {{ t("diagnostics.exportReport") }}
          </button>
        </UiTooltip>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="diagnostics.inspect">
      <div v-if="diagnostics?.repairPlan" class="banner banner-warn">
        <Wrench :size="16" class="banner-icon" aria-hidden="true" />
        <div class="banner-body">
          <span class="banner-title">{{ t("diagnostics.repairTitle") }}</span>
          <span class="banner-text">{{ t("diagnostics.repairDesc") }}</span>
          <span class="text-xs text-muted mono">
            port {{ diagnostics.repairPlan.currentPort }} → {{ diagnostics.repairPlan.proposedPort }} ·
            rev {{ diagnostics.repairPlan.expectedRevision }}
          </span>
          <div class="banner-actions">
            <button
              v-if="connection.hasCapability('diagnostics.repair')"
              type="button"
              class="btn btn-sm btn-primary"
              @click="showRepairConfirm = true"
            >
              {{ t("diagnostics.applyRepair") }}
            </button>
          </div>
        </div>
      </div>

      <div v-if="diagnostics" class="panel">
        <div class="panel-header">
          <h2 class="panel-title">
            <Stethoscope :size="15" aria-hidden="true" />
            {{ t("diagnostics.title") }} ({{ diagnostics.report.checks.length }})
          </h2>
          <span class="text-xs text-muted tabular">
            {{ formatTimestamp(diagnostics.report.capturedAt, locale) }}
          </span>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>{{ t("common.name") }}</th>
                <th>{{ t("common.status") }}</th>
                <th>{{ t("common.type") }}</th>
                <th>{{ t("common.code") }}</th>
                <th>{{ t("common.details") }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="chk in diagnostics.report.checks" :key="chk.id">
                <td class="mono" style="font-weight: 600">{{ chk.id }}</td>
                <td><StatusBadge :status="chk.status" /></td>
                <td><span class="badge">{{ chk.confidence }}</span></td>
                <td class="mono text-xs">{{ chk.code }}</td>
                <td class="mono text-xs text-secondary">{{ chk.suggestion ?? "—" }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="exportedReport" class="panel panel-body stack">
        <div class="row-between">
          <h3 class="panel-title">{{ t("diagnostics.exportReport") }}</h3>
          <button type="button" class="btn btn-sm" @click="copyExported">
            <Copy :size="13" aria-hidden="true" />
            {{ t("actions.copy") }}
          </button>
        </div>
        <div class="banner banner-info">
          <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="text-xs">{{ t("diagnostics.shareNotice") }}</span>
          </div>
        </div>
        <pre class="code-block text-xs">{{ JSON.stringify(exportedReport, null, 2) }}</pre>
      </div>
    </CapabilityGate>

    <ConfirmModal
      :open="showRepairConfirm"
      :title="t('diagnostics.applyRepair')"
      :scope="effectiveInstanceId"
      :impact="t('diagnostics.repairDesc')"
      :loading="repairing"
      @close="showRepairConfirm = false"
      @confirm="confirmRepair"
    />
  </div>
</template>
