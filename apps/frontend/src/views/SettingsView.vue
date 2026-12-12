<script setup lang="ts">
import { computed, onMounted, ref, toRaw, watch } from "vue";
import { useI18n } from "vue-i18n";
import type {
  NetworkConfiguration,
  NetworkProbeReport,
  NetworkSource,
  OwnerState,
  Settings,
} from "@tsukimi/types";
import { Save, Wifi, Plus, Trash2, Monitor, Info } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import ProtectionSettings from "@/components/market/ProtectionSettings.vue";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import StorageLocations from "@/components/settings/StorageLocations.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { desktopAction, type DesktopAutostart, type DesktopCloseBehavior } from "@/transport/tauri";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { ACCENT_PRESETS, useThemeStore, type AccentPreset } from "@/stores/theme";
import { useToastStore } from "@/stores/toast";
import { persistLocalePreference, type AppLocale } from "@/i18n";
import { newIdempotencyKey } from "@/utils/format";
import {
  validateArtifactOverrideUrl,
  validateProxyUrl,
  validateRootPreference,
} from "@/utils/validation";

const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const theme = useThemeStore();
const toast = useToastStore();

const activeTab = ref<"appearance" | "storage" | "network" | "desktop" | "protection">("appearance");
const saving = ref(false);
const error = ref<unknown>(null);
const closeBehavior = ref<DesktopCloseBehavior | null>(null);
const autostart = ref<DesktopAutostart | null>(null);
const changingAutostart = ref(false);

// Settings draft
const draftLocale = ref<AppLocale>(locale.value === "en" ? "en" : "zh-CN");
const draftTheme = ref<Settings["theme"]>(theme.preference);

watch(locale, (val) => {
  draftLocale.value = val === "en" ? "en" : "zh-CN";
});
watch(
  () => theme.preference,
  (val) => {
    draftTheme.value = val;
  },
);
const draftStrategy = ref<Settings["installStrategy"]>("hybrid");
const draftRuntimeMode = ref<Settings["runtimeMode"]>("managed");
const draftRuntimeRoot = ref("");
const draftProjectRoot = ref("");
const draftDataRoot = ref("");
const settingsRevision = ref<number | undefined>(undefined);

// Network draft
const networkDraft = ref<NetworkConfiguration>({
  manager: { proxy: { mode: "auto", endpoint: null }, sourcePolicy: "officialFirst", sourceOverrides: {} },
  runtime: { proxy: { mode: "auto", endpoint: null }, sourcePolicy: "officialFirst", sourceOverrides: {} },
});
const installRelayPrefix = ref("");
const installRelayAddress = ref("");
const managerProxyUrl = ref("http://127.0.0.1:7890");
const runtimeProxyUrl = ref("http://127.0.0.1:7890");
const overrideSource = ref<NetworkSource>("node");
const overrideUrl = ref("");
const overrideKind = ref<"mirror" | "custom">("mirror");

const probeSources: readonly NetworkSource[] = [
  "node",
  "npm",
  "github",
  "git",
  "browser",
  "valkey",
  "redis",
  "addon",
  "bridge",
  "manager",
];
const probeSource = ref<NetworkSource>("node");
const probing = ref(false);
const probeReport = ref<NetworkProbeReport | null>(null);

const ownerState = ref<OwnerState | null>(null);

const localeOptions: SelectOption[] = [
  { value: "zh-CN", label: "简体中文" },
  { value: "en", label: "English" },
];

const themeOptions = computed<SelectOption[]>(() => [
  { value: "system", label: t("settings.themeSystem") },
  { value: "light", label: t("settings.themeLight") },
  { value: "dark", label: t("settings.themeDark") },
]);

const strategyOptions = computed<SelectOption[]>(() => [
  { value: "hybrid", label: t("welcome.strategyHybrid") },
  { value: "portable", label: t("welcome.strategyPortable") },
  { value: "system", label: t("welcome.strategySystem") },
]);

const runtimeModeOptions = computed<SelectOption[]>(() => [
  { value: "managed", label: t("environment.ownershipManaged") },
  { value: "system", label: t("environment.ownershipSystem") },
  { value: "custom", label: t("environment.ownershipCustom") },
]);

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

const probeSourceOptions = computed<SelectOption[]>(() =>
  probeSources.map((src) => ({ value: src, label: src })),
);

const overrideKindOptions = computed<SelectOption[]>(() => [
  { value: "mirror", label: t("settings.overrideKindMirror") },
  { value: "custom", label: t("settings.overrideKindCustom") },
]);

const closeBehaviorOptions = computed<SelectOption[]>(() => [
  { value: "tray", label: t("desktop.closeTray") },
  { value: "keepDaemon", label: t("desktop.closeKeepDaemon") },
  { value: "stopOwner", label: t("desktop.closeStopOwner") },
]);

const accentLabels: Record<AccentPreset, string> = {
  indigo: "settings.accentIndigo",
  silver: "settings.accentSilver",
  jade: "settings.accentJade",
  wisteria: "settings.accentWisteria",
  amber: "settings.accentAmber",
  sakura: "settings.accentSakura",
};

const accentSwatches: Record<AccentPreset, string> = {
  indigo: "#5672f0",
  silver: "#64748b",
  jade: "#14b8a6",
  wisteria: "#8b5cf6",
  amber: "#d97706",
  sakura: "#db2777",
};

const rootErrors = computed(() => ({
  runtimeRoot: validateRootPreference(draftRuntimeRoot.value.trim() || null),
  projectRoot: validateRootPreference(draftProjectRoot.value.trim() || null),
  dataRoot: validateRootPreference(draftDataRoot.value.trim() || null),
}));

const hasRootError = computed(() => Object.values(rootErrors.value).some(Boolean));

const managerProxyError = computed(() =>
  networkDraft.value.manager.proxy.mode === "manual" ? validateProxyUrl(managerProxyUrl.value) : null,
);
const runtimeProxyError = computed(() =>
  networkDraft.value.runtime.proxy.mode === "manual" ? validateProxyUrl(runtimeProxyUrl.value) : null,
);
const overrideUrlError = computed(() =>
  overrideUrl.value.trim() ? validateArtifactOverrideUrl(overrideUrl.value.trim()) : null,
);

const addOverrideDisabledReason = computed(() => {
  if (overrideUrlError.value) return overrideUrlError.value;
  if (!overrideUrl.value.trim()) return t("settings.enterOverrideUrl");
  return undefined;
});

const saveNetworkDisabledReason = computed(() => {
  if (managerProxyError.value) return managerProxyError.value;
  if (runtimeProxyError.value) return runtimeProxyError.value;
  return undefined;
});

function populateSettings(s: Settings): void {
  settingsRevision.value = s.revision;
  draftStrategy.value = s.installStrategy;
  draftRuntimeMode.value = s.runtimeMode;
  draftRuntimeRoot.value = s.runtimeRoot ?? "";
  draftProjectRoot.value = s.projectRoot ?? "";
  draftDataRoot.value = s.dataRoot ?? "";
}

async function loadAll(): Promise<void> {
  error.value = null;
  if (connection.hasCapability("settings")) {
    try {
      const s = await connection.getClient().settings();
      workspace.applySettingsToUi(s);
      populateSettings(s);
    } catch (err) {
      error.value = err;
    }
  }
  if (connection.hasCapability("network.sources")) {
    try {
      const net = await workspace.loadNetworkConfig();
      if (net) {
        networkDraft.value = structuredClone(toRaw(net));
        installRelayPrefix.value = net.manager.githubInstallRelay?.prefix ?? "";
        installRelayAddress.value = net.manager.githubInstallRelay?.address ?? "";
        if (net.manager.proxy.endpoint?.url) managerProxyUrl.value = net.manager.proxy.endpoint.url;
        if (net.runtime.proxy.endpoint?.url) runtimeProxyUrl.value = net.runtime.proxy.endpoint.url;
      }
    } catch (err) {
      error.value = err;
    }
  }
  if (connection.hasCapability("owner.shutdown")) {
    ownerState.value = await connection.getClient().ownerState().catch(() => null);
  }
}

async function saveSettings(): Promise<void> {
  if (hasRootError.value) return;
  saving.value = true;
  error.value = null;
  try {
    const updated = await connection.getClient().updateSettings(
      {
        ...(settingsRevision.value !== undefined ? { revision: settingsRevision.value } : {}),
        installStrategy: draftStrategy.value,
        runtimeMode: draftRuntimeMode.value,
        runtimeRoot: draftRuntimeRoot.value.trim() || null,
        projectRoot: draftProjectRoot.value.trim() || null,
        dataRoot: draftDataRoot.value.trim() || null,
      },
      newIdempotencyKey(),
    );
    workspace.applySettingsToUi(updated);
    populateSettings(updated);
    toast.push("ok", t("settings.title"), t("settings.saved"));
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

watch(() => connection.desktopFeatures?.closePreferences, async (enabled) => {
  if (!enabled) return;
  closeBehavior.value = await desktopAction({ operation: "getCloseBehavior" }).catch(() => null);
}, { immediate: true });

watch(() => connection.desktopFeatures?.autostart, async (available) => {
  autostart.value = available ? await desktopAction({ operation: "getAutostart" }).catch(() => null) : null;
}, { immediate: true });

async function changeAutostart(): Promise<void> {
  if (changingAutostart.value || autostart.value === "conflict") return;
  changingAutostart.value = true;
  try {
    autostart.value = await desktopAction({ operation: "setAutostart", enabled: autostart.value !== "configured" });
  } catch {
    autostart.value = await desktopAction({ operation: "getAutostart" }).catch(() => null);
    toast.push("danger", t("desktop.operationFailed"));
  } finally {
    changingAutostart.value = false;
  }
}

async function changeCloseBehavior(nextBehavior: string): Promise<void> {
  try {
    closeBehavior.value = await desktopAction({
      operation: "setCloseBehavior",
      behavior: nextBehavior as DesktopCloseBehavior,
    });
  } catch {
    toast.push("danger", t("desktop.operationFailed"));
  }
}

async function openLogs(): Promise<void> {
  try {
    await desktopAction({ operation: "openLogs" });
  } catch {
    toast.push("danger", t("desktop.operationFailed"));
  }
}

function updateLocale(next: string): void {
  draftLocale.value = next as AppLocale;
  locale.value = draftLocale.value;
  persistLocalePreference(draftLocale.value);
}

function updateTheme(next: string): void {
  draftTheme.value = next as Settings["theme"];
  theme.setPreference(draftTheme.value);
}

function addOverride(): void {
  if (!overrideUrl.value.trim() || overrideUrlError.value) return;
  const current = networkDraft.value.manager.sourceOverrides ?? {};
  const list = [...(current[overrideSource.value] ?? [])];
  if (list.length >= 8) return;
  list.push({ url: overrideUrl.value.trim(), kind: overrideKind.value });
  networkDraft.value.manager.sourceOverrides = { ...current, [overrideSource.value]: list };
  overrideUrl.value = "";
}

function removeOverride(source: string, idx: number): void {
  const current = networkDraft.value.manager.sourceOverrides ?? {};
  const list = [...(current[source] ?? [])];
  list.splice(idx, 1);
  networkDraft.value.manager.sourceOverrides = { ...current, [source]: list };
}

async function saveNetwork(): Promise<void> {
  if (managerProxyError.value || runtimeProxyError.value) return;
  saving.value = true;
  error.value = null;
  try {
    const payload: NetworkConfiguration = {
      manager: {
        ...networkDraft.value.manager,
        ...(connection.hasCapability("network.installRelay") ? { githubInstallRelay: installRelayPrefix.value.trim() ? { prefix: installRelayPrefix.value.trim(), ...(installRelayAddress.value.trim() ? { address: installRelayAddress.value.trim() } : {}) } : null } : {}),
        proxy:
          networkDraft.value.manager.proxy.mode === "manual"
            ? { mode: "manual", endpoint: { url: managerProxyUrl.value.trim() } }
            : { mode: networkDraft.value.manager.proxy.mode, endpoint: null },
      },
      runtime: {
        ...networkDraft.value.runtime,
        proxy:
          networkDraft.value.runtime.proxy.mode === "manual"
            ? { mode: "manual", endpoint: { url: runtimeProxyUrl.value.trim() } }
            : { mode: networkDraft.value.runtime.proxy.mode, endpoint: null },
      },
    };
    const updated = await connection
      .getClient()
      .updateNetworkSettings(payload, newIdempotencyKey());
    workspace.networkConfig = updated;
    networkDraft.value = structuredClone(updated);
    toast.push("ok", t("settings.tabNetwork"), t("settings.saved"));
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

async function runProbe(): Promise<void> {
  probing.value = true;
  probeReport.value = null;
  error.value = null;
  try {
    const accepted = await connection
      .getClient()
      .probeNetwork({ source: probeSource.value }, newIdempotencyKey());
    const finished = await workspace.followTask(accepted.taskId);
    if (finished.state === "succeeded" && finished.result) {
      probeReport.value = finished.result as unknown as NetworkProbeReport;
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    probing.value = false;
  }
}

onMounted(() => {
  void loadAll();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("settings.title") }}</h1>
        <p class="page-subtitle">{{ t("settings.subtitle") }}</p>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div class="tab-bar" role="tablist">
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'appearance' }" @click="activeTab = 'appearance'">
        {{ t("settings.tabAppearance") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'storage' }" @click="activeTab = 'storage'">
        {{ t("settings.tabStorage") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'network' }" @click="activeTab = 'network'">
        {{ t("settings.tabNetwork") }}
      </button>
      <button v-if="connection.hasCapability('plugins.protection')" type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'protection' }" @click="activeTab = 'protection'">
        {{ t("protection.title") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'desktop' }" @click="activeTab = 'desktop'">
        {{ t("settings.tabDesktop") }}
      </button>
    </div>

    <!-- Tab 1: Appearance & Language -->
    <section v-if="activeTab === 'appearance'" class="panel panel-body stack-lg">
      <div class="grid-2">
        <div class="field">
          <label class="field-label" for="set-locale">{{ t("welcome.languageLabel") }}</label>
          <UiSelect
            id="set-locale"
            :model-value="draftLocale"
            :options="localeOptions"
            :aria-label="t('welcome.languageLabel')"
            @update:model-value="updateLocale"
          />
        </div>
        <div class="field">
          <label class="field-label" for="set-theme">{{ t("welcome.themeLabel") }}</label>
          <UiSelect
            id="set-theme"
            :model-value="draftTheme"
            :options="themeOptions"
            :aria-label="t('welcome.themeLabel')"
            @update:model-value="updateTheme"
          />
        </div>
      </div>

      <label class="checkbox-row">
        <input type="checkbox" :checked="theme.motionEnabled" @change="theme.setMotionEnabled(($event.target as HTMLInputElement).checked)" />
        <span>{{ t("shell.motion") }}<small class="field-hint" style="display: block">{{ t("shell.motionHint") }}</small></span>
      </label>
      <div class="field">
        <span class="field-label">{{ t("welcome.accentLabel") }}</span>
        <div class="row-wrap">
          <button
            v-for="preset in ACCENT_PRESETS"
            :key="preset"
            type="button"
            class="btn btn-sm"
            :class="theme.accent === preset ? 'btn-primary' : ''"
            @click="theme.setAccent(preset)"
          >
            <span
              style="width: 10px; height: 10px; border-radius: 50%; display: inline-block"
              :style="{ background: accentSwatches[preset] }"
            />
            <span>{{ t(accentLabels[preset]) }}</span>
          </button>
        </div>
        <span class="field-hint">{{ t("settings.accentLocalNote") }}</span>
      </div>
    </section>

    <!-- Tab 2: Storage Paths & Strategy -->
    <section v-else-if="activeTab === 'storage'">
      <CapabilityGate capability="settings">
        <div class="panel panel-body stack">
          <StorageLocations />
          <div class="grid-2">
            <div class="field">
              <label class="field-label">{{ t("welcome.strategyTitle") }}</label>
              <UiSelect
                :model-value="draftStrategy"
                :options="strategyOptions"
                :aria-label="t('welcome.strategyTitle')"
                @update:model-value="(val) => { draftStrategy = val as Settings['installStrategy']; }"
              />
            </div>
            <div class="field">
              <label class="field-label">{{ t("settings.runtimeMode") }}</label>
              <UiSelect
                :model-value="draftRuntimeMode"
                :options="runtimeModeOptions"
                :aria-label="t('settings.runtimeMode')"
                @update:model-value="(val) => { draftRuntimeMode = val as Settings['runtimeMode']; }"
              />
            </div>
          </div>

          <div class="field">
            <label class="field-label">{{ t("welcome.runtimeRootLabel") }}</label>
            <input v-model="draftRuntimeRoot" type="text" class="input mono" :placeholder="t('welcome.defaultManagedPlaceholder')" />
            <NativePathButton @selected="draftRuntimeRoot = $event" />
            <span v-if="rootErrors.runtimeRoot" class="field-error">{{ rootErrors.runtimeRoot }}</span>
          </div>
          <div class="field">
            <label class="field-label">{{ t("welcome.projectRootLabel") }}</label>
            <input v-model="draftProjectRoot" type="text" class="input mono" :placeholder="t('welcome.defaultManagedPlaceholder')" />
            <NativePathButton @selected="draftProjectRoot = $event" />
            <span v-if="rootErrors.projectRoot" class="field-error">{{ rootErrors.projectRoot }}</span>
          </div>
          <div class="field">
            <label class="field-label">{{ t("welcome.dataRootLabel") }}</label>
            <input v-model="draftDataRoot" type="text" class="input mono" :placeholder="t('welcome.defaultManagedPlaceholder')" />
            <NativePathButton @selected="draftDataRoot = $event" />
            <span v-if="rootErrors.dataRoot" class="field-error">{{ rootErrors.dataRoot }}</span>
          </div>

          <div class="row-between">
            <span class="text-xs text-muted">{{ t("welcome.pathsTitle") }}</span>
            <UiTooltip :text="hasRootError ? t('settings.fixValidationErrors') : undefined">
              <button
                type="button"
                class="btn btn-primary"
                :disabled="saving || hasRootError"
                @click="saveSettings"
              >
                <Save :size="14" aria-hidden="true" />
                {{ saving ? t("actions.saving") : t("actions.save") }}
              </button>
            </UiTooltip>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 3: Network, Proxy & Mirrors -->
    <section v-else-if="activeTab === 'network'" class="stack">
      <CapabilityGate capability="network.sources">
        <div class="grid-2">
          <div class="panel panel-body stack">
            <h2 class="panel-title">{{ t("settings.networkManagerScope") }}</h2>
            <template v-if="connection.hasCapability('network.installRelay')">
              <label class="field">
                <span class="field-label">{{ t("settings.installRelay") }}</span>
                <input v-model="installRelayPrefix" type="url" class="input mono" maxlength="2048" autocomplete="off" />
                <span class="text-muted">{{ t("settings.installRelayHelp") }}</span>
              </label>
              <label v-if="installRelayPrefix.trim()" class="field">
                <span class="field-label">{{ t("settings.installRelayAddress") }}</span>
                <input v-model="installRelayAddress" class="input mono" maxlength="45" autocomplete="off" />
              </label>
            </template>
            <div class="field">
              <label class="field-label">{{ t("welcome.proxyModeLabel") }}</label>
              <UiSelect
                :model-value="networkDraft.manager.proxy.mode"
                :options="proxyModeOptions"
                :aria-label="t('welcome.proxyModeLabel')"
                @update:model-value="(val) => { networkDraft.manager.proxy.mode = val as NetworkConfiguration['manager']['proxy']['mode']; }"
              />
            </div>
            <div v-if="networkDraft.manager.proxy.mode === 'manual'" class="field">
              <label class="field-label">{{ t("settings.proxyUrl") }}</label>
              <input v-model="managerProxyUrl" type="text" class="input mono" />
              <span v-if="managerProxyError" class="field-error">{{ managerProxyError }}</span>
            </div>
            <div class="field">
              <label class="field-label">{{ t("welcome.sourcePolicyLabel") }}</label>
              <UiSelect
                :model-value="networkDraft.manager.sourcePolicy"
                :options="sourcePolicyOptions"
                :aria-label="t('welcome.sourcePolicyLabel')"
                @update:model-value="(val) => { networkDraft.manager.sourcePolicy = val as NetworkConfiguration['manager']['sourcePolicy']; }"
              />
            </div>
          </div>

          <div class="panel panel-body stack">
            <h2 class="panel-title">{{ t("settings.networkRuntimeScope") }}</h2>
            <div class="field">
              <label class="field-label">{{ t("welcome.proxyModeLabel") }}</label>
              <UiSelect
                :model-value="networkDraft.runtime.proxy.mode"
                :options="proxyModeOptions"
                :aria-label="t('welcome.proxyModeLabel')"
                @update:model-value="(val) => { networkDraft.runtime.proxy.mode = val as NetworkConfiguration['runtime']['proxy']['mode']; }"
              />
            </div>
            <div v-if="networkDraft.runtime.proxy.mode === 'manual'" class="field">
              <label class="field-label">{{ t("settings.proxyUrl") }}</label>
              <input v-model="runtimeProxyUrl" type="text" class="input mono" />
              <span v-if="runtimeProxyError" class="field-error">{{ runtimeProxyError }}</span>
            </div>
            <div class="field">
              <label class="field-label">{{ t("welcome.sourcePolicyLabel") }}</label>
              <UiSelect
                :model-value="networkDraft.runtime.sourcePolicy"
                :options="sourcePolicyOptions"
                :aria-label="t('welcome.sourcePolicyLabel')"
                @update:model-value="(val) => { networkDraft.runtime.sourcePolicy = val as NetworkConfiguration['runtime']['sourcePolicy']; }"
              />
            </div>
          </div>
        </div>

        <!-- Per-Source Overrides -->
        <div class="panel panel-body stack">
          <h3 class="panel-title">{{ t("settings.sourceOverridesTitle") }}</h3>
          <div class="row-wrap" style="align-items: flex-end">
            <div style="width: 150px">
              <UiSelect
                :model-value="overrideSource"
                :options="probeSourceOptions"
                size="sm"
                :aria-label="t('common.source')"
                @update:model-value="(val) => { overrideSource = val as NetworkSource; }"
              />
            </div>
            <div style="width: 156px">
              <UiSelect
                :model-value="overrideKind"
                :options="overrideKindOptions"
                size="sm"
                :aria-label="t('common.type')"
                @update:model-value="(val) => { overrideKind = val as 'mirror' | 'custom'; }"
              />
            </div>
            <div class="field" style="flex: 1; min-width: 220px">
              <input v-model="overrideUrl" type="url" class="input mono" placeholder="https://mirror.example.com/artifact.zip" />
              <span v-if="overrideUrlError" class="field-error">{{ overrideUrlError }}</span>
            </div>
            <UiTooltip :text="addOverrideDisabledReason">
              <button type="button" class="btn btn-sm" :disabled="!overrideUrl.trim() || Boolean(overrideUrlError)" @click="addOverride">
                <Plus :size="13" aria-hidden="true" />
                {{ t("settings.addOverride") }}
              </button>
            </UiTooltip>
          </div>

          <div
            v-for="[src, items] in Object.entries(networkDraft.manager.sourceOverrides ?? {}).filter(([, list]) => list.length > 0)"
            :key="src"
            class="stack-sm"
          >
            <span class="text-xs text-muted mono">{{ src }}</span>
            <div v-for="(ov, idx) in items" :key="`${src}-${idx}`" class="row-between panel-subtle" style="padding: 6px 10px; border-radius: var(--radius-sm)">
              <span class="mono text-xs truncate">{{ ov.kind }} · {{ ov.url }}</span>
              <button type="button" class="btn btn-icon btn-ghost btn-sm" @click="removeOverride(src, idx)">
                <Trash2 :size="13" aria-hidden="true" />
              </button>
            </div>
          </div>

          <div>
            <UiTooltip :text="saveNetworkDisabledReason">
              <button
                type="button"
                class="btn btn-primary"
                :disabled="saving || Boolean(managerProxyError) || Boolean(runtimeProxyError)"
                @click="saveNetwork"
              >
                <Save :size="14" aria-hidden="true" />
                {{ saving ? t("actions.saving") : t("actions.save") }}
              </button>
            </UiTooltip>
          </div>
        </div>

        <!-- Fixed Source Probe -->
        <div v-if="connection.hasCapability('network.probe')" class="panel panel-body stack">
          <h3 class="panel-title">{{ t("settings.probeSourceTitle") }}</h3>
          <div class="row-wrap">
            <div style="width: 190px">
              <UiSelect
                :model-value="probeSource"
                :options="probeSourceOptions"
                size="sm"
                :aria-label="t('settings.probeSourceTitle')"
                @update:model-value="(val) => { probeSource = val as NetworkSource; }"
              />
            </div>
            <button type="button" class="btn" :disabled="probing" @click="runProbe">
              <Wifi :size="14" aria-hidden="true" />
              {{ probing ? t("actions.processing") : t("settings.probeSourceBtn") }}
            </button>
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

        <CapabilityGate capability="network.credentials" compact />
      </CapabilityGate>
    </section>

    <ProtectionSettings v-else-if="activeTab === 'protection' && connection.hasCapability('plugins.protection')" />

    <!-- Tab 4: Desktop & Lifecycle -->
    <section v-else class="stack">
      <div class="panel panel-body stack">
        <div class="row-between">
          <h2 class="panel-title">
            <Monitor :size="16" aria-hidden="true" />
            {{ t("settings.desktopCloseTitle") }}
          </h2>
          <StatusBadge
            v-if="ownerState"
            :status="ownerState.stopping ? 'stopping' : 'ok'"
            :label="ownerState.stopping ? t('settings.ownerStopping') : t('settings.ownerActive')"
          />
        </div>
        <div v-if="connection.isLocalIpc && closeBehavior" class="field">
          <label class="field-label" for="desktop-close-behavior">{{ t("settings.desktopCloseTitle") }}</label>
          <UiSelect
            id="desktop-close-behavior"
            :model-value="closeBehavior"
            :options="closeBehaviorOptions"
            :aria-label="t('settings.desktopCloseTitle')"
            @update:model-value="changeCloseBehavior"
          />
        </div>
        <p v-else-if="connection.isDesktopShell" class="text-sm text-secondary" style="margin: 0">
          {{ t("settings.desktopCloseCurrent") }}
        </p>
        <button v-if="connection.isLocalIpc && connection.desktopFeatures?.openDirectories" type="button" class="btn btn-sm" @click="openLogs">
          {{ t("desktop.openLogs") }}
        </button>
        <p v-if="connection.isDesktopShell" class="text-sm text-secondary" style="margin: 0">
          {{ t("settings.desktopMenuGuide") }}
        </p>
        <div v-else class="banner banner-info">
          <Info :size="16" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("settings.desktopWebWarning") }}</span>
          </div>
        </div>

        <hr class="divider" />

        <div v-if="connection.isLocalIpc && connection.desktopFeatures?.notifications" class="field">
          <button
            type="button"
            class="btn btn-sm"
            @click="desktopAction({ operation: 'notify', notice: 'test' }).catch((failure: unknown) => { error = failure; })"
          >
            {{ t("settings.desktopNotificationTest") }}
          </button>
        </div>

        <div v-if="connection.isLocalIpc && connection.desktopFeatures?.autostart" class="field">
          <h3 class="field-label">{{ t("settings.desktopAutostart") }}</h3>
          <p class="field-hint">{{ t("settings.desktopAutostartNote") }}</p>
          <p v-if="autostart === 'conflict' || autostart === null" class="text-sm text-secondary">
            {{ t(autostart === 'conflict' ? "settings.desktopAutostartConflict" : "settings.desktopAutostartUnavailable") }}
          </p>
          <button v-else type="button" class="btn btn-sm" :disabled="changingAutostart" @click="changeAutostart">
            {{ t(autostart === 'configured' ? "settings.desktopAutostartDisable" : "settings.desktopAutostartEnable") }}
          </button>
        </div>
        <p v-else-if="connection.isDesktopShell" class="text-xs text-muted" style="margin: 0">
          {{ t("settings.desktopPendingCaps") }}
        </p>
      </div>

      <CapabilityGate capability="instance.autoStart" compact />
    </section>
  </div>
</template>
