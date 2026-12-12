<script setup lang="ts">
import { useI18n } from "vue-i18n";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useProtectionStore } from "@/stores/protection";
const { t } = useI18n();
const protection = useProtectionStore();
function toggle(event: Event) {
  const checkbox = event.target as HTMLInputElement;
  const requested = checkbox.checked;
  checkbox.checked = protection.automatic === true;
  void protection.changeAutomatic(requested);
}
</script>
<template>
  <section class="panel panel-body stack">
    <h2 class="panel-title">{{ t("protection.title") }}</h2>
    <UiTooltip :text="protection.automatic === null ? t('common.capabilityUnavailable') : undefined">
      <label class="checkbox-row">
        <input type="checkbox" :checked="protection.automatic === true" :disabled="protection.automatic === null || protection.busy" @change="toggle" />
        {{ t("protection.automatic") }}
      </label>
    </UiTooltip>
    <p class="field-hint">{{ t("protection.behavior") }}</p>
    <p v-if="protection.automatic !== null && !protection.configured" class="text-sm">{{ t("protection.unconfigured") }}</p>
    <ErrorBanner v-if="protection.error" :error="protection.error" @retry="protection.refresh" />
    <h3 class="panel-title">{{ t("protection.history") }}</h3>
    <p v-if="!protection.items.length && protection.automatic !== null" class="text-secondary">{{ t("protection.empty") }}</p>
    <div v-for="finding in protection.items" :key="finding.id" class="row-between">
      <div class="stack-sm">
        <strong>{{ finding.pluginName }}</strong>
        <span class="text-sm">{{ finding.instanceName }} {{ finding.path }}</span>
        <span>{{ t("protection.states." + finding.state) }} {{ finding.withdrawn ? t("protection.withdrawn") : "" }}</span>
      </div>
      <button type="button" class="btn btn-sm" @click="protection.selected = finding.id">{{ t("protection.review") }}</button>
    </div>
  </section>
</template>
