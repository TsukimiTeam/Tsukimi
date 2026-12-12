<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import { actionsFor, type ProtectionAction, useProtectionStore } from "@/stores/protection";
import { useWorkspaceStore } from "@/stores/workspace";

const { t } = useI18n();
const protection = useProtectionStore();
const workspace = useWorkspaceStore();
const choice = ref<ProtectionAction>("acknowledge");
const finding = computed(() => protection.current);
const options = computed(() => finding.value ? actionsFor(finding.value) : []);
const selectOptions = computed<SelectOption[]>(() =>
  options.value.map((action) => ({ value: action, label: t("protection.actions." + action) })),
);
watch(() => [protection.enabled, workspace.protectionRevision], () => { void protection.refresh(); }, { immediate: true });
watch(() => [finding.value?.id, finding.value?.state, finding.value?.withdrawn], () => { choice.value = "acknowledge"; });
function close() {
  if (finding.value) void protection.act(finding.value, "acknowledge");
}
</script>

<template>
  <ConfirmModal
    v-if="protection.enabled && finding" :key="finding.id" open
    :title="t(finding.withdrawn ? 'protection.withdrawn' : finding.state === 'identity_required' ? 'protection.identityTitle' : 'protection.alert')"
    :description="finding.reason" :scope="[finding.pluginName, finding.instanceName, finding.path, finding.version].filter(Boolean).join(' · ')"
    :impact="t('protection.states.' + finding.state)" :danger="choice !== 'acknowledge'" :loading="protection.busy"
    :cancel-label="t('protection.close')" :confirm-label="t('protection.actions.' + choice)"
    @close="close" @confirm="protection.act(finding, choice)"
  >
    <p class="text-sm"><strong>{{ finding.registryId }} / {{ finding.advisoryId }}</strong><br>{{ finding.evidence }}</p>
    <div v-if="options.length > 1" class="field">
      <span class="field-label">{{ t("protection.select") }}</span>
      <UiSelect
        :model-value="choice"
        :options="selectOptions"
        :disabled="protection.busy"
        :aria-label="t('protection.select')"
        @update:model-value="(val) => { choice = val as ProtectionAction; }"
      />
    </div>
    <ErrorBanner v-if="protection.error" :error="protection.error" compact @retry="protection.refresh" />
  </ConfirmModal>
</template>
