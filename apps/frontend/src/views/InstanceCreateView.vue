<script setup lang="ts">
import ExecutionModePicker from "@/components/instance/ExecutionModePicker.vue";
import InstallationReview from "@/components/instance/InstallationReview.vue";
import { useOperationScope } from "@/composables/useOperationScope";
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type { RuntimePlan, Task } from "@tsukimi/types";
import { ArrowLeft, Info, FolderPlus } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatBytes, newIdempotencyKey } from "@/utils/format";

const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();
const operation = useOperationScope();

const name = ref("");
const framework = ref<"trss" | "miao">("trss");
const customFramework = ref("trss");
const projectPath = ref("");
const executionMode = ref<"normal" | "isolated" | null>(null);
const canSubmitMode = computed(() => executionMode.value === "normal" || executionMode.value === "isolated" && connection.hasCapability("instance.secureExecution"));
const gitRuntimeId = ref("");
const nodeRuntimeId = ref("");
const pnpmRuntimeId = ref("");
const prepareDependencies = ref(connection.hasCapability("instance.frameworkStart") && connection.frameworkRequirements.length > 0);
const prepareNativeAddons = ref(false);
const installBridge = ref(false);
const managedLaunch = ref(prepareDependencies.value);
const databaseRuntimeId = ref("");
const browserRuntimeId = ref("");

const planning = ref(false);
const installing = ref(false);
const planTask = shallowRef<Task | null>(null);
const installTask = shallowRef<Task | null>(null);
const runtimeTask = shallowRef<Task | null>(null);
const runtimePlan = shallowRef<RuntimePlan | null>(null);
const preparingRuntimes = ref(false);
const error = ref<unknown>(null);
const busy = computed(() => planning.value || installing.value || preparingRuntimes.value);
const requirements = computed(() => connection.frameworkRequirements.find((item) => item.framework === framework.value));
const planFingerprint = ref<string | null>(null);
const inputsFingerprint = computed(() => JSON.stringify([
  name.value.trim(), framework.value, projectPath.value.trim(), executionMode.value,
  gitRuntimeId.value, nodeRuntimeId.value, pnpmRuntimeId.value, prepareDependencies.value,
  prepareNativeAddons.value, installBridge.value, managedLaunch.value, databaseRuntimeId.value, browserRuntimeId.value,
]));
watch(inputsFingerprint, () => { planTask.value = null; planFingerprint.value = null; }, { flush: "sync" });

const canPlanCheckout = computed(
  () => connection.hasCapability("instance.plan") && connection.hasCapability("instance.checkout"),
);
const canWebRegister = computed(() => connection.hasCapability("instances.register"));
const canPrepareDependencies = computed(() => connection.hasCapability("instance.prepareDependencies"));
const canPrepareNativeAddons = computed(() => canPrepareDependencies.value && prepareDependencies.value
  && framework.value === "miao" && connection.hasCapability("instance.prepareNativeAddons"));
const canPrepareBridge = computed(() => canPrepareDependencies.value && prepareDependencies.value
  && connection.hasCapability("instance.prepareBridge"));
const canConfigureLaunch = computed(() => connection.hasCapability("instance.frameworkStart"));

const healthyManagedByProvider = computed(() => {
  const byProvider = (p: string) =>
    workspace.runtimes.filter(
      (r) => r.provider === p && r.ownership === "managed" && r.health?.healthy === true,
    );
  return {
    git: byProvider("git"),
    node: byProvider("node"),
    pnpm: byProvider("pnpm"),
    database: byProvider("redis_windows"),
    browser: byProvider("browser"),
  };
});

const canSubmitLaunch = computed(() => !managedLaunch.value || (
  canConfigureLaunch.value && !!databaseRuntimeId.value && !!browserRuntimeId.value
  && healthyManagedByProvider.value.node.some((runtime) => runtime.id === nodeRuntimeId.value && runtime.version === requirements.value?.nodeVersion)
  && healthyManagedByProvider.value.pnpm.some((runtime) => runtime.id === pnpmRuntimeId.value && runtime.version === requirements.value?.pnpmVersion)
));

const missingReviewedRuntimes = computed(() => {
  if (!requirements.value) return [];
  const available = healthyManagedByProvider.value;
  const required = [
    { provider: "node", version: requirements.value.nodeVersion, ready: available.node.some((runtime) => runtime.version === requirements.value?.nodeVersion) },
    { provider: "git", ready: available.git.length > 0 },
    { provider: "pnpm", version: requirements.value.pnpmVersion, ready: available.pnpm.some((runtime) => runtime.version === requirements.value?.pnpmVersion) },
    { provider: "redis_windows", ready: available.database.length > 0 },
    { provider: "browser", ready: available.browser.length > 0 },
  ].filter((runtime) => !runtime.ready);
  const matching = required.map(({ provider, version }) => workspace.runtimeCatalog.find(
    (manifest) => manifest.provider === provider && (!version || manifest.version === version),
  ));
  return matching.every((manifest) => manifest !== undefined) ? matching.map((manifest) => manifest.id) : [];
});

function chooseRuntimeDefaults(): void {
  const available = healthyManagedByProvider.value;
  gitRuntimeId.value = available.git[0]?.id ?? "";
  nodeRuntimeId.value = available.node.find((runtime) => runtime.version === requirements.value?.nodeVersion)?.id
    ?? (managedLaunch.value ? "" : available.node[0]?.id ?? "");
  pnpmRuntimeId.value = available.pnpm.find((runtime) => runtime.version === requirements.value?.pnpmVersion)?.id
    ?? (managedLaunch.value ? "" : available.pnpm[0]?.id ?? "");
  databaseRuntimeId.value = available.database[0]?.id ?? "";
  browserRuntimeId.value = available.browser[0]?.id ?? "";
}

watch(managedLaunch, (enabled) => {
  runtimePlan.value = null;
  if (enabled) {
    prepareDependencies.value = true;
    chooseRuntimeDefaults();
  }
});
watch(framework, () => { runtimePlan.value = null; chooseRuntimeDefaults(); });

async function reviewMissingRuntimes(): Promise<void> {
  if (busy.value || !managedLaunch.value || !missingReviewedRuntimes.value.length) return;
  preparingRuntimes.value = true;
  error.value = null;
  try {
    const review = await connection.getClient().planRuntimes(
      { manifestIds: missingReviewedRuntimes.value }, newIdempotencyKey(),
    );
    operation.assertCurrent();
    if (managedLaunch.value) runtimePlan.value = review;
  } catch (err) {
    error.value = err;
  } finally {
    preparingRuntimes.value = false;
  }
}

async function installMissingRuntimes(): Promise<void> {
  const review = runtimePlan.value;
  if (busy.value || !managedLaunch.value || !review) return;
  preparingRuntimes.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().installRuntimes(
      { manifestIds: review.manifestIds, confirmed: true }, newIdempotencyKey(),
    );
    operation.assertCurrent();
    runtimePlan.value = null;
    runtimeTask.value = await workspace.followTask(accepted.taskId, { signal: operation.signal, onProgress: (task) => { runtimeTask.value = task; } });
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
  const result = installTask.value?.state === "succeeded" ? installTask.value.result as Record<string, unknown> | null : null;
  return typeof result?.instanceId === "string" ? result.instanceId : null;
});

async function submitPlan(): Promise<void> {
  if (busy.value || installedId.value || !executionMode.value || !canSubmitMode.value || !name.value.trim() || !projectPath.value.trim() || !gitRuntimeId.value || !nodeRuntimeId.value || !pnpmRuntimeId.value || !canSubmitLaunch.value) {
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
        ...(canPrepareNativeAddons.value && (prepareNativeAddons.value || managedLaunch.value) ? { prepareNativeAddons: true } : {}),
        ...(managedLaunch.value ? { managedLaunch: { databaseRuntimeId: databaseRuntimeId.value, browserRuntimeId: browserRuntimeId.value } } : {}),
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    operation.assertCurrent();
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
    if (planTask.value.error) {
      error.value = planTask.value.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    planning.value = false;
  }
}

async function confirmCheckout(): Promise<void> {
  if (busy.value || installedId.value || !planId.value) return;
  if (planFingerprint.value !== inputsFingerprint.value || typeof planResult.value?.expiresAt !== "number" || planResult.value.expiresAt <= Date.now()) {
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
    installTask.value = await workspace.followTask(accepted.taskId, {
      signal: operation.signal,
      onProgress: (tk) => {
        installTask.value = tk;
      },
    });
    operation.assertCurrent();
    if (installTask.value.state === "succeeded") {
      toast.push("ok", t(planIncludesDependencies.value ? "instances.dependenciesPrepared" : "instances.checkoutPrepared"));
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
  if (busy.value || !executionMode.value || !canSubmitMode.value || !name.value.trim() || !projectPath.value.trim()) return;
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

onMounted(async () => {
  if (connection.hasCapability("runtime.inventory")) {
    try {
      await workspace.loadRuntimesBundle(operation.signal);
      operation.assertCurrent();
      chooseRuntimeDefaults();
    } catch {
      // Handled when user triggers action
    }
  }
});
</script>

<template>
  <div class="page-shell">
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
        <p class="page-subtitle">{{ t("instances.createSubtitle") }}</p>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" @open-network="router.push('/settings')" />

    <fieldset class="setup-fields" :disabled="busy || !!installedId">
      <ExecutionModePicker v-model="executionMode" />
    </fieldset>

    <!-- Desktop Local IPC: Full Plan + Checkout Flow -->
    <template v-if="canPlanCheckout">
      <div class="banner banner-info">
        <Info :size="16" class="banner-icon" aria-hidden="true" />
        <div class="banner-body">
          <span class="banner-text">{{ t("instances.createCheckoutNotice") }}</span>
        </div>
      </div>

      <fieldset class="panel panel-body stack setup-fields" :disabled="busy || !!installedId">
        <legend class="sr-only">{{ t("instances.createTitle") }}</legend>
        <h2 class="panel-title">{{ t("setup.basic") }}</h2>
        <div class="grid-2">
          <div class="field">
            <label class="field-label" for="create-name">{{ t("instances.instanceName") }}</label>
            <input id="create-name" v-model="name" type="text" class="input" placeholder="TRSS Main Bot" />
          </div>
          <div class="field">
            <label class="field-label" for="create-fw">{{ t("instances.framework") }}</label>
            <select id="create-fw" v-model="framework" class="select">
              <option value="trss">TRSS-Yunzai</option>
              <option value="miao">Miao-Yunzai</option>
            </select>
          </div>
        </div>

        <div class="field">
          <div class="row between">
            <label class="field-label" for="create-path">{{ t("instances.absolutePath") }}</label>
            <NativePathButton @selected="projectPath = $event" />
          </div>
          <input
            id="create-path"
            v-model="projectPath"
            type="text"
            class="input mono"
            :placeholder="t('instances.pathPlaceholderWin')"
          />
        </div>

        <h2 class="panel-title">{{ t("setup.environment") }}</h2>
        <p v-if="!requirements" class="text-sm text-secondary">{{ t("setup.requirementsUnavailable") }}</p>
        <details>
          <summary>{{ t("setup.runtimeOptions") }}</summary>
          <div class="grid-3">
            <div class="field">
              <label class="field-label" for="create-git">{{ t("instances.gitRuntime") }}</label>
              <select id="create-git" v-model="gitRuntimeId" class="select">
                <option value="">—</option>
                <option v-for="rt in healthyManagedByProvider.git" :key="rt.id" :value="rt.id">
                  {{ rt.version }} ({{ rt.id.slice(0, 8) }})
                </option>
              </select>
            </div>
            <div class="field">
              <label class="field-label" for="create-node">{{ t("instances.nodeRuntime") }}</label>
              <select id="create-node" v-model="nodeRuntimeId" class="select">
                <option value="">—</option>
                <option v-for="rt in healthyManagedByProvider.node" :key="rt.id" :value="rt.id">
                  {{ rt.version }} ({{ rt.id.slice(0, 8) }})
                </option>
              </select>
            </div>
            <div class="field">
              <label class="field-label" for="create-pnpm">{{ t("instances.pnpmRuntime") }}</label>
              <select id="create-pnpm" v-model="pnpmRuntimeId" class="select">
                <option value="">—</option>
                <option v-for="rt in healthyManagedByProvider.pnpm" :key="rt.id" :value="rt.id">
                  {{ rt.version }} ({{ rt.id.slice(0, 8) }})
                </option>
              </select>
            </div>
          </div>
        </details>

        <div v-if="canConfigureLaunch" class="field">
          <label class="row" for="create-managed-launch">
            <input id="create-managed-launch" v-model="managedLaunch" type="checkbox" />
            <span>{{ t("instances.managedLaunch") }}</span>
          </label>
          <span class="field-hint">{{ t("instances.managedLaunchHint") }}</span>
          <div v-if="managedLaunch" class="grid-2">
            <div class="field">
              <label class="field-label" for="create-database">{{ t("instances.managedLaunchDatabase") }}</label>
              <select id="create-database" v-model="databaseRuntimeId" class="select">
                <option value="">—</option>
                <option v-for="runtime in healthyManagedByProvider.database" :key="runtime.id" :value="runtime.id">{{ runtime.version }} ({{ runtime.id.slice(0, 8) }})</option>
              </select>
            </div>
            <div class="field">
              <label class="field-label" for="create-browser">{{ t("instances.managedLaunchBrowser") }}</label>
              <select id="create-browser" v-model="browserRuntimeId" class="select">
                <option value="">—</option>
                <option v-for="runtime in healthyManagedByProvider.browser" :key="runtime.id" :value="runtime.id">{{ runtime.version }} ({{ runtime.id.slice(0, 8) }})</option>
              </select>
            </div>
          </div>
          <button v-if="managedLaunch && !canSubmitLaunch" type="button" class="btn btn-sm" @click="router.push('/environment')">
            {{ t("nav.environment") }}
          </button>
          <button
            v-if="managedLaunch && connection.hasCapability('runtime.install') && missingReviewedRuntimes.length"
            type="button"
            class="btn btn-sm"
            :disabled="preparingRuntimes || installing || planning"
            @click="reviewMissingRuntimes"
          >
            {{ t("instances.reviewMissingRuntimes") }}
          </button>
          <div v-if="managedLaunch && runtimePlan" class="panel panel-body stack">
            <strong>{{ t("environment.planReviewTitle") }}</strong>
            <ul class="text-sm">
              <li v-for="id in runtimePlan.manifestIds" :key="id" class="mono">{{ id }}</li>
            </ul>
            <p class="text-sm">{{ t("instances.runtimePlanSummary", { download: formatBytes(runtimePlan.downloadBytes), disk: formatBytes(runtimePlan.requiredBytes) }) }}</p>
            <p class="mono text-xs">{{ runtimePlan.runtimeRoot }}</p>
            <p v-for="warning in runtimePlan.warnings" :key="warning" class="text-muted text-xs">{{ warning }}</p>
            <div>
              <button type="button" class="btn btn-primary" :disabled="preparingRuntimes" @click="installMissingRuntimes">
                {{ t("instances.installMissingRuntimes") }}
              </button>
            </div>
          </div>
        </div>

        <div v-if="canPrepareDependencies" class="field">
          <label class="row" for="create-dependencies">
            <input id="create-dependencies" v-model="prepareDependencies" type="checkbox" :disabled="managedLaunch" />
            <span>{{ t("instances.prepareDependencies") }}</span>
          </label>
          <span class="field-hint">{{ t("instances.prepareDependenciesHint") }}</span>
        </div>
        <div v-if="canPrepareNativeAddons && !managedLaunch" class="field">
          <label class="row" for="create-native-addons">
            <input id="create-native-addons" v-model="prepareNativeAddons" type="checkbox" aria-describedby="create-native-addons-hint" />
            <span>{{ t("instances.prepareNativeAddons") }}</span>
          </label>
          <span id="create-native-addons-hint" class="field-hint">{{ t("instances.prepareNativeAddonsHint") }}</span>
        </div>
        <div v-if="canPrepareBridge" class="field">
          <label class="row" for="create-bridge">
            <input id="create-bridge" v-model="installBridge" type="checkbox" aria-describedby="create-bridge-hint" />
            <span>{{ t("instances.prepareBridge") }}</span>
          </label>
          <span id="create-bridge-hint" class="field-hint">{{ t("instances.prepareBridgeHint") }}</span>
        </div>

        <div
          v-if="!healthyManagedByProvider.git.length || !healthyManagedByProvider.node.length || !healthyManagedByProvider.pnpm.length"
          class="banner banner-warn"
        >
          <div class="banner-body">
            <span class="banner-text">{{ t("instances.noHealthyRuntime") }}</span>
            <div class="banner-actions">
              <button type="button" class="btn btn-sm" @click="router.push('/environment')">
                {{ t("nav.environment") }}
              </button>
            </div>
          </div>
        </div>

        <div class="row">
          <button
            type="button"
            class="btn btn-primary"
            :disabled="!canSubmitMode || planning || installing || preparingRuntimes || !name.trim() || !projectPath.trim() || !gitRuntimeId || !nodeRuntimeId || !pnpmRuntimeId || !canSubmitLaunch"
            @click="submitPlan"
          >
            <FolderPlus :size="14" aria-hidden="true" />
            {{ planning ? t("actions.processing") : t("instances.generatePlan") }}
          </button>
        </div>
      </fieldset>

      <TaskProgressCard v-if="runtimeTask" :task="runtimeTask" />
      <TaskProgressCard v-if="planTask" :task="planTask" />

      <div v-if="planResult" class="panel panel-body stack">
        <h2 class="panel-title">{{ t("setup.review") }}</h2>
        <InstallationReview :result="planResult" />
        <div class="row">
          <button
            v-if="planId"
            type="button"
            class="btn btn-primary"
            :disabled="busy || !!installedId"
            @click="confirmCheckout"
          >
            {{ installing ? t("actions.processing") : t(planIncludesDependencies ? "instances.confirmPreparation" : "instances.confirmCheckout") }}
          </button>
        </div>
      </div>

      <TaskProgressCard v-if="installTask" :task="installTask" />
      <button v-if="installedId" type="button" class="btn btn-secondary" @click="router.push(`/instances/${installedId}`)">
        {{ t("instances.openInstance") }}
      </button>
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
        <div>
          <button type="submit" class="btn btn-primary" :disabled="!canSubmitMode || installing || !name.trim() || !projectPath.trim()">
            {{ installing ? t("actions.processing") : t("actions.confirm") }}
          </button>
        </div>
      </form>
    </template>

    <CapabilityGate v-else capability="instance.plan" />
  </div>
</template>

<style scoped>
.setup-fields { min-width: 0; margin: 0; }
.setup-fields:not(.panel) { border: 0; padding: 0; }
summary { cursor: pointer; margin-bottom: 12px; }
</style>
