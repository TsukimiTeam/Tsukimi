<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import { useRouter, useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  MarketItem,
  MarketPage,
  MarketSources as SourcePage,
  MarketTarget,
  MarketVersion,
  MarketChangePlan,
  MarketTrust,
  PluginAction,
  Task,
} from "@tsukimi/types";
import {
  Store,
  RefreshCw,
  ShieldCheck,
  ShieldAlert,
  Star,
  Settings2,
  Plus,
  Search,
  ExternalLink,
  X,
  Download,
  CheckCircle2,
  RotateCcw,
  Sparkles,
  Wrench,
  Gamepad2,
  BookOpen,
  FileCode2,
  Award,
  PackageCheck,
  Layers,
  ChevronRight,
} from "lucide-vue-next";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { useDialogFocus } from "@/composables/useDialogFocus";
import { newIdempotencyKey } from "@/utils/format";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import EmptyState from "@/components/ui/EmptyState.vue";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import SourcePlatformIcon from "@/components/ui/SourcePlatformIcon.vue";
import MarketSources from "./MarketSources.vue";
import TrustDetails from "./TrustDetails.vue";

const { t: translate } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();
const router = useRouter();
const route = useRoute();

const items = shallowRef<MarketItem[]>([]);
const sources = shallowRef<SourcePage>({ items: [], registryConfigured: false });
const more = ref(false);
const cursor = ref(0);

// Category & compact filters
type MarketSection = "all" | "recommended" | "function" | "game" | "wordGame" | "javascript" | "official" | "installed";
const activeSection = ref<MarketSection>("all");
const search = ref("");
const origin = ref("");
const framework = ref<"" | "miao" | "trss" | "unknown">("");
const verified = ref<"" | "true" | "false">("");
const loading = ref(false);
const busy = ref(false);
const error = ref<unknown>(null);
const lastTask = shallowRef<Task | null>(null);
const settingsOpen = ref(false);
const personalOpen = ref(false);

// Multi-select batch install
const selectedBatchIds = ref<string[]>([]);
const batchConfirmOpen = ref(false);
const batchProgressText = ref("");
const restartAfterInstall = ref(false);

// Plugin Detail slide-over drawer
const selected = shallowRef<MarketItem | null>(null);
const detailPanelRef = ref<HTMLElement | null>(null);
useDialogFocus(() => selected.value !== null, detailPanelRef, () => {
  if (!busy.value) selected.value = null;
});

const target = shallowRef<MarketTarget | null>(null);
const discoveredVersions = shallowRef<MarketVersion[]>([]);
const activePlan = shallowRef<MarketChangePlan | null>(null);
const activePlanName = ref("");
const trustDialog = shallowRef<MarketTrust | null>(null);
const instanceId = ref("");
const versionKind = ref<"latest" | "branch" | "tag" | "commit">("latest");
const version = ref("");
const directory = ref("");
const mirror = ref("");
const consent = ref(false);
const dependencies = ref(false);
const trustedOnly = ref(false);

// Personal catalog modal
const personalName = ref("");
const personalUrl = ref("");
const personalJs = ref(false);
const personalDescription = ref("");
const personalCategories = ref("other");

// Preference state
const note = ref("");
const favorite = ref(false);
const personalTrust = ref(false);

let generation = 0;
let timer: ReturnType<typeof setTimeout> | undefined;

const categories = ["recommended", "function", "game", "wordGame", "javascript"];
const modeLabels: Record<string, string> = {
  repository: "repositoryTrust",
  branch: "branchTrust",
  commit: "commitTrust",
  file_hash: "fileTrust",
};

const sectionTabs = computed(() => {
  const list: Array<{ id: MarketSection; label: string; icon: unknown }> = [
    { id: "all", label: translate("market.categories.all"), icon: Layers },
    { id: "recommended", label: translate("market.categories.recommended"), icon: Sparkles },
    { id: "function", label: translate("market.categories.function"), icon: Wrench },
    { id: "game", label: translate("market.categories.game"), icon: Gamepad2 },
    { id: "wordGame", label: translate("market.categories.wordGame"), icon: BookOpen },
    { id: "javascript", label: translate("market.categories.javascript"), icon: FileCode2 },
    { id: "official", label: translate("market.categories.official"), icon: Award },
  ];
  if (connection.isLocalIpc) {
    list.push({ id: "installed", label: translate("market.categories.installed"), icon: PackageCheck });
  }
  return list;
});

const cached = computed(() => sources.value.items.some((source) => source.documents.length > 0));
const canLifecycle = computed(
  () => connection.isLocalIpc && connection.hasCapability("plugins.lifecycle"),
);

const pluginSourceId = ref("primary");
const selectedSource = computed(() =>
  selected.value?.pluginSources?.find((source) => source.id === pluginSourceId.value),
);
const selectedInstallable = computed(
  () => selectedSource.value?.installable ?? selected.value?.installable ?? false,
);

const planBlockedReason = computed(() => {
  if (!canLifecycle.value) return translate("capabilities.defaultUnsupported");
  if (!instanceId.value) return translate("market.selectInstancePlaceholder");
  if (!selectedInstallable.value) return translate("market.checkoutBlocked");
  if (!consent.value) return translate("market.unknownConsent");
  return undefined;
});

const canPlan = computed(() => !planBlockedReason.value);

const selectedInstance = computed(() =>
  workspace.unifiedInstances.find((inst) => inst.id === instanceId.value) ?? null,
);

const instanceOptions = computed<SelectOption[]>(() =>
  workspace.unifiedInstances.map((inst) => ({
    value: inst.id,
    label: inst.name,
    badge: inst.framework,
    badgeTone: inst.observedState === "running" ? "ok" : "neutral",
    description: translate(`status.${inst.observedState}`),
  })),
);

const sourceFilterOptions = computed<SelectOption[]>(() => [
  { value: "", label: translate("market.allSources") },
  ...sources.value.items.map((src) => ({
    value: src.id,
    label: sourceLabel(src.id),
    platform: src.location || src.id,
  })),
]);

const frameworkFilterOptions = computed<SelectOption[]>(() => [
  { value: "", label: translate("instances.allFrameworks") },
  { value: "trss", label: "TRSS-Yunzai" },
  { value: "miao", label: "Miao-Yunzai" },
  { value: "unknown", label: translate("market.unknownCompatibility") },
]);

const trustFilterOptions = computed<SelectOption[]>(() => [
  { value: "", label: translate("market.allTrust") },
  { value: "true", label: translate("market.verified") },
  { value: "false", label: translate("market.unverified") },
]);

const pluginSourceOptions = computed<SelectOption[]>(() =>
  (selected.value?.pluginSources ?? []).map((src) => ({
    value: src.id,
    label: `${src.id} · ${src.coordinate.repository}`,
    platform: src.coordinate.repository || src.url || src.id,
    badge: src.risk?.state === "blocked" ? translate("status.denied") : undefined,
    badgeTone: src.risk?.state === "blocked" ? "danger" : undefined,
  })),
);

const versionKindOptions = computed<SelectOption[]>(() => [
  { value: "latest", label: translate("market.latest") },
  { value: "branch", label: translate("market.branch") },
  { value: "tag", label: translate("market.tag") },
  { value: "commit", label: translate("market.commit") },
]);

const mirrorOptions = computed<SelectOption[]>(() => {
  const list = selectedSource.value?.mirrors ?? selected.value?.metadata.mirrors ?? [];
  return [
    { value: "", label: translate("market.originalSource") },
    ...list.map((url) => ({ value: url, label: url, platform: url })),
  ];
});

const hasActiveFilters = computed(
  () =>
    activeSection.value !== "all" ||
    search.value.trim().length > 0 ||
    origin.value !== "" ||
    framework.value !== "" ||
    verified.value !== "",
);

const batchSelectedItems = computed(() =>
  selectedBatchIds.value
    .map((id) => items.value.find((i) => i.id === id))
    .filter((item): item is MarketItem => Boolean(item)),
);

function sourceLabel(source: string): string {
  if (source === "community") return translate("market.community");
  if (source === "maintainer") return translate("market.officialRegistry");
  if (source === "personal") return translate("market.personal");
  if (source === "installed") return translate("market.installed");
  return translate("market.custom");
}

function trustLabel(trust: MarketTrust): string {
  return (
    translate(`market.${trust.state}`) +
    (trust.state === "verified" && trust.mode ? ` · ${translate(`market.${modeLabels[trust.mode]}`)}` : "")
  );
}

function installedOn(item: MarketItem, instance?: string): boolean {
  return item.installations.some(
    (entry) =>
      (!instance || entry.instanceId === instance) &&
      entry.receipt &&
      typeof entry.receipt === "object" &&
      !Array.isArray(entry.receipt) &&
      entry.receipt.state !== "uninstalled",
  );
}

function itemPlatforms(item: MarketItem): string[] {
  const urls: string[] = [];
  if (item.pluginSources?.length) {
    for (const s of item.pluginSources) {
      urls.push(s.coordinate.repository || s.url || s.id);
    }
  } else if (item.coordinate?.repository) {
    urls.push(item.coordinate.repository);
  } else if (item.homepage) {
    urls.push(item.homepage);
  }
  const seen = new Set<string>();
  const out: string[] = [];
  for (const u of urls) {
    const low = u.toLowerCase();
    const key = low.includes("gitcode")
      ? "gitcode"
      : low.includes("gitee")
        ? "gitee"
        : low.includes("github")
          ? "github"
          : item.type === "javascript"
            ? "js"
            : "git";
    if (!seen.has(key)) {
      seen.add(key);
      out.push(key);
    }
  }
  if (out.length === 0) out.push(item.type === "javascript" ? "js" : "git");
  return out;
}

function toggleBatchItem(item: MarketItem): void {
  if (!item.installable) return;
  if (selectedBatchIds.value.includes(item.id)) {
    selectedBatchIds.value = selectedBatchIds.value.filter((id) => id !== item.id);
  } else {
    selectedBatchIds.value = [...selectedBatchIds.value, item.id];
  }
}

function selectSection(section: MarketSection): void {
  activeSection.value = section;
}

async function load(append = false): Promise<void> {
  const current = ++generation;
  const scope = connection.scopeKey;
  loading.value = true;
  error.value = null;

  const queryCategory = ["recommended", "function", "game", "wordGame", "javascript"].includes(
    activeSection.value,
  )
    ? activeSection.value
    : "";
  const querySource = activeSection.value === "official" ? "maintainer" : origin.value;
  const queryInstalled = activeSection.value === "installed" && connection.isLocalIpc ? "true" : "";
  const queryType = activeSection.value === "javascript" ? "javascript" : "";

  try {
    const page: MarketPage = await connection.getClient().marketPlugins({
      after: append ? cursor.value : 0,
      limit: 24,
      search: search.value,
      category: queryCategory,
      source: querySource,
      ...(queryType ? { type: queryType } : {}),
      ...(verified.value ? { verified: verified.value } : {}),
      ...(framework.value ? { framework: framework.value } : {}),
      ...(queryInstalled ? { installed: queryInstalled } : {}),
    });
    if (current !== generation || scope !== connection.scopeKey) return;
    items.value = append
      ? [...items.value, ...page.items.filter((item) => !items.value.some((old) => old.id === item.id))]
      : page.items;
    cursor.value = page.cursor;
    more.value = page.hasMore;
    const refreshedSources = await connection.getClient().marketSources();
    if (current === generation && scope === connection.scopeKey) sources.value = refreshedSources;
  } catch (failure) {
    if (current === generation && scope === connection.scopeKey) error.value = failure;
  } finally {
    if (current === generation) loading.value = false;
  }
}

async function follow(taskId: string): Promise<Task> {
  const scope = connection.scopeKey;
  const finished = await workspace.followTask(taskId, {
    onProgress: (task) => {
      if (scope === connection.scopeKey) lastTask.value = task;
    },
  });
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
  try {
    const accepted = await connection
      .getClient()
      .syncMarketSource({ sourceId: id, confirmed: true }, newIdempotencyKey());
    workspace.setTaskHint?.(accepted.taskId, { targetLabel: sourceLabel(id) });
    await follow(accepted.taskId);
    toast.push("ok", translate("taskKinds.market_sync"), sourceLabel(id));
  } catch (problem) {
    failure = problem;
  } finally {
    busy.value = false;
    if (scope === connection.scopeKey) {
      await load();
      if (failure && scope === connection.scopeKey) error.value = failure;
    }
  }
}

async function syncAll(): Promise<void> {
  const scope = connection.scopeKey;
  for (const source of sources.value.items.filter(
    (source) => source.enabled && source.kind !== "personal" && (source.id === "community" || connection.isLocalIpc),
  )) {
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
    const accepted = await connection.getClient().resolveMarketTarget(
      {
        id,
        ...(selectedSource.value ? { sourceId } : {}),
        versionKind: kind,
        ...(kind !== "latest" ? { version: reference } : {}),
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    const finished = await follow(accepted.taskId);
    if (
      scope !== connection.scopeKey ||
      selected.value?.id !== id ||
      versionKind.value !== kind ||
      version.value !== reference ||
      pluginSourceId.value !== sourceId
    ) {
      return;
    }
    target.value = finished.result as unknown as MarketTarget;
    discoveredVersions.value = target.value.versions;
    const item = await connection.getClient().marketPlugin(id);
    if (scope === connection.scopeKey && selected.value?.id === id) selected.value = item;
  } catch (failure) {
    target.value = null;
    error.value = failure;
  } finally {
    busy.value = false;
  }
}

async function maybeRestartInstance(targetInstanceId: string, wasRunning: boolean): Promise<void> {
  if (!restartAfterInstall.value) return;
  if (!connection.hasCapability("instance.lifecycle")) return;
  const inst = workspace.unifiedInstances.find((i) => i.id === targetInstanceId);
  const instName = inst?.name;
  try {
    if (wasRunning || inst?.observedState === "running") {
      const accepted = await connection
        .getClient()
        .restartInstance(targetInstanceId, { confirmed: true }, newIdempotencyKey());
      workspace.setTaskHint?.(accepted.taskId, {
        instanceId: targetInstanceId,
        ...(instName ? { instanceName: instName } : {}),
      });
      await follow(accepted.taskId);
      toast.push("ok", translate("taskKinds.instance_restart"), instName);
    } else if (inst?.observedState === "stopped") {
      const accepted = await connection
        .getClient()
        .startInstance(targetInstanceId, { confirmed: true }, newIdempotencyKey());
      workspace.setTaskHint?.(accepted.taskId, {
        instanceId: targetInstanceId,
        ...(instName ? { instanceName: instName } : {}),
      });
      await follow(accepted.taskId);
      toast.push("ok", translate("taskKinds.instance_start"), instName);
    }
  } catch (restartErr) {
    error.value = restartErr;
  }
}

async function planChange(action: PluginAction = "install"): Promise<void> {
  if (!selected.value || !canPlan.value) return;
  busy.value = true;
  error.value = null;
  try {
    const instName = selectedInstance.value?.name;
    const pluginName = selected.value.name;
    const accepted = await connection.getClient().planMarketPluginChange(
      instanceId.value,
      {
        marketId: selected.value.id,
        ...(selectedSource.value ? { sourceId: pluginSourceId.value } : {}),
        action,
        versionKind: versionKind.value,
        ...(versionKind.value !== "latest" ? { version: version.value } : {}),
        ...(directory.value ? { directory: directory.value } : {}),
        ...(mirror.value ? { mirror: mirror.value } : {}),
        installDependencies: dependencies.value,
        trustedOnly: trustedOnly.value,
        confirmed: true,
        confirmedUnknownCompatibility: consent.value,
      },
      newIdempotencyKey(),
    );
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: instanceId.value,
      ...(instName ? { instanceName: instName } : {}),
      targetLabel: pluginName,
    });
    const finished = await follow(accepted.taskId);
    activePlan.value = finished.result as unknown as MarketChangePlan;
    activePlanName.value = pluginName;
    selected.value = null;
  } catch (failure) {
    error.value = failure;
  } finally {
    busy.value = false;
  }
}

async function apply(): Promise<void> {
  if (!activePlan.value) return;
  busy.value = true;
  error.value = null;
  const targetInstId = instanceId.value;
  const instName = selectedInstance.value?.name;
  const wasRunning = selectedInstance.value?.observedState === "running";
  try {
    const accepted = await connection
      .getClient()
      .applyMarketPluginChange(targetInstId, { planId: activePlan.value.planId, confirmed: true }, newIdempotencyKey());
    workspace.setTaskHint?.(accepted.taskId, {
      instanceId: targetInstId,
      ...(instName ? { instanceName: instName } : {}),
      targetLabel: activePlanName.value,
    });
    await follow(accepted.taskId);
    toast.push("ok", translate("taskKinds.instance_marketPluginApply"), activePlanName.value);
    activePlan.value = null;
    await maybeRestartInstance(targetInstId, wasRunning);
    await load();
  } catch (failure) {
    error.value = failure;
  } finally {
    busy.value = false;
  }
}

async function runBatchInstall(): Promise<void> {
  if (!instanceId.value || batchSelectedItems.value.length === 0 || busy.value) return;
  busy.value = true;
  batchConfirmOpen.value = false;
  error.value = null;
  const targetInstId = instanceId.value;
  const instName = selectedInstance.value?.name;
  const wasRunning = selectedInstance.value?.observedState === "running";
  const queue = [...batchSelectedItems.value];
  let okCount = 0;
  let failCount = 0;

  try {
    for (let i = 0; i < queue.length; i += 1) {
      const item = queue[i]!;
      batchProgressText.value = translate("market.batchProgress", {
        current: i + 1,
        total: queue.length,
        name: item.name,
      });
      try {
        const action: PluginAction = installedOn(item, targetInstId) ? "update" : "install";
        const planAccepted = await connection.getClient().planMarketPluginChange(
          targetInstId,
          {
            marketId: item.id,
            action,
            versionKind: "latest",
            installDependencies: false,
            trustedOnly: false,
            confirmed: true,
            confirmedUnknownCompatibility: true,
          },
          newIdempotencyKey(),
        );
        workspace.setTaskHint?.(planAccepted.taskId, {
          instanceId: targetInstId,
          ...(instName ? { instanceName: instName } : {}),
          targetLabel: item.name,
        });
        const planDone = await follow(planAccepted.taskId);
        const planResult = planDone.result as unknown as MarketChangePlan | null;
        if (!planResult?.planId) throw new Error("Plan failed");

        const applyAccepted = await connection
          .getClient()
          .applyMarketPluginChange(targetInstId, { planId: planResult.planId, confirmed: true }, newIdempotencyKey());
        workspace.setTaskHint?.(applyAccepted.taskId, {
          instanceId: targetInstId,
          ...(instName ? { instanceName: instName } : {}),
          targetLabel: item.name,
        });
        await follow(applyAccepted.taskId);
        okCount += 1;
      } catch (itemErr) {
        failCount += 1;
        error.value = itemErr;
      }
    }

    selectedBatchIds.value = [];
    toast.push(
      failCount === 0 ? "ok" : "warn",
      translate("market.batchComplete", { ok: okCount, failed: failCount }),
      instName,
    );
    if (okCount > 0) {
      await maybeRestartInstance(targetInstId, wasRunning);
    }
    await load();
  } finally {
    batchProgressText.value = "";
    busy.value = false;
  }
}

async function retry(): Promise<void> {
  if (!lastTask.value) return;
  busy.value = true;
  error.value = null;
  try {
    const finished = await follow(
      (await connection.getClient().retryTask(lastTask.value.id, {}, newIdempotencyKey())).taskId,
    );
    if (finished.kind === "instance.marketPluginPlan") {
      activePlan.value = finished.result as unknown as MarketChangePlan;
    }
    if (finished.kind === "market.resolve") {
      target.value = finished.result as unknown as MarketTarget;
    }
    await load();
  } catch (failure) {
    error.value = failure;
  } finally {
    busy.value = false;
  }
}

async function toggleCardFavorite(item: MarketItem): Promise<void> {
  if (!connection.hasCapability("plugins.personalTrust")) return;
  try {
    await connection.getClient().setMarketPreference(
      { id: item.id, favorite: !item.favorite, personalTrust: item.personalTrust, note: item.note ?? "" },
      newIdempotencyKey(),
    );
    await load();
  } catch (failure) {
    error.value = failure;
  }
}

async function savePreference(): Promise<void> {
  if (!selected.value) return;
  try {
    await connection.getClient().setMarketPreference(
      { id: selected.value.id, favorite: favorite.value, personalTrust: personalTrust.value, note: note.value },
      newIdempotencyKey(),
    );
    toast.push("ok", translate("market.saved"));
    await load();
  } catch (failure) {
    error.value = failure;
  }
}

async function addPersonal(): Promise<void> {
  busy.value = true;
  error.value = null;
  try {
    await connection.getClient().addPersonalPlugin(
      {
        name: personalName.value,
        url: personalUrl.value,
        javascript: personalJs.value,
        description: personalDescription.value,
        categories: personalCategories.value
          .split(",")
          .map((value) => value.trim())
          .filter(Boolean),
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    personalOpen.value = false;
    personalName.value = "";
    personalUrl.value = "";
    personalDescription.value = "";
    toast.push("ok", translate("market.addPersonal"));
    await load();
  } catch (failure) {
    error.value = failure;
  } finally {
    busy.value = false;
  }
}

function reset(): void {
  activeSection.value = "all";
  search.value = "";
  origin.value = "";
  framework.value = "";
  verified.value = "";
}

watch([activeSection, search, origin, verified, framework], () => {
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => {
    void load();
  }, 180);
});

watch([versionKind, version], () => {
  target.value = null;
});

watch(
  () => connection.scopeKey,
  () => {
    generation++;
    items.value = [];
    sources.value = { items: [], registryConfigured: false };
    selected.value = null;
    activePlan.value = null;
    target.value = null;
    lastTask.value = null;
    selectedBatchIds.value = [];
    void load();
  },
);

onMounted(async () => {
  const queryInst = typeof route.query.instance === "string" ? route.query.instance : "";
  if (queryInst && workspace.unifiedInstances.some((i) => i.id === queryInst)) {
    instanceId.value = queryInst;
  } else if (!instanceId.value && workspace.unifiedInstances[0]) {
    instanceId.value = workspace.unifiedInstances[0].id;
  }
  await load();
  if (typeof route.query.plugin === "string" && /^[a-f0-9]{64}$/.test(route.query.plugin)) {
    try {
      await inspect(await connection.getClient().marketPlugin(route.query.plugin));
    } catch (failure) {
      error.value = failure;
    }
  }
});

onBeforeUnmount(() => {
  generation++;
  if (timer) clearTimeout(timer);
});
</script>

<template>
  <div class="page-shell market-page">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ translate("market.title") }}</h1>
        <p class="page-subtitle">{{ translate("market.subtitle") }}</p>
      </div>
      <div class="page-actions">
        <div v-if="canLifecycle && workspace.unifiedInstances.length > 0" style="min-width: 200px">
          <UiSelect
            v-model="instanceId"
            :options="instanceOptions"
            size="sm"
            :placeholder="translate('market.selectInstancePlaceholder')"
            :aria-label="translate('market.selectTargetInstance')"
          />
        </div>
        <button
          v-if="connection.hasCapability('plugins.sync')"
          class="btn btn-primary"
          type="button"
          :disabled="busy"
          @click="syncAll"
        >
          <RefreshCw :size="14" :class="{ spin: busy }" aria-hidden="true" />
          {{ translate("market.sync") }}
        </button>
        <button class="btn" type="button" @click="settingsOpen = !settingsOpen">
          <Settings2 :size="14" aria-hidden="true" />
          {{ translate("market.sources") }}
        </button>
        <button
          v-if="connection.hasCapability('plugins.customSources')"
          class="btn"
          type="button"
          @click="personalOpen = true"
        >
          <Plus :size="14" aria-hidden="true" />
          {{ translate("market.addPersonal") }}
        </button>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div v-if="batchProgressText" class="banner banner-info">
      <RefreshCw :size="15" class="banner-icon spin" aria-hidden="true" />
      <div class="banner-body">
        <span class="banner-title">{{ batchProgressText }}</span>
      </div>
    </div>

    <TaskProgressCard v-if="lastTask && !['succeeded'].includes(lastTask.state)" :task="lastTask" compact />
    <div v-if="lastTask && ['failed', 'cancelled', 'interrupted'].includes(lastTask.state)">
      <button class="btn btn-sm btn-soft" type="button" :disabled="busy" @click="retry">
        <RotateCcw :size="13" aria-hidden="true" />
        {{ translate("market.retry") }}
      </button>
    </div>

    <Transition name="fade-slide">
      <MarketSources
        v-if="settingsOpen"
        :sources="sources.items"
        :configured="sources.registryConfigured"
        :busy="busy"
        @sync="sync"
        @changed="load()"
      />
    </Transition>

    <!-- Category Navigation (mirrors community index cleanly) -->
    <nav class="pill-tabs" role="tablist" :aria-label="translate('market.allCategories')">
      <button
        v-for="tab in sectionTabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="pill-tab"
        :class="{ active: activeSection === tab.id }"
        :aria-selected="activeSection === tab.id"
        @click="selectSection(tab.id)"
      >
        <component :is="tab.icon" :size="14" aria-hidden="true" />
        <span>{{ tab.label }}</span>
      </button>
    </nav>

    <!-- Sleek compact search & filter bar -->
    <section class="panel panel-body market-toolbar" :aria-label="translate('market.view')">
      <div class="market-search-box">
        <Search :size="15" class="text-muted" aria-hidden="true" />
        <input
          id="market-search"
          v-model="search"
          type="search"
          class="market-search-input"
          :aria-label="translate('market.searchPlaceholder')"
          :placeholder="translate('market.searchPlaceholder')"
        />
      </div>

      <div class="market-filter-controls">
        <div v-if="activeSection !== 'official'" style="min-width: 148px">
          <UiSelect
            id="market-source"
            v-model="origin"
            :options="sourceFilterOptions"
            size="sm"
            :aria-label="translate('market.allSources')"
          />
        </div>
        <div style="min-width: 140px">
          <UiSelect
            id="market-framework"
            v-model="framework"
            :options="frameworkFilterOptions"
            size="sm"
            :aria-label="translate('instances.allFrameworks')"
          />
        </div>
        <div style="min-width: 132px">
          <UiSelect
            id="market-verified"
            v-model="verified"
            :options="trustFilterOptions"
            size="sm"
            :aria-label="translate('market.allTrust')"
          />
        </div>
        <button v-if="hasActiveFilters" class="btn btn-sm btn-ghost" type="button" @click="reset">
          {{ translate("market.reset") }}
        </button>
      </div>
    </section>

    <div class="row-between text-xs text-muted">
      <span>{{ translate(cached ? "market.cachedNotice" : "market.noCache") }}</span>
      <span>{{ translate("market.showing", { count: items.length }) }}</span>
    </div>

    <!-- Empty state -->
    <div v-if="!items.length && !loading" class="panel">
      <EmptyState
        :icon="Store"
        :title="translate('market.noMatches')"
        :description="cached ? translate('market.reset') : translate('market.noCache')"
      >
        <template #actions>
          <button v-if="hasActiveFilters" type="button" class="btn" @click="reset">
            {{ translate("market.reset") }}
          </button>
          <button
            v-else-if="connection.hasCapability('plugins.sync')"
            type="button"
            class="btn btn-primary"
            :disabled="busy"
            @click="syncAll"
          >
            <RefreshCw :size="14" aria-hidden="true" />
            {{ translate("market.sync") }}
          </button>
        </template>
      </EmptyState>
    </div>

    <!-- Modern Plugin Grid -->
    <div v-else class="market-grid">
      <article
        v-for="item in items"
        :key="item.id"
        class="panel panel-interactive market-card"
        :class="{ 'is-selected': selectedBatchIds.includes(item.id) }"
        :data-market-id="item.id"
      >
        <div class="market-card-top">
          <div class="row" style="min-width: 0; flex: 1">
            <label
              v-if="canLifecycle && item.installable"
              class="market-check"
              :title="translate('market.selectPlugin')"
            >
              <input
                type="checkbox"
                :checked="selectedBatchIds.includes(item.id)"
                :aria-label="`${translate('market.selectPlugin')}: ${item.name}`"
                @change="toggleBatchItem(item)"
              />
            </label>
            <h2 class="market-card-title truncate" :title="item.name" @click="inspect(item)">
              {{ item.name }}
            </h2>
          </div>

          <div class="row" style="flex-shrink: 0; gap: 6px">
            <SourcePlatformIcon
              v-for="plat in itemPlatforms(item)"
              :key="plat"
              :platform="plat"
              :size="14"
            />
            <span class="badge" :class="item.type === 'javascript' ? 'badge-warn' : ''">
              {{ item.type === "javascript" ? "JS" : "Git" }}
            </span>
            <button
              v-if="connection.hasCapability('plugins.personalTrust')"
              type="button"
              class="btn btn-icon btn-ghost btn-sm"
              :aria-label="translate('market.favorite')"
              @click.stop="toggleCardFavorite(item)"
            >
              <Star
                :size="14"
                :fill="item.favorite ? 'currentColor' : 'none'"
                :class="item.favorite ? 'text-warn' : 'text-muted'"
                aria-hidden="true"
              />
            </button>
          </div>
        </div>

        <p class="market-card-desc">
          {{ item.description || "—" }}
        </p>

        <div class="market-card-meta">
          <span class="text-xs text-muted truncate">
            {{ item.authors.map((a) => a.text).join(" · ") || "—" }}
          </span>
          <div class="row-wrap" style="gap: 5px">
            <span
              v-for="entry in item.categories.slice(0, 3)"
              :key="entry"
              class="badge"
            >
              {{ categories.includes(entry) ? translate(`market.categories.${entry}`) : entry }}
            </span>
            <button
              v-if="item.trust.state === 'verified' || item.trust.records.length || item.trust.revocations.length"
              class="badge market-trust-button"
              :class="item.trust.state === 'verified' ? 'badge-ok' : 'badge-dashed'"
              type="button"
              @click.stop="trustDialog = item.trust"
            >
              <ShieldCheck :size="11" aria-hidden="true" />
              {{ trustLabel(item.trust) }}
            </button>
            <span v-if="installedOn(item, instanceId || undefined)" class="badge badge-ok">
              <CheckCircle2 :size="11" aria-hidden="true" />
              {{ translate("market.installed") }}
            </span>
          </div>
        </div>

        <footer class="market-card-foot">
          <div class="row" style="min-width: 0; gap: 6px">
            <span
              v-for="src in [...new Set(item.origins.map((o) => o.source))].slice(0, 2)"
              :key="src"
              class="text-xs text-muted truncate"
            >
              {{ sourceLabel(src) }}
            </span>
          </div>
          <button
            class="btn btn-sm btn-soft"
            type="button"
            :disabled="busy"
            @click="inspect(item)"
          >
            {{ translate("market.openPluginDetail") }}
            <ChevronRight :size="13" aria-hidden="true" />
          </button>
        </footer>
      </article>
    </div>

    <div v-if="more" class="row" style="justify-content: center">
      <button type="button" class="btn" :disabled="loading" @click="load(true)">
        {{ loading ? translate("actions.processing") : translate("market.showMore") }}
      </button>
    </div>

    <!-- Floating Batch Install Bar -->
    <Transition name="float-bar">
      <div v-if="selectedBatchIds.length > 0 && canLifecycle" class="floating-bar">
        <span class="badge badge-accent" style="font-weight: 600">
          {{ translate("market.batchSelected", { count: selectedBatchIds.length }) }}
        </span>
        <div style="min-width: 185px">
          <UiSelect
            v-model="instanceId"
            :options="instanceOptions"
            size="sm"
            :placeholder="translate('market.selectInstancePlaceholder')"
          />
        </div>
        <label class="checkbox-row text-xs" style="align-items: center">
          <input v-model="restartAfterInstall" type="checkbox" />
          <span>{{ translate("market.restartAfterInstall") }}</span>
        </label>
        <div class="row" style="margin-left: auto">
          <button
            type="button"
            class="btn btn-sm btn-ghost"
            :disabled="busy"
            @click="selectedBatchIds = []"
          >
            {{ translate("market.batchClear") }}
          </button>
          <UiTooltip :text="!instanceId ? translate('market.selectInstancePlaceholder') : undefined">
            <button
              type="button"
              class="btn btn-sm btn-primary"
              :disabled="busy || !instanceId"
              @click="batchConfirmOpen = true"
            >
              <Download :size="13" aria-hidden="true" />
              {{ translate("market.batchInstall", { count: selectedBatchIds.length }) }}
            </button>
          </UiTooltip>
        </div>
      </div>
    </Transition>

    <!-- Modern Slide-Over Plugin Detail Drawer (replaces messy ConfirmModal) -->
    <Teleport to="body">
      <Transition name="drawer">
        <div
          v-if="selected !== null"
          class="market-detail-backdrop"
          role="presentation"
          @click.self="!busy && (selected = null)"
        >
          <aside
            ref="detailPanelRef"
            tabindex="-1"
            class="drawer-panel market-detail-drawer"
            role="dialog"
            aria-modal="true"
            :aria-label="selected.name"
          >
            <!-- Drawer Header -->
            <header class="market-detail-head">
              <div class="stack-sm" style="gap: 4px; min-width: 0; flex: 1">
                <div class="row-wrap">
                  <SourcePlatformIcon
                    :url="selectedSource?.coordinate.repository ?? selected.coordinate?.repository"
                    :platform="selected.type === 'javascript' ? 'js' : undefined"
                    :size="18"
                  />
                  <h2 class="modal-title truncate">{{ selected.name }}</h2>
                  <span class="badge">{{ selected.type === "javascript" ? "JS" : "Git" }}</span>
                  <StatusBadge
                    v-if="selectedSource"
                    :status="selectedSource.trust.state"
                    :label="trustLabel(selectedSource.trust)"
                  />
                  <StatusBadge
                    v-else
                    :status="selected.trust.state"
                    :label="trustLabel(selected.trust)"
                  />
                </div>
                <div class="row-wrap text-xs text-muted">
                  <a
                    v-for="author in selected.authors.filter((a) => a.url)"
                    :key="author.url!"
                    :href="author.url!"
                    target="_blank"
                    rel="noopener noreferrer"
                    class="row"
                    style="gap: 3px"
                  >
                    {{ author.text }}
                    <ExternalLink :size="11" aria-hidden="true" />
                  </a>
                  <span v-if="!selected.authors.some((a) => a.url) && selected.authors.length">
                    {{ selected.authors.map((a) => a.text).join(" · ") }}
                  </span>
                  <a
                    v-if="selected.homepage"
                    :href="selected.homepage"
                    target="_blank"
                    rel="noopener noreferrer"
                    class="row"
                    style="gap: 3px"
                  >
                    {{ translate("market.originalSource") }}
                    <ExternalLink :size="11" aria-hidden="true" />
                  </a>
                </div>
              </div>
              <button
                type="button"
                class="btn btn-icon btn-ghost btn-sm"
                :aria-label="translate('actions.close')"
                :disabled="busy"
                @click="selected = null"
              >
                <X :size="17" aria-hidden="true" />
              </button>
            </header>

            <!-- Drawer Scrollable Body -->
            <div class="market-detail-body stack">
              <ErrorBanner v-if="error" :error="error" />

              <!-- Description & Risk / Install Notes -->
              <div class="panel-subtle panel-body stack-sm">
                <p style="margin: 0; line-height: 1.6">{{ selected.description || "—" }}</p>
                <div
                  v-if="selectedSource?.coordinate.repository ?? selected.coordinate?.repository"
                  class="row-wrap text-xs text-muted mono"
                >
                  <SourcePlatformIcon
                    :url="selectedSource?.coordinate.repository ?? selected.coordinate?.repository"
                    :size="13"
                  />
                  <span class="market-path">
                    {{ selectedSource?.coordinate.repository ?? selected.coordinate?.repository }}
                  </span>
                </div>
                <p v-if="selected.metadata.installNotes" class="text-xs text-secondary" style="margin: 0">
                  {{ selected.metadata.installNotes }}
                </p>
                <div v-if="selected.metadata.risks.length" class="banner banner-warn">
                  <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
                  <div class="banner-body">
                    <span v-for="risk in selected.metadata.risks" :key="risk" class="banner-text text-xs">
                      {{ risk }}
                    </span>
                  </div>
                </div>
              </div>

              <!-- Source Risk Banner -->
              <div
                v-if="selectedSource?.risk"
                class="banner"
                :class="selectedSource.risk.state === 'blocked' ? 'banner-danger' : 'banner-info'"
                data-source-risk
              >
                <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
                <div class="banner-body">
                  <span class="banner-title text-xs">
                    {{ translate(`market.sourceRiskStates.${selectedSource.risk.state}`) }}
                  </span>
                  <span
                    v-for="advisory in selectedSource.risk.advisories"
                    :key="`${advisory.registryId}:${advisory.id}`"
                    class="banner-text text-xs text-danger"
                  >
                    {{ advisory.reason }} · {{ advisory.evidence }}
                  </span>
                </div>
              </div>

              <!-- Clear Install & Configuration Card -->
              <section v-if="canLifecycle" class="panel panel-body stack">
                <h3 class="panel-title">{{ translate("market.goToInstall") }}</h3>

                <!-- Step 1: Target Instance -->
                <div class="field">
                  <label class="field-label" for="market-instance">
                    {{ translate("market.selectTargetInstance") }}
                  </label>
                  <UiSelect
                    v-if="workspace.unifiedInstances.length > 0"
                    id="market-instance"
                    v-model="instanceId"
                    :options="instanceOptions"
                    :placeholder="translate('market.selectInstancePlaceholder')"
                  />
                  <p v-else class="text-xs text-warn" style="margin: 0">
                    {{ translate("market.noInstanceHint") }}
                  </p>
                </div>

                <!-- Step 2: Source Selector (with GitHub/Gitee/GitCode icons) -->
                <div v-if="selected.pluginSources && selected.pluginSources.length > 1" class="field">
                  <label class="field-label" for="market-plugin-source">
                    {{ translate("market.installSource") }}
                  </label>
                  <UiSelect
                    id="market-plugin-source"
                    v-model="pluginSourceId"
                    :options="pluginSourceOptions"
                    :disabled="busy"
                  />
                  <span class="field-hint">{{ translate("market.sourceReview") }}</span>
                </div>

                <!-- Step 3: Version & Optional Preview -->
                <div v-if="connection.hasCapability('plugins.sync')" class="field">
                  <label class="field-label" for="market-version-kind">
                    {{ translate("market.versions") }}
                  </label>
                  <div class="row-wrap">
                    <div style="min-width: 150px">
                      <UiSelect
                        id="market-version-kind"
                        v-model="versionKind"
                        :options="versionKindOptions"
                        size="sm"
                        :disabled="busy"
                      />
                    </div>
                    <input
                      v-if="versionKind !== 'latest'"
                      v-model="version"
                      class="input mono"
                      style="flex: 1; min-width: 150px"
                      :disabled="busy"
                      :aria-label="translate(`market.${versionKind}`)"
                      :placeholder="translate(`market.${versionKind}`)"
                      list="market-versions"
                    />
                    <datalist id="market-versions">
                      <option
                        v-for="entry in discoveredVersions.filter(
                          (entry) => versionKind === 'commit' || entry.kind === versionKind,
                        )"
                        :key="`${entry.kind}:${entry.name}`"
                        :value="versionKind === 'commit' ? entry.commit : entry.name"
                      />
                    </datalist>
                    <UiTooltip :text="!selectedInstallable ? translate('market.checkoutBlocked') : undefined">
                      <button
                        class="btn btn-sm"
                        type="button"
                        :disabled="busy || !selectedInstallable || (versionKind !== 'latest' && !version)"
                        @click="resolveTarget"
                      >
                        {{ translate("market.resolve") }}
                      </button>
                    </UiTooltip>
                  </div>
                </div>

                <!-- Resolved Target Info -->
                <div v-if="target" class="panel-subtle panel-body stack-sm">
                  <div class="row-between">
                    <span class="text-xs text-muted">{{ translate("market.targetPin") }}</span>
                    <StatusBadge :status="target.trust.state" :label="trustLabel(target.trust)" />
                  </div>
                  <code class="mono text-xs market-path" data-market-target-pin>{{ target.commit ?? target.sha256 }}</code>
                  <p v-for="warning in target.warnings" :key="warning" class="text-xs text-warn" style="margin: 0">
                    {{ warning }}
                  </p>
                  <details v-if="target.preview !== null" class="dev-accordion">
                    <summary>{{ translate("market.preview") }}</summary>
                    <div class="dev-accordion-body">
                      <pre class="code-block text-xs">{{ target.preview }}</pre>
                      <p v-if="target.previewTruncated" class="text-xs text-muted">
                        {{ translate("market.truncated") }}
                      </p>
                    </div>
                  </details>
                </div>

                <!-- Restart after install + Consent -->
                <div class="stack-sm">
                  <label class="checkbox-row">
                    <input v-model="restartAfterInstall" type="checkbox" />
                    <span>{{ translate("market.restartAfterInstall") }}</span>
                  </label>
                  <label class="checkbox-row">
                    <input v-model="consent" type="checkbox" />
                    <span>{{ translate("market.unknownConsent") }}</span>
                  </label>
                </div>

                <!-- Collapsible Advanced Install Options -->
                <details class="dev-accordion">
                  <summary>{{ translate("shell.advanced") }}</summary>
                  <div class="dev-accordion-body stack-sm">
                    <div
                      v-if="
                        selected.type === 'git' &&
                          selected.fieldSource === 'maintainer' &&
                          (selectedSource?.mirrors ?? selected.metadata.mirrors).length
                      "
                      class="field"
                    >
                      <label class="field-label" for="market-install-mirror">
                        {{ translate("market.channel") }}
                      </label>
                      <UiSelect id="market-install-mirror" v-model="mirror" :options="mirrorOptions" size="sm" />
                    </div>
                    <div v-if="selected.type === 'git' && !installedOn(selected, instanceId)" class="field">
                      <label class="field-label">{{ translate("market.directory") }}</label>
                      <input v-model="directory" class="input" />
                    </div>
                    <label v-if="selected.type === 'git'" class="checkbox-row">
                      <input v-model="dependencies" type="checkbox" />
                      <span>{{ translate("market.dependencies") }}</span>
                    </label>
                    <label class="checkbox-row">
                      <input v-model="trustedOnly" type="checkbox" />
                      <span>{{ translate("market.trustedOnly") }}</span>
                    </label>
                  </div>
                </details>

                <!-- Primary CTA Row -->
                <div class="row-wrap">
                  <UiTooltip :text="planBlockedReason">
                    <button
                      class="btn btn-primary"
                      type="button"
                      :disabled="busy || !canPlan"
                      @click="planChange(installedOn(selected, instanceId) ? 'update' : 'install')"
                    >
                      <Download :size="14" aria-hidden="true" />
                      {{ busy ? translate("actions.processing") : translate("market.planAndInstall") }}
                    </button>
                  </UiTooltip>
                  <button
                    v-if="instanceId"
                    class="btn"
                    type="button"
                    @click="selected = null; router.push(`/instances/${instanceId}/plugins`)"
                  >
                    {{ translate("market.manage") }}
                  </button>
                </div>
              </section>

              <!-- Personal Favorite & Notes -->
              <section
                v-if="connection.hasCapability('plugins.personalTrust')"
                class="panel-subtle panel-body stack-sm"
              >
                <div class="row-wrap">
                  <label class="checkbox-row">
                    <input v-model="favorite" type="checkbox" />
                    <span>{{ translate("market.favorite") }}</span>
                  </label>
                  <label class="checkbox-row">
                    <input v-model="personalTrust" type="checkbox" />
                    <span>{{ translate("market.personalTrust") }}</span>
                  </label>
                </div>
                <div class="field">
                  <label class="field-label">{{ translate("market.note") }}</label>
                  <textarea v-model="note" class="textarea" rows="2" maxlength="1024" />
                </div>
                <div>
                  <button type="button" class="btn btn-sm" @click="savePreference">
                    {{ translate("actions.save") }}
                  </button>
                </div>
              </section>

              <!-- Collapsible Developer & Trust Technical Details -->
              <details class="dev-accordion">
                <summary>{{ translate("market.devDetails") }}</summary>
                <div class="dev-accordion-body stack">
                  <p v-if="!target && selected.trust.state === 'verified'" class="text-xs text-muted" style="margin: 0">
                    {{ translate("market.emptyTrust") }}
                  </p>
                  <TrustDetails :trust="target?.trust ?? selectedSource?.trust ?? selected.trust" />
                  <details class="dev-accordion">
                    <summary>{{ translate("market.provenance") }} · {{ selected.fieldSource }}</summary>
                    <div class="dev-accordion-body">
                      <pre class="code-block text-xs">{{ JSON.stringify(selected.origins, null, 2) }}</pre>
                    </div>
                  </details>
                  <details v-if="selected.conflicts.length" class="dev-accordion">
                    <summary>{{ translate("market.conflicts") }}</summary>
                    <div class="dev-accordion-body">
                      <pre class="code-block text-xs">{{ JSON.stringify(selected.conflicts, null, 2) }}</pre>
                    </div>
                  </details>
                  <details
                    v-if="selected.metadata.environment.length || selected.metadata.compatibilityNotes.length"
                    class="dev-accordion"
                  >
                    <summary>{{ translate("instances.framework") }}</summary>
                    <div class="dev-accordion-body">
                      <pre class="code-block text-xs">{{
                        JSON.stringify(
                          { environment: selected.metadata.environment, notes: selected.metadata.compatibilityNotes },
                          null,
                          2,
                        )
                      }}</pre>
                    </div>
                  </details>
                  <details v-if="selected.installations.length" class="dev-accordion">
                    <summary>{{ translate("market.installedVersion") }}</summary>
                    <div class="dev-accordion-body">
                      <pre class="code-block text-xs">{{ JSON.stringify(selected.installations, null, 2) }}</pre>
                    </div>
                  </details>
                </div>
              </details>
            </div>
          </aside>
        </div>
      </Transition>
    </Teleport>

    <!-- Single Plugin Plan Confirm Modal (clean human summary + collapsible JSON) -->
    <ConfirmModal
      :open="activePlan !== null"
      :title="translate('market.confirmPlan')"
      :scope="activePlanName || activePlan?.review.coordinate.repository"
      :impact="translate('market.retained')"
      :confirm-label="translate('actions.install')"
      :loading="busy"
      size="lg"
      @close="activePlan = null"
      @confirm="apply"
    >
      <div v-if="activePlan" class="stack">
        <div class="kv-grid">
          <span class="kv-key">{{ translate("market.selectTargetInstance") }}</span>
          <span class="kv-val">{{ selectedInstance?.name ?? instanceId }}</span>
          <span class="kv-key">{{ translate("market.repository") }}</span>
          <span class="kv-val row" style="gap: 6px">
            <SourcePlatformIcon :url="activePlan.review.coordinate.repository" :size="14" />
            <span class="mono text-xs">{{ activePlan.review.coordinate.repository }}</span>
          </span>
          <span v-if="activePlan.review.target?.commit || activePlan.review.target?.sha256" class="kv-key">
            {{ translate("market.targetPin") }}
          </span>
          <span v-if="activePlan.review.target?.commit || activePlan.review.target?.sha256" class="kv-val mono text-xs">
            {{ activePlan.review.target.commit ?? activePlan.review.target.sha256 }}
          </span>
        </div>
        <label class="checkbox-row">
          <input v-model="restartAfterInstall" type="checkbox" />
          <span>{{ translate("market.restartAfterInstall") }}</span>
        </label>
        <details class="dev-accordion">
          <summary>{{ translate("market.devDetails") }}</summary>
          <div class="dev-accordion-body">
            <pre class="code-block text-xs">{{
              JSON.stringify(
                {
                  ...activePlan.review,
                  target: activePlan.review.target ? { ...activePlan.review.target, preview: undefined } : null,
                },
                null,
                2,
              )
            }}</pre>
          </div>
        </details>
        <ErrorBanner v-if="error" :error="error" />
      </div>
    </ConfirmModal>

    <!-- Batch Install Confirm Modal -->
    <ConfirmModal
      :open="batchConfirmOpen"
      :title="translate('market.batchInstall', { count: batchSelectedItems.length })"
      :scope="selectedInstance?.name ?? instanceId"
      :impact="translate('market.customSourcesNote')"
      :confirm-label="translate('actions.install')"
      :loading="busy"
      @close="batchConfirmOpen = false"
      @confirm="runBatchInstall"
    >
      <div class="stack-sm">
        <div v-for="item in batchSelectedItems" :key="item.id" class="row-between panel-subtle" style="padding: 7px 10px">
          <div class="row" style="gap: 7px">
            <SourcePlatformIcon :url="item.coordinate?.repository" :size="13" />
            <span style="font-weight: 500">{{ item.name }}</span>
          </div>
          <span class="badge">{{ item.type === "javascript" ? "JS" : "Git" }}</span>
        </div>
        <label class="checkbox-row">
          <input v-model="restartAfterInstall" type="checkbox" />
          <span>{{ translate("market.restartAfterInstall") }}</span>
        </label>
      </div>
    </ConfirmModal>

    <!-- Trust Details Quick Dialog -->
    <ConfirmModal
      :open="trustDialog !== null"
      :title="translate('market.trustDetail')"
      :confirm-label="translate('actions.close')"
      size="lg"
      @close="trustDialog = null"
      @confirm="trustDialog = null"
    >
      <TrustDetails v-if="trustDialog" :trust="trustDialog" />
    </ConfirmModal>

    <!-- Add Personal Plugin Modal -->
    <ConfirmModal
      :open="personalOpen"
      :title="translate('market.addPersonal')"
      :description="translate('market.sourceRisk')"
      :loading="busy"
      @close="personalOpen = false"
      @confirm="addPersonal"
    >
      <div class="stack">
        <div class="field">
          <label class="field-label">{{ translate("market.name") }}</label>
          <input v-model="personalName" class="input" maxlength="256" />
        </div>
        <div class="field">
          <label class="field-label">{{ translate("market.repository") }}</label>
          <input v-model="personalUrl" class="input mono" type="url" placeholder="https://github.com/..." />
        </div>
        <label class="checkbox-row">
          <input v-model="personalJs" type="checkbox" />
          <span>{{ translate("market.personalJs") }}</span>
        </label>
        <div class="field">
          <label class="field-label">{{ translate("market.description") }}</label>
          <textarea v-model="personalDescription" class="textarea" rows="3" />
        </div>
        <div class="field">
          <label class="field-label">{{ translate("market.categoryList") }}</label>
          <input v-model="personalCategories" class="input" />
        </div>
        <ErrorBanner v-if="error" :error="error" />
      </div>
    </ConfirmModal>
  </div>
</template>

<style scoped>
.market-page {
  padding-bottom: 92px;
}

.market-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 12px 14px;
}

.market-search-box {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 1;
  min-width: 220px;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-inset);
  transition: border-color var(--duration-fast) var(--ease-standard),
    box-shadow var(--duration-fast) var(--ease-standard);
}

.market-search-box:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--focus-ring);
  background: var(--bg-surface);
}

.market-search-input {
  width: 100%;
  border: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 13px;
  outline: none;
}

.market-filter-controls {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.market-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(310px, 1fr));
  gap: 14px;
}

.market-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 15px 16px;
  min-width: 0;
}

.market-card.is-selected {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--accent-soft);
}

.market-card-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.market-check {
  display: inline-flex;
  align-items: center;
  cursor: pointer;
}

.market-check input {
  width: 15px;
  height: 15px;
  accent-color: var(--accent);
  cursor: pointer;
}

.market-card-title {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
  cursor: pointer;
}

.market-card-title:hover {
  color: var(--accent);
}

.market-card-desc {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.5;
  color: var(--text-secondary);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  min-height: 38px;
}

.market-card-meta {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.market-card-foot {
  margin-top: auto;
  padding-top: 10px;
  border-top: 1px solid var(--border-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.market-path {
  overflow-wrap: anywhere;
}

.market-trust-button {
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.market-detail-backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-modal);
  background: var(--bg-overlay);
  backdrop-filter: blur(5px);
  display: flex;
  justify-content: flex-end;
}

.market-detail-drawer {
  width: min(600px, 100vw);
  height: 100%;
  background: var(--bg-surface);
  border-left: 1px solid var(--border-default);
  box-shadow: var(--shadow-lg);
  display: flex;
  flex-direction: column;
}

.market-detail-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 16px 20px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
}

.market-detail-body {
  flex: 1;
  overflow-y: auto;
  padding: 18px 20px 28px;
}
</style>
