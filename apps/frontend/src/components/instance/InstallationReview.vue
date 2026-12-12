<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { formatBytes } from "@/utils/format";

const props = defineProps<{ result: Record<string, unknown> }>();
const { t } = useI18n();
const object = (value: unknown): Record<string, unknown> => value && typeof value === "object" && !Array.isArray(value) ? value as Record<string, unknown> : {};
const review = computed(() => object(props.result.review));
const details = computed(() => object(review.value.details));
const framework = computed(() => object(details.value.framework));
const warnings = computed(() => Array.isArray(details.value.warnings)
  ? details.value.warnings.filter((item): item is string => typeof item === "string") : []);
const rows = computed(() => [
  ["setup.framework", framework.value.name],
  ["setup.destination", typeof details.value.target === "string" ? details.value.target.replace(/^\\\\\?\\/, "") : null],
  ["setup.source", framework.value.repository],
  ["setup.diskSpace", typeof details.value.requiredBytes === "number" ? formatBytes(details.value.requiredBytes) : null],
].filter((row): row is [string, string] => typeof row[1] === "string"));
</script>

<template>
  <div class="stack">
    <dl class="review-grid">
      <template v-for="[label, value] in rows" :key="label">
        <dt class="text-secondary">{{ t(label) }}</dt>
        <dd>{{ value }}<span v-if="label === 'setup.diskSpace'" class="field-hint"> · {{ t("setup.diskHelp") }}</span></dd>
      </template>
    </dl>
    <ul class="text-sm summary-list">
      <li>{{ t(details.dependenciesSupported ? "setup.dependenciesIncluded" : "setup.sourceOnly") }}</li>
      <li v-if="review.nativeAddon">{{ t("setup.nativeReview") }}</li>
      <li>{{ t(review.managedLaunch ? "setup.launchConfigured" : "setup.launchNotConfigured") }}</li>
      <li>{{ t(review.bridgeArtifact ? "setup.bridgeIncluded" : "setup.bridgeNotIncluded") }}</li>
    </ul>
    <details>
      <summary>{{ t("setup.technicalDetails") }}</summary>
      <dl class="review-grid">
        <dt>{{ t("setup.commit") }}</dt><dd>{{ framework.commit }}</dd>
        <dt>Node.js / pnpm</dt><dd>{{ details.nodeVersion }} / {{ details.pnpmVersion }}</dd>
      </dl>
      <template v-if="warnings.length">
        <strong class="text-sm">{{ t("setup.reviewNotes") }}</strong>
        <ul class="text-sm summary-list"><li v-for="warning in warnings" :key="warning">{{ warning }}</li></ul>
      </template>
      <pre class="code-block text-xs">{{ JSON.stringify(result, null, 2) }}</pre>
    </details>
  </div>
</template>

<style scoped>
.review-grid { display: grid; grid-template-columns: minmax(90px, auto) minmax(0, 1fr); gap: 8px 16px; margin: 0; font-size: 13px; }
.review-grid dd { margin: 0; overflow-wrap: anywhere; }
.summary-list { padding-inline-start: 20px; line-height: 1.9; }
details { min-width: 0; }
details .review-grid { margin: 12px 0; }
summary { cursor: pointer; color: var(--accent); }
</style>
