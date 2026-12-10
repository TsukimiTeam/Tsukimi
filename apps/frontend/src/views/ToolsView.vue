<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { ArrowUpRight } from "lucide-vue-next";
import { useConnectionStore } from "@/stores/connection";
import { visibleTools } from "@/router/navigation";
const { t } = useI18n();
const connection = useConnectionStore();
const entries = computed(() => visibleTools(connection.isRemote, connection.isReadOnly));
</script>
<template>
  <div class="page-shell stack-lg">
    <header class="page-header"><div><h1 class="page-title">{{ t("shell.tools") }}</h1><p class="page-subtitle">{{ t("shell.toolsDescription") }}</p></div></header>
    <section v-for="group in (['maintenance', 'application'] as const)" :key="group" class="stack">
      <h2 class="panel-title">{{ t(`shell.${group}`) }}</h2>
      <div class="tool-grid">
        <RouterLink v-for="item in entries.filter(entry => entry.group === group)" :key="item.to" :to="item.to" class="tool-card">
          <component :is="item.icon" :size="24" aria-hidden="true" />
          <span>{{ t(item.labelKey) }}</span><ArrowUpRight :size="16" aria-hidden="true" />
        </RouterLink>
      </div>
    </section>
  </div>
</template>
<style scoped>
.tool-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(240px, 100%), 1fr)); gap: 12px; }
.tool-card { display: flex; align-items: center; gap: 16px; padding: 24px; border: 1px solid var(--border-subtle); border-radius: var(--radius-lg); background: var(--bg-surface); color: var(--text-primary); box-shadow: var(--shadow-sm); transition: background 160ms var(--ease-standard), border-color 160ms var(--ease-standard); }
.tool-card span { flex: 1; font-weight: 600; }
.tool-card:hover { background: var(--bg-surface-hover); border-color: var(--border-strong); text-decoration: none; }
.tool-card > svg:first-child { color: var(--accent); }
</style>
