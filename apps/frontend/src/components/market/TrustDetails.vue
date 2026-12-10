<script setup lang="ts">
import { useI18n } from "vue-i18n";
import type { JsonValue, MarketTrust } from "@tsukimi/types";

defineProps<{ trust: MarketTrust }>();
const { t: translate } = useI18n();
function value(record: JsonValue, field: string): JsonValue | undefined {
  return record && typeof record === "object" && !Array.isArray(record) ? record[field] : undefined;
}
function modeLabel(mode: JsonValue | undefined): string {
  const labels: Record<string, string> = { repository: "repositoryTrust", branch: "branchTrust", commit: "commitTrust", file_hash: "fileTrust" };
  return translate(`market.${labels[String(mode)] ?? "unknown"}`);
}
function date(timestamp: JsonValue | undefined): string {
  return typeof timestamp === "number" ? new Date(timestamp * 1000).toLocaleString() : "—";
}
</script>

<template>
  <section class="stack">
    <h3 class="panel-title">{{ translate("market.trustDetail") }}</h3>
    <p v-if="trust.records.length === 0" class="text-secondary">{{ translate("market.noTrust") }}</p>
    <article v-for="(record, index) in trust.records" :key="index" class="panel-subtle panel-body stack-sm">
      <h4>{{ modeLabel(value(record, "mode")) }}</h4>
      <p class="text-secondary">{{ translate(`market.${value(record, "mode") === "repository" ? "continuousNotice" : value(record, "mode") === "branch" ? "branchNotice" : "fixedNotice"}`) }}</p>
      <div class="kv-grid text-xs">
        <span class="kv-key">{{ translate("market.grantBy") }}</span><span>{{ value(record, "grantedBy") }}</span>
        <span class="kv-key">{{ translate("market.grantTime") }}</span><span>{{ date(value(record, "grantedAt")) }}</span>
        <span class="kv-key">{{ translate("market.expires") }}</span><span>{{ date(value(record, "expiresAt")) }}</span>
      </div>
      <span class="text-xs text-secondary">{{ value(record, "reason") }}</span>
      <details><summary>{{ translate("market.trustScope") }}</summary><pre class="code-block text-xs">{{ JSON.stringify(value(record, "scope"), null, 2) }}</pre></details>
      <details><summary>{{ translate("market.tests") }}</summary><pre class="code-block text-xs">{{ JSON.stringify(value(record, "tests") ?? [], null, 2) }}</pre></details>
    </article>
    <details v-if="trust.revocations.length"><summary class="text-danger">{{ translate("market.revocations") }}</summary><pre class="code-block text-xs">{{ JSON.stringify(trust.revocations, null, 2) }}</pre></details>
  </section>
</template>
