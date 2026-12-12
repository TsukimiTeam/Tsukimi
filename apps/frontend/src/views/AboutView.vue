<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import TsukimiLogo from "@/components/brand/TsukimiLogo.vue";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";

const { t, te } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();

const search = ref("");
const statusFilter = ref<"all" | "available" | "unsupported" | "planned">("all");

const statusOptions = computed<SelectOption[]>(() => [
  { value: "all", label: t("tasks.filterAll") },
  { value: "available", label: t("status.available") },
  { value: "unsupported", label: t("status.unsupported") },
  { value: "planned", label: t("status.planned") },
]);

const filteredCapabilities = computed(() => {
  const q = search.value.trim().toLowerCase();
  return connection.capabilities.filter((cap) => {
    if (statusFilter.value !== "all" && cap.status !== statusFilter.value) return false;
    if (!q) return true;
    return (
      cap.id.toLowerCase().includes(q) ||
      (cap.reason ?? "").toLowerCase().includes(q)
    );
  });
});

function formatReason(reason?: string): string {
  if (!reason) return "—";
  const key = `capabilityReasons.${reason}`;
  return te(key) ? t(key) : reason;
}
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("about.title") }}</h1>
        <p class="page-subtitle">{{ t("about.subtitle") }}</p>
      </div>
    </header>

    <section class="panel panel-body stack">
      <div class="row" style="gap: 16px">
        <TsukimiLogo :size="52" />
        <div class="stack-sm" style="gap: 3px">
          <h2 class="page-title" style="font-size: 18px">{{ t("brand.name") }}</h2>
          <p class="text-sm text-secondary" style="margin: 0">{{ t("brand.tagline") }}</p>
          <div class="row-wrap text-xs text-muted mono">
            <span>Version: {{ connection.version ?? "—" }}</span>
            <span>·</span>
            <span>API Protocol: v{{ connection.protocolVersion }}</span>
            <span>·</span>
            <span>Transport: {{ connection.kind }}</span>
          </div>
        </div>
      </div>

      <p class="text-sm text-secondary" style="margin: 0">
        {{ t("about.architectureSummary") }}
      </p>

      <div v-if="workspace.platformReport" class="kv-grid text-xs">
        <span class="kv-key">{{ t("about.hostPlatform") }}</span>
        <span class="kv-val mono">
          {{ workspace.platformReport.os }} / {{ workspace.platformReport.arch }} ({{ workspace.platformReport.abi }})
        </span>
        <span class="kv-key">{{ t("about.kernel") }}</span>
        <span class="kv-val mono">{{ workspace.platformReport.kernel }}</span>
      </div>
    </section>

    <section class="panel">
      <div class="panel-header">
        <h2 class="panel-title">
          {{ t("about.capabilitiesInspector") }} ({{ connection.capabilities.length }})
        </h2>
        <div class="row-wrap">
          <input
            v-model="search"
            type="search"
            class="input"
            style="width: 220px"
            :placeholder="t('about.capabilitiesSearch')"
          />
          <div style="width: 150px">
            <UiSelect
              :model-value="statusFilter"
              :options="statusOptions"
              size="sm"
              @update:model-value="(val) => { statusFilter = val as typeof statusFilter; }"
            />
          </div>
        </div>
      </div>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>{{ t("about.colCapability") }}</th>
              <th>{{ t("about.colStatus") }}</th>
              <th>{{ t("about.colReason") }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="cap in filteredCapabilities" :key="cap.id">
              <td class="mono text-xs" style="font-weight: 600">{{ cap.id }}</td>
              <td><StatusBadge :status="cap.status" /></td>
              <td class="text-xs text-secondary">{{ formatReason(cap.reason) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  </div>
</template>
