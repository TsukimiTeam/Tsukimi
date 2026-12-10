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
const warnings = computed(() => Array.isArray(details.value.warnings) ? details.value.warnings.filter((v): v is string => typeof v === "string") : []);
const rows = computed(() => [
  ["instances.framework", framework.value.name],
  ["instances.absolutePath", details.value.target],
  ["setup.source", framework.value.repository],
  ["setup.commit", framework.value.commit],
  ["instances.nodeRuntime", details.value.nodeVersion],
  ["instances.pnpmRuntime", details.value.pnpmVersion],
  ["setup.diskSpace", typeof details.value.requiredBytes === "number" ? formatBytes(details.value.requiredBytes) : null],
].filter((row): row is [string, string] => typeof row[1] === "string"));
</script>

<template>
  <div class="stack">
    <dl class="review-grid">
      <template v-for="[label, value] in rows" :key="label">
        <dt class="text-secondary">{{ t(label) }}</dt>
        <dd>{{ value }}</dd>
      </template>
    </dl>
    <p class="text-sm">{{ t(details.dependenciesSupported ? "setup.dependenciesIncluded" : "setup.sourceOnly") }}</p>
    <p class="text-sm">{{ t(review.managedLaunch ? "setup.launchConfigured" : "setup.launchNotConfigured") }}</p>
    <p class="text-sm">{{ t(review.bridgeArtifact ? "setup.bridgeIncluded" : "setup.bridgeNotIncluded") }}</p>
    <ul v-if="warnings.length" class="text-sm text-secondary">
      <li v-for="warning in warnings" :key="warning">{{ warning }}</li>
    </ul>
    <details>
      <summary>{{ t("setup.technicalDetails") }}</summary>
      <pre class="code-block text-xs">{{ JSON.stringify(result, null, 2) }}</pre>
    </details>
  </div>
</template>

<style scoped>
.review-grid { display: grid; grid-template-columns: minmax(100px, auto) minmax(0, 1fr); gap: 8px 16px; margin: 0; font-size: var(--text-sm); }
.review-grid dd { margin: 0; overflow-wrap: anywhere; }
summary { cursor: pointer; color: var(--text-secondary); }
</style>
