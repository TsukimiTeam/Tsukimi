<script setup lang="ts">
import IsolationSettings from "@/components/instance/IsolationSettings.vue";
import { computed, onMounted, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type {
  InstanceConfiguration,
  InstanceProcess,
  ManifestProvider,
  RuntimeBinding,
  RuntimeBindings,
} from "@tsukimi/types";
import { Plus, Trash2, Save, RotateCcw, AlertTriangle } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { formatShortId, newIdempotencyKey } from "@/utils/format";
import { formatProviderName } from "@/utils/presentation";
import { validateOrdinaryEnvKey } from "@/utils/validation";

const route = useRoute();
const router = useRouter();
const { t, te } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const summary = computed(() => workspace.unifiedInstances.find((i) => i.id === instanceId.value) ?? null);
const isRunning = computed(() => summary.value?.observedState === "running");
const activeTab = ref<"runtime" | "bindings" | "danger">("runtime");

const config = ref<InstanceConfiguration | null>(null);
const argsText = ref("");
const envRows = ref<Array<{ key: string; value: string }>>([]);
const bindingsInfo = ref<RuntimeBindings | null>(null);
const bindingDraft = ref<Record<string, string>>({});
const processInfo = ref<InstanceProcess | null>(null);

const loading = ref(false);
const saving = ref(false);
const showForgetConfirm = ref(false);
const error = ref<unknown>(null);

const providers: readonly ManifestProvider[] = [
  "node",
  "git",
  "pnpm",
  "redis_windows",
  "valkey",
  "browser",
  "ffmpeg",
];

const dbModeOptions = computed<SelectOption[]>(() => [
  { value: "disabled", label: t("instanceSettings.dbDisabled") },
  { value: "managed", label: t("instanceSettings.dbManaged") },
  { value: "external", label: t("instanceSettings.dbExternal") },
]);

const envErrors = computed(() =>
  envRows.value.map((row) => (row.key.trim() ? validateOrdinaryEnvKey(row.key.trim()) : null)),
);
const hasEnvErrors = computed(() => envErrors.value.some(Boolean));

function ownershipLabel(ownership: string): string {
  if (ownership === "managed") return t("environment.ownershipManaged");
  if (ownership === "system") return t("environment.ownershipSystem");
  return t("environment.ownershipCustom");
}

function bindingOptionsFor(provider: ManifestProvider): SelectOption[] {
  const effective = effectiveBindingFor(provider);
  const effRt = effective ? workspace.runtimes.find((r) => r.id === effective) : undefined;
  const inheritDesc = effRt
    ? `${effRt.version} (${ownershipLabel(effRt.ownership)})`
    : t("common.none");
  return [
    {
      value: "",
      label: `${t("instanceSettings.inheritedBadge")} · ${inheritDesc}`,
    },
    ...workspace.runtimes
      .filter((r) => r.provider === provider)
      .map((rt) => ({
        value: rt.id,
        label: rt.version,
        badge: ownershipLabel(rt.ownership),
        badgeTone: (rt.ownership === "managed" ? "accent" : "info") as "accent" | "info",
        description: rt.location,
      })),
  ];
}

async function loadSettings(): Promise<void> {
  loading.value = true;
  error.value = null;
  const client = connection.getClient();
  try {
    if (connection.hasCapability("instance.configuration")) {
      const cfg = await client.instanceConfiguration(instanceId.value);
      config.value = structuredClone(cfg);
      argsText.value = cfg.arguments.join("\n");
      envRows.value = Object.entries(cfg.environment).map(([key, value]) => ({ key, value }));
    }
    if (connection.hasCapability("runtime.inventory")) {
      await workspace.loadRuntimesBundle();
    }
    if (connection.hasCapability("runtime.bindings")) {
      bindingsInfo.value = await client.instanceRuntimeBindings(instanceId.value);
      const draft: Record<string, string> = {};
      for (const p of providers) {
        const override = bindingsInfo.value.bindings.find((b) => b.provider === p);
        draft[p] = override?.runtimeId ?? "";
      }
      bindingDraft.value = draft;
    }
    if (connection.hasCapability("instance.lifecycle")) {
      processInfo.value = await client.instanceProcess(instanceId.value).catch(() => null);
    }
  } catch (err) {
    error.value = err;
  } finally {
    loading.value = false;
  }
}

async function saveConfiguration(): Promise<void> {
  if (!config.value || hasEnvErrors.value) return;
  saving.value = true;
  error.value = null;
  try {
    const environment: Record<string, string> = {};
    for (const row of envRows.value) {
      if (row.key.trim()) {
        environment[row.key.trim()] = row.value;
      }
    }
    const cleanEntrypoint = config.value.entrypoint?.trim() || null;
    const payload: InstanceConfiguration = {
      ...config.value,
      entrypoint: cleanEntrypoint,
      arguments: cleanEntrypoint
        ? argsText.value
            .split("\n")
            .map((line) => line.trim())
            .filter(Boolean)
        : [],
      cwd: cleanEntrypoint ? config.value.cwd.trim() || "." : ".",
      environment,
      bridgeRequested: config.value.bridgeRequested,
    };
    const updated = await connection
      .getClient()
      .updateInstanceConfiguration(
        instanceId.value,
        { configuration: payload, confirmed: true },
        newIdempotencyKey(),
      );
    config.value = updated;
    toast.push("ok", t("instanceSettings.title"), t("settings.saved"));
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

async function saveInstanceBindings(resetAll = false): Promise<void> {
  saving.value = true;
  error.value = null;
  try {
    const bindings: RuntimeBinding[] = [];
    if (!resetAll) {
      for (const p of providers) {
        const rtId = bindingDraft.value[p];
        if (rtId) bindings.push({ provider: p, runtimeId: rtId });
      }
    }
    bindingsInfo.value = await connection
      .getClient()
      .updateInstanceRuntimeBindings(instanceId.value, { bindings }, newIdempotencyKey());
    const nextDraft: Record<string, string> = {};
    for (const p of providers) {
      nextDraft[p] = bindingsInfo.value.bindings.find((b) => b.provider === p)?.runtimeId ?? "";
    }
    bindingDraft.value = nextDraft;
    toast.push("ok", t("instanceSettings.tabBindings"), t("settings.saved"));
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

async function confirmForget(): Promise<void> {
  saving.value = true;
  error.value = null;
  try {
    const accepted = await connection
      .getClient()
      .forgetInstance(instanceId.value, { confirmed: true }, newIdempotencyKey());
    showForgetConfirm.value = false;
    const finished = await workspace.followTask(accepted.taskId);
    if (finished.state === "succeeded") {
      toast.push("ok", t("actions.forget"), summary.value?.name);
      connection.resyncNow();
      await router.replace("/instances");
    } else if (finished.error) {
      error.value = finished.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    saving.value = false;
  }
}

function effectiveBindingFor(provider: ManifestProvider): string | null {
  return bindingsInfo.value?.effectiveBindings.find((b) => b.provider === provider)?.runtimeId ?? null;
}

function isOverridden(provider: ManifestProvider): boolean {
  return Boolean(bindingsInfo.value?.bindings.some((b) => b.provider === provider));
}

onMounted(() => {
  void loadSettings();
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("instanceSettings.title") }}</h2>
        <p class="page-subtitle">{{ t("instanceSettings.subtitle") }}</p>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <div class="tab-bar" role="tablist">
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'runtime' }" @click="activeTab = 'runtime'">
        {{ t("instanceSettings.tabRuntime") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'bindings' }" @click="activeTab = 'bindings'">
        {{ t("instanceSettings.tabBindings") }}
      </button>
      <button type="button" role="tab" class="tab-item" :class="{ active: activeTab === 'danger' }" @click="activeTab = 'danger'">
        {{ t("instanceSettings.tabDanger") }}
      </button>
    </div>

    <!-- Tab 1: Process & Launch Configuration -->
    <section v-if="activeTab === 'runtime'" class="stack">
      <IsolationSettings v-if="connection.hasCapability('instance.isolationPolicy')" :instance-id="instanceId" />
      <CapabilityGate capability="instance.configuration">
        <div v-if="config" class="panel panel-body stack-lg">
          <div class="grid-2">
            <div class="field">
              <label class="field-label" for="cfg-notes">{{ t("instanceSettings.notes") }}</label>
              <input id="cfg-notes" v-model="config.notes" type="text" class="input" />
            </div>
            <div class="field">
              <label class="field-label" for="cfg-entry">{{ t("instanceSettings.entrypoint") }}</label>
              <input id="cfg-entry" v-model="config.entrypoint" type="text" class="input mono" placeholder="app.js" />
            </div>
          </div>

          <div class="grid-2">
            <div class="field">
              <label class="field-label" for="cfg-args">{{ t("instanceSettings.arguments") }}</label>
              <UiTooltip :text="!config.entrypoint ? t('instanceSettings.entrypoint') : undefined" block>
                <textarea id="cfg-args" v-model="argsText" class="textarea textarea-code" :disabled="!config.entrypoint" />
              </UiTooltip>
            </div>
            <div class="field">
              <label class="field-label" for="cfg-cwd">{{ t("instanceSettings.cwd") }}</label>
              <UiTooltip :text="!config.entrypoint ? t('instanceSettings.entrypoint') : undefined" block>
                <input id="cfg-cwd" v-model="config.cwd" type="text" class="input mono" :disabled="!config.entrypoint" />
              </UiTooltip>
            </div>
          </div>

          <!-- Database Configuration -->
          <div class="grid-2">
            <div class="field">
              <label class="field-label" for="cfg-db-mode">{{ t("instanceSettings.databaseMode") }}</label>
              <UiSelect id="cfg-db-mode" v-model="config.database.mode" :options="dbModeOptions" />
            </div>
            <div class="field">
              <label class="field-label" for="cfg-db-port">{{ t("instanceSettings.dbPort") }}</label>
              <input id="cfg-db-port" v-model.number="config.database.port" type="number" class="input tabular" min="0" max="65535" />
            </div>
          </div>

          <!-- Restart Backoff & Terminal/Log Policy -->
          <div class="stack">
            <label class="checkbox-row">
              <input v-model="config.restart.enabled" type="checkbox" />
              <span>{{ t("instanceSettings.restartEnabled") }}</span>
            </label>
            <div class="grid-4">
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.maxAttempts") }}</label>
                <input v-model.number="config.restart.maxAttempts" type="number" class="input tabular" min="0" max="20" />
              </div>
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.windowSeconds") }}</label>
                <input v-model.number="config.restart.windowSeconds" type="number" class="input tabular" min="10" />
              </div>
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.baseDelayMs") }}</label>
                <input v-model.number="config.restart.baseDelayMs" type="number" class="input tabular" min="100" />
              </div>
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.maxDelayMs") }}</label>
                <input v-model.number="config.restart.maxDelayMs" type="number" class="input tabular" min="100" />
              </div>
            </div>

            <div class="grid-4">
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.logMaxBytes") }}</label>
                <input v-model.number="config.logs.maxBytes" type="number" class="input tabular" />
              </div>
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.logMaxRows") }}</label>
                <input v-model.number="config.logs.maxRows" type="number" class="input tabular" />
              </div>
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.termCols") }}</label>
                <input v-model.number="config.terminal.columns" type="number" class="input tabular" min="20" max="500" />
              </div>
              <div class="field">
                <label class="field-label">{{ t("instanceSettings.termRows") }}</label>
                <input v-model.number="config.terminal.rows" type="number" class="input tabular" min="5" max="200" />
              </div>
            </div>
          </div>

          <!-- Ordinary Environment Variables -->
          <div class="stack-sm">
            <div class="row-between">
              <span class="field-label">{{ t("instanceSettings.envVars") }}</span>
              <button type="button" class="btn btn-sm" @click="envRows.push({ key: '', value: '' })">
                <Plus :size="13" aria-hidden="true" />
                {{ t("instanceSettings.addEnvVar") }}
              </button>
            </div>
            <div v-for="(row, idx) in envRows" :key="idx" class="row" style="align-items: flex-start">
              <div class="field" style="flex: 1">
                <input v-model="row.key" type="text" class="input mono" placeholder="NODE_ENV" />
                <span v-if="envErrors[idx]" class="field-error">{{ envErrors[idx] }}</span>
              </div>
              <input v-model="row.value" type="text" class="input mono" style="flex: 2" placeholder="production" />
              <button type="button" class="btn btn-icon btn-sm btn-ghost" @click="envRows.splice(idx, 1)">
                <Trash2 :size="14" aria-hidden="true" />
              </button>
            </div>
          </div>

          <div class="row-between">
            <span class="text-xs text-muted mono">revision {{ config.revision }}</span>
            <UiTooltip :text="hasEnvErrors ? t('errorCodes.VALIDATION_ERROR') : isRunning ? t('adapters.disabledStopRequired') : undefined">
              <button
                type="button"
                class="btn btn-primary"
                :disabled="saving || hasEnvErrors || isRunning"
                @click="saveConfiguration"
              >
                <Save :size="14" aria-hidden="true" />
                {{ saving ? t("actions.saving") : t("actions.save") }}
              </button>
            </UiTooltip>
          </div>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 2: Runtime Bindings & Live Leases -->
    <section v-else-if="activeTab === 'bindings'" class="stack">
      <CapabilityGate capability="runtime.bindings">
        <div class="panel">
          <div class="panel-header">
            <h3 class="panel-title">{{ t("instanceSettings.tabBindings") }}</h3>
            <div class="row">
              <button type="button" class="btn btn-sm" :disabled="saving" @click="saveInstanceBindings(true)">
                <RotateCcw :size="13" aria-hidden="true" />
                {{ t("actions.resetToInherit") }}
              </button>
              <button type="button" class="btn btn-sm btn-primary" :disabled="saving" @click="saveInstanceBindings(false)">
                {{ saving ? t("actions.saving") : t("actions.save") }}
              </button>
            </div>
          </div>
          <div class="panel-body stack">
            <div v-for="p in providers" :key="p" class="kv-grid" style="align-items: center">
              <div class="row">
                <span style="font-weight: 600">{{ formatProviderName(p, t, te) }}</span>
                <span class="badge" :class="isOverridden(p) ? 'badge-accent' : ''">
                  {{ isOverridden(p) ? t("instanceSettings.overriddenBadge") : t("instanceSettings.inheritedBadge") }}
                </span>
              </div>
              <UiSelect
                :model-value="bindingDraft[p] ?? ''"
                :options="bindingOptionsFor(p)"
                @update:model-value="(val) => { bindingDraft[p] = val; }"
              />
            </div>
          </div>
        </div>

        <div class="panel panel-body stack-sm">
          <h3 class="panel-title">{{ t("instanceSettings.liveLeasesTitle") }}</h3>
          <p class="text-xs text-secondary" style="margin: 0">{{ t("instanceSettings.liveLeasesHint") }}</p>
          <div v-if="processInfo && processInfo.runtimeIds.length > 0" class="row-wrap">
            <span v-for="id in processInfo.runtimeIds" :key="id" class="badge badge-info mono">
              lease:{{ formatShortId(id, 12) }}
            </span>
          </div>
          <span v-else class="text-xs text-muted">{{ t("status.not_observed") }}</span>
        </div>
      </CapabilityGate>
    </section>

    <!-- Tab 3: Danger Zone (Forget Registration) -->
    <section v-else class="stack">
      <div class="panel panel-body stack">
        <div class="row">
          <AlertTriangle :size="18" class="text-danger" aria-hidden="true" />
          <h3 class="panel-title">{{ t("instanceSettings.forgetTitle") }}</h3>
        </div>
        <p class="text-sm text-secondary" style="margin: 0">
          {{ t("instanceSettings.forgetDesc") }}
        </p>
        <div>
          <UiTooltip :text="isRunning ? t('adapters.disabledStopRequired') : !connection.hasCapability('instance.lifecycle') ? t('capabilities.defaultUnsupported') : undefined">
            <button
              type="button"
              class="btn btn-danger"
              :disabled="!connection.hasCapability('instance.lifecycle') || saving || isRunning"
              @click="showForgetConfirm = true"
            >
              <Trash2 :size="14" aria-hidden="true" />
              {{ t("actions.forget") }}
            </button>
          </UiTooltip>
        </div>
      </div>
    </section>

    <ConfirmModal
      :open="showForgetConfirm"
      :title="t('instanceSettings.forgetTitle')"
      :scope="summary ? `${summary.name} (${summary.id.slice(0, 8)})` : instanceId"
      :impact="t('instanceSettings.forgetDesc')"
      :require-phrase="summary?.name ?? 'FORGET'"
      danger
      :loading="saving"
      @close="showForgetConfirm = false"
      @confirm="confirmForget"
    />
  </div>
</template>
