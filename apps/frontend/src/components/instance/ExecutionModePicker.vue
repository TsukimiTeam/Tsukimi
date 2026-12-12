<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ExecutionMode, IsolationCapabilities } from "@tsukimi/types";
import { useConnectionStore } from "@/stores/connection";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";

const model = defineModel<ExecutionMode | null>({ required: true });
const props = defineProps<{ compact?: boolean }>();
const { t } = useI18n();
const connection = useConnectionStore();
const capabilities = ref<IsolationCapabilities | null>(null);
const error = ref<unknown>(null);
onMounted(async () => {
  if (props.compact && !connection.hasCapability("instance.secureExecution")) return;
  if (!connection.isLocalIpc || !connection.hasCapability("instance.isolationPolicy")) return;
  try { capabilities.value = await connection.getClient().isolationCapabilities(); }
  catch (failure) { error.value = failure; }
});
</script>

<template>
  <label v-if="compact && !connection.hasCapability('instance.secureExecution')" class="permission-check">
    <input id="create-permission" type="checkbox" :checked="model === 'normal'" @change="model = ($event.target as HTMLInputElement).checked ? 'normal' : null" />
    <span>{{ t("setup.permission") }}</span>
  </label>
  <fieldset v-else class="panel-subtle panel-body stack-sm">
    <legend>{{ t("isolation.mode") }}</legend>
    <label class="row"><input v-model="model" type="radio" value="normal" />{{ t("isolation.normal") }}</label>
    <UiTooltip :text="!connection.hasCapability('instance.isolationPolicy') ? t('common.isolationUnavailable') : undefined">
      <label class="row"><input v-model="model" type="radio" value="isolated" :disabled="!connection.hasCapability('instance.isolationPolicy')" />{{ t("isolation.isolated") }}</label>
    </UiTooltip>
    <p class="text-sm text-secondary">{{ t(model === 'isolated' ? 'isolation.authorizedData' : 'isolation.normalHint') }}</p>
    <p v-if="model === 'isolated' && !capabilities?.available" class="text-sm text-warn" role="status">{{ t("isolation.blocked") }} · {{ capabilities?.backend }}</p>
    <ErrorBanner v-if="error" :error="error" />
  </fieldset>
</template>

<style scoped>
.permission-check { display: flex; align-items: flex-start; gap: 9px; font-size: 13px; line-height: 1.6; cursor: pointer; }
.permission-check input { flex: none; margin-top: 4px; }
</style>
