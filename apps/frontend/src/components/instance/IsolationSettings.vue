<script setup lang="ts">
import { computed, onMounted, ref, toRaw, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { InstanceIsolation, IsolationPolicy } from "@tsukimi/types";
import { useConnectionStore } from "@/stores/connection";
import { newIdempotencyKey } from "@/utils/format";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";

const props = defineProps<{ instanceId: string }>();
const { t } = useI18n();
const connection = useConnectionStore();
const current = ref<InstanceIsolation | null>(null);
const policy = ref<IsolationPolicy | null>(null);
const error = ref<unknown>(null);
const saving = ref(false);
const confirming = ref(false);
let generation = 0;

const modeOptions = computed<SelectOption[]>(() => [
  { value: "normal", label: t("isolation.normal") },
  { value: "isolated", label: t("isolation.isolated") },
]);

const protocolOptions: SelectOption[] = [
  { value: "tcp", label: "TCP" },
  { value: "udp", label: "UDP" },
];

async function load(): Promise<void> {
  const request = ++generation;
  confirming.value = false;
  current.value = null;
  policy.value = null;
  error.value = null;
  try {
    const value = await connection.getClient().instanceIsolation(props.instanceId);
    if (request !== generation) return;
    current.value = value;
    policy.value = structuredClone(value.policy);
  } catch (failure) { if (request === generation) error.value = failure; }
}

async function save(): Promise<void> {
  if (!current.value || !policy.value) return;
  saving.value = true;
  error.value = null;
  const id = props.instanceId;
  const request = generation;
  try {
    const value = await connection.getClient().updateInstanceIsolation(id, {
      revision: current.value.revision, policy: structuredClone(toRaw(policy.value)), confirmed: true,
    }, newIdempotencyKey());
    if (request !== generation) return;
    current.value = value;
    policy.value = structuredClone(value.policy);
    confirming.value = false;
  } catch (failure) { if (request === generation) error.value = failure; }
  finally { saving.value = false; }
}

watch(() => [props.instanceId, connection.scopeKey], load);
onMounted(load);
</script>

<template>
  <section class="panel panel-body stack" :aria-label="t('isolation.title')">
    <h3 class="panel-title">{{ t("isolation.title") }}</h3>
    <ErrorBanner v-if="error" :error="error" @resync="load" @retry="load" />
    <template v-if="policy && current">
      <div class="field">
        <span class="field-label">{{ t("isolation.mode") }}</span>
        <UiSelect
          :model-value="policy.mode"
          :options="modeOptions"
          :disabled="saving"
          :aria-label="t('isolation.mode')"
          @update:model-value="(val) => { if (policy) policy.mode = val as IsolationPolicy['mode']; }"
        />
      </div>
      <template v-if="policy.mode === 'isolated'">
        <p class="text-sm text-warn" role="status">{{ current.capabilities.backend }} · {{ t("isolation.blocked") }}</p>
        <p class="text-sm text-secondary">{{ t("isolation.authorizedData") }}</p>
        <label class="row"><input v-model="policy.network.internet" type="checkbox" />{{ t("isolation.internet") }}</label>
        <fieldset v-for="kind in (['lan', 'host'] as const)" :key="kind" class="stack-sm">
          <legend>{{ t(`isolation.${kind}`) }}</legend>
          <div v-for="(endpoint, index) in policy.network[kind]" :key="index" class="row-wrap">
            <input v-model="endpoint.address" class="input" :aria-label="t('isolation.address')" />
            <div style="width: 108px">
              <UiSelect
                :model-value="endpoint.protocol"
                :options="protocolOptions"
                size="sm"
                :aria-label="t('isolation.protocol')"
                @update:model-value="(val) => { endpoint.protocol = val as 'tcp' | 'udp'; }"
              />
            </div>
            <input v-model.number="endpoint.port" class="input" type="number" min="1" max="65535" :aria-label="t('isolation.port')" />
            <button class="btn btn-sm" type="button" @click="policy.network[kind].splice(index, 1)">{{ t("isolation.remove") }}</button>
          </div>
          <button class="btn btn-sm" type="button" @click="policy.network[kind].push({ address: '', protocol: 'tcp', port: 443 })">{{ t("isolation.addEndpoint") }}</button>
        </fieldset>
        <fieldset class="stack-sm">
          <legend>{{ t("isolation.inbound") }}</legend>
          <div v-for="(mapping, index) in policy.network.inbound" :key="index" class="row-wrap">
            <input v-model="mapping.listenAddress" class="input" :aria-label="t('isolation.address')" />
            <div style="width: 108px">
              <UiSelect
                :model-value="mapping.protocol"
                :options="protocolOptions"
                size="sm"
                :aria-label="t('isolation.protocol')"
                @update:model-value="(val) => { mapping.protocol = val as 'tcp' | 'udp'; }"
              />
            </div>
            <input v-model.number="mapping.hostPort" class="input" type="number" min="1" max="65535" :aria-label="t('isolation.hostPort')" />
            <input v-model.number="mapping.guestPort" class="input" type="number" min="1" max="65535" :aria-label="t('isolation.guestPort')" />
            <button class="btn btn-sm" type="button" @click="policy.network.inbound.splice(index, 1)">{{ t("isolation.remove") }}</button>
          </div>
          <button class="btn btn-sm" type="button" @click="policy.network.inbound.push({ listenAddress: '127.0.0.1', protocol: 'tcp', hostPort: 8080, guestPort: 8080 })">{{ t("isolation.addMapping") }}</button>
        </fieldset>
        <fieldset class="stack-sm">
          <legend>{{ t("isolation.directories") }}</legend>
          <div v-for="(grant, index) in policy.directories" :key="index" class="row-wrap">
            <input v-model="grant.path" class="input" :aria-label="t('isolation.path')" />
            <label class="row"><input v-model="grant.writable" type="checkbox" />{{ t("isolation.writable") }}</label>
            <button class="btn btn-sm" type="button" @click="policy.directories.splice(index, 1)">{{ t("isolation.remove") }}</button>
          </div>
          <button class="btn btn-sm" type="button" @click="policy.directories.push({ path: '', writable: false })">{{ t("isolation.addDirectory") }}</button>
        </fieldset>
      </template>
      <p class="text-xs text-secondary">{{ t("isolation.stopped") }}</p>
      <div>
        <button class="btn" type="button" :disabled="saving" @click="confirming = true">{{ t("isolation.save") }}</button>
      </div>
    </template>
    <ConfirmModal :open="confirming" :title="t('isolation.save')" :impact="t('isolation.changeImpact')" :loading="saving" @close="confirming = false" @confirm="save" />
  </section>
</template>
