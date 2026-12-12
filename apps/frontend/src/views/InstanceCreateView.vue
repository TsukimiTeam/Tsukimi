<script setup lang="ts">
import ExecutionModePicker from "@/components/instance/ExecutionModePicker.vue";
import InstallationReview from "@/components/instance/InstallationReview.vue";
import { useOperationScope } from "@/composables/useOperationScope";
import { computed, nextTick, onMounted, ref, shallowRef, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type { ManifestProvider, Runtime, RuntimePlan, Task } from "@tsukimi/types";
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  CircleDashed,
  Download,
  FolderInput,
  Info,
  PlusCircle,
  SlidersHorizontal,
} from "lucide-vue-next";
import { desktopAction } from "@/transport/tauri";
import { joinInstallPath, suggestedFolder, validInstallPath } from "@/utils/installation-path";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatBytes, newIdempotencyKey, utf8ByteLength } from "@/utils/format";

const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();
const operation = useOperationScope();

const name = ref("");
const framework = ref<"trss" | "miao">("trss");
const customFramework = ref("trss");
const selectedParent = ref("");
const customPath = ref<string | null>(null);
const suggestedPath = computed(() =>
  selectedParent.value
    ? joinInstallPath(selectedParent.value, suggestedFolder(name.value, framework.value))
    : "",
);
const projectPath = computed({
  get: () => customPath.value ?? suggestedPath.value,
  set: (value: string) => {
    customPath.value = value;
  },
});

const frameworkOptions: SelectOption[] = [
  { value: "trss", label: "TRSS-Yunzai", description: "推荐新手与主流多适配器生态" },
  { value: "miao", label: "Miao-Yunzai", description: "经典喵版框架（附带喵喵插件与 SQLite）" },
];

function chooseParent(path: string) {
  selectedParent.value = path;
  customPath.value = null;
}

async function loadParent() {
  const preference = workspace.settings?.projectRoot?.trim();
  if (preference && /^(?:[a-z]:[\\/]|\/)/i.test(preference)) {
    chooseParent(preference);
    return;
  }
  if (!connection.isLocalIpc || !connection.desktopFeatures?.storagePaths) return;
  try {
    const paths = await desktopAction({ operation: "storagePaths" });
    if (operation.isCurrent() && !selectedParent.value && customPath.value === null) {
      chooseParent(preference ? joinInstallPath(paths.dataRoot, preference) : paths.projectRoot);
    }
  } catch {
    // Directory picker and manual entry remain available.
  }
}

const executionMode = ref<"normal" | "isolated" | null>(null);
const canSubmitMode = computed(
  () =>
    executionMode.value === "normal" ||
    (executionMode.value === "isolated" && connection.hasCapability("instance.secureExecution")),
);
const gitRuntimeId = ref("");
const nodeRuntimeId = ref("");
const pnpmRuntimeId = ref("");
const prepareDependencies = ref(
  connection.hasCapability("instance.prepareDependencies") && connection.frameworkRequirements.length > 0,
);
const prepareNativeAddons = ref(false);
const installBridge = ref(false);
const managedLaunch = ref(prepareDependencies.value && connection.hasCapability("instance.frameworkStart"));
const databaseRuntimeId = ref("");
const browserRuntimeId = ref("");

const loadingRuntimes = ref(false);
const inventoryError = ref<unknown>(null);
const reviewHeading = ref<HTMLElement | null>(null);
const downloadReview = ref<HTMLElement | null>(null);
const errorArea = ref<HTMLElement | null>(null);
const nameField = ref<HTMLInputElement | null>(null);
const planning = ref(false);
const installing = ref(false);
const verifyingCandidate = ref<string | null>(null);
const planTask = shallowRef<Task | null>(null);
const installTask = shallowRef<Task | null>(null);
const runtimeTask = shallowRef<Task | null>(null);
const runtimePlan = shallowRef<RuntimePlan | null>(null);
const preparingRuntimes = ref(false);
const error = ref<unknown>(null);

watch(error, async (failure) => {
  if (!failure) return;
  await nextTick();
  errorArea.value?.focus();
});

const busy = computed(
  () =>
    planning.value ||
    installing.value ||
    preparingRuntimes.value ||
    loadingRuntimes.value ||
    verifyingCandidate.value !== null,
);

const requirements = computed(() =>
  connection.frameworkRequirements.find((item) => item.framework === framework.value),
);
const planFingerprint = ref<string | null>(null);
const inputsFingerprint = computed(() =>
  JSON.stringify([
    name.value.trim(),
    framework.value,
    projectPath.value.trim(),
    executionMode.value,
    gitRuntimeId.value,
    nodeRuntimeId.value,
    pnpmRuntimeId.value,
    prepareDependencies.value,
    prepareNativeAddons.value,
    installBridge.value,
    managedLaunch.value,
    databaseRuntimeId.value,
    browserRuntimeId.value,
  ]),
);
watch(
  inputsFingerprint,
  () => {
    planTask.value = null;
    planFingerprint.value = null;
    if (!busy.value) error.value = null;
  },
  { flush: "sync" },
);

const canPlanCheckout = computed(
  () => connection.hasCapability("instance.plan") && connection.hasCapability("instance.checkout"),
);
const canWebRegister = computed(() => connection.hasCapability("instances.register"));
const canPrepareDependencies = computed(() => connection.hasCapability("instance.prepareDependencies"));
const canRegisterLocal = computed(() => connection.hasCapability("runtime.register"));
const needsNativeAddon = computed(() => requirements.value?.nativeAddonRequired ?? framework.value === "miao");
const canPrepareNativeAddons = computed(
  () =>
    canPrepareDependencies.value &&
    prepareDependencies.value &&
    needsNativeAddon.value &&
    connection.hasCapability("instance.prepareNativeAddons"),
);
const canPrepareBridge = computed(
  () =>
    canPrepareDependencies.value &&
    prepareDependencies.value &&
    connection.hasCapability("instance.prepareBridge"),
);
const canConfigureLaunch = computed(
  () =>
    !!requirements.value &&
    canPrepareDependencies.value &&
    connection.hasCapability("instance.frameworkStart") &&
    (!needsNativeAddon.value || connection.hasCapability("instance.prepareNativeAddons")),
);

function ownershipLabel(ownership: Runtime["ownership"]): string {
  if (ownership === "managed") return t("environment.ownershipManaged");
  if (ownership === "system") return t("environment.ownershipSystem");
  return t("environment.ownershipCustom");
}

function normalizePath(p: string | null | undefined): string {
  if (!p) return "";
  return p.trim().replace(/^\\\\\?\\/, "").replaceAll("/", "\\").toLowerCase();
}

const slots = computed(() => {
  const pinned = prepareDependencies.value ? requirements.value : undefined;
  const entries: Array<{
    key: string;
    provider: ManifestProvider;
    label: string;
    selected: typeof nodeRuntimeId;
    version: string | undefined;
    allowLocal: boolean;
  }> = [
    { key: "node", provider: "node", label: "Node.js", selected: nodeRuntimeId, version: pinned?.nodeVersion, allowLocal: true },
    { key: "git", provider: "git", label: "Git", selected: gitRuntimeId, version: undefined, allowLocal: true },
    { key: "pnpm", provider: "pnpm", label: "pnpm", selected: pnpmRuntimeId, version: pinned?.pnpmVersion, allowLocal: true },
  ];
  if (managedLaunch.value) {
    entries.push(
      { key: "database", provider: "redis_windows", label: t("setup.database"), selected: databaseRuntimeId, version: undefined, allowLocal: false },
      { key: "browser", provider: "browser", label: t("setup.browser"), selected: browserRuntimeId, version: undefined, allowLocal: true },
    );
  }
  return entries.map((entry) => {
    const matches = (item: { provider: string; version: string }) =>
      item.provider === entry.provider && (!entry.version || item.version === entry.version);
    const choices = workspace.runtimes.filter(
      (item) =>
        matches(item) &&
        (entry.allowLocal || item.ownership === "managed") &&
        item.health?.healthy === true,
    );
    const current = choices.find((item) => item.id === entry.selected.value);
    const manifest = workspace.runtimeCatalog.find(matches);
    const detectedCandidates = entry.allowLocal
      ? (workspace.platformReport?.systemCandidates ?? []).filter(
          (c) =>
            c.provider === entry.provider &&
            Boolean(c.path) &&
            (!entry.version || !c.version || c.version === entry.version) &&
            !workspace.runtimes.some(
              (r) => r.provider === entry.provider && normalizePath(r.location) === normalizePath(c.path),
            ),
        )
      : [];
    const options: SelectOption[] =
      choices.length > 0
        ? choices.map((rt) => ({
            value: rt.id,
            label: rt.version,
            badge: ownershipLabel(rt.ownership),
            badgeTone: rt.ownership === "managed" ? "accent" : "info",
            description: rt.location,
          }))
        : [{ value: "", label: `${t("setup.missing")} ${entry.version ?? ""}`.trim(), disabled: true }];
    return { ...entry, choices, current, manifest, detectedCandidates, options };
  });
});

const missing = computed(() => slots.value.filter((slot) => !slot.current));
const missingReviewedRuntimes = computed(() => {
  if (!requirements.value || !missing.value.every((slot) => slot.manifest)) return [];
  return missing.value.flatMap((slot) => (slot.manifest ? [slot.manifest.id] : []));
});
const canDownload = computed(
  () => connection.hasCapability("runtime.install") && missingReviewedRuntimes.value.length > 0,
);
const nameTooLong = computed(() => utf8ByteLength(name.value.trim()) > 120);
const invalidPath = computed(() => !!projectPath.value.trim() && !validInstallPath(projectPath.value.trim()));
const blockedReason = computed(() => {
  if (!name.value.trim()) return t("setup.needName");
  if (nameTooLong.value) return t("setup.nameTooLong");
  if (!projectPath.value.trim()) return t("setup.needPath");
  if (invalidPath.value) return t("setup.invalidPath");
  if (loadingRuntimes.value) return t("setup.checking");
  if (inventoryError.value || missing.value.length) return t("setup.needTools");
  if (!canSubmitMode.value) return t("setup.needPermission");
  return "";
});

function chooseRuntimeDefaults(): void {
  for (const slot of slots.value) {
    if (!slot.current) {
      const boundId = workspace.runtimeBindings?.bindings.find((b) => b.provider === slot.provider)?.runtimeId;
      const preferred = boundId ? slot.choices.find((c) => c.id === boundId) : undefined;
      slot.selected.value = preferred?.id ?? slot.choices[0]?.id ?? "";
    }
  }
}

watch(
  [framework, managedLaunch, prepareDependencies],
  () => {
    if (!canConfigureLaunch.value) managedLaunch.value = false;
    if (managedLaunch.value) prepareDependencies.value = true;
    if (!canPrepareNativeAddons.value) prepareNativeAddons.value = false;
    if (!canPrepareBridge.value) installBridge.value = false;
    runtimePlan.value = null;
    chooseRuntimeDefaults();
  },
  { immediate: true },
);

const runtimeSelection = computed(() =>
  JSON.stringify([
    framework.value,
    managedLaunch.value,
    prepareDependencies.value,
    slots.value.map((slot) => [slot.key, slot.current?.id, slot.manifest?.id]),
  ]),
);
watch(
  runtimeSelection,
  () => {
    runtimePlan.value = null;
  },
  { flush: "sync" },
);

function manifestLabel(id: string): string {
  const slot = slots.value.find((item) => item.manifest?.id === id);
  return slot?.manifest ? `${slot.label} ${slot.manifest.version}` : id;
}

async function verifyLocalCandidate(provider: ManifestProvider, executablePath: string): Promise<void> {
  if (busy.value || !canRegisterLocal.value) return;
  verifyingCandidate.value = executablePath;
  error.value = null;
  try {
    const accepted = await connection.getClient().registerRuntime(
      { provider, ownership: "system", executablePath, confirmed: true },
      newIdempotencyKey(),
    );
    operation.assertCurrent();
    const task = await workspace.followTask(accepted.taskId, { signal: operation.signal });
    operation.assertCurrent();
    if (task.state !== "succeeded") {
      throw task.error ?? new Error(t("existingEnvironment.verificationFailed"));
    }
    await workspace.loadRuntimesBundle(operation.signal);
    operation.assertCurrent();
    const newId = (task.result as Record<string, unknown> | null)?.runtimeId;
    const slot = slots.value.find((s) => s.provider === provider);
    if (slot && typeof newId === "string" && slot.choices.some((c) => c.id === newId)) {
      slot.selected.value = newId;
    } else {
      chooseRuntimeDefaults();
    }
    toast.push("ok", slot?.label ?? provider, t("environment.verifyAndAddSuccess"));
  } catch (err) {
    error.value = err;
  } finally {
    verifyingCandidate.value = null;
  }
}

async function reviewMissingRuntimes(): Promise<void> {
  if (busy.value || !canDownload.value) return;
  const selected = runtimeSelection.value;
  preparingRuntimes.value = true;
  error.value = null;
  try {
    const review = await connection
      .getClient()
      .planRuntimes({ manifestIds: missingReviewedRuntimes.value }, newIdempotencyKey());
    operation.assertCurrent();
    if (selected !== runtimeSelection.value) throw new Error(t("setup.changed"));
    runtimePlan.value = review;
    await nextTick();
    downloadReview.value?.focus();
  } catch (err) {
    error.value = err;
  } finally {
    preparingRuntimes.value = false;
  }
}

async function installMissingRuntimes(): Promise<void> {
  const review = runtimePlan.value;
  if (busy.value || !canDownload.value || !review) return;
  preparingRuntimes.value = true;
  error.value = null;
  try {
    const accepted = await connection
      .getClient()
      .installRuntimes({ manifestIds: review.manifestIds, confirmed: true }, newIdempotencyKey());
    operation.assertCurrent();
    workspace.setTaskHint?.(accepted.taskId, {
      targetLabel: review.manifestIds.map(manifestLabel).join("、"),
    });
    runtimePlan.value = null;
    runtimeTask.value = await workspace.followTask(accepted.taskId, {
      signal: operation.signal,
      onProgress: (task) => {
        runtimeTask.value = task;
      },
    });
    operation.assertCurrent();
    await workspace.loadRuntimesBundle(operation.signal);
    operation.assertCurrent();
    chooseRuntimeDefaults();
    if (runtimeTask.value.error) error.value = runtimeTask.value.error;
  } catch (err) {
    error.value = err;
  } finally {
    preparingRuntimes.value = false;
  }
}

const planResult = computed<Record<string, unknown> | null>(() => {
  if (planTask.value?.state === "succeeded" && planTask.value.result) {
    return planTask.value.result as Record<string, unknown>;
  }
  return null;
});

const planId = computed<string | null>(() => {
  const raw = planResult.value?.planId;
  return typeof raw === "string" ? raw : null;
});
const planIncludesDependencies = computed(() => {
  const review = planResult.value?.review as { details?: { dependenciesSupported?: boolean } } | undefined;
  return review?.details?.dependenciesSupported === true;
});
const installedId = computed(() => {
  const result =
    installTask.value?.state === "succeeded"
      ? (installTask.value.result as Record<string, unknown> | null)
      : null;
  return typeof result?.instanceId === "string" ? result.instanceId : null;
});

async function submitPlan(): Promise<void> {
  if (busy.value || installedId.value || !executionMode.value || blockedReason.value) {
    return;
  }
  planning.value = true;
  error.value = null;
  planTask.value = null;
  installTask.value = null;
  const setupBridge = canPrepareBridge.value && installBridge.value;
  const submitted = inputsFingerprint.value;
  try {
    const accepted = await connection.getClient().planInstance(
      {
        name: name.value.trim(),
        framework: framework.value,
        projectPath: projectPath.value.trim(),
        gitRuntimeId: gitRuntimeId.value,
        nodeRuntimeId: nodeRuntimeId.value,
        pnpmRuntimeId: pnpmRuntimeId.value,
        ...(connection.hasCapability("instance.isolationPolicy") ? { executionMode: executionMode.value } : {}),
        bridgeRequested: setupBridge,
        ...(setupBridge ? { installBridge: true } : {}),
        ...(canPrepareDependencies.value && prepareDependencies.value ? { prepareDependencies: true } : {}),
        ...(canPrepareNativeAddons.value && (prepareNativeAddons.value || managedLaunch.value)
          ? { prepareNativeAddons: true }
          : {}),
        ...(managedLaunch.value
          ? { managedLaunch: { databaseRuntimeId: databaseRuntimeId.value, browserRuntimeId: browserRuntimeId.value } }
          : {}),
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    operation.assertCurrent();
    workspace.setTaskHint?.(accepted.taskId, { instanceName: name.value.trim() });
    const completed = await workspace.followTask(accepted.taskId, {
      signal: operation.signal,
      onProgress: (tk) => {
        if (submitted === inputsFingerprint.value) planTask.value = tk;
      },
    });
    operation.assertCurrent();
    if (submitted !== inputsFingerprint.value) throw new Error(t("setup.changed"));
    planTask.value = completed;
    planFingerprint.value = submitted;
    if (planId.value) {
      await nextTick();
      reviewHeading.value?.focus();
    }
    if (planTask.value.error) {
      error.value = planTask.value.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    planning.value = false;
  }
}

async function editPlan() {
  planTask.value = null;
  planFingerprint.value = null;
  installTask.value = null;
  error.value = null;
  await nextTick();
  nameField.value?.focus();
}

async function confirmCheckout(): Promise<void> {
  if (busy.value || installedId.value || !planId.value) return;
  if (
    planFingerprint.value !== inputsFingerprint.value ||
    typeof planResult.value?.expiresAt !== "number" ||
    planResult.value.expiresAt <= Date.now()
  ) {
    error.value = new Error(t("setup.changed"));
    planTask.value = null;
    return;
  }
  installing.value = true;
  error.value = null;
  try {
    const accepted = await connection
      .getClient()
      .installInstance({ planId: planId.value, confirmed: true }, newIdempotencyKey());
    operation.assertCurrent();
    workspace.setTaskHint?.(accepted.taskId, { instanceName: name.value.trim() });
    installTask.value = await workspace.followTask(accepted.taskId, {
      signal: operation.signal,
      onProgress: (tk) => {
        installTask.value = tk;
      },
    });
    operation.assertCurrent();
    if (installTask.value.state === "succeeded") {
      toast.push(
        "ok",
        t(planIncludesDependencies.value ? "instances.dependenciesPrepared" : "instances.checkoutPrepared"),
        name.value.trim(),
      );
      connection.resyncNow();
    } else if (installTask.value.error) {
      error.value = installTask.value.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    installing.value = false;
  }
}

async function submitMetadataRegister(): Promise<void> {
  if (busy.value || !executionMode.value || !canSubmitMode.value || !name.value.trim() || !projectPath.value.trim()) {
    return;
  }
  installing.value = true;
  error.value = null;
  try {
    const created = await connection.getClient().registerInstance(
      {
        name: name.value.trim(),
        framework: customFramework.value.trim() || "trss",
        ...(connection.hasCapability("instance.isolationPolicy") ? { executionMode: executionMode.value } : {}),
        projectPath: projectPath.value.trim(),
      },
      newIdempotencyKey(),
    );
    operation.assertCurrent();
    workspace.upsertInstance(created);
    toast.push("ok", created.name);
    await router.push(`/instances/${created.id}`);
  } catch (err) {
    error.value = err;
  } finally {
    installing.value = false;
  }
}

async function loadInventory() {
  if (!connection.hasCapability("runtime.inventory") || loadingRuntimes.value) return;
  loadingRuntimes.value = true;
  inventoryError.value = null;
  try {
    await workspace.loadRuntimesBundle(operation.signal);
    operation.assertCurrent();
    chooseRuntimeDefaults();
  } catch (err) {
    if (operation.isCurrent()) inventoryError.value = err;
  } finally {
    loadingRuntimes.value = false;
  }
}

onMounted(() => {
  if (canPlanCheckout.value) {
    void loadParent();
    void loadInventory();
  }
});
</script>

<template>
  <div class="page-shell create-page">
    <header class="page-header">
      <div class="page-header-main">
        <div class="row">
          <button
            type="button"
            class="btn btn-icon btn-ghost btn-sm"
            :aria-label="t('actions.back')"
            @click="router.push('/instances')"
          >
            <ArrowLeft :size="16" aria-hidden="true" />
          </button>
          <h1 class="page-title">{{ t("instances.createTitle") }}</h1>
        </div>
        <p v-if="canPlanCheckout" class="page-subtitle">{{ t("instances.createSubtitle") }}</p>
      </div>
      <button
        v-if="canPlanCheckout && !planId && connection.hasCapability('instance.import')"
        type="button"
        class="btn"
        :disabled="busy"
        @click="router.push('/instances/import')"
      >
        <FolderInput :size="15" aria-hidden="true" />{{ t("setup.haveProject") }}
      </button>
    </header>

    <template v-if="canPlanCheckout">
      <fieldset v-show="!planId" class="panel setup-fields create-grid" :disabled="busy || !!installedId">
        <legend class="sr-only">{{ t("instances.createTitle") }}</legend>
        <section class="create-main">
          <h2 class="panel-title">{{ t("setup.basic") }}</h2>
          <div class="grid-2">
            <div class="field">
              <label class="field-label" for="create-name">{{ t("instances.instanceName") }}</label>
              <input
                id="create-name"
                ref="nameField"
                v-model="name"
                type="text"
                class="input"
                required
                :placeholder="t('setup.nameExample')"
                :aria-invalid="nameTooLong"
              />
              <span v-if="nameTooLong" class="field-error">{{ t("setup.nameTooLong") }}</span>
            </div>
            <div class="field">
              <label class="field-label" for="create-fw">{{ t("setup.framework") }}</label>
              <UiSelect
                id="create-fw"
                :model-value="framework"
                :options="frameworkOptions"
                :disabled="busy || !!installedId"
                @update:model-value="(val) => { framework = val as 'trss' | 'miao'; }"
              />
              <span id="framework-hint" class="field-hint">
                {{ t(framework === "miao" ? "setup.miao" : "setup.trss") }}
              </span>
            </div>
          </div>

          <div class="field">
            <div class="row-wrap between">
              <label class="field-label" for="create-path">{{ t("setup.destination") }}</label>
              <NativePathButton :label="t('setup.pickParent')" @selected="chooseParent" />
            </div>
            <textarea
              id="create-path"
              v-model="projectPath"
              class="input install-path"
              rows="2"
              required
              spellcheck="false"
              :aria-invalid="invalidPath"
              aria-describedby="path-hint"
              :placeholder="t('instances.pathPlaceholderWin')"
              @keydown.enter.prevent
            />
            <div id="path-hint" class="field-hint">
              <span :class="{ 'field-error': invalidPath }">
                {{ t(invalidPath ? "setup.invalidPath" : "setup.pathHelp") }}
              </span>
              <button
                v-if="customPath !== null && suggestedPath"
                type="button"
                class="reset-path"
                @click="customPath = null"
              >
                {{ t("setup.useSuggestion") }}
              </button>
            </div>
          </div>

          <h2 class="panel-title options-title">{{ t("setup.options") }}</h2>
          <label v-if="canConfigureLaunch" class="option" for="create-managed-launch">
            <input id="create-managed-launch" v-model="managedLaunch" type="checkbox" />
            <span>
              <strong>{{ t("instances.managedLaunch") }}</strong>
              <small class="recommended">{{ t("setup.recommended") }}</small>
              <span class="field-hint">
                {{ t("instances.managedLaunchHint") }}
                <template v-if="needsNativeAddon"> {{ t("setup.sqlite") }}</template>
              </span>
            </span>
          </label>
          <label v-if="canPrepareDependencies && !managedLaunch" class="option" for="create-dependencies">
            <input id="create-dependencies" v-model="prepareDependencies" type="checkbox" />
            <span>
              <strong>{{ t("instances.prepareDependencies") }}</strong>
              <span class="field-hint">
                {{ t(prepareDependencies ? "instances.prepareDependenciesHint" : "setup.sourceOnly") }}
              </span>
            </span>
          </label>
          <label v-if="canPrepareNativeAddons && !managedLaunch" class="option" for="create-native-addons">
            <input id="create-native-addons" v-model="prepareNativeAddons" type="checkbox" />
            <span>
              <strong>{{ t("instances.prepareNativeAddons") }}</strong>
              <span class="field-hint">{{ t("instances.prepareNativeAddonsHint") }}</span>
            </span>
          </label>
          <label v-if="canPrepareBridge" class="option" for="create-bridge">
            <input id="create-bridge" v-model="installBridge" type="checkbox" />
            <span>
              <strong>{{ t("instances.prepareBridge") }}</strong>
              <span class="field-hint">{{ t("instances.prepareBridgeHint") }}</span>
            </span>
          </label>
          <p v-if="!managedLaunch" class="field-hint">{{ t("setup.launchNotConfigured") }}</p>
        </section>

        <section class="create-side">
          <h2 class="panel-title">{{ t("setup.environment") }}</h2>
          <p v-if="!requirements" class="text-sm text-secondary">{{ t("setup.requirementsUnavailable") }}</p>
          <p v-if="loadingRuntimes" role="status" class="text-sm text-secondary">{{ t("setup.checking") }}</p>
          <div v-else-if="inventoryError" class="stack-sm">
            <ErrorBanner :error="inventoryError" compact />
            <button type="button" class="btn" @click="loadInventory">{{ t("actions.retry") }}</button>
          </div>
          <template v-else>
            <ul class="tool-list">
              <li v-for="slot in slots" :key="slot.key" :class="{ missing: !slot.current }">
                <CheckCircle2 v-if="slot.current" :size="16" aria-hidden="true" />
                <CircleDashed v-else :size="16" aria-hidden="true" />
                <span>{{ slot.label }}</span>
                <span class="tool-state">
                  <template v-if="slot.current">
                    {{ slot.current.version }}
                    <span class="badge" :class="slot.current.ownership === 'managed' ? 'badge-accent' : 'badge-info'">
                      {{ ownershipLabel(slot.current.ownership) }}
                    </span>
                  </template>
                  <template v-else>{{ t("setup.missing") }}</template>
                </span>
              </li>
            </ul>

            <!-- Quick local candidate verification for missing slots -->
            <template v-if="canRegisterLocal">
              <div
                v-for="slot in missing.filter((s) => s.detectedCandidates.length > 0)"
                :key="`cand-${slot.key}`"
                class="local-quick-add"
              >
                <span class="text-xs text-secondary">
                  检测到本机 {{ slot.label }}：
                  <code class="mono">{{ slot.detectedCandidates[0]!.path }}</code>
                </span>
                <button
                  type="button"
                  class="btn btn-sm btn-soft"
                  :disabled="busy"
                  @click="verifyLocalCandidate(slot.provider, slot.detectedCandidates[0]!.path!)"
                >
                  <PlusCircle :size="13" aria-hidden="true" />
                  {{ verifyingCandidate === slot.detectedCandidates[0]!.path ? t("actions.processing") : t("environment.oneClickVerifyAdd") }}
                </button>
              </div>
            </template>

            <details class="advanced">
              <summary><SlidersHorizontal :size="14" aria-hidden="true" /> {{ t("setup.runtimeOptions") }}</summary>
              <div v-for="slot in slots" :key="slot.key" class="field">
                <label class="field-label" :for="'create-' + slot.key">{{ slot.label }}</label>
                <UiSelect
                  :id="'create-' + slot.key"
                  :model-value="slot.selected.value"
                  :options="slot.options"
                  size="sm"
                  :disabled="!slot.choices.length || busy"
                  :disabled-reason="!slot.choices.length ? `${t('setup.missing')} ${slot.version ?? ''}`.trim() : undefined"
                  @update:model-value="(val) => { slot.selected.value = val; }"
                />
              </div>
            </details>

            <div v-if="missing.length" class="stack-sm">
              <p class="field-hint">{{ t(canDownload ? "setup.downloadHint" : "instances.noHealthyRuntime") }}</p>
              <button
                v-if="canDownload && !runtimePlan"
                type="button"
                class="btn btn-primary"
                @click="reviewMissingRuntimes"
              >
                <Download :size="15" aria-hidden="true" />{{ t("instances.reviewMissingRuntimes") }}
              </button>
              <button
                v-else-if="!canDownload"
                type="button"
                class="btn"
                @click="router.push('/environment')"
              >
                {{ t("setup.openEnvironment") }}
              </button>
              <div v-if="runtimePlan" ref="downloadReview" tabindex="-1" class="download-review stack-sm">
                <strong>{{ t("setup.downloadReview") }}</strong>
                <p>{{ runtimePlan.manifestIds.map(manifestLabel).join(" · ") }}</p>
                <p>
                  {{
                    t("instances.runtimePlanSummary", {
                      download: formatBytes(runtimePlan.downloadBytes),
                      disk: formatBytes(runtimePlan.requiredBytes),
                    })
                  }}
                </p>
                <p class="text-secondary">{{ runtimePlan.runtimeRoot.replace(/^\\\\\?\\/, "") }}</p>
                <details v-if="runtimePlan.warnings.length">
                  <summary>{{ t("setup.downloadNotes") }}</summary>
                  <p v-for="warning in runtimePlan.warnings" :key="warning">{{ warning }}</p>
                </details>
                <button type="button" class="btn btn-primary" @click="installMissingRuntimes">
                  {{ t("instances.installMissingRuntimes") }}
                </button>
                <button type="button" class="btn" @click="runtimePlan = null">{{ t("actions.cancel") }}</button>
              </div>
            </div>
            <p v-else class="ready" role="status">{{ t("setup.ready") }}</p>
          </template>

          <div class="continue-block stack-sm">
            <ExecutionModePicker v-model="executionMode" compact />
            <UiTooltip :text="blockedReason || undefined" block>
              <button
                id="create-continue"
                type="button"
                class="btn btn-primary"
                :disabled="busy || !!blockedReason"
                aria-describedby="create-next-hint"
                @click="submitPlan"
              >
                {{ planning ? t("setup.checking") : t("instances.generatePlan") }}
                <ArrowRight :size="15" aria-hidden="true" />
              </button>
            </UiTooltip>
            <span id="create-next-hint" class="field-hint" role="status">
              {{ blockedReason || t("setup.reviewFirst") }}
            </span>
          </div>
        </section>
      </fieldset>

      <TaskProgressCard v-if="runtimeTask && preparingRuntimes && !error" :task="runtimeTask" compact />
      <TaskProgressCard v-if="planTask && planning && !planId && !error" :task="planTask" compact />
      <section v-if="planResult && planId && !installedId" class="panel panel-body stack review">
        <h2 ref="reviewHeading" tabindex="-1" class="panel-title">{{ t("setup.review") }} · {{ name }}</h2>
        <InstallationReview :result="planResult" />
        <div class="row-wrap">
          <button type="button" class="btn" :disabled="busy" @click="editPlan">
            <ArrowLeft :size="15" aria-hidden="true" />{{ t("setup.edit") }}
          </button>
          <button type="button" class="btn btn-primary" :disabled="busy" @click="confirmCheckout">
            {{
              installing
                ? t("actions.processing")
                : t(planIncludesDependencies ? "instances.confirmPreparation" : "instances.confirmCheckout")
            }}
          </button>
        </div>
      </section>
      <TaskProgressCard v-if="installTask && !installedId" :task="installTask" />
      <section v-if="installedId" class="panel panel-body stack">
        <h2 class="panel-title">
          <CheckCircle2 :size="18" class="ready" aria-hidden="true" />{{ t("setup.created", { name }) }}
        </h2>
        <p class="text-sm">{{ t(managedLaunch ? "setup.nextStart" : "setup.launchNotConfigured") }}</p>
        <div>
          <button type="button" class="btn btn-primary" @click="router.push(`/instances/${installedId}`)">
            {{ t("instances.openInstance") }}
          </button>
        </div>
      </section>
    </template>

    <!-- Loopback Web Admin: Metadata-only registration -->
    <template v-else-if="canWebRegister">
      <div class="banner banner-info">
        <Info :size="16" class="banner-icon" aria-hidden="true" />
        <div class="banner-body">
          <span class="banner-title">{{ t("instances.registerWebTitle") }}</span>
          <span class="banner-text">{{ t("instances.registerWebDesc") }}</span>
        </div>
      </div>

      <form class="panel panel-body stack" @submit.prevent="submitMetadataRegister">
        <div class="grid-2">
          <div class="field">
            <label class="field-label" for="reg-name">{{ t("instances.instanceName") }}</label>
            <input id="reg-name" v-model="name" type="text" class="input" required />
          </div>
          <div class="field">
            <label class="field-label" for="reg-fw">{{ t("instances.framework") }}</label>
            <input id="reg-fw" v-model="customFramework" type="text" class="input" required />
          </div>
        </div>
        <div class="field">
          <label class="field-label" for="reg-path">{{ t("instances.absolutePath") }}</label>
          <input
            id="reg-path"
            v-model="projectPath"
            type="text"
            class="input mono"
            :placeholder="t('instances.pathPlaceholderWin')"
            required
          />
        </div>
        <ExecutionModePicker v-model="executionMode" compact />
        <div>
          <UiTooltip :text="!canSubmitMode ? t('setup.needPermission') : !name.trim() ? t('setup.needName') : !projectPath.trim() ? t('setup.needPath') : undefined">
            <button
              type="submit"
              class="btn btn-primary"
              :disabled="!canSubmitMode || installing || !name.trim() || !projectPath.trim()"
            >
              {{ installing ? t("actions.processing") : t("actions.confirm") }}
            </button>
          </UiTooltip>
        </div>
      </form>
    </template>

    <CapabilityGate v-else capability="instance.plan" />
    <div v-if="error" ref="errorArea" tabindex="-1">
      <ErrorBanner :error="error" @open-network="router.push('/settings')" />
    </div>
  </div>
</template>

<style scoped>
.create-page { max-width: 1120px; container-type: inline-size; }
.setup-fields { min-width: 0; padding: 0; margin: 0; }
.create-grid { display: grid; grid-template-columns: minmax(0, 1.55fr) minmax(320px, 1fr); }
.create-main, .create-side { min-width: 0; display: flex; flex-direction: column; gap: 16px; padding: 22px; }
.create-main .grid-2 { align-items: start; }
.install-path { field-sizing: content; line-height: 1.5; overflow-wrap: anywhere; resize: vertical; max-height: 12em; }
.create-side { background: var(--bg-surface-subtle); border-left: 1px solid var(--border-default); border-radius: 0 var(--radius-lg) var(--radius-lg) 0; }
.create-page .panel-title { font-size: 16px; }
.options-title, .continue-block { border-top: 1px solid var(--border-default); padding-top: 18px; }
.continue-block { margin-top: auto; gap: 12px; }
.between { justify-content: space-between; }
.option { display: flex; align-items: flex-start; gap: 10px; cursor: pointer; line-height: 1.5; }
.option input { margin-top: 4px; flex: none; }
.option strong { font-size: 14px; font-weight: 600; }
.option .field-hint { display: block; margin-top: 4px; }
.recommended { display: inline-block; color: var(--accent); background: var(--accent-soft); font-size: 12px; border-radius: var(--radius-xs); margin-left: 8px; padding: 1px 6px; }
.tool-list { padding: 0; margin: 0; display: grid; gap: 10px; font-size: 13px; }
.tool-list li { display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: 8px; }
.tool-list svg, .ready { color: var(--status-ok); }
.tool-state { color: var(--text-secondary); font-variant-numeric: tabular-nums; display: inline-flex; align-items: center; gap: 6px; }
.missing svg, .missing .tool-state { color: var(--status-warn); }
.local-quick-add { display: flex; flex-direction: column; gap: 6px; padding: 9px 11px; border-radius: var(--radius-sm); border: 1px dashed var(--accent-border); background: var(--accent-soft); }
.ready, .download-review { font-size: 13px; }
.create-side p { margin: 0; line-height: 1.6; }
.download-review, .review { overflow-wrap: anywhere; }
.reset-path, summary { cursor: pointer; font-size: 13px; color: var(--accent); }
.reset-path { border: 0; background: transparent; margin-left: 6px; padding: 0; }
.advanced svg { vertical-align: -2px; margin-inline: 4px; }
.advanced .field { margin-top: 10px; }
.continue-block .btn { width: 100%; }
@container (max-width: 760px) {
  .create-grid { grid-template-columns: minmax(0, 1fr); }
  .create-side { border-left: none; border-top: 1px solid var(--border-default); border-radius: 0 0 var(--radius-lg) var(--radius-lg); }
  .create-main, .create-side { padding: 16px; }
}
@container (max-width: 480px) {
  .create-main .grid-2 { grid-template-columns: minmax(0, 1fr); }
  .create-page .page-header { flex-wrap: wrap; }
}
</style>
