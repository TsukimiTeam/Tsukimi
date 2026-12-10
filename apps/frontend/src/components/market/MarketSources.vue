<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { MarketSource, MarketSourceInput } from "@tsukimi/types";
import { useConnectionStore } from "@/stores/connection";
import { newIdempotencyKey } from "@/utils/format";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";

defineProps<{ sources: MarketSource[]; configured: boolean; busy: boolean }>();
const emit = defineEmits<{ changed: []; sync: [id: string] }>();
const { t: translate } = useI18n();
const connection = useConnectionStore();
const draft = ref<MarketSourceInput | null>(null);
const pending = ref<{ action: "save" | "remove" | "clear"; id: string } | null>(null);
const saving = ref(false);
const error = ref<unknown>(null);

function edit(source?: MarketSource): void {
  draft.value = source ? { id: source.id, kind: source.kind === "json" ? "json" : "guoba", location: source.location, branch: source.branch, channel: source.channel, enabled: source.enabled, ttlSeconds: source.ttlSeconds, confirmed: true }
    : { kind: "guoba", location: "", branch: "main", channel: "auto", enabled: true, ttlSeconds: 21600, confirmed: true };
}

async function confirm(): Promise<void> {
  if (!pending.value) return;
  saving.value = true;
  error.value = null;
  try {
    const client = connection.getClient();
    const { action, id } = pending.value;
    if (action === "save" && draft.value) await client.setMarketSource(draft.value, newIdempotencyKey());
    if (action === "remove") await client.removeMarketSource({ sourceId: id, confirmed: true }, newIdempotencyKey());
    if (action === "clear") await client.clearMarketCache({ sourceId: id, confirmed: true }, newIdempotencyKey());
    pending.value = null;
    draft.value = null;
    emit("changed");
  } catch (failure) { error.value = failure; } finally { saving.value = false; }
}

function date(value: number | null): string { return value === null ? "—" : new Date(value).toLocaleString(); }
</script>

<template>
  <section class="stack" aria-labelledby="market-sources-title">
    <div class="row-between"><h2 id="market-sources-title" class="panel-title">{{ translate("market.sources") }}</h2><button v-if="connection.hasCapability('plugins.sourceManagement')" class="btn btn-sm" type="button" @click="edit()">{{ translate("market.addSource") }}</button></div>
    <div class="banner banner-info">{{ translate(configured ? "market.registryConfigured" : "market.registryPending") }}</div>
    <ErrorBanner v-if="error" :error="error" />
    <article v-for="source in sources" :key="source.id" class="panel panel-body stack-sm">
      <header class="row-between"><h3 class="panel-title">{{ source.id === 'community' ? translate('market.community') : source.id === 'maintainer' ? translate('market.maintainer') : source.id === 'personal' ? translate('market.personal') : source.id === 'installed' ? translate('market.installed') : translate('market.custom') }}</h3><span class="badge" :class="{ 'badge-dashed': !source.enabled }">{{ source.enabled ? translate('market.enabled') : translate('actions.disable') }}</span></header>
      <p class="text-xs mono market-source-url">{{ source.location || source.id }}</p>
      <div class="kv-grid text-xs">
        <span class="kv-key">{{ translate('market.channel') }}</span><span>{{ source.channel }}</span>
        <span class="kv-key">{{ translate('market.sourceCount') }}</span><span>{{ source.count }}</span>
        <span class="kv-key">{{ translate('market.lastSuccess') }}</span><span>{{ date(source.lastSuccess) }}</span>
        <span class="kv-key">{{ translate('market.ttl') }}</span><span>{{ source.ttlSeconds }}</span>
      </div>
      <p v-if="source.error" class="text-warn text-xs mono">{{ source.error }}</p>
      <details v-if="source.documents.length"><summary>{{ translate('market.documents') }}</summary><pre class="code-block text-xs">{{ JSON.stringify(source.documents, null, 2) }}</pre></details>
      <div v-if="source.kind !== 'personal'" class="row-wrap">
        <button v-if="connection.hasCapability('plugins.sync') && source.enabled && (source.id === 'community' || connection.isLocalIpc)" class="btn btn-sm" type="button" :disabled="busy" @click="emit('sync', source.id)">{{ translate('market.syncSource') }}</button>
        <template v-if="connection.hasCapability('plugins.sourceManagement')">
          <button v-if="source.kind !== 'maintainer'" class="btn btn-sm" type="button" @click="edit(source)">{{ translate('actions.edit') }}</button>
          <button class="btn btn-sm" type="button" @click="pending = { action: 'clear', id: source.id }">{{ translate('market.clearCache') }}</button>
          <button v-if="source.id !== 'community' && source.id !== 'maintainer'" class="btn btn-sm btn-danger" type="button" @click="pending = { action: 'remove', id: source.id }">{{ translate('actions.delete') }}</button>
        </template>
      </div>
    </article>
    <form v-if="draft" class="panel panel-body stack" @submit.prevent="pending = { action: 'save', id: draft.id ?? 'new source' }">
      <div class="field"><label for="index-kind">{{ translate('market.sourceKind') }}</label><select id="index-kind" v-model="draft.kind" class="select" :disabled="draft.id === 'community'"><option value="guoba">GUOBA Markdown</option><option value="json">JSON Registry</option></select></div>
      <div class="field"><label for="index-url">{{ translate('market.indexLocation') }}</label><input id="index-url" v-model="draft.location" class="input mono" required type="url" :readonly="draft.id === 'community'" /></div>
      <div class="row-wrap"><div class="field"><label for="index-branch">{{ translate('market.branch') }}</label><input id="index-branch" v-model="draft.branch" class="input" required :readonly="draft.id === 'community'" /></div><div class="field"><label for="index-ttl">{{ translate('market.ttl') }}</label><input id="index-ttl" v-model.number="draft.ttlSeconds" type="number" min="900" max="604800" class="input" required /></div></div>
      <div v-if="draft.id === 'community'" class="field"><label for="index-channel">{{ translate('market.channel') }}</label><select id="index-channel" v-model="draft.channel" class="select"><option value="auto">Auto</option><option value="github">GitHub</option><option value="gitee">Gitee</option></select></div>
      <label class="checkbox-row"><input v-model="draft.enabled" type="checkbox" />{{ translate('market.enabled') }}</label>
      <div class="row-wrap"><button class="btn btn-primary" type="submit">{{ translate('actions.save') }}</button><button class="btn" type="button" @click="draft = null">{{ translate('actions.cancel') }}</button></div>
    </form>
    <ConfirmModal :open="pending !== null" :title="translate('market.confirmSourceChange')" :scope="pending?.id" :impact="translate('market.protectedState')" :danger="pending?.action !== 'save'" :loading="saving" @close="pending = null" @confirm="confirm" />
  </section>
</template>

<style scoped>
.market-source-url { overflow-wrap: anywhere; }
</style>
