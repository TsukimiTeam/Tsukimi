<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import { newIdempotencyKey } from "@/utils/format";

const props = defineProps<{ provider: "git" | "node"; disabled?: boolean }>();
const model = defineModel<string>({ required: true });
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const path = ref("");
const busy = ref(false);
const error = ref<unknown>(null);
const runtimes = computed(() => workspace.runtimes.filter((r) => r.provider === props.provider && r.health?.healthy === true));
const candidates = computed(() => workspace.platformReport?.systemCandidates.filter((r) => r.provider === props.provider && r.path) ?? []);

async function usePath(executablePath: string, ownership: "system" | "custom"): Promise<void> {
  if (busy.value || props.disabled || !executablePath.trim()) return;
  const scope = connection.scopeKey;
  const client = connection.getClient();
  busy.value = true;
  error.value = null;
  try {
    const accepted = await client.registerRuntime({ provider: props.provider, ownership, executablePath: executablePath.trim(), confirmed: true }, newIdempotencyKey());
    const task = await workspace.followTask(accepted.taskId);
    if (scope !== connection.scopeKey) return;
    if (task.state !== "succeeded") throw task.error ?? new Error(t("existingEnvironment.verificationFailed"));
    await workspace.loadRuntimesBundle();
    if (scope !== connection.scopeKey) return;
    const id = (task.result as Record<string, unknown> | null)?.runtimeId;
    if (typeof id !== "string" || !runtimes.value.some((r) => r.id === id)) throw new Error(t("existingEnvironment.verificationFailed"));
    model.value = id;
    path.value = "";
  } catch (err) {
    if (scope === connection.scopeKey) error.value = err;
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="panel-subtle panel-body stack-sm" :data-runtime-picker="provider">
    <label class="field-label" :for="`existing-${provider}`">{{ provider === "node" ? "Node.js" : "Git" }}</label>
    <select :id="`existing-${provider}`" v-model="model" class="select" :disabled="disabled || busy">
      <option value="">{{ t("existingEnvironment.choose") }}</option>
      <option v-for="rt in runtimes" :key="rt.id" :value="rt.id">
        {{ rt.version }} · {{ rt.ownership }} · {{ rt.location }}
      </option>
    </select>
    <template v-if="connection.hasCapability('runtime.register')">
      <p class="text-xs text-secondary">{{ t("existingEnvironment.verifyHint") }}</p>
      <div v-for="candidate in candidates" :key="candidate.path!" class="stack-sm">
        <span class="mono text-xs break-all">{{ candidate.path }}</span>
        <button type="button" class="btn btn-sm" :disabled="disabled || busy" @click="usePath(candidate.path!, 'system')">
          {{ busy ? t("actions.processing") : t("existingEnvironment.useDetected") }}
        </button>
      </div>
      <details>
        <summary class="text-sm">{{ t("existingEnvironment.manual") }}</summary>
        <div class="stack-sm">
          <label class="field-label" :for="`existing-path-${provider}`">{{ t("environment.executablePath") }}</label>
          <input :id="`existing-path-${provider}`" v-model="path" class="input mono" :disabled="disabled || busy" :placeholder="provider === 'node' ? 'D:\\node\\node.exe' : 'C:\\Program Files\\Git\\cmd\\git.exe'" />
          <NativePathButton kind="file" @selected="path = $event" />
          <button type="button" class="btn btn-sm" :disabled="disabled || busy || !path.trim()" @click="usePath(path, 'custom')">
            {{ busy ? t("actions.processing") : t("existingEnvironment.verifyUse") }}
          </button>
        </div>
      </details>
    </template>
    <ErrorBanner v-if="error" :error="error" />
  </div>
</template>
