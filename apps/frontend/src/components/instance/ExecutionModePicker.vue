<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ExecutionMode, IsolationCapabilities } from "@tsukimi/types";
import { useConnectionStore } from "@/stores/connection";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";

const model = defineModel<ExecutionMode | null>({ required: true });
const { t } = useI18n();
const connection = useConnectionStore();
const capabilities = ref<IsolationCapabilities | null>(null);
const error = ref<unknown>(null);
onMounted(async () => {
  if (!connection.isLocalIpc || !connection.hasCapability("instance.isolationPolicy")) return;
  try { capabilities.value = await connection.getClient().isolationCapabilities(); }
  catch (failure) { error.value = failure; }
});
</script>

<template>
  <fieldset class="panel-subtle panel-body stack-sm">
    <legend>{{ t("isolation.mode") }}</legend>
    <label class="row"><input v-model="model" type="radio" value="normal" />{{ t("isolation.normal") }}</label>
    <label class="row"><input v-model="model" type="radio" value="isolated" :disabled="!connection.hasCapability('instance.isolationPolicy')" />{{ t("isolation.isolated") }}</label>
    <p class="text-sm text-secondary">{{ t(model === 'isolated' ? 'isolation.authorizedData' : 'isolation.normalHint') }}</p>
    <p v-if="model === 'isolated' && !capabilities?.available" class="text-sm text-warn" role="status">{{ t("isolation.blocked") }} · {{ capabilities?.backend }}</p>
    <ErrorBanner v-if="error" :error="error" />
  </fieldset>
</template>
