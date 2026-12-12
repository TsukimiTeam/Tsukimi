<script setup lang="ts">
import ExistingRuntimePicker from "@/components/instance/ExistingRuntimePicker.vue";
import ExecutionModePicker from "@/components/instance/ExecutionModePicker.vue";
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { useOperationScope } from "@/composables/useOperationScope";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import type { Task } from "@tsukimi/types";
import { ArrowLeft, Search, FolderInput, CheckCircle2 } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useToastStore } from "@/stores/toast";
import { newIdempotencyKey } from "@/utils/format";

const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const toast = useToastStore();
const operation = useOperationScope();

const projectPath = ref("");
const executionMode = ref<"normal" | "isolated" | null>(null);
const canSubmitMode = computed(
  () =>
    executionMode.value === "normal" ||
    (executionMode.value === "isolated" && connection.hasCapability("instance.secureExecution")),
);
const name = ref("");
const gitRuntimeId = ref("");
const nodeRuntimeId = ref("");
const entrypoint = ref("app.js");
const inheritEnvironment = ref(true);
const importedId = ref<string | null>(null);
const inspecting = ref(false);
const importing = ref(false);
const inspectTask = shallowRef<Task | null>(null);
const importTask = shallowRef<Task | null>(null);
const error = ref<unknown>(null);

watch([projectPath, gitRuntimeId, executionMode], () => {
  inspectTask.value = null;
}, { flush: "sync" });

const inspectBlockedReason = computed(() => {
  if (importedId.value) return t("existingEnvironment.setupFailed");
  if (!canSubmitMode.value) return t("setup.needPermission");
  if (!projectPath.value.trim()) return t("setup.needPath");
  if (!gitRuntimeId.value) return `${t("existingEnvironment.choose")} (Git)`;
  return undefined;
});

const importBlockedReason = computed(() => {
  if (!canSubmitMode.value) return t("setup.needPermission");
  if (!projectPath.value.trim()) return t("setup.needPath");
  if (!name.value.trim()) return t("setup.needName");
  if (!gitRuntimeId.value) return `${t("existingEnvironment.choose")} (Git)`;
  if (!nodeRuntimeId.value) return `${t("existingEnvironment.choose")} (Node.js)`;
  if (!entrypoint.value.trim()) return t("existingEnvironment.entrypoint");
  return undefined;
});

const readyToImport = computed(() => !importBlockedReason.value);

const inspectSummary = computed(() => {
  const res = inspectTask.value?.state === "succeeded"
    ? (inspectTask.value.result as Record<string, unknown> | null)
    : null;
  if (!res) return null;
  const git = (res.git as Record<string, unknown> | undefined) ?? undefined;
  return {
    framework: typeof res.framework === "string" ? res.framework : null,
    branch: typeof git?.branch === "string" ? git.branch : null,
    commit: typeof git?.commit === "string" ? git.commit.slice(0, 10) : null,
    dirty: typeof git?.dirty === "boolean" ? git.dirty : null,
    raw: res,
  };
});

async function saveLaunchSettings(id: string): Promise<void> {
  operation.assertCurrent();
  const client = connection.getClient();
  const configuration = await client.instanceConfiguration(id);
  operation.assertCurrent();
  await client.updateInstanceRuntimeBindings(
    id,
    {
      bindings: [
        { provider: "git", runtimeId: gitRuntimeId.value },
        { provider: "node", runtimeId: nodeRuntimeId.value },
      ],
    },
    newIdempotencyKey(),
  );
  operation.assertCurrent();
  await client.updateInstanceConfiguration(
    id,
    {
      configuration: {
        ...configuration,
        entrypoint: entrypoint.value.trim(),
        inheritEnvironment: inheritEnvironment.value,
      },
      confirmed: true,
    },
    newIdempotencyKey(),
  );
  operation.assertCurrent();
  toast.push("ok", t("taskKinds.instance_import"), name.value.trim());
  connection.resyncNow();
  await router.push(`/instances/${id}`);
}

async function runInspect(): Promise<void> {
  if (inspecting.value || importing.value || !executionMode.value || inspectBlockedReason.value) return;
  inspecting.value = true;
  error.value = null;
  inspectTask.value = null;
  try {
    const accepted = await connection.getClient().inspectInstance(
      {
        ...(connection.hasCapability("instance.isolationPolicy") ? { executionMode: executionMode.value } : {}),
        projectPath: projectPath.value.trim(),
        gitRuntimeId: gitRuntimeId.value,
        confirmed: true,
        ...(name.value.trim() ? { name: name.value.trim() } : {}),
      },
      newIdempotencyKey(),
    );
    operation.assertCurrent();
    inspectTask.value = await workspace.followTask(accepted.taskId, {
      signal: operation.signal,
      onProgress: (tk) => {
        inspectTask.value = tk;
      },
    });
    operation.assertCurrent();
    if (inspectTask.value.error) {
      error.value = inspectTask.value.error;
    } else if (!name.value.trim()) {
      const segments = projectPath.value.trim().split(/[\\/]/).filter(Boolean);
      name.value = segments.at(-1) ?? "Yunzai";
    }
  } catch (err) {
    error.value = err;
  } finally {
    inspecting.value = false;
  }
}

async function runImport(): Promise<void> {
  if (!executionMode.value || !readyToImport.value || importing.value) return;
  importing.value = true;
  error.value = null;
  try {
    if (importedId.value) {
      await saveLaunchSettings(importedId.value);
      return;
    }
    const accepted = await connection.getClient().importInstance(
      {
        ...(connection.hasCapability("instance.isolationPolicy") ? { executionMode: executionMode.value } : {}),
        projectPath: projectPath.value.trim(),
        name: name.value.trim(),
        gitRuntimeId: gitRuntimeId.value,
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    operation.assertCurrent();
    workspace.setTaskHint?.(accepted.taskId, { instanceName: name.value.trim() });
    importTask.value = await workspace.followTask(accepted.taskId, {
      signal: operation.signal,
      onProgress: (tk) => {
        importTask.value = tk;
      },
    });
    operation.assertCurrent();
    if (importTask.value.state === "succeeded") {
      const id = (importTask.value.result as Record<string, unknown> | null)?.instanceId;
      if (typeof id === "string") {
        importedId.value = id;
        await saveLaunchSettings(id);
      } else {
        await router.push("/instances");
      }
    } else if (importTask.value.error) {
      error.value = importTask.value.error;
    }
  } catch (err) {
    error.value = err;
  } finally {
    importing.value = false;
  }
}

onMounted(async () => {
  if (connection.hasCapability("runtime.inventory")) {
    try {
      await workspace.loadRuntimesBundle(operation.signal);
      operation.assertCurrent();
      for (const [provider, selected] of [
        ["git", gitRuntimeId],
        ["node", nodeRuntimeId],
      ] as const) {
        const healthy = workspace.runtimes.filter((r) => r.provider === provider && r.health?.healthy === true);
        const preferred = workspace.runtimeBindings?.bindings.find((b) => b.provider === provider)?.runtimeId;
        selected.value = healthy.find((r) => r.id === preferred)?.id ?? healthy[0]?.id ?? "";
      }
    } catch (err) {
      error.value = err;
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
          <h1 class="page-title">{{ t("instances.importTitle") }}</h1>
        </div>
        <p class="page-subtitle">{{ t("instances.importSubtitle") }}</p>
      </div>
    </header>

    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="instance.import">
      <p class="banner banner-info">{{ t("existingEnvironment.hint") }}</p>
      <fieldset class="mode-fields" :disabled="importing || inspecting">
        <ExecutionModePicker v-if="!importedId" v-model="executionMode" />
      </fieldset>

      <div class="panel panel-body stack">
        <div class="field">
          <div class="row-between">
            <label class="field-label" for="imp-path">{{ t("instances.absolutePath") }}</label>
            <NativePathButton v-if="!importing && !inspecting && !importedId" @selected="projectPath = $event" />
          </div>
          <input
            id="imp-path"
            v-model="projectPath"
            :disabled="importing || inspecting || !!importedId"
            type="text"
            class="input mono"
            :placeholder="t('instances.pathPlaceholderWin')"
          />
        </div>

        <div class="field">
          <label class="field-label" for="imp-name">{{ t("instances.instanceName") }}</label>
          <input
            id="imp-name"
            v-model="name"
            type="text"
            class="input"
            :disabled="importing || !!importedId"
            placeholder="My Existing Yunzai"
          />
        </div>

        <div class="grid-2">
          <ExistingRuntimePicker v-model="gitRuntimeId" provider="git" :disabled="importing || inspecting" />
          <ExistingRuntimePicker v-model="nodeRuntimeId" provider="node" :disabled="importing || inspecting" />
        </div>

        <hr class="divider" />
        <h2 class="panel-title">{{ t("existingEnvironment.launchTitle") }}</h2>
        <p class="text-sm text-secondary" style="margin: 0">{{ t("existingEnvironment.launchHint") }}</p>

        <div class="field">
          <label class="field-label" for="imp-entrypoint">{{ t("existingEnvironment.entrypoint") }}</label>
          <input
            id="imp-entrypoint"
            v-model="entrypoint"
            class="input mono"
            :disabled="importing"
            placeholder="app.js"
          />
          <p class="text-xs text-muted" style="margin: 0">{{ t("existingEnvironment.entrypointHint") }}</p>
        </div>

        <label class="checkbox-row">
          <input v-model="inheritEnvironment" type="checkbox" :disabled="importing" />
          <span>{{ t("existingEnvironment.inherit") }}</span>
        </label>

        <div v-if="importedId" class="banner banner-warn">
          <div class="banner-body">
            <span class="banner-text">{{ t("existingEnvironment.setupFailed") }}</span>
            <button
              class="btn btn-sm"
              type="button"
              @click="router.push(`/instances/${importedId}/settings`)"
            >
              {{ t("existingEnvironment.openSettings") }}
            </button>
          </div>
        </div>

        <div class="row-wrap">
          <UiTooltip :text="inspectBlockedReason">
            <button
              type="button"
              class="btn"
              :disabled="!!inspectBlockedReason || inspecting || importing"
              @click="runInspect"
            >
              <Search :size="14" aria-hidden="true" />
              {{ inspecting ? t("actions.processing") : t("instances.inspectDir") }}
            </button>
          </UiTooltip>
          <UiTooltip :text="importBlockedReason">
            <button
              type="button"
              class="btn btn-primary"
              :disabled="!readyToImport || importing || inspecting"
              @click="runImport"
            >
              <FolderInput :size="14" aria-hidden="true" />
              {{
                importing
                  ? t("actions.processing")
                  : importedId
                    ? t("existingEnvironment.retrySetup")
                    : t("instances.confirmImport")
              }}
            </button>
          </UiTooltip>
          <span v-if="importBlockedReason" class="field-hint">{{ importBlockedReason }}</span>
        </div>
      </div>

      <TaskProgressCard v-if="inspectTask" :task="inspectTask" />

      <div v-if="inspectSummary" class="panel panel-body stack-sm">
        <div class="row">
          <CheckCircle2 :size="16" class="text-ok" aria-hidden="true" />
          <h2 class="panel-title">{{ t("instances.inspectDir") }}</h2>
        </div>
        <div class="kv-grid">
          <template v-if="inspectSummary.framework">
            <span class="kv-key">{{ t("instances.framework") }}</span>
            <span class="kv-val mono">{{ inspectSummary.framework }}</span>
          </template>
          <template v-if="inspectSummary.branch || inspectSummary.commit">
            <span class="kv-key">{{ t("plugins.gitInfo") }}</span>
            <span class="kv-val mono">
              {{ inspectSummary.branch ?? "HEAD" }}
              <template v-if="inspectSummary.commit">@ {{ inspectSummary.commit }}</template>
            </span>
          </template>
        </div>
        <details class="dev-accordion">
          <summary>{{ t("setup.technicalDetails") }}</summary>
          <div class="dev-accordion-body">
            <pre class="code-block text-xs">{{ JSON.stringify(inspectSummary.raw, null, 2) }}</pre>
          </div>
        </details>
      </div>

      <TaskProgressCard v-if="importTask" :task="importTask" />
    </CapabilityGate>
  </div>
</template>

<style scoped>
.mode-fields { border: 0; padding: 0; margin: 0; min-width: 0; }
</style>
