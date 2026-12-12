<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { CheckCircle2, PlusCircle } from "lucide-vue-next";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import NativePathButton from "@/components/ui/NativePathButton.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { newIdempotencyKey } from "@/utils/format";

const props = defineProps<{
  provider: "git" | "node" | "pnpm" | "browser";
  disabled?: boolean;
}>();
const model = defineModel<string>({ required: true });
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const path = ref("");
const busy = ref(false);
const error = ref<unknown>(null);

const runtimes = computed(() =>
  workspace.runtimes.filter((r) => r.provider === props.provider && r.health?.healthy === true),
);

const candidates = computed(() =>
  workspace.platformReport?.systemCandidates.filter((r) => r.provider === props.provider && r.path) ?? [],
);

function normalizePath(p: string | null | undefined): string {
  if (!p) return "";
  return p.trim().replace(/^\\\\\?\\/, "").replaceAll("/", "\\").toLowerCase();
}

function findRegisteredByPath(candidatePath: string | null) {
  const norm = normalizePath(candidatePath);
  if (!norm) return undefined;
  return runtimes.value.find((r) => normalizePath(r.location) === norm);
}

function ownershipLabel(ownership: string): string {
  if (ownership === "managed") return t("environment.ownershipManaged");
  if (ownership === "system") return t("environment.ownershipSystem");
  return t("environment.ownershipCustom");
}

const providerTitle = computed(() => {
  if (props.provider === "node") return "Node.js";
  if (props.provider === "git") return "Git";
  if (props.provider === "pnpm") return "pnpm";
  return t("environment.providerBrowser");
});

const selectOptions = computed<SelectOption[]>(() => [
  { value: "", label: t("existingEnvironment.choose") },
  ...runtimes.value.map((rt) => ({
    value: rt.id,
    label: `${rt.version}`,
    badge: ownershipLabel(rt.ownership),
    badgeTone: (rt.ownership === "managed" ? "accent" : "info") as "accent" | "info",
    description: rt.location,
  })),
]);

async function usePath(executablePath: string, ownership: "system" | "custom"): Promise<void> {
  if (busy.value || props.disabled || !executablePath.trim()) return;
  const scope = connection.scopeKey;
  const client = connection.getClient();
  busy.value = true;
  error.value = null;
  try {
    const accepted = await client.registerRuntime(
      { provider: props.provider, ownership, executablePath: executablePath.trim(), confirmed: true },
      newIdempotencyKey(),
    );
    const task = await workspace.followTask(accepted.taskId);
    if (scope !== connection.scopeKey) return;
    if (task.state !== "succeeded") {
      throw task.error ?? new Error(t("existingEnvironment.verificationFailed"));
    }
    await workspace.loadRuntimesBundle();
    if (scope !== connection.scopeKey) return;
    const id = (task.result as Record<string, unknown> | null)?.runtimeId;
    if (typeof id !== "string" || !runtimes.value.some((r) => r.id === id)) {
      throw new Error(t("existingEnvironment.verificationFailed"));
    }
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
    <label class="field-label" :for="`existing-${provider}`">{{ providerTitle }}</label>
    <UiSelect
      :id="`existing-${provider}`"
      v-model="model"
      :options="selectOptions"
      :disabled="disabled || busy"
      :placeholder="t('existingEnvironment.choose')"
    />
    <div v-if="model" class="text-xs text-muted mono truncate">
      {{ runtimes.find((r) => r.id === model)?.location }}
    </div>

    <template v-if="connection.hasCapability('runtime.register')">
      <p class="text-xs text-secondary" style="margin: 0">{{ t("existingEnvironment.verifyHint") }}</p>
      <div
        v-for="candidate in candidates"
        :key="candidate.path!"
        class="candidate-chip"
      >
        <span class="mono text-xs truncate" style="flex: 1; min-width: 0" :title="candidate.path!">
          {{ candidate.path }}
        </span>
        <template v-if="findRegisteredByPath(candidate.path)">
          <span class="badge badge-ok">
            <CheckCircle2 :size="12" aria-hidden="true" />
            {{ t("environment.alreadyAdded") }}
          </span>
          <button
            v-if="model !== findRegisteredByPath(candidate.path)?.id"
            type="button"
            class="btn btn-sm btn-ghost"
            :disabled="disabled || busy"
            @click="model = findRegisteredByPath(candidate.path)!.id"
          >
            {{ t("common.select") }}
          </button>
        </template>
        <button
          v-else
          type="button"
          class="btn btn-sm btn-soft"
          :disabled="disabled || busy"
          @click="usePath(candidate.path!, 'system')"
        >
          {{ busy ? t("actions.processing") : t("existingEnvironment.useDetected") }}
        </button>
      </div>

      <details class="dev-accordion">
        <summary>{{ t("existingEnvironment.manual") }}</summary>
        <div class="dev-accordion-body stack-sm">
          <div class="row-between">
            <label class="field-label" :for="`existing-path-${provider}`">{{ t("environment.executablePath") }}</label>
            <NativePathButton kind="file" @selected="path = $event" />
          </div>
          <input
            :id="`existing-path-${provider}`"
            v-model="path"
            class="input mono"
            :disabled="disabled || busy"
            :placeholder="provider === 'node' ? 'D:\\node\\node.exe' : 'C:\\Program Files\\Git\\cmd\\git.exe'"
          />
          <div>
            <UiTooltip :text="!path.trim() ? t('environment.executablePath') : undefined">
              <button
                type="button"
                class="btn btn-sm btn-soft"
                :disabled="disabled || busy || !path.trim()"
                @click="usePath(path, 'custom')"
              >
                <PlusCircle :size="13" aria-hidden="true" />
                {{ busy ? t("actions.processing") : t("existingEnvironment.verifyUse") }}
              </button>
            </UiTooltip>
          </div>
        </div>
      </details>
    </template>
    <ErrorBanner v-if="error" :error="error" />
  </div>
</template>

<style scoped>
.candidate-chip {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px dashed var(--border-default);
  background: var(--bg-inset);
}
</style>
