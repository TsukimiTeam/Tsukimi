<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

export type BadgeTone = "ok" | "warn" | "danger" | "info" | "accent" | "neutral";

const props = withDefaults(
  defineProps<{
    status?: string | null;
    label?: string | undefined;
    tone?: BadgeTone | undefined;
    dashed?: boolean | undefined;
    dot?: boolean;
  }>(),
  {
    status: null,
    label: undefined,
    tone: undefined,
    dashed: undefined,
    dot: true,
  },
);

const { t, te } = useI18n();

const resolvedTone = computed<BadgeTone>(() => {
  if (props.tone) return props.tone;
  switch (props.status) {
    case "running":
    case "ready":
    case "fresh":
    case "ok":
    case "online":
    case "available":
    case "succeeded":
    case "loaded":
    case "enabled":
    case "applied":
    case "connected":
    case "healthy":
    case "accepted":
      return "ok";
    case "starting":
    case "stopping":
    case "connecting":
    case "backoff":
    case "stale":
    case "pending":
    case "cancel_requested":
    case "paused":
    case "busy":
    case "retained":
    case "reconnecting":
    case "resyncRequired":
    case "skipped":
      return "warn";
    case "failed":
    case "error":
    case "issue":
    case "revoked":
    case "incompatible":
    case "incompatibleProtocol":
    case "identityMismatch":
    case "offline":
    case "unreachable":
    case "interrupted":
    case "conflict":
    case "denied":
    case "unhealthy":
    case "not_sent":
      return "danger";
    case "queued":
    case "info":
    case "planned":
      return "info";
    default:
      return "neutral";
  }
});

const isDashed = computed<boolean>(() => {
  if (props.dashed !== undefined) return props.dashed;
  return (
    props.status === "unknown" ||
    props.status === "unavailable" ||
    props.status === "unsupported" ||
    props.status === "planned" ||
    props.status === "not_observed" ||
    props.status === "notObserved" ||
    props.status === "stale" ||
    props.status === null
  );
});

const displayLabel = computed<string>(() => {
  if (props.label !== undefined) return props.label;
  if (!props.status) return t("status.unknown");
  const key = `status.${props.status}`;
  return te(key) ? t(key) : props.status;
});
</script>

<template>
  <span
    class="badge"
    :class="[`badge-${resolvedTone}`, { 'badge-dashed': isDashed }]"
  >
    <span v-if="dot" class="badge-dot" aria-hidden="true" />
    <span>{{ displayLabel }}</span>
  </span>
</template>
