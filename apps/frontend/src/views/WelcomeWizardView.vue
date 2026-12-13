<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  NetworkConfiguration,
  NetworkProbeReport,
  PlatformReport,
  Settings,
} from "@tsukimi/types";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Cpu,
  FolderPlus,
  FolderInput,
  LayoutDashboard,
  Wifi,
  RefreshCw,
} from "lucide-vue-next";
import TsukimiLogo from "@/components/brand/TsukimiLogo.vue";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import StorageLocations from "@/components/settings/StorageLocations.vue";
import { ACCENT_PRESETS, useThemeStore, type AccentPreset } from "@/stores/theme";
import { useToastStore } from "@/stores/toast";
import { persistLocalePreference, type AppLocale } from "@/i18n";
import { formatBytes, newIdempotencyKey } from "@/utils/format";
import { formatProviderName } from "@/utils/presentation";
import { validateProxyUrl, validateRootPreference } from "@/utils/validation";
import { useOperationScope } from "@/composables/useOperationScope";

const router = useRouter();
const { t, te, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const theme = useThemeStore();
const toast = useToastStore();
const operation = useOperationScope();

const advancedOpen = ref(false);
const step = ref(0);
const body = ref<HTMLElement | null>(null);
const steps = [
  "welcome.stepWelcome",
  "welcome.stepPaths",
  "welcome.stepNetwork",
  "welcome.stepDetect",
  "welcome.stepAction",
] as const;

const selectedLocale = ref<AppLocale>(locale.value === "en" ? "en" : "zh-CN");
const selectedTheme = ref<Settings["theme"]>(theme.preference);
const installStrategy = ref<Settings["installStrategy"]>("hybrid");
const runtimeMode = ref<Settings["runtimeMode"]>("managed");
const runtimeRoot = ref("");
const projectRoot = ref("");
const dataRoot = ref("");

const proxyMode = ref<NetworkConfiguration["manager"]["proxy"]["mode"]>("auto");
const proxyUrl = ref("http://127.0.0.1:7890");
const sourcePolicy = ref<NetworkConfiguration["manager"]["sourcePolicy"]>("officialFirst");

const platform = ref<PlatformReport | null>(null);
const detectingPlatform = ref(false);
const probingNetwork = ref(false);
const probeReport = ref<NetworkProbeReport | null>(null);
const saving = ref(false);
const error = ref<unknown>(null);

const canEditSettings = computed(() => connection.hasCapability("settings"));
const canEditNetwork = computed(() => connection.hasCapability("network.sources"));
const canProbeNetwork = computed(() => connection.hasCapability("network.probe"));
const canDetectPlatform = computed(() => connection.hasCapability("runtime.detect"));

const proxyModeOptions = computed<SelectOption[]>(() => [
  { value: "auto", label: t("welcome.proxyAuto") },
  { value: "system", label: t("welcome.proxySystem") },
  { value: "manual", label: t("welcome.proxyManual") },
  { value: "direct", label: t("welcome.proxyDirect") },
]);

const sourcePolicyOptions = computed<SelectOption[]>(() => [
  { value: "officialFirst", label: t("welcome.policyOfficialFirst") },
  { value: "mirrorFirst", label: t("welcome.policyMirrorFirst") },
  { value: "auto", label: t("welcome.policyAuto") },
  { value: "custom", label: t("welcome.policyCustom") },
]);

const pathValidationErrors = computed(() => ({
  runtimeRoot: validateRootPreference(runtimeRoot.value.trim() || null),
  projectRoot: validateRootPreference(projectRoot.value.trim() || null),
  dataRoot: validateRootPreference(dataRoot.value.trim() || null),
}));

const proxyUrlError = computed(() =>
  proxyMode.value === "manual" ? validateProxyUrl(proxyUrl.value) : null,
);

const probeDisabledReason = computed(() => {
  if (!canProbeNetwork.value) return t("common.capabilityUnavailable");
  if (proxyUrlError.value) return proxyUrlError.value;
  return undefined;
});

const nextDisabledReason = computed(() => {
  if (step.value === 1 && Object.values(pathValidationErrors.value).some(Boolean)) {
    return t("settings.fixValidationErrors");
  }
  if (step.value === 2 && proxyUrlError.value) {
    return proxyUrlError.value;
  }
  return undefined;
});

const accentLabelMap: Record<AccentPreset, string> = {
  indigo: "settings.accentIndigo",
  silver: "settings.accentSilver",
  jade: "settings.accentJade",
  wisteria: "settings.accentWisteria",
  amber: "settings.accentAmber",
  sakura: "settings.accentSakura",
};

const accentSwatchHex: Record<AccentPreset, string> = {
  indigo: "#5672f0",
  silver: "#64748b",
  jade: "#14b8a6",
  wisteria: "#8b5cf6",
  amber: "#d97706",
  sakura: "#db2777",
};

function applyLocale(next: AppLocale): void {
  selectedLocale.value = next;
  locale.value = next;
  persistLocalePreference(next);
}

function applyTheme(next: Settings["theme"]): void {
  selectedTheme.value = next;
  theme.setPreference(next);
}

async function loadInitial(): Promise<void> {
  if (workspace.settings) {
    selectedLocale.value = workspace.settings.locale;
    selectedTheme.value = workspace.settings.theme;
    installStrategy.value = workspace.settings.installStrategy;
    runtimeMode.value = workspace.settings.runtimeMode;
    runtimeRoot.value = workspace.settings.runtimeRoot ?? "";
    projectRoot.value = workspace.settings.projectRoot ?? "";
    dataRoot.value = workspace.settings.dataRoot ?? "";
  }
  if (canEditNetwork.value) {
    try {
      const cfg = await workspace.loadNetworkConfig();
      if (cfg) {
        proxyMode.value = cfg.manager.proxy.mode;
        if (cfg.manager.proxy.endpoint?.url) {
          proxyUrl.value = cfg.manager.proxy.endpoint.url;
        }
        sourcePolicy.value = cfg.manager.sourcePolicy;
      }
    } catch {
      // Non-fatal in wizard
    }
  }
}

async function detectEnvironment(): Promise<void> {
  if (!canDetectPlatform.value) return;
  detectingPlatform.value = true;
  error.value = null;
  try {
    const report = await connection.getClient(operation.signal).runtimePlatform();
    operation.assertCurrent();
    platform.value = report;
    workspace.platformReport = platform.value;
  } catch (err) {
    error.value = err;
  } finally {
    detectingPlatform.value = false;
  }
}

async function runNetworkProbe(): Promise<void> {
  if (!canProbeNetwork.value) return;
  probingNetwork.value = true;
  probeReport.value = null;
  error.value = null;
  try {
    await saveNetworkOnly();
    operation.assertCurrent();
    const accepted = await connection.getClient().probeNetwork({ source: "node" }, newIdempotencyKey());
    operation.assertCurrent();
    const finished = await workspace.followTask(accepted.taskId, { signal: operation.signal });
    if (finished.state === "succeeded" && finished.result) {
      probeReport.value = finished.result as unknown as NetworkProbeReport;
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    probingNetwork.value = false;
  }
}

async function saveNetworkOnly(): Promise<void> {
  if (!canEditNetwork.value) return;
  if (proxyUrlError.value) return;
  const existing = workspace.networkConfig;
  const nextManager: NetworkConfiguration["manager"] = {
    proxy:
      proxyMode.value === "manual"
        ? { mode: "manual", endpoint: { url: proxyUrl.value.trim() } }
        : { mode: proxyMode.value, endpoint: null },
    sourcePolicy: sourcePolicy.value,
    ...(existing?.manager.githubInstallRelay ? { githubInstallRelay: existing.manager.githubInstallRelay } : {}),
    ...(existing?.manager.sourceProxies ? { sourceProxies: existing.manager.sourceProxies } : {}),
    ...(existing?.manager.sourcePolicies ? { sourcePolicies: existing.manager.sourcePolicies } : {}),
    ...(existing?.manager.sourceOverrides ? { sourceOverrides: existing.manager.sourceOverrides } : {}),
  };
  const payload: NetworkConfiguration = {
    manager: nextManager,
    runtime: existing?.runtime ?? { proxy: { mode: "auto", endpoint: null }, sourcePolicy: "officialFirst" },
  };
  const updated = await connection.getClient().updateNetworkSettings(payload, newIdempotencyKey());
  operation.assertCurrent();
  workspace.networkConfig = updated;
}

async function completeWizard(destination: string, skipPreferences = false): Promise<void> {
  if (saving.value) return;
  if (!skipPreferences && (Object.values(pathValidationErrors.value).some(Boolean) || proxyUrlError.value)) return;
  saving.value = true;
  error.value = null;
  try {
    if (!skipPreferences && canEditNetwork.value) await saveNetworkOnly();
    operation.assertCurrent();
    if (canEditSettings.value) {
      const current = workspace.settings ?? (await connection.getClient().settings());
      operation.assertCurrent();
      const patch = skipPreferences
        ? { revision: current.revision, onboardingComplete: true }
        : {
            revision: current.revision,
            onboardingComplete: true,
            installStrategy: installStrategy.value,
            runtimeMode: runtimeMode.value,
            runtimeRoot: runtimeRoot.value.trim() || null,
            projectRoot: projectRoot.value.trim() || null,
            dataRoot: dataRoot.value.trim() || null,
          };
      const updated = await connection.getClient().updateSettings(patch, newIdempotencyKey());
      operation.assertCurrent();
      workspace.applySettingsToUi(updated);
    }
    toast.push("ok", t("welcome.title"));
    await router.replace(destination);
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

function goNext(): void {
  if (step.value < steps.length - 1) {
    step.value += 1;
    if (step.value === 3 && !platform.value) {
      void detectEnvironment();
    }
  }
}

watch(step, () => {
  if (body.value) body.value.scrollTop = 0;
}, { flush: "post" });

onMounted(() => {
  if (connection.isRemote || connection.isReadOnly) {
    void router.replace("/");
    return;
  }
  void loadInitial();
});
</script>

<template>
  <div class="wizard-page">
    <div class="wizard-shell panel">
      <header class="wizard-header">
        <div class="row" style="gap: 12px">
          <TsukimiLogo :size="36" />
          <div>
            <h1 class="wizard-title">{{ t("welcome.title") }}</h1>
            <p class="text-sm text-secondary" style="margin: 2px 0 0">
              {{ t("welcome.subtitle") }}
            </p>
          </div>
        </div>
        <button
          type="button"
          class="btn btn-ghost btn-sm"
          :disabled="saving"
          @click="completeWizard('/', true)"
        >
          {{ t("welcome.skipToMain") }}
        </button>
      </header>

      <section v-if="!advancedOpen" class="wizard-body stack-lg">
        <div><h2 class="page-title">{{ t("shell.quickStart") }}</h2><p class="text-secondary">{{ t("shell.quickStartHint") }}</p></div>
        <ErrorBanner v-if="error" :error="error" />
        <div class="quick-start-grid">
          <button v-if="connection.hasCapability('instance.plan') || connection.hasCapability('instances.register')" class="quick-start-card" :disabled="saving" @click="completeWizard('/instances/new', true)">
            <FolderPlus :size="28" aria-hidden="true" /><strong>{{ t("home.quickNewInstance") }}</strong><span>{{ t("shell.createHint") }}</span>
          </button>
          <button v-if="connection.hasCapability('instance.import')" class="quick-start-card" :disabled="saving" @click="completeWizard('/instances/import', true)">
            <FolderInput :size="28" aria-hidden="true" /><strong>{{ t("home.quickImportInstance") }}</strong><span>{{ t("shell.importHint") }}</span>
          </button>
          <button class="quick-start-card" :disabled="saving" @click="completeWizard('/', true)">
            <LayoutDashboard :size="28" aria-hidden="true" /><strong>{{ t("welcome.skipToMain") }}</strong><span>{{ t("shell.enterHint") }}</span>
          </button>
        </div>
        <StorageLocations />
        <button class="btn btn-ghost" :disabled="saving" @click="advancedOpen = true">{{ t("shell.advanced") }}<ChevronRight :size="16" /></button>
      </section>
      <template v-if="advancedOpen">
        <!-- Step indicator -->
        <ol class="wizard-steps" aria-label="Onboarding Steps">
          <li
            v-for="(labelKey, idx) in steps"
            :key="labelKey"
            class="wizard-step"
            :class="{ active: idx === step, done: idx < step }"
          >
            <button type="button" class="wizard-step-btn" @click="step = idx; if (idx === 3 && !platform) detectEnvironment()">
              <span class="step-num tabular">
                <Check v-if="idx < step" :size="12" aria-hidden="true" />
                <template v-else>{{ idx + 1 }}</template>
              </span>
              <span class="step-label">{{ t(labelKey) }}</span>
            </button>
          </li>
        </ol>

        <div ref="body" class="wizard-body" tabindex="0" role="region" :aria-label="t(steps[step]!)">
          <ErrorBanner v-if="error" :error="error" />

          <!-- Step 0: Welcome, language, theme & accent -->
          <section v-if="step === 0" class="stack-lg">
            <div class="grid-2">
              <div class="field">
                <label class="field-label">{{ t("welcome.languageLabel") }}</label>
                <div class="row">
                  <button
                    type="button"
                    class="btn"
                    :class="selectedLocale === 'zh-CN' ? 'btn-primary' : ''"
                    @click="applyLocale('zh-CN')"
                  >
                    简体中文
                  </button>
                  <button
                    type="button"
                    class="btn"
                    :class="selectedLocale === 'en' ? 'btn-primary' : ''"
                    @click="applyLocale('en')"
                  >
                    English
                  </button>
                </div>
              </div>

              <div class="field">
                <label class="field-label">{{ t("welcome.themeLabel") }}</label>
                <div class="row-wrap">
                  <button
                    v-for="mode in (['system', 'light', 'dark'] as const)"
                    :key="mode"
                    type="button"
                    class="btn"
                    :class="selectedTheme === mode ? 'btn-primary' : ''"
                    @click="applyTheme(mode)"
                  >
                    {{
                      mode === "system"
                        ? t("settings.themeSystem")
                        : mode === "light"
                          ? t("settings.themeLight")
                          : t("settings.themeDark")
                    }}
                  </button>
                </div>
              </div>
            </div>

            <div class="field">
              <label class="field-label">{{ t("welcome.accentLabel") }}</label>
              <div class="row-wrap">
                <button
                  v-for="preset in ACCENT_PRESETS"
                  :key="preset"
                  type="button"
                  class="accent-chip"
                  :class="{ active: theme.accent === preset }"
                  @click="theme.setAccent(preset)"
                >
                  <span class="accent-dot" :style="{ background: accentSwatchHex[preset] }" />
                  <span>{{ t(accentLabelMap[preset]) }}</span>
                </button>
              </div>
            </div>
          </section>

          <!-- Step 1: Strategy & Directories -->
          <section v-else-if="step === 1" class="stack-lg">
            <div class="field">
              <span id="wiz-strategy-title" class="field-label">{{ t("welcome.strategyTitle") }}</span>
              <p id="wiz-strategy-help" class="field-hint">{{ t("welcome.strategyHelp") }}</p>
              <div class="grid-3" role="group" aria-labelledby="wiz-strategy-title" aria-describedby="wiz-strategy-help">
                <button
                  v-for="opt in ([
                    { id: 'hybrid', title: 'welcome.strategyHybrid', desc: 'welcome.strategyHybridDesc' },
                    { id: 'portable', title: 'welcome.strategyPortable', desc: 'welcome.strategyPortableDesc' },
                    { id: 'system', title: 'welcome.strategySystem', desc: 'welcome.strategySystemDesc' },
                  ] as const)"
                  :key="opt.id"
                  type="button"
                  class="choice-card"
                  :class="{ active: installStrategy === opt.id }"
                  :aria-pressed="installStrategy === opt.id"
                  @click="installStrategy = opt.id"
                >
                  <span class="choice-title">{{ t(opt.title) }}</span>
                  <span class="text-xs text-secondary">{{ t(opt.desc) }}</span>
                </button>
              </div>
            </div>

            <div class="stack">
              <StorageLocations />
              <span class="field-label">{{ t("welcome.pathsTitle") }}</span>
              <div class="field">
                <label class="field-label" for="wiz-runtime-root">{{ t("welcome.runtimeRootLabel") }}</label>
                <input
                  id="wiz-runtime-root"
                  v-model="runtimeRoot"
                  type="text"
                  class="input mono"
                  :placeholder="t('welcome.defaultManagedPlaceholder')"
                />
                <NativePathButton @selected="runtimeRoot = $event" />
                <span v-if="pathValidationErrors.runtimeRoot" class="field-error">
                  {{ pathValidationErrors.runtimeRoot }}
                </span>
              </div>
              <div class="field">
                <label class="field-label" for="wiz-project-root">{{ t("welcome.projectRootLabel") }}</label>
                <input
                  id="wiz-project-root"
                  v-model="projectRoot"
                  type="text"
                  class="input mono"
                  :placeholder="t('welcome.defaultManagedPlaceholder')"
                />
                <NativePathButton @selected="projectRoot = $event" />
                <span v-if="pathValidationErrors.projectRoot" class="field-error">
                  {{ pathValidationErrors.projectRoot }}
                </span>
              </div>
              <div class="field">
                <label class="field-label" for="wiz-data-root">{{ t("welcome.dataRootLabel") }}</label>
                <input
                  id="wiz-data-root"
                  v-model="dataRoot"
                  type="text"
                  class="input mono"
                  :placeholder="t('welcome.defaultManagedPlaceholder')"
                />
                <NativePathButton @selected="dataRoot = $event" />
                <span v-if="pathValidationErrors.dataRoot" class="field-error">
                  {{ pathValidationErrors.dataRoot }}
                </span>
              </div>
            </div>
          </section>

          <!-- Step 2: Network & Proxy -->
          <section v-else-if="step === 2" class="stack-lg">
            <div class="grid-2">
              <div class="field">
                <label class="field-label" for="wiz-proxy-mode">{{ t("welcome.proxyModeLabel") }}</label>
                <UiSelect
                  id="wiz-proxy-mode"
                  :model-value="proxyMode"
                  :options="proxyModeOptions"
                  :aria-label="t('welcome.proxyModeLabel')"
                  @update:model-value="(val) => { proxyMode = val as NetworkConfiguration['manager']['proxy']['mode']; }"
                />
              </div>

              <div class="field">
                <label class="field-label" for="wiz-source-policy">{{ t("welcome.sourcePolicyLabel") }}</label>
                <UiSelect
                  id="wiz-source-policy"
                  :model-value="sourcePolicy"
                  :options="sourcePolicyOptions"
                  :aria-label="t('welcome.sourcePolicyLabel')"
                  @update:model-value="(val) => { sourcePolicy = val as NetworkConfiguration['manager']['sourcePolicy']; }"
                />
              </div>
            </div>

            <div v-if="proxyMode === 'manual'" class="field">
              <label class="field-label" for="wiz-proxy-url">{{ t("settings.proxyUrl") }}</label>
              <input
                id="wiz-proxy-url"
                v-model="proxyUrl"
                type="text"
                class="input mono"
                placeholder="http://127.0.0.1:7890"
              />
              <span v-if="proxyUrlError" class="field-error">{{ proxyUrlError }}</span>
            </div>

            <div class="panel-subtle panel-body stack">
              <div class="row-between">
                <span class="text-sm" style="font-weight: 600">{{ t("welcome.probeNow") }}</span>
                <UiTooltip :text="probeDisabledReason">
                  <button
                    type="button"
                    class="btn btn-sm"
                    :disabled="!canProbeNetwork || probingNetwork || Boolean(proxyUrlError)"
                    @click="runNetworkProbe"
                  >
                    <Wifi :size="13" aria-hidden="true" />
                    {{ probingNetwork ? t("actions.processing") : t("actions.probe") }}
                  </button>
                </UiTooltip>
              </div>
              <div v-if="probeReport" class="banner banner-ok">
                <div class="banner-body">
                  <span class="banner-title">
                    {{
                      t("welcome.probeResult", {
                        route: probeReport.route,
                        status: probeReport.status,
                        latency: probeReport.latencyMs,
                        attempts: probeReport.attempts,
                      })
                    }}
                  </span>
                  <span class="text-xs text-muted mono">{{ probeReport.target }}</span>
                </div>
              </div>
            </div>
          </section>

          <!-- Step 3: Live Environment Detection -->
          <section v-else-if="step === 3" class="stack">
            <div class="row-between">
              <span class="field-label">{{ t("welcome.stepDetect") }}</span>
              <UiTooltip :text="!canDetectPlatform ? t('common.capabilityUnavailable') : undefined">
                <button
                  type="button"
                  class="btn btn-sm"
                  :disabled="!canDetectPlatform || detectingPlatform"
                  @click="detectEnvironment"
                >
                  <RefreshCw :size="13" aria-hidden="true" />
                  {{ t("actions.refresh") }}
                </button>
              </UiTooltip>
            </div>

            <div v-if="detectingPlatform" class="panel-subtle panel-body text-secondary">
              {{ t("welcome.detecting") }}
            </div>

            <template v-else-if="platform">
              <div class="grid-2">
                <div class="metric-tile">
                  <span class="metric-label">{{ t("welcome.detectPlatform") }}</span>
                  <span class="metric-value mono">{{ platform.os }} / {{ platform.arch }}</span>
                  <span class="metric-meta mono">{{ platform.abi }} · {{ platform.kernel }}</span>
                </div>
                <div class="metric-tile">
                  <span class="metric-label">{{ t("welcome.detectSpace") }}</span>
                  <span class="metric-value tabular">{{ formatBytes(platform.availableBytes) }}</span>
                  <span class="metric-meta">
                    <StatusBadge :status="platform.writable ? 'ok' : 'failed'" />
                  </span>
                </div>
              </div>

              <div class="panel-subtle panel-body stack-sm">
                <span class="field-label">{{ t("welcome.detectCandidates") }}</span>
                <p class="text-sm text-secondary">{{ t("existingEnvironment.detectedHint") }}</p>
                <p v-if="platform.systemCandidates.length === 0" class="text-sm text-muted" style="margin: 0">
                  {{ t("welcome.noCandidates") }}
                </p>
                <div v-else class="table-wrap">
                  <table class="data-table">
                    <thead>
                      <tr>
                        <th>{{ t("about.colProvider") }}</th>
                        <th>{{ t("about.colVersion") }}</th>
                        <th>{{ t("about.colStatus") }}</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr v-for="(cand, i) in platform.systemCandidates" :key="i">
                        <td>{{ formatProviderName(cand.provider, t, te) }}</td>
                        <td class="mono">{{ cand.version ?? "—" }}</td>
                        <td><StatusBadge :status="cand.status" /></td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </div>
            </template>
          </section>

          <!-- Step 4: Final Action -->
          <section v-else class="stack">
            <span class="field-label">{{ t("welcome.actionTitle") }}</span>
            <div class="grid-2">
              <button
                type="button"
                class="choice-card"
                :disabled="saving"
                @click="completeWizard('/environment')"
              >
                <Cpu :size="20" class="text-muted" aria-hidden="true" />
                <span class="choice-title">{{ t("welcome.actionInstallRuntime") }}</span>
                <span class="text-xs text-secondary">{{ t("welcome.actionInstallRuntimeDesc") }}</span>
              </button>
              <button
                type="button"
                class="choice-card"
                :disabled="saving"
                @click="completeWizard('/instances/new')"
              >
                <FolderPlus :size="20" class="text-muted" aria-hidden="true" />
                <span class="choice-title">{{ t("welcome.actionCreateInstance") }}</span>
                <span class="text-xs text-secondary">{{ t("welcome.actionCreateInstanceDesc") }}</span>
              </button>
              <button
                type="button"
                class="choice-card"
                :disabled="saving"
                @click="completeWizard('/instances/import')"
              >
                <FolderInput :size="20" class="text-muted" aria-hidden="true" />
                <span class="choice-title">{{ t("welcome.actionImportInstance") }}</span>
                <span class="text-xs text-secondary">{{ t("welcome.actionImportInstanceDesc") }}</span>
              </button>
              <button
                type="button"
                class="choice-card"
                :disabled="saving"
                @click="completeWizard('/')"
              >
                <LayoutDashboard :size="20" class="text-muted" aria-hidden="true" />
                <span class="choice-title">{{ t("welcome.actionEnterMain") }}</span>
                <span class="text-xs text-secondary">{{ t("welcome.actionEnterMainDesc") }}</span>
              </button>
            </div>
          </section>
        </div>

        <footer class="wizard-footer">
          <UiTooltip :text="step === 0 ? t('common.alreadyFirstStep') : undefined">
            <button
              type="button"
              class="btn"
              :disabled="step === 0 || saving"
              @click="step -= 1"
            >
              <ChevronLeft :size="15" aria-hidden="true" />
              {{ t("actions.previous") }}
            </button>
          </UiTooltip>

          <div class="row">
            <UiTooltip v-if="step < steps.length - 1" :text="nextDisabledReason">
              <button
                type="button"
                class="btn btn-primary"
                :disabled="Boolean(nextDisabledReason)"
                @click="goNext"
              >
                {{ t("actions.next") }}
                <ChevronRight :size="15" aria-hidden="true" />
              </button>
            </UiTooltip>
            <button
              v-else
              type="button"
              class="btn btn-primary"
              :disabled="saving"
              @click="completeWizard('/')"
            >
              {{ saving ? t("actions.saving") : t("welcome.saveAndContinue") }}
            </button>
          </div>
        </footer>
      </template>
    </div>
  </div>
</template>

<style scoped>
.quick-start-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(180px, 100%), 1fr)); gap: 14px; }
.quick-start-card { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; padding: 24px; text-align: left; background: var(--bg-surface); border: 1px solid var(--border-default); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); transition: background 160ms var(--ease-standard), border-color 160ms var(--ease-standard), transform 180ms var(--ease-spring); }
.quick-start-card:hover { background: var(--bg-surface-hover); border-color: var(--accent); transform: translateY(-2px); }
.quick-start-card svg { color: var(--accent); }
.quick-start-card span { color: var(--text-secondary); font-size: 13px; }

.wizard-page {
  height: 100%;
  height: 100dvh;
  overflow: auto;
  background: var(--bg-canvas);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px 16px;
}

.wizard-shell {
  width: min(820px, 100%);
  min-width: 0;
  min-height: 0;
  max-height: 100%;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.wizard-header {
  flex-shrink: 0;
  padding: 20px 24px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
}

.wizard-title {
  margin: 0;
  font-family: var(--font-display);
  font-size: 19px;
  font-weight: 650;
}

.wizard-steps {
  flex-shrink: 0;
  list-style: none;
  margin: 0;
  padding: 10px 16px;
  display: flex;
  align-items: center;
  gap: 6px;
  background: var(--bg-surface-subtle);
  border-bottom: 1px solid var(--border-subtle);
  overflow-x: auto;
}

.wizard-step-btn {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 6px 10px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font-size: 12.5px;
  white-space: nowrap;
}

.wizard-step.active .wizard-step-btn {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.wizard-step.done .wizard-step-btn {
  color: var(--text-primary);
}

.step-num {
  width: 20px;
  height: 20px;
  border-radius: 50%;
  border: 1px solid currentColor;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 11px;
}

.wizard-body {
  padding: 22px 24px;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
}

.wizard-footer {
  flex-shrink: 0;
  padding: 14px 24px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-surface-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.choice-card {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  padding: 14px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-default);
  background: var(--bg-surface-subtle);
  text-align: left;
  transition: border-color var(--duration-fast) var(--ease-standard),
    background var(--duration-fast) var(--ease-standard);
}

.choice-card:hover:not(:disabled) {
  border-color: var(--border-strong);
  background: var(--bg-surface-hover);
}

.choice-card.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.choice-title {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.accent-chip {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 6px 11px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-surface);
  font-size: 12.5px;
}

.accent-chip.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.accent-dot {
  width: 11px;
  height: 11px;
  border-radius: 50%;
  flex-shrink: 0;
}

@media (max-width: 600px), (max-height: 500px) {
  .wizard-page { padding: 8px; }
  .wizard-header { padding: 12px 16px; gap: 8px; }
  .wizard-body { padding: 16px; }
  .wizard-footer { padding: 10px 16px; }
}
</style>
