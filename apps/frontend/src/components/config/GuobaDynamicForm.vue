<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type {
  GuobaChanges,
  GuobaConfig,
  GuobaField,
  GuobaForm,
  GuobaJson,
  GuobaOption,
  GuobaTarget,
  GuobaValidation,
} from "@tsukimi/types";
import { ExternalLink, ShieldAlert, CheckCircle2, RefreshCw, Save } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import UiSelect, { type SelectOption } from "@/components/ui/UiSelect.vue";
import UiSplitButton, { type SplitAction } from "@/components/ui/UiSplitButton.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";

const props = defineProps<{
  form: GuobaForm;
  config: GuobaConfig;
  disabled?: boolean;
  saving?: boolean;
  validation?: GuobaValidation | null;
  resolveField: (fieldId: string, target: GuobaTarget, changes: GuobaChanges) => Promise<boolean | GuobaOption[]>;
}>();

const emit = defineEmits<{
  validate: [changes: GuobaChanges];
  save: [payload: { changes: GuobaChanges; hasSensitiveChanges: boolean; restartAfter?: boolean }];
}>();

const { t } = useI18n();

const draft = ref<Record<string, GuobaJson>>({});
const dirtyFields = ref<Set<string>>(new Set());
const dynamicOptions = ref<Record<string, GuobaOption[]>>({});
const dynamicVisible = ref<Record<string, boolean>>({});
const dynamicRequired = ref<Record<string, boolean>>({});
const resolvingField = ref<string | null>(null);
const objectTextDraft = ref<Record<string, string>>({});
const arrayTextDraft = ref<Record<string, string>>({});
const resolveGeneration = ref(0);

const maskedSet = computed(() => new Set(props.config.masked));

function initDraftFromConfig(): void {
  resolveGeneration.value += 1;
  const next: Record<string, GuobaJson> = {};
  const objText: Record<string, string> = {};
  const arrText: Record<string, string> = {};
  for (const field of props.form.fields) {
    if (!field.id) continue;
    if (maskedSet.value.has(field.id)) {
      next[field.id] = "";
    } else {
      const val = Object.hasOwn(props.config.values, field.id)
        ? (props.config.values[field.id] ?? null)
        : field.defaultValue;
      next[field.id] = structuredClone(val);
      if (field.component === "object") {
        objText[field.id] = JSON.stringify(val ?? {}, null, 2);
      } else if (field.component === "array") {
        arrText[field.id] = Array.isArray(val) ? val.map((v) => String(v ?? "")).join("\n") : "";
      }
    }
  }
  draft.value = next;
  objectTextDraft.value = objText;
  arrayTextDraft.value = arrText;
  dirtyFields.value = new Set();
  dynamicOptions.value = {};
  dynamicVisible.value = {};
  dynamicRequired.value = {};
}

watch(
  () => [props.form, props.config],
  () => initDraftFromConfig(),
  { immediate: true },
);

function buildChanges(): GuobaChanges {
  const changes: GuobaChanges = {};
  for (const field of props.form.fields) {
    if (!field.id || field.readOnly || field.component === "group" || field.component === "unsupported") {
      continue;
    }
    // Masked secret fields are OMITTED unless explicitly edited to a non-empty value
    if (maskedSet.value.has(field.id)) {
      if (!dirtyFields.value.has(field.id)) continue;
      const val = draft.value[field.id];
      if (typeof val !== "string" || val.length === 0) continue;
      changes[field.id] = val;
      continue;
    }
    if (!dirtyFields.value.has(field.id)) continue;
    const val = draft.value[field.id];
    changes[field.id] = val === undefined ? null : val;
  }
  return changes;
}

const currentChanges = computed(() => buildChanges());
const hasChanges = computed(() => Object.keys(currentChanges.value).length > 0);
const hasSensitiveChanges = computed(() =>
  props.form.fields.some(
    (f) => f.id !== null && (f.sensitive || maskedSet.value.has(f.id)) && Object.hasOwn(currentChanges.value, f.id),
  ),
);

const saveDisabledReason = computed(() => {
  if (props.disabled) return t("errorCodes.GUOBA_OFFLINE");
  if (!props.form.writable) return t("status.unsupported");
  if (!hasChanges.value) return t("config.noChangesTooltip");
  return undefined;
});

const saveSplitActions = computed<SplitAction[]>(() => [
  {
    id: "hot",
    label: t("config.saveHotReload"),
    description: t("config.hotReloadDesc"),
  },
  {
    id: "restart",
    label: t("config.saveAndRestart"),
    description: t("config.writeAndRestartDesc"),
  },
]);

function handleSplitAction(id: string): void {
  emit("save", {
    changes: currentChanges.value,
    hasSensitiveChanges: hasSensitiveChanges.value,
    restartAfter: id === "restart",
  });
}

function isVisible(field: GuobaField): boolean {
  if (field.id && Object.hasOwn(dynamicVisible.value, field.id)) {
    return dynamicVisible.value[field.id] ?? field.visible;
  }
  return field.visible;
}

function isRequired(field: GuobaField): boolean {
  if (field.id && Object.hasOwn(dynamicRequired.value, field.id)) {
    return dynamicRequired.value[field.id] ?? field.required;
  }
  return field.required;
}

function optionsFor(field: GuobaField): GuobaOption[] {
  if (field.id && dynamicOptions.value[field.id]) {
    return dynamicOptions.value[field.id] ?? [];
  }
  return field.options ?? [];
}

function selectOptionsFor(field: GuobaField): SelectOption[] {
  return optionsFor(field).map((opt) => ({
    value: String(opt.value),
    label: opt.label,
    disabled: opt.disabled,
  }));
}

function issuesFor(fieldId: string | null): string[] {
  if (!fieldId || !props.validation) return [];
  return props.validation.issues.filter((i) => i.field === fieldId).map((i) => i.code);
}

async function resolveDynamic(field: GuobaField, target: GuobaTarget): Promise<void> {
  if (!field.id || props.disabled) return;
  const gen = resolveGeneration.value;
  resolvingField.value = `${field.id}:${target}`;
  try {
    const result = await props.resolveField(field.id, target, buildChanges());
    if (gen !== resolveGeneration.value) return;
    if (target === "options" && Array.isArray(result)) {
      dynamicOptions.value = { ...dynamicOptions.value, [field.id]: result };
    } else if (target === "visible" && typeof result === "boolean") {
      dynamicVisible.value = { ...dynamicVisible.value, [field.id]: result };
    } else if (target === "required" && typeof result === "boolean") {
      dynamicRequired.value = { ...dynamicRequired.value, [field.id]: result };
    }
  } finally {
    if (gen === resolveGeneration.value) {
      resolvingField.value = null;
    }
  }
}

function markChanged(fieldId: string, value: GuobaJson): void {
  draft.value = { ...draft.value, [fieldId]: value };
  const nextDirty = new Set(dirtyFields.value);
  nextDirty.add(fieldId);
  dirtyFields.value = nextDirty;

  for (const depField of props.form.fields) {
    if (depField.id && depField.dependsOn.includes(fieldId)) {
      for (const target of depField.dynamic) {
        if (target !== "validator") {
          void resolveDynamic(depField, target);
        }
      }
    }
  }
}

function onSelectChange(field: GuobaField, raw: string): void {
  if (!field.id) return;
  const matched = optionsFor(field).find((o) => String(o.value) === raw);
  markChanged(field.id, matched ? matched.value : raw);
}

function onArrayInput(fieldId: string, raw: string): void {
  arrayTextDraft.value = { ...arrayTextDraft.value, [fieldId]: raw };
  const lines = raw
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
  markChanged(fieldId, lines);
}

function onObjectInput(fieldId: string, raw: string): void {
  objectTextDraft.value = { ...objectTextDraft.value, [fieldId]: raw };
  try {
    const parsed = JSON.parse(raw) as GuobaJson;
    markChanged(fieldId, parsed);
  } catch {
    // Wait until valid JSON
  }
}

function toggleMultiOption(fieldId: string, val: string | number | boolean): void {
  const existing = Array.isArray(draft.value[fieldId]) ? [...(draft.value[fieldId] as GuobaJson[])] : [];
  const idx = existing.indexOf(val);
  if (idx >= 0) existing.splice(idx, 1);
  else existing.push(val);
  markChanged(fieldId, existing);
}

function stringValue(fieldId: string): string {
  const val = draft.value[fieldId];
  return typeof val === "string" ? val : "";
}

function isSafeHttpsLink(link: string | null): boolean {
  if (!link) return false;
  try {
    const parsed = new URL(link);
    return parsed.protocol === "https:" && !parsed.username && !parsed.password && !parsed.search && !parsed.hash;
  } catch {
    return false;
  }
}
</script>

<template>
  <div class="stack">
    <div class="row-between">
      <div class="stack-sm" style="gap: 2px">
        <div class="row-wrap">
          <h3 class="panel-title">{{ form.plugin.title }}</h3>
          <StatusBadge :status="form.writable ? 'available' : 'unsupported'" :label="form.writable ? '可写入' : '只读'" />
        </div>
        <p v-if="form.plugin.description" class="text-xs text-secondary" style="margin: 0">
          {{ form.plugin.description }}
        </p>
      </div>
      <div class="row-wrap">
        <UiTooltip :text="disabled ? t('errorCodes.GUOBA_OFFLINE') : !hasChanges ? t('config.noChangesTooltip') : undefined">
          <button
            type="button"
            class="btn btn-sm"
            :disabled="disabled || !hasChanges"
            @click="emit('validate', currentChanges)"
          >
            <CheckCircle2 :size="13" aria-hidden="true" />
            {{ t("config.guobaValidate") }}
          </button>
        </UiTooltip>
        <UiSplitButton
          :label="saving ? t('actions.saving') : t('config.saveHotReload')"
          size="sm"
          :disabled="disabled || !form.writable || !hasChanges"
          :disabled-reason="saveDisabledReason"
          :loading="saving"
          :actions="saveSplitActions"
          @click="handleSplitAction('hot')"
          @action="handleSplitAction"
        >
          <template #icon>
            <Save :size="13" aria-hidden="true" />
          </template>
        </UiSplitButton>
      </div>
    </div>

    <p v-if="config.masked.length > 0" class="text-xs text-muted" style="margin: 0">
      {{ t("config.guobaMaskedHint") }}
    </p>

    <div class="stack">
      <template v-for="(field, idx) in form.fields" :key="field.id ?? `group-${idx}`">
        <!-- Group Divider -->
        <div v-if="field.component === 'group' || !field.id" class="guoba-group">
          <span class="guoba-group-title">{{ field.label }}</span>
          <span v-if="field.description" class="text-xs text-muted">{{ field.description }}</span>
        </div>

        <!-- Hidden field -->
        <template v-else-if="!isVisible(field)" />

        <!-- Unsupported Field Degradation -->
        <div v-else-if="field.component === 'unsupported'" class="banner">
          <ShieldAlert :size="15" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <div class="row-wrap">
              <span class="banner-title">{{ field.label }}</span>
              <StatusBadge status="unsupported" />
              <code class="text-xs text-muted">{{ field.id }}</code>
            </div>
            <span class="text-xs text-secondary">{{ field.unsupportedReason ?? "Unsupported schema control" }}</span>
          </div>
        </div>

        <!-- Supported Neutral Field Controls -->
        <div v-else class="field guoba-field-row">
          <div class="row-between">
            <label class="field-label" :for="`guoba-${field.id}`">
              <span>{{ field.label }}</span>
              <span v-if="isRequired(field)" class="text-danger">*</span>
              <span v-if="field.sensitive || maskedSet.has(field.id)" class="badge badge-warn">secret</span>
              <span v-if="field.readOnly" class="badge">read-only</span>
            </label>
            <div class="row">
              <a
                v-if="isSafeHttpsLink(field.link)"
                :href="field.link!"
                target="_blank"
                rel="noopener noreferrer"
                class="text-xs row"
              >
                <ExternalLink :size="12" aria-hidden="true" />
                Docs
              </a>
              <button
                v-if="field.dynamic.includes('options')"
                type="button"
                class="btn btn-sm btn-ghost"
                :disabled="disabled || resolvingField === `${field.id}:options`"
                @click="resolveDynamic(field, 'options')"
              >
                <RefreshCw :size="12" aria-hidden="true" />
                {{ t("actions.refresh") }}
              </button>
            </div>
          </div>

          <span v-if="field.description" class="field-hint">{{ field.description }}</span>

          <!-- Switch -->
          <button
            v-if="field.component === 'switch'"
            :id="`guoba-${field.id}`"
            type="button"
            role="switch"
            class="switch"
            :aria-checked="Boolean(draft[field.id])"
            :disabled="disabled || field.readOnly"
            @click="markChanged(field.id, !draft[field.id])"
          >
            <span class="switch-thumb" />
          </button>

          <!-- Number -->
          <input
            v-else-if="field.component === 'number'"
            :id="`guoba-${field.id}`"
            type="number"
            class="input tabular"
            :value="typeof draft[field.id] === 'number' ? draft[field.id] : ''"
            :min="field.constraints.min ?? undefined"
            :max="field.constraints.max ?? undefined"
            :step="field.constraints.step ?? undefined"
            :disabled="disabled || field.readOnly"
            @input="markChanged(field.id, ($event.target as HTMLInputElement).value === '' ? null : Number(($event.target as HTMLInputElement).value))"
          />

          <!-- Slider -->
          <div v-else-if="field.component === 'slider'" class="row">
            <input
              :id="`guoba-${field.id}`"
              type="range"
              style="flex: 1"
              :value="typeof draft[field.id] === 'number' ? draft[field.id] : (field.constraints.min ?? 0)"
              :min="field.constraints.min ?? 0"
              :max="field.constraints.max ?? 100"
              :step="field.constraints.step ?? 1"
              :disabled="disabled || field.readOnly"
              @input="markChanged(field.id, Number(($event.target as HTMLInputElement).value))"
            />
            <span class="mono tabular text-sm">{{ draft[field.id] }}</span>
          </div>

          <!-- Password / Masked Secret -->
          <input
            v-else-if="field.component === 'password' || maskedSet.has(field.id)"
            :id="`guoba-${field.id}`"
            type="password"
            class="input mono"
            autocomplete="new-password"
            :value="typeof draft[field.id] === 'string' ? draft[field.id] : ''"
            :placeholder="maskedSet.has(field.id) ? '•••••••• (留空保持原值)' : ''"
            :disabled="disabled || field.readOnly"
            @input="markChanged(field.id, ($event.target as HTMLInputElement).value)"
          />

          <!-- Textarea -->
          <textarea
            v-else-if="field.component === 'textarea'"
            :id="`guoba-${field.id}`"
            class="textarea"
            :value="stringValue(field.id)"
            :disabled="disabled || field.readOnly"
            @input="markChanged(field.id, ($event.target as HTMLTextAreaElement).value)"
          />

          <!-- Select (UiSelect!) -->
          <UiSelect
            v-else-if="field.component === 'select'"
            :id="`guoba-${field.id}`"
            :model-value="String(draft[field.id] ?? '')"
            :options="selectOptionsFor(field)"
            :disabled="disabled || field.readOnly"
            @update:model-value="(val) => onSelectChange(field, val)"
          />

          <!-- Multi-Select -->
          <div v-else-if="field.component === 'multi-select'" class="row-wrap">
            <label
              v-for="opt in optionsFor(field)"
              :key="String(opt.value)"
              class="checkbox-row panel-subtle"
              style="padding: 5px 9px; border-radius: var(--radius-sm)"
            >
              <input
                type="checkbox"
                :checked="Array.isArray(draft[field.id]) && (draft[field.id] as GuobaJson[]).includes(opt.value)"
                :disabled="disabled || field.readOnly || opt.disabled"
                @change="toggleMultiOption(field.id, opt.value)"
              />
              <span class="text-sm">{{ opt.label }}</span>
            </label>
          </div>

          <!-- Radio -->
          <div v-else-if="field.component === 'radio'" class="row-wrap">
            <label
              v-for="opt in optionsFor(field)"
              :key="String(opt.value)"
              class="checkbox-row"
            >
              <input
                type="radio"
                :name="`guoba-radio-${field.id}`"
                :checked="draft[field.id] === opt.value"
                :disabled="disabled || field.readOnly || opt.disabled"
                @change="markChanged(field.id, opt.value)"
              />
              <span>{{ opt.label }}</span>
            </label>
          </div>

          <!-- Color -->
          <div v-else-if="field.component === 'color'" class="row">
            <input
              :id="`guoba-${field.id}`"
              type="color"
              :value="typeof draft[field.id] === 'string' && /^#[0-9a-f]{6}$/i.test(draft[field.id] as string) ? (draft[field.id] as string) : '#4f6bed'"
              :disabled="disabled || field.readOnly"
              @input="markChanged(field.id, ($event.target as HTMLInputElement).value)"
            />
            <span class="mono text-xs">{{ draft[field.id] }}</span>
          </div>

          <!-- Date (YYYY-MM-DD) -->
          <input
            v-else-if="field.component === 'date'"
            :id="`guoba-${field.id}`"
            type="date"
            class="input mono"
            :value="typeof draft[field.id] === 'string' ? draft[field.id] : ''"
            :disabled="disabled || field.readOnly"
            @input="markChanged(field.id, ($event.target as HTMLInputElement).value)"
          />

          <!-- Array (one item per line) -->
          <textarea
            v-else-if="field.component === 'array'"
            :id="`guoba-${field.id}`"
            class="textarea textarea-code"
            :value="arrayTextDraft[field.id] ?? ''"
            :disabled="disabled || field.readOnly"
            @input="onArrayInput(field.id, ($event.target as HTMLTextAreaElement).value)"
          />

          <!-- Object (JSON) -->
          <textarea
            v-else-if="field.component === 'object'"
            :id="`guoba-${field.id}`"
            class="textarea textarea-code"
            :value="objectTextDraft[field.id] ?? '{}'"
            :disabled="disabled || field.readOnly"
            @input="onObjectInput(field.id, ($event.target as HTMLTextAreaElement).value)"
          />

          <!-- Default Text Input -->
          <input
            v-else
            :id="`guoba-${field.id}`"
            type="text"
            class="input"
            :value="draft[field.id] === undefined || draft[field.id] === null ? '' : String(draft[field.id])"
            :minlength="field.constraints.minLength ?? undefined"
            :maxlength="field.constraints.maxLength ?? undefined"
            :disabled="disabled || field.readOnly"
            @input="markChanged(field.id, ($event.target as HTMLInputElement).value)"
          />

          <div v-if="issuesFor(field.id).length > 0" class="field-error">
            {{ issuesFor(field.id).join(", ") }}
          </div>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.guoba-group {
  padding: 10px 0 4px;
  border-bottom: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.guoba-group-title {
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text-primary);
}

.guoba-field-row {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-surface-subtle);
  border: 1px solid var(--border-subtle);
}
</style>
