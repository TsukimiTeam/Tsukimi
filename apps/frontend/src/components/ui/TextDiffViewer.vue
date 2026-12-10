<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { computeLineDiff } from "@/utils/diff";

const props = defineProps<{
  before: string;
  after: string;
}>();

const { t } = useI18n();
const lines = computed(() => computeLineDiff(props.before, props.after));
const summary = computed(() => {
  let added = 0;
  let removed = 0;
  for (const line of lines.value) {
    if (line.kind === "add") added++;
    if (line.kind === "del") removed++;
  }
  return { added, removed };
});
</script>

<template>
  <div class="panel-subtle">
    <div class="panel-header">
      <span class="text-sm" style="font-weight: 600">{{ t("diff.title") }}</span>
      <div class="row text-xs tabular mono">
        <span class="text-ok">+{{ summary.added }}</span>
        <span class="text-danger">-{{ summary.removed }}</span>
      </div>
    </div>
    <div class="diff-scroll">
      <div v-if="summary.added === 0 && summary.removed === 0" class="panel-body text-sm text-muted">
        {{ t("diff.noChanges") }}
      </div>
      <template v-else>
        <span
          v-for="(line, index) in lines"
          :key="index"
          class="diff-line"
          :class="`diff-${line.kind}`"
        >
          {{ line.kind === "add" ? "+" : line.kind === "del" ? "-" : " " }} {{ line.text }}
        </span>
      </template>
    </div>
  </div>
</template>

<style scoped>
.diff-scroll {
  max-height: 280px;
  overflow: auto;
  padding: 6px 0;
}
</style>
