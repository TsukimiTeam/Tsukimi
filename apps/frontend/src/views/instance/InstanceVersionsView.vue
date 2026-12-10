<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import type { Task } from "@tsukimi/types";
import { GitBranch, Search } from "lucide-vue-next";
import CapabilityGate from "@/components/ui/CapabilityGate.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import TaskProgressCard from "@/components/ui/TaskProgressCard.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { newIdempotencyKey } from "@/utils/format";

const route = useRoute();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();

const instanceId = computed(() => String(route.params.id ?? ""));
const instance = computed(() => workspace.instances.find((i) => i.id === instanceId.value) ?? null);
const gitRuntimeId = ref("");
const inspecting = ref(false);
const inspectTask = shallowRef<Task | null>(null);
const error = ref<unknown>(null);

const gitRuntimes = computed(() =>
  workspace.runtimes.filter((r) => r.provider === "git" && r.health?.healthy === true),
);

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
          <div class="field" style="flex: 1; min-width: 200px">
            <label class="field-label" for="ver-git">{{ t("instances.gitRuntime") }}</label>
            <select id="ver-git" v-model="gitRuntimeId" class="select">
              <option value="">—</option>
              <option v-for="rt in gitRuntimes" :key="rt.id" :value="rt.id">
                {{ rt.version }} ({{ rt.ownership }})
              </option>
            </select>
          </div>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="inspecting || !gitRuntimeId || !instance?.projectPath"
            @click="runInspect"
          >
            <Search :size="14" aria-hidden="true" />
            {{ inspecting ? t("actions.processing") : t("versions.inspectNow") }}
          </button>
        </div>

        <TaskProgressCard v-if="inspectTask" :task="inspectTask" compact />

        <div v-if="inspectTask?.state === 'succeeded' && inspectTask.result" class="stack-sm">
          <h3 class="panel-title">
            <GitBranch :size="15" aria-hidden="true" />
            Read-Only Git Inspection
          </h3>
          <pre class="code-block text-xs">{{ JSON.stringify(inspectTask.result, null, 2) }}</pre>
        </div>
      </div>
    </CapabilityGate>
  </div>
</template>
