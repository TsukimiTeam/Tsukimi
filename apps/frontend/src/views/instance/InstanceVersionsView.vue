<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { Task } from "@tsukimi/types";
import { GitBranch, Search } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useTasksStore } from "@/stores/tasks";
import { newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const tasksStore = useTasksStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const instance = computed(() => workspace.instances.find((i) => i.id === instanceId.value) ?? null);
const gitRuntimeId = ref("");
const inspecting = ref(false);
const inspectTask = shallowRef<Task | null>(null);
const error = ref<unknown>(null);

const gitRuntimes = computed(() =>
  workspace.runtimes.filter((r) => r.provider === "git" && r.health?.healthy === true),
);

const gitRuntimeOptions = computed<SelectOption[]>(() =>
  gitRuntimes.value.map((rt) => ({
    value: rt.id,
    label: `Git ${rt.version}`,
    badge:
      rt.ownership === "managed"
        ? t("environment.ownershipManaged")
        : rt.ownership === "system"
          ? t("environment.ownershipSystem")
          : t("environment.ownershipCustom"),
    badgeTone: rt.ownership === "managed" ? "accent" : "info",
    description: rt.location || undefined,
  })),
);

const inspectDisabledReason = computed(() => {
  if (!instance.value?.projectPath) return t("versions.projectPathMissing");
  if (!gitRuntimeId.value) return t("versions.gitRuntimeRequired");
  return undefined;
});

const inspectSummaryEntries = computed<Array<{ label: string; value: string }>>(() => {
  const res = inspectTask.value?.result;
  if (!res || typeof res !== "object") return [];
  const obj = res as Record<string, unknown>;
  const entries: Array<{ label: string; value: string }> = [];
  const pushStr = (label: string, val: unknown) => {
    if (typeof val === "string" && val.trim()) entries.push({ label, value: val });
    else if (typeof val === "boolean") entries.push({ label, value: val ? "Yes" : "No" });
  };
  pushStr(t("common.type"), obj.framework);
  const git = (typeof obj.git === "object" && obj.git !== null ? obj.git : obj) as Record<string, unknown>;
  pushStr("Branch", git.branch ?? obj.branch);
  pushStr("Commit", git.commit ?? git.head ?? obj.commit);
  pushStr("Remote", git.remote ?? git.remoteUrl ?? obj.remote);
  if (typeof git.dirty === "boolean") pushStr("Working Tree", git.dirty ? "Modified (dirty)" : "Clean");
  return entries;
});

async function runInspect(): Promise<void> {
  if (!instance.value?.projectPath || !gitRuntimeId.value) return;
  inspecting.value = true;
  error.value = null;
  try {
    const accepted = await connection.getClient().inspectInstance(
      {
        projectPath: instance.value.projectPath,
        gitRuntimeId: gitRuntimeId.value,
        confirmed: true,
      },
      newIdempotencyKey(),
    );
    tasksStore.setTaskHint(accepted.taskId, {
      instanceId: instanceId.value,
      instanceName: instance.value.name,
    });
    inspectTask.value = await workspace.followTask(accepted.taskId, {
      onProgress: (tk) => {
        inspectTask.value = tk;
      },
    });
    if (inspectTask.value.error) error.value = inspectTask.value.error;
  } catch (err) {
    error.value = err;
  } finally {
    inspecting.value = false;
  }
}

onMounted(async () => {
  if (connection.hasCapability("runtime.inventory")) {
    await workspace.loadRuntimesBundle().catch(() => undefined);
    gitRuntimeId.value = gitRuntimes.value[0]?.id ?? "";
  }
});
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h2 class="page-title">{{ t("versions.title") }}</h2>
        <p class="page-subtitle">{{ t("versions.subtitle") }}</p>
      </div>
    </header>

    <CapabilityGate capability="instance.update" :title="t('versions.title')" />
    <ErrorBanner v-if="error" :error="error" />

    <CapabilityGate capability="instance.inspect">
      <div class="panel panel-body stack">
        <div class="row-wrap" style="align-items: flex-end">
          <div class="field" style="flex: 1; min-width: 220px">
            <label class="field-label" for="ver-git">{{ t("instances.gitRuntime") }}</label>
            <UiSelect
              id="ver-git"
              v-model="gitRuntimeId"
              :options="gitRuntimeOptions"
              :placeholder="t('common.select')"
              :aria-label="t('instances.gitRuntime')"
            />
          </div>
          <UiTooltip :text="inspectDisabledReason">
            <button
              type="button"
              class="btn btn-primary"
              :disabled="inspecting || !gitRuntimeId || !instance?.projectPath"
              @click="runInspect"
            >
              <Search :size="14" aria-hidden="true" />
              {{ inspecting ? t("actions.processing") : t("versions.inspectNow") }}
            </button>
          </UiTooltip>
        </div>

        <TaskProgressCard v-if="inspectTask" :task="inspectTask" compact />

        <div v-if="inspectTask?.state === 'succeeded' && inspectTask.result" class="stack-sm">
          <h3 class="panel-title">
            <GitBranch :size="15" aria-hidden="true" />
            {{ t("versions.inspectResultTitle") }}
          </h3>
          <div v-if="inspectSummaryEntries.length > 0" class="panel-subtle panel-body kv-grid">
            <template v-for="entry in inspectSummaryEntries" :key="entry.label">
              <span class="kv-key">{{ entry.label }}</span>
              <span class="kv-val mono">{{ entry.value }}</span>
            </template>
          </div>
          <details class="dev-accordion" :open="inspectSummaryEntries.length === 0">
            <summary>{{ t("versions.rawJsonDetails") }}</summary>
            <div class="dev-accordion-body">
              <pre class="code-block text-xs">{{ JSON.stringify(inspectTask.result, null, 2) }}</pre>
            </div>
          </details>
        </div>
      </div>
    </CapabilityGate>
  </div>
</template>
