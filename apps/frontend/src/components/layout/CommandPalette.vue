<script setup lang="ts">
import { useDialogFocus } from "@/composables/useDialogFocus";
import { computed, nextTick, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { Search, ArrowRight, Boxes } from "lucide-vue-next";
import { visibleTools } from "@/router/navigation";
import { useWorkspaceStore } from "@/stores/workspace";
import { useConnectionStore } from "@/stores/connection";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

const router = useRouter();
const panel = ref<HTMLElement | null>(null);
useDialogFocus(() => props.open, panel, () => emit("close"));

const { t } = useI18n();
const workspace = useWorkspaceStore();
const connection = useConnectionStore();

const query = ref("");
const activeIndex = ref(0);
const inputRef = ref<HTMLInputElement | null>(null);

interface Entry {
  id: string;
  label: string;
  meta: string;
  to: string;
  group: "pages" | "instances";
}

const entries = computed<Entry[]>(() => {
  const q = query.value.trim().toLowerCase();
  const pages: Entry[] = [
    { id: "p-home", label: t("nav.overview"), meta: "/", to: "/", group: "pages" },
    { id: "p-instances", label: t("nav.instances"), meta: "/instances", to: "/instances", group: "pages" },
    ...(!connection.isRemote
      ? [
          { id: "p-env", label: t("nav.environment"), meta: "/environment", to: "/environment", group: "pages" as const },
          { id: "p-tasks", label: t("nav.downloads"), meta: "/downloads", to: "/downloads", group: "pages" as const },
          { id: "p-market", label: t("nav.market"), meta: "/market", to: "/market", group: "pages" as const },
          { id: "p-settings", label: t("nav.settings"), meta: "/settings", to: "/settings", group: "pages" as const },
        ]
      : []),
    { id: "p-tools", label: t("shell.tools"), meta: "/tools", to: "/tools", group: "pages" },
    ...visibleTools(connection.isRemote, connection.isReadOnly).map(item => ({ id: `p-${item.to}`, label: t(item.labelKey), meta: item.to, to: item.to, group: "pages" as const })),
  ];

  const insts: Entry[] = workspace.unifiedInstances.map((inst) => ({
    id: `i-${inst.id}`,
    label: inst.name,
    meta: `${inst.framework} · ${inst.observedState}`,
    to: `/instances/${inst.id}`,
    group: "instances",
  }));

  const combined = [...insts, ...pages];
  if (!q) return combined;
  return combined.filter(
    (entry) =>
      entry.label.toLowerCase().includes(q) || entry.meta.toLowerCase().includes(q),
  );
});

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      query.value = "";
      activeIndex.value = 0;
      void nextTick(() => inputRef.value?.focus());
    }
  },
);

watch(entries, () => {
  activeIndex.value = 0;
});

function pick(entry: Entry): void {
  emit("close");
  void router.push(entry.to);
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") {
    emit("close");
  } else if (event.key === "ArrowDown") {
    event.preventDefault();
    if (entries.value.length) {
      activeIndex.value = (activeIndex.value + 1) % entries.value.length;
    }
  } else if (event.key === "ArrowUp") {
    event.preventDefault();
    if (entries.value.length) {
      activeIndex.value = (activeIndex.value - 1 + entries.value.length) % entries.value.length;
    }
  } else if (event.key === "Enter") {
    const selected = entries.value[activeIndex.value];
    if (selected) pick(selected);
  }
}
</script>

<template>
  <Teleport to="body">
    <Transition name="dialog">
      <div v-if="open" class="palette-backdrop" role="presentation" @click.self="emit('close')">
        <div ref="panel" tabindex="-1" class="palette-card" role="dialog" aria-modal="true" :aria-label="t('nav.commandPalette')" @keydown="onKeydown">
          <div class="palette-input-row">
            <Search :size="16" class="text-muted" aria-hidden="true" />
            <input
              ref="inputRef"
              v-model="query"
              type="text"
              class="palette-input"
              :placeholder="t('commandPalette.placeholder')"
              autocomplete="off"
            />
            <kbd class="kbd">Esc</kbd>
          </div>

          <div class="palette-list">
            <div v-if="entries.length === 0" class="palette-empty text-sm text-muted">
              {{ t("commandPalette.noMatches") }}
            </div>
            <button
              v-for="(entry, index) in entries"
              :key="entry.id"
              type="button"
              class="palette-item"
              :class="{ active: index === activeIndex }"
              @mouseenter="activeIndex = index"
              @click="pick(entry)"
            >
              <Boxes v-if="entry.group === 'instances'" :size="15" class="text-muted" aria-hidden="true" />
              <ArrowRight v-else :size="15" class="text-muted" aria-hidden="true" />
              <span class="palette-label truncate">{{ entry.label }}</span>
              <span class="text-xs text-muted mono">{{ entry.meta }}</span>
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.palette-backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-command);
  background: var(--bg-overlay);
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 12vh 16px 16px;
}

.palette-card {
  width: min(560px, 100%);
  background: var(--bg-surface);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-lg);
  overflow: hidden;
}

.palette-input-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 14px;
  border-bottom: 1px solid var(--border-subtle);
}

.palette-input {
  flex: 1;
  border: 0;
  background: transparent;
  font-size: 14px;
  color: var(--text-primary);
  outline: none;
}

.palette-list {
  max-height: 340px;
  overflow-y: auto;
  padding: 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.palette-item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px 10px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  text-align: left;
  font-size: 13px;
}

.palette-item.active {
  background: var(--accent-soft);
  color: var(--accent);
}

.palette-label {
  flex: 1;
  font-weight: 500;
}

.palette-empty {
  padding: 24px;
  text-align: center;
}
</style>
