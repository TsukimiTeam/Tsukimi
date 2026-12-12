<script setup lang="ts">
import { useDialogFocus } from "@/composables/useDialogFocus";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { AlertTriangle, X } from "lucide-vue-next";
import UiTooltip from "./UiTooltip.vue";

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    description?: string | undefined;
    scope?: string | undefined;
    impact?: string | undefined;
    confirmLabel?: string | undefined;
    cancelLabel?: string | undefined;
    danger?: boolean;
    loading?: boolean;
    requirePhrase?: string | undefined;
    requireSensitiveConsent?: boolean;
    sensitiveConsentLabel?: string | undefined;
    size?: "md" | "lg";
  }>(),
  {
    description: undefined,
    scope: undefined,
    impact: undefined,
    confirmLabel: undefined,
    cancelLabel: undefined,
    danger: false,
    loading: false,
    requirePhrase: undefined,
    requireSensitiveConsent: false,
    sensitiveConsentLabel: undefined,
    size: "md",
  },
);

const emit = defineEmits<{
  close: [];
  confirm: [payload: { confirmedSensitive: boolean }];
}>();

const panel = ref<HTMLElement | null>(null);
useDialogFocus(() => props.open, panel, () => !props.loading && emit("close"));

const { t } = useI18n();
const typedPhrase = ref("");
const sensitiveChecked = ref(false);
const actionChecked = ref(false);

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      typedPhrase.value = "";
      sensitiveChecked.value = false;
      actionChecked.value = false;
    }
  },
);

const canConfirm = computed(() => {
  if (props.loading) return false;
  if (props.danger && !actionChecked.value) return false;
  if (props.requirePhrase && typedPhrase.value.trim() !== props.requirePhrase) return false;
  if (props.requireSensitiveConsent && !sensitiveChecked.value) return false;
  return true;
});

const confirmDisabledReason = computed(() => {
  if (props.loading) return t("actions.processing");
  if (props.danger && !actionChecked.value) return t("confirm.disabledNeedAck");
  if (props.requireSensitiveConsent && !sensitiveChecked.value) return t("confirm.disabledNeedSensitive");
  if (props.requirePhrase && typedPhrase.value.trim() !== props.requirePhrase) {
    return t("confirm.disabledNeedPhrase", { phrase: props.requirePhrase });
  }
  return undefined;
});

</script>

<template>
  <Teleport to="body">
    <Transition name="dialog">
      <div
        v-if="open"
        class="modal-backdrop"
        role="presentation"
        @click.self="!loading && emit('close')"
      >
        <div
          ref="panel" tabindex="-1" class="modal-card"
          :class="{ 'modal-card-lg': size === 'lg' }"
          role="dialog"
          aria-modal="true"
          :aria-label="title"
        >
          <div class="modal-header">
            <h2 class="modal-title row">
              <AlertTriangle
                v-if="danger"
                :size="17"
                class="text-danger"
                aria-hidden="true"
              />
              <span>{{ title }}</span>
            </h2>
            <button
              type="button"
              class="btn btn-icon btn-ghost btn-sm"
              :aria-label="t('actions.close')"
              :disabled="loading"
              @click="emit('close')"
            >
              <X :size="16" aria-hidden="true" />
            </button>
          </div>

          <div class="modal-body">
            <p v-if="description" class="text-secondary" style="margin: 0">
              {{ description }}
            </p>

            <div v-if="scope || impact" class="panel-subtle panel-body stack-sm">
              <div v-if="scope" class="kv-grid">
                <span class="kv-key">{{ t("confirm.scope") }}</span>
                <span class="kv-val mono text-sm">{{ scope }}</span>
              </div>
              <div v-if="impact" class="kv-grid">
                <span class="kv-key">{{ t("confirm.impact") }}</span>
                <span class="kv-val">{{ impact }}</span>
              </div>
            </div>

            <slot />

            <label v-if="danger" class="checkbox-row">
              <input v-model="actionChecked" type="checkbox" :disabled="loading" />
              <span>{{ t("confirm.acknowledgeAction") }}</span>
            </label>

            <label v-if="requireSensitiveConsent" class="checkbox-row">
              <input v-model="sensitiveChecked" type="checkbox" :disabled="loading" />
              <span>{{ sensitiveConsentLabel ?? t("confirm.acknowledgeSensitive") }}</span>
            </label>

            <div v-if="requirePhrase" class="field">
              <label class="field-label">
                {{ t("confirm.typePhrasePrompt", { phrase: requirePhrase }) }}
              </label>
              <input
                v-model="typedPhrase"
                type="text"
                class="input mono"
                :placeholder="requirePhrase"
                :disabled="loading"
                autocomplete="off"
                spellcheck="false"
              />
            </div>
          </div>

          <div class="modal-footer">
            <button
              type="button"
              class="btn"
              :disabled="loading"
              @click="emit('close')"
            >
              {{ cancelLabel ?? t("actions.cancel") }}
            </button>
            <UiTooltip :text="!canConfirm ? confirmDisabledReason : undefined">
              <button
                type="button"
                class="btn"
                :class="danger ? 'btn-danger-solid' : 'btn-primary'"
                :disabled="!canConfirm"
                @click="emit('confirm', { confirmedSensitive: sensitiveChecked })"
              >
                {{ loading ? t("actions.processing") : (confirmLabel ?? t("actions.confirm")) }}
              </button>
            </UiTooltip>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
