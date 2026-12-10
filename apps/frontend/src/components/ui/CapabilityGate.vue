<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { ShieldAlert, Sparkles } from "lucide-vue-next";
import { useConnectionStore } from "@/stores/connection";
import StatusBadge from "./StatusBadge.vue";

const props = withDefaults(
  defineProps<{
    capability: string;
    title?: string | undefined;
    compact?: boolean;
  }>(),
  {
    title: undefined,
    compact: false,
  },
);

const { t, te } = useI18n();
const connection = useConnectionStore();

const cap = computed(() => connection.getCapability(props.capability));
const isAvailable = computed(() => cap.value?.status === "available");
const status = computed(() => cap.value?.status ?? "unsupported");

const reasonText = computed(() => {
  const raw = cap.value?.reason;
  if (!raw) {
    return status.value === "planned"
      ? t("capabilities.defaultPlanned")
      : t("capabilities.defaultUnsupported");
  }
  const key = `capabilityReasons.${raw}`;
  return te(key) ? t(key) : raw;
});
</script>

<template>
  <slot v-if="isAvailable" />
  <div
    v-else
    class="banner"
    :class="status === 'planned' ? 'banner-info' : ''"
    role="status"
  >
    <component
      :is="status === 'planned' ? Sparkles : ShieldAlert"
      :size="16"
      class="banner-icon"
      aria-hidden="true"
    />
    <div class="banner-body">
      <div class="row-wrap">
        <span class="banner-title">{{ title ?? t("capabilities.unavailableTitle") }}</span>
        <StatusBadge :status="status" />
        <code class="text-xs text-muted">{{ capability }}</code>
      </div>
      <div v-if="!compact" class="banner-text">{{ reasonText }}</div>
      <div v-if="$slots.fallback" class="banner-actions">
        <slot name="fallback" />
      </div>
    </div>
  </div>
</template>
