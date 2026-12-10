<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import { useRouter, useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { MarketItem, MarketPage, MarketSources as SourcePage, MarketTarget, MarketVersion, MarketChangePlan, MarketTrust, PluginAction, Task } from "@tsukimi/types";
import { Store, RefreshCw, ShieldCheck, ShieldAlert, Star } from "lucide-vue-next";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { newIdempotencyKey } from "@/utils/format";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import MarketSources from "./MarketSources.vue";
import TrustDetails from "./TrustDetails.vue";

const { t: translate } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const router = useRouter();
const route = useRoute();
const items = shallowRef<MarketItem[]>([]);
const sources = shallowRef<SourcePage>({ items: [], registryConfigured: false });
const more = ref(false);
const cursor = ref(0);
const search = ref("");
const category = ref("");
const origin = ref("");
const type = ref<"" | "git" | "javascript">("");
const trustMode = ref<"" | "repository" | "branch" | "commit" | "file_hash">("");
const verified = ref<"" | "true" | "false">("");
const installed = ref<"" | "true">("");
const framework = ref<"" | "miao" | "trss" | "unknown">("");
const loading = ref(false);
const busy = ref(false);
const error = ref<unknown>(null);
const lastTask = shallowRef<Task | null>(null);
const settingsOpen = ref(false);
const personalOpen = ref(false);
const selected = shallowRef<MarketItem | null>(null);
const target = shallowRef<MarketTarget | null>(null);
const discoveredVersions = shallowRef<MarketVersion[]>([]);
const activePlan = shallowRef<MarketChangePlan | null>(null);
const trustDialog = shallowRef<MarketTrust | null>(null);
const instanceId = ref("");
const versionKind = ref<"latest" | "branch" | "tag" | "commit">("latest");
const version = ref("");
const directory = ref("");
const mirror = ref("");
const consent = ref(false);
const dependencies = ref(false);
const trustedOnly = ref(false);
const personalName = ref("");
const personalUrl = ref("");
const personalJs = ref(false);
const personalDescription = ref("");
const personalCategories = ref("other");
const note = ref("");
const favorite = ref(false);
const personalTrust = ref(false);
let generation = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
const categories = ["recommended", "function", "game", "wordGame", "javascript"];
const cached = computed(() => sources.value.items.some((source) => source.documents.length > 0));
const canPlan = computed(() => connection.hasCapability("plugins.lifecycle") && connection.isLocalIpc && !!instanceId.value && consent.value && selectedInstallable.value);
const modeLabels: Record<string, string> = { repository: "repositoryTrust", branch: "branchTrust", commit: "commitTrust", file_hash: "fileTrust" };

function sourceLabel(source: string): string { return translate(`market.${source === "community" ? "community" : source === "maintainer" ? "maintainer" : source === "personal" ? "personal" : source === "installed" ? "installed" : "custom"}`); }
function trustLabel(trust: MarketTrust): string { return translate(`market.${trust.state}`) + (trust.state === "verified" && trust.mode ? ` · ${translate(`market.${modeLabels[trust.mode]}`)}` : ""); }
function installedOn(item: MarketItem, instance?: string): boolean { return item.installations.some((entry) => (!instance || entry.instanceId === instance) && entry.receipt && typeof entry.receipt === "object" && !Array.isArray(entry.receipt) && entry.receipt.state !== "uninstalled"); }

async function load(append = false): Promise<void> {
  const current = ++generation;
  const scope = connection.scopeKey;
  loading.value = true;
  error.value = null;
  try {
    const page: MarketPage = await connection.getClient().marketPlugins({ after: append ? cursor.value : 0, limit: 24, search: search.value, category: category.value, source: origin.value, ...(type.value ? { type: type.value } : {}), ...(verified.value ? { verified: verified.value } : {}), ...(trustMode.value ? { trustMode: trustMode.value } : {}), ...(framework.value ? { framework: framework.value } : {}), ...(installed.value && connection.isLocalIpc ? { installed: installed.value } : {}) });
    if (current !== generation || scope !== connection.scopeKey) return;
    items.value = append ? [...items.value, ...page.items.filter((item) => !items.value.some((old) => old.id === item.id))] : page.items;
    cursor.value = page.cursor;
    more.value = page.hasMore;
    const refreshedSources = await connection.getClient().marketSources();
    if (current === generation && scope === connection.scopeKey) sources.value = refreshedSources;
  } catch (failure) { if (current === generation && scope === connection.scopeKey) error.value = failure; }
  finally { if (current === generation) loading.value = false; }
}

async function follow(taskId: string): Promise<Task> {
  const scope = connection.scopeKey;
  const finished = await workspace.followTask(taskId, { onProgress: (task) => { if (scope === connection.scopeKey) lastTask.value = task; } });
  if (scope !== connection.scopeKey) throw new Error("Connection scope changed");
  lastTask.value = finished;
  if (finished.state !== "succeeded") throw finished.error ?? new Error(finished.state);
  return finished;
}

async function sync(id = "community"): Promise<void> {
  const scope = connection.scopeKey;
  let failure: unknown = null;
  busy.value = true;
  error.value = null;
  try { await follow((await connection.getClient().syncMarketSource({ sourceId: id, confirmed: true }, newIdempotencyKey())).taskId); }
  catch (problem) { failure = problem; }
  finally { busy.value = false; if (scope === connection.scopeKey) { await load(); if (failure && scope === connection.scopeKey) error.value = failure; } }
}

async function syncAll(): Promise<void> {
  const scope = connection.scopeKey;
  for (const source of sources.value.items.filter((source) => source.enabled && source.kind !== "personal" && (source.id === "community" || connection.isLocalIpc))) {
    if (scope !== connection.scopeKey) break;
    await sync(source.id);
  }
}

async function inspect(item: MarketItem): Promise<void> {
  const scope = connection.scopeKey;
  selected.value = item;
  pluginSourceId.value = "primary";
  target.value = null;
  discoveredVersions.value = [];
  consent.value = false;
  versionKind.value = "latest";
  version.value = "";
  directory.value = "";
  mirror.value = "";
  note.value = item.note ?? "";
  favorite.value = item.favorite;
  personalTrust.value = item.personalTrust;
  if (!instanceId.value) instanceId.value = workspace.unifiedInstances[0]?.id ?? "";
  const details = await connection.getClient().marketPlugin(item.id).catch(() => item);
  if (scope === connection.scopeKey && selected.value?.id === item.id) selected.value = details;
}

const pluginSourceId = ref("primary");
const selectedSource = computed(() => selected.value?.pluginSources?.find((source) => source.id === pluginSourceId.value));
const selectedInstallable = computed(() => selectedSource.value?.installable ?? selected.value?.installable ?? false);
watch(pluginSourceId, () => {
  target.value = null;
  activePlan.value = null;
  discoveredVersions.value = [];
  versionKind.value = "latest";
  version.value = "";
  mirror.value = "";
  consent.value = false;
});

async function resolveTarget(): Promise<void> {
  if (!selected.value) return;
  const id = selected.value.id;
  const scope = connection.scopeKey;
  const kind = versionKind.value;
  const reference = version.value;
  const sourceId = pluginSourceId.value;
  target.value = null;
  busy.value = true;
  error.value = null;
  try {
    const finished = await follow((await connection.getClient().resolveMarketTarget({ id, ...(selectedSource.value ? { sourceId } : {}), versionKind: kind, ...(kind !== "latest" ? { version: reference } : {}), confirmed: true }, newIdempotencyKey())).taskId);
    if (scope !== connection.scopeKey || selected.value?.id !== id || versionKind.value !== kind || version.value !== reference || pluginSourceId.value !== sourceId) return;
    target.value = finished.result as unknown as MarketTarget;
    discoveredVersions.value = target.value.versions;
    const item = await connection.getClient().marketPlugin(id);
    if (scope === connection.scopeKey && selected.value?.id === id) selected.value = item;
  } catch (failure) { target.value = null; error.value = failure; } finally { busy.value = false; }
}

async function planChange(action: PluginAction = "install"): Promise<void> {
  if (!selected.value || !canPlan.value) return;
  busy.value = true;
  error.value = null;
  try {
    const finished = await follow((await connection.getClient().planMarketPluginChange(instanceId.value, { marketId: selected.value.id, ...(selectedSource.value ? { sourceId: pluginSourceId.value } : {}), action, versionKind: versionKind.value, ...(versionKind.value !== "latest" ? { version: version.value } : {}), ...(directory.value ? { directory: directory.value } : {}), ...(mirror.value ? { mirror: mirror.value } : {}), installDependencies: dependencies.value, trustedOnly: trustedOnly.value, confirmed: true, confirmedUnknownCompatibility: consent.value }, newIdempotencyKey())).taskId);
    activePlan.value = finished.result as unknown as MarketChangePlan;
    selected.value = null;
  } catch (failure) { error.value = failure; } finally { busy.value = false; }
}

async function apply(): Promise<void> {
  if (!activePlan.value) return;
  busy.value = true;
  error.value = null;
  try {
    await follow((await connection.getClient().applyMarketPluginChange(instanceId.value, { planId: activePlan.value.planId, confirmed: true }, newIdempotencyKey())).taskId);
    activePlan.value = null;
    await load();
  } catch (failure) { error.value = failure; } finally { busy.value = false; }
}

async function retry(): Promise<void> {
  if (!lastTask.value) return;
  busy.value = true;
  error.value = null;
  try {
    const finished = await follow((await connection.getClient().retryTask(lastTask.value.id, {}, newIdempotencyKey())).taskId);
    if (finished.kind === "instance.marketPluginPlan") activePlan.value = finished.result as unknown as MarketChangePlan;
    if (finished.kind === "market.resolve") target.value = finished.result as unknown as MarketTarget;
    await load();
  } catch (failure) { error.value = failure; } finally { busy.value = false; }
}

async function savePreference(): Promise<void> {
  if (!selected.value) return;
  try { await connection.getClient().setMarketPreference({ id: selected.value.id, favorite: favorite.value, personalTrust: personalTrust.value, note: note.value }, newIdempotencyKey()); await load(); }
  catch (failure) { error.value = failure; }
}

async function addPersonal(): Promise<void> {
  busy.value = true;
  error.value = null;
  try {
    await connection.getClient().addPersonalPlugin({ name: personalName.value, url: personalUrl.value, javascript: personalJs.value, description: personalDescription.value, categories: personalCategories.value.split(",").map((value) => value.trim()).filter(Boolean), confirmed: true }, newIdempotencyKey());
    personalOpen.value = false;
    await load();
  } catch (failure) { error.value = failure; } finally { busy.value = false; }
}

function reset(): void { search.value = ""; category.value = ""; origin.value = ""; type.value = ""; verified.value = ""; trustMode.value = ""; installed.value = ""; framework.value = ""; }
watch([search, category, origin, type, verified, trustMode, installed, framework], () => { if (timer) clearTimeout(timer); timer = setTimeout(() => { void load(); }, 220); });
watch([versionKind, version], () => { target.value = null; });
watch(() => connection.scopeKey, () => { generation++; items.value = []; sources.value = { items: [], registryConfigured: false }; selected.value = null; activePlan.value = null; target.value = null; lastTask.value = null; void load(); });
onMounted(async () => { await load(); if (typeof route.query.plugin === "string" && /^[a-f0-9]{64}$/.test(route.query.plugin)) { try { await inspect(await connection.getClient().marketPlugin(route.query.plugin)); } catch (failure) { error.value = failure; } } });
onBeforeUnmount(() => { generation++; if (timer) clearTimeout(timer); });
</script>

<template>
  <div class="page-shell">
    <header class="page-header"><div class="page-header-main"><h1 class="page-title">{{ translate('market.title') }}</h1><p class="page-subtitle">{{ translate('market.subtitle') }}</p></div><div class="page-actions"><button v-if="connection.hasCapability('plugins.sync')" class="btn btn-primary" type="button" :disabled="busy" @click="syncAll"><RefreshCw :size="14" />{{ translate('market.sync') }}</button><button class="btn" type="button" @click="settingsOpen = !settingsOpen">{{ translate('market.sources') }}</button><button v-if="connection.hasCapability('plugins.customSources')" class="btn" type="button" @click="personalOpen = true">{{ translate('market.addPersonal') }}</button></div></header>
    <div class="banner banner-info"><ShieldAlert :size="16" /><span>{{ translate('market.customSourcesNote') }}</span></div>
    <ErrorBanner v-if="error" :error="error" />
    <TaskProgressCard v-if="lastTask" :task="lastTask" compact />
    <button v-if="lastTask && ['failed', 'cancelled', 'interrupted'].includes(lastTask.state)" class="btn btn-sm" type="button" :disabled="busy" @click="retry">{{ translate('market.retry') }}</button>
    <MarketSources v-if="settingsOpen" :sources="sources.items" :configured="sources.registryConfigured" :busy="busy" @sync="sync" @changed="load()" />
    <p class="text-xs text-muted">{{ translate(cached ? 'market.cachedNotice' : 'market.noCache') }}</p>
    <section class="panel panel-body stack-sm" :aria-label="translate('market.view')">
      <input id="market-search" v-model="search" type="search" class="input" :aria-label="translate('market.searchPlaceholder')" :placeholder="translate('market.searchPlaceholder')" />
      <div class="row-wrap">
        <select id="market-category" v-model="category" class="select" :aria-label="translate('market.allCategories')"><option value="">{{ translate('market.allCategories') }}</option><option v-for="entry in categories" :key="entry" :value="entry">{{ translate(`market.categories.${entry}`) }}</option></select>
        <select id="market-source" v-model="origin" class="select" :aria-label="translate('market.allSources')"><option value="">{{ translate('market.allSources') }}</option><option v-for="source in sources.items" :key="source.id" :value="source.id">{{ sourceLabel(source.id) }}</option></select>
        <select id="market-type" v-model="type" class="select" :aria-label="translate('market.allTypes')"><option value="">{{ translate('market.allTypes') }}</option><option value="git">Git</option><option value="javascript">JavaScript</option></select>
        <select id="market-framework" v-model="framework" class="select" :aria-label="translate('instances.allFrameworks')"><option value="">{{ translate('instances.allFrameworks') }}</option><option value="miao">Miao-Yunzai</option><option value="trss">TRSS-Yunzai</option><option value="unknown">{{ translate('market.unknownCompatibility') }}</option></select>
        <select id="market-verified" v-model="verified" class="select" :aria-label="translate('market.allTrust')"><option value="">{{ translate('market.allTrust') }}</option><option value="true">{{ translate('market.verified') }}</option><option value="false">{{ translate('market.unverified') }}</option></select>
        <select id="market-mode" v-model="trustMode" class="select" :aria-label="translate('market.trustMode')"><option value="">{{ translate('market.trustMode') }}</option><option v-for="(key, mode) in modeLabels" :key="mode" :value="mode">{{ translate(`market.${key}`) }}</option></select>
        <label v-if="connection.isLocalIpc" class="checkbox-row"><input :checked="installed === 'true'" type="checkbox" @change="installed = installed === 'true' ? '' : 'true'" />{{ translate('market.installed') }}</label>
        <button class="btn btn-sm" type="button" @click="reset">{{ translate('market.reset') }}</button>
      </div>
    </section>
    <EmptyState v-if="!items.length && !loading" :icon="Store" :title="translate('market.noMatches')" :description="cached ? translate('market.reset') : translate('market.noCache')" />
    <div class="grid-2">
      <article v-for="item in items" :key="item.id" class="panel panel-body stack market-card" :data-market-id="item.id">
        <header class="row-between"><h2 class="panel-title">{{ item.name }}</h2><span class="badge">{{ item.type === 'javascript' ? 'JS' : 'Git' }}</span></header>
        <p class="text-sm text-secondary market-description">{{ item.description }}</p>
        <p class="text-xs text-muted">{{ item.authors.map((author) => author.text).join(' · ') || '—' }}</p>
        <div class="row-wrap"><span v-for="entry in item.categories" :key="entry" class="badge">{{ categories.includes(entry) ? translate(`market.categories.${entry}`) : entry }}</span><span v-for="source in [...new Set(item.origins.map((origin) => origin.source))]" :key="source" class="text-xs text-muted">{{ sourceLabel(source) }}</span></div>
        <p class="text-xs text-muted mono market-path">{{ item.coordinate?.repository ?? item.homepage ?? '—' }}</p>
        <div class="row-wrap"><button v-if="item.trust.state === 'verified' || item.trust.records.length || item.trust.revocations.length" class="badge market-trust-button" :class="{ 'badge-ok': item.trust.state === 'verified', 'badge-dashed': item.trust.state !== 'verified' }" type="button" @click="trustDialog = item.trust"><ShieldCheck :size="12" />{{ trustLabel(item.trust) }}</button><span v-if="installedOn(item)" class="badge">{{ translate('market.installed') }}</span><span v-if="item.personalTrust" class="badge badge-dashed">{{ translate('market.personalTrust') }}</span><Star v-if="item.favorite" :size="14" :aria-label="translate('market.favorite')" /></div>
        <footer class="row-between"><span class="text-xs text-muted">{{ translate('market.unknownCompatibility') }}</span><button class="btn btn-sm" type="button" :disabled="busy" @click="inspect(item)">{{ translate('market.details') }}</button></footer>
      </article>
    </div>
    <div class="row-between"><span class="text-xs text-muted">{{ translate('market.showing', { count: items.length }) }}</span><button v-if="more" type="button" class="btn" :disabled="loading" @click="load(true)">{{ translate('market.showMore') }}</button></div>
    <ConfirmModal :open="selected !== null" :title="selected?.name ?? translate('market.details')" :scope="selected?.coordinate?.repository" :confirm-label="translate('actions.close')" size="lg" @close="selected = null" @confirm="selected = null">
      <div v-if="selected" class="stack">
        <div v-if="selected.pluginSources && selected.pluginSources.length > 1" class="field">
          <label for="market-plugin-source">{{ translate('market.installSource') }}</label>
          <select id="market-plugin-source" v-model="pluginSourceId" class="select" :disabled="busy">
            <option v-for="source in selected.pluginSources" :key="source.id" :value="source.id">{{ source.id }} · {{ source.coordinate.repository }}</option>
          </select>
          <p class="field-hint">{{ translate('market.sourceReview') }}</p>
          <StatusBadge v-if="selectedSource" :status="selectedSource.trust.state" :label="trustLabel(selectedSource.trust)" />
        </div>
        <div v-if="selectedSource?.risk" class="stack-sm" data-source-risk>
          <p class="text-xs" :class="selectedSource.risk.state === 'blocked' ? 'text-danger' : 'text-muted'">{{ translate(`market.sourceRiskStates.${selectedSource.risk.state}`) }}</p>
          <p v-for="advisory in selectedSource.risk.advisories" :key="`${advisory.registryId}:${advisory.id}`" class="text-xs text-danger">{{ advisory.reason }} · {{ advisory.evidence }}</p>
        </div>
        <ErrorBanner v-if="error" :error="error" />
        <p>{{ selected.description }}</p><span class="text-xs mono market-path">{{ selected.coordinate?.path }}</span>
        <div class="row-wrap"><a v-for="author in selected.authors.filter((author) => author.url)" :key="author.url" :href="author.url" target="_blank" rel="noopener noreferrer">{{ author.text }}</a><a v-if="selected.homepage" :href="selected.homepage" target="_blank" rel="noopener noreferrer">{{ translate('market.originalSource') }}</a></div>
        <details><summary>{{ translate('market.provenance') }} · {{ selected.fieldSource }}</summary><pre class="code-block text-xs">{{ JSON.stringify(selected.origins, null, 2) }}</pre></details>
        <details v-if="selected.conflicts.length"><summary>{{ translate('market.conflicts') }}</summary><pre class="code-block text-xs">{{ JSON.stringify(selected.conflicts, null, 2) }}</pre></details>
        <p class="text-xs text-warn">{{ translate('market.unknownCompatibility') }}</p>
        <p v-if="selected.metadata.installNotes" class="text-xs text-secondary">{{ selected.metadata.installNotes }}</p>
        <p v-for="risk in selected.metadata.risks" :key="risk" class="text-xs text-danger">{{ risk }}</p>
        <details v-if="selected.metadata.environment.length || selected.metadata.compatibilityNotes.length"><summary>{{ translate('instances.framework') }}</summary><pre class="code-block text-xs">{{ JSON.stringify({ environment: selected.metadata.environment, notes: selected.metadata.compatibilityNotes }, null, 2) }}</pre></details>
        <div v-if="connection.isLocalIpc && selected.type === 'git' && selected.fieldSource === 'maintainer' && (selectedSource?.mirrors ?? selected.metadata.mirrors).length" class="field"><label for="market-install-mirror">{{ translate('market.channel') }}</label><select id="market-install-mirror" v-model="mirror" class="select"><option value="">{{ translate('market.originalSource') }}</option><option v-for="url in (selectedSource?.mirrors ?? selected.metadata.mirrors)" :key="url" :value="url">{{ url }}</option></select></div>
        <div v-if="connection.hasCapability('plugins.sync')" class="row-wrap"><select id="market-version-kind" v-model="versionKind" class="select" :disabled="busy" :aria-label="translate('market.versions')"><option value="latest">{{ translate('market.latest') }}</option><option value="branch">{{ translate('market.branch') }}</option><option value="tag">{{ translate('market.tag') }}</option><option value="commit">{{ translate('market.commit') }}</option></select><input v-if="versionKind !== 'latest'" v-model="version" class="input mono" :disabled="busy" :aria-label="translate(`market.${versionKind}`)" list="market-versions" /><datalist id="market-versions"><option v-for="entry in discoveredVersions.filter((entry) => versionKind === 'commit' || entry.kind === versionKind)" :key="`${entry.kind}:${entry.name}`" :value="versionKind === 'commit' ? entry.commit : entry.name" /></datalist><button class="btn" type="button" :disabled="busy || !selectedInstallable || (versionKind !== 'latest' && !version)" @click="resolveTarget">{{ translate('market.resolve') }}</button></div>
        <div v-if="target" class="panel-subtle panel-body stack-sm"><span class="mono market-path" data-market-target-pin>{{ target.commit ?? target.sha256 }}</span><StatusBadge :status="target.trust.state" :label="trustLabel(target.trust)" /><p v-for="warning in target.warnings" :key="warning" class="text-xs text-warn">{{ warning }}</p><details v-if="target.preview !== null"><summary>{{ translate('market.preview') }}</summary><pre class="code-block text-xs">{{ target.preview }}</pre><p v-if="target.previewTruncated">{{ translate('market.truncated') }}</p></details></div>
        <p v-if="!target && selected.trust.state === 'verified'" class="text-xs text-muted">{{ translate('market.emptyTrust') }}</p>
        <TrustDetails :trust="target?.trust ?? selectedSource?.trust ?? selected.trust" />
        <details v-if="selected.installations.length"><summary>{{ translate('market.installedVersion') }}</summary><pre class="code-block text-xs">{{ JSON.stringify(selected.installations, null, 2) }}</pre></details>
        <template v-if="connection.hasCapability('plugins.personalTrust')"><label class="checkbox-row"><input v-model="favorite" type="checkbox" />{{ translate('market.favorite') }}</label><label class="checkbox-row"><input v-model="personalTrust" type="checkbox" />{{ translate('market.personalTrust') }}</label><label class="field">{{ translate('market.note') }}<textarea v-model="note" class="textarea" maxlength="1024" /></label><button type="button" class="btn btn-sm" @click="savePreference">{{ translate('actions.save') }}</button></template>
        <template v-if="connection.isLocalIpc && connection.hasCapability('plugins.lifecycle')"><select id="market-instance" v-model="instanceId" class="select" :aria-label="translate('market.selectTargetInstance')"><option value="">{{ translate('market.selectTargetInstance') }}</option><option v-for="instance in workspace.unifiedInstances" :key="instance.id" :value="instance.id">{{ instance.name }} · {{ instance.framework }}</option></select><label v-if="selected.type === 'git' && !installedOn(selected, instanceId)" class="field">{{ translate('market.directory') }}<input v-model="directory" class="input" /></label><label class="checkbox-row"><input v-model="consent" type="checkbox" />{{ translate('market.unknownConsent') }}</label><label v-if="selected.type === 'git'" class="checkbox-row"><input v-model="dependencies" type="checkbox" />{{ translate('market.dependencies') }}</label><label class="checkbox-row"><input v-model="trustedOnly" type="checkbox" />{{ translate('market.trustedOnly') }}</label><div class="row-wrap"><button class="btn btn-primary" type="button" :disabled="busy || !canPlan" @click="planChange(installedOn(selected, instanceId) ? 'update' : 'install')">{{ translate('market.createPlan') }}</button><button class="btn" type="button" :disabled="!instanceId" @click="router.push(`/instances/${instanceId}/plugins`)">{{ translate('market.manage') }}</button></div></template>
      </div>
    </ConfirmModal>
    <ConfirmModal :open="activePlan !== null" :title="translate('market.confirmPlan')" :scope="activePlan?.review.coordinate.repository" :impact="translate('market.retained')" :danger="true" :loading="busy" size="lg" @close="activePlan = null" @confirm="apply"><pre v-if="activePlan" class="code-block text-xs">{{ JSON.stringify({ ...activePlan.review, target: activePlan.review.target ? { ...activePlan.review.target, preview: undefined } : null }, null, 2) }}</pre><ErrorBanner v-if="error" :error="error" /></ConfirmModal>
    <ConfirmModal :open="trustDialog !== null" :title="translate('market.trustDetail')" :confirm-label="translate('actions.close')" size="lg" @close="trustDialog = null" @confirm="trustDialog = null"><TrustDetails v-if="trustDialog" :trust="trustDialog" /></ConfirmModal>
    <ConfirmModal :open="personalOpen" :title="translate('market.addPersonal')" :description="translate('market.sourceRisk')" :loading="busy" @close="personalOpen = false" @confirm="addPersonal"><div class="stack"><label class="field">{{ translate('market.name') }}<input v-model="personalName" class="input" maxlength="256" /></label><label class="field">{{ translate('market.repository') }}<input v-model="personalUrl" class="input mono" type="url" /></label><label class="checkbox-row"><input v-model="personalJs" type="checkbox" />{{ translate('market.personalJs') }}</label><label class="field">{{ translate('market.description') }}<textarea v-model="personalDescription" class="textarea" /></label><label class="field">{{ translate('market.categoryList') }}<input v-model="personalCategories" class="input" /></label><ErrorBanner v-if="error" :error="error" /></div></ConfirmModal>
  </div>
</template>

<style scoped>
.market-card { min-width: 0; }
.market-description { display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; margin: 0; }
.market-path { overflow-wrap: anywhere; }
.market-trust-button { cursor: pointer; display: inline-flex; align-items: center; gap: 4px; }
.select { max-width: 100%; }
.row-wrap > .select { width: auto; }
</style>
