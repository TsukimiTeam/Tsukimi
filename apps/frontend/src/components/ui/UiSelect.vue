<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { Check, ChevronDown, Search } from "lucide-vue-next";
import UiTooltip from "./UiTooltip.vue";
import SourcePlatformIcon from "./SourcePlatformIcon.vue";

export interface SelectOption {
  value: string;
  label: string;
  description?: string | undefined;
  badge?: string | undefined;
  badgeTone?: "ok" | "warn" | "danger" | "info" | "accent" | "neutral" | undefined;
  disabled?: boolean | undefined;
  disabledReason?: string | undefined;
  group?: string | undefined;
  platform?: string | undefined;
}

const props = withDefaults(
  defineProps<{
    modelValue: string | null | undefined;
    options: SelectOption[];
    id?: string | undefined;
    placeholder?: string | undefined;
    disabled?: boolean;
    disabledReason?: string | undefined;
    searchable?: boolean | undefined;
    searchPlaceholder?: string | undefined;
    size?: "sm" | "md";
    emptyLabel?: string | undefined;
    ariaLabel?: string | undefined;
    ariaLabelledby?: string | undefined;
  }>(),
  {
    id: undefined,
    placeholder: undefined,
    disabled: false,
    disabledReason: undefined,
    searchable: undefined,
    searchPlaceholder: undefined,
    size: "md",
    emptyLabel: undefined,
    ariaLabel: undefined,
    ariaLabelledby: undefined,
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: string];
  change: [value: string];
}>();

const open = ref(false);
const query = ref("");
const activeIndex = ref(-1);
const triggerRef = ref<HTMLButtonElement | null>(null);
const menuRef = ref<HTMLElement | null>(null);
const searchRef = ref<HTMLInputElement | null>(null);
const menuStyle = ref<Record<string, string>>({});

const selectedOption = computed(() =>
  props.options.find((opt) => opt.value === (props.modelValue ?? "")),
);

const showSearch = computed(() =>
  props.searchable !== undefined ? props.searchable : props.options.length > 8,
);

const filteredOptions = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return props.options;
  return props.options.filter(
    (opt) =>
      opt.label.toLowerCase().includes(q) ||
      (opt.description?.toLowerCase().includes(q) ?? false) ||
      (opt.badge?.toLowerCase().includes(q) ?? false) ||
      opt.value.toLowerCase().includes(q),
  );
});

const groupedRows = computed(() => {
  const rows: Array<
    | { kind: "group"; label: string }
    | { kind: "option"; option: SelectOption; index: number }
  > = [];
  let lastGroup: string | undefined;
  filteredOptions.value.forEach((option, index) => {
    if (option.group && option.group !== lastGroup) {
      lastGroup = option.group;
      rows.push({ kind: "group", label: option.group });
    }
    rows.push({ kind: "option", option, index });
  });
  return rows;
});

function updatePosition(): void {
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const vw = window.innerWidth || 1280;
  const vh = window.innerHeight || 800;
  const estHeight = Math.min(300, Math.max(120, filteredOptions.value.length * 40 + (showSearch.value ? 42 : 12)));
  const spaceBelow = vh - rect.bottom - 10;
  const spaceAbove = rect.top - 10;
  const openUp = spaceBelow < estHeight && spaceAbove > spaceBelow;
  const width = Math.min(vw - 16, Math.max(rect.width, 196));
  const left = Math.max(8, Math.min(vw - width - 8, rect.left));
  const maxHeight = Math.max(120, Math.min(300, openUp ? spaceAbove - 6 : spaceBelow - 6));

  if (openUp) {
    menuStyle.value = {
      left: `${Math.round(left)}px`,
      bottom: `${Math.round(vh - rect.top + 5)}px`,
      minWidth: `${Math.round(width)}px`,
      maxWidth: `${Math.round(Math.min(vw - 16, Math.max(width, 360)))}px`,
      maxHeight: `${Math.round(maxHeight)}px`,
    };
  } else {
    menuStyle.value = {
      left: `${Math.round(left)}px`,
      top: `${Math.round(rect.bottom + 5)}px`,
      minWidth: `${Math.round(width)}px`,
      maxWidth: `${Math.round(Math.min(vw - 16, Math.max(width, 360)))}px`,
      maxHeight: `${Math.round(maxHeight)}px`,
    };
  }
}

function openMenu(): void {
  if (props.disabled) return;
  open.value = true;
  query.value = "";
  const idx = props.options.findIndex((o) => o.value === props.modelValue && !o.disabled);
  activeIndex.value = idx >= 0 ? idx : props.options.findIndex((o) => !o.disabled);
  void nextTick(() => {
    updatePosition();
    if (showSearch.value) searchRef.value?.focus();
  });
}

function closeMenu(refocus = false): void {
  if (!open.value) return;
  open.value = false;
  query.value = "";
  if (refocus) triggerRef.value?.focus();
}

function toggle(): void {
  if (open.value) closeMenu();
  else openMenu();
}

function selectOption(opt: SelectOption): void {
  if (opt.disabled) return;
  emit("update:modelValue", opt.value);
  emit("change", opt.value);
  closeMenu(true);
}

function moveActive(delta: 1 | -1): void {
  const list = filteredOptions.value;
  if (!list.length) return;
  let next = activeIndex.value;
  for (let i = 0; i < list.length; i += 1) {
    next = (next + delta + list.length) % list.length;
    if (!list[next]?.disabled) {
      activeIndex.value = next;
      return;
    }
  }
}

function onKeydown(event: KeyboardEvent): void {
  if (props.disabled) return;
  if (!open.value) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp" || event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      openMenu();
    }
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    closeMenu(true);
  } else if (event.key === "ArrowDown") {
    event.preventDefault();
    moveActive(1);
  } else if (event.key === "ArrowUp") {
    event.preventDefault();
    moveActive(-1);
  } else if (event.key === "Enter") {
    event.preventDefault();
    const target = filteredOptions.value[activeIndex.value];
    if (target && !target.disabled) selectOption(target);
  }
}

function onOutsideClick(event: MouseEvent): void {
  if (!open.value) return;
  const target = event.target as HTMLElement | null;
  if (!target) return;
  if (triggerRef.value?.contains(target) || menuRef.value?.contains(target)) return;
  closeMenu(false);
}

function onViewportChange(): void {
  if (open.value) updatePosition();
}

watch(open, (isOpen) => {
  if (isOpen) {
    window.addEventListener("mousedown", onOutsideClick, true);
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);
  } else {
    window.removeEventListener("mousedown", onOutsideClick, true);
    window.removeEventListener("resize", onViewportChange);
    window.removeEventListener("scroll", onViewportChange, true);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("mousedown", onOutsideClick, true);
  window.removeEventListener("resize", onViewportChange);
  window.removeEventListener("scroll", onViewportChange, true);
});
</script>

<template>
  <UiTooltip :text="disabled ? disabledReason : undefined" block>
    <button
      :id="id"
      ref="triggerRef"
      type="button"
      class="ui-select-trigger"
      :class="{ 'is-open': open, 'is-sm': size === 'sm' }"
      role="combobox"
      :aria-expanded="open"
      aria-haspopup="listbox"
      :aria-label="ariaLabel"
      :aria-labelledby="ariaLabelledby"
      :disabled="disabled"
      @click="toggle"
      @keydown="onKeydown"
    >
      <span class="ui-select-value">
        <SourcePlatformIcon
          v-if="selectedOption?.platform"
          :platform="selectedOption.platform"
          :size="14"
        />
        <span
          class="ui-select-value-text"
          :class="{ 'ui-select-placeholder': !selectedOption }"
        >
          {{ selectedOption?.label ?? placeholder ?? "请选择…" }}
        </span>
        <span
          v-if="selectedOption?.badge"
          class="badge"
          :class="selectedOption.badgeTone ? `badge-${selectedOption.badgeTone}` : ''"
        >
          {{ selectedOption.badge }}
        </span>
      </span>
      <ChevronDown :size="15" class="ui-select-chevron" aria-hidden="true" />
    </button>
  </UiTooltip>

  <Teleport to="body">
    <Transition name="popover">
      <div
        v-if="open"
        ref="menuRef"
        class="ui-select-menu"
        :style="menuStyle"
        role="listbox"
        @keydown="onKeydown"
      >
        <div v-if="showSearch" class="ui-select-search-wrap">
          <Search :size="13" class="text-muted" aria-hidden="true" />
          <input
            ref="searchRef"
            v-model="query"
            type="search"
            class="ui-select-search"
            :placeholder="searchPlaceholder ?? '筛选选项…'"
            @keydown.stop="onKeydown"
          />
        </div>

        <div class="ui-select-list">
          <template v-for="(row, rowIdx) in groupedRows" :key="row.kind === 'group' ? `g:${row.label}:${rowIdx}` : `o:${row.option.value}`">
            <div v-if="row.kind === 'group'" class="ui-select-group">
              {{ row.label }}
            </div>
            <UiTooltip
              v-else
              :text="row.option.disabled ? row.option.disabledReason : undefined"
              block
              placement="right"
            >
              <button
                type="button"
                role="option"
                class="ui-select-option"
                :class="{
                  'is-selected': row.option.value === (modelValue ?? ''),
                  'is-active': row.index === activeIndex,
                }"
                :aria-selected="row.option.value === (modelValue ?? '')"
                :disabled="row.option.disabled"
                @mouseenter="activeIndex = row.index"
                @click="selectOption(row.option)"
              >
                <span class="ui-select-option-main">
                  <span class="ui-select-option-line">
                    <SourcePlatformIcon
                      v-if="row.option.platform"
                      :platform="row.option.platform"
                      :size="14"
                    />
                    <span class="ui-select-option-label">{{ row.option.label }}</span>
                    <span
                      v-if="row.option.badge"
                      class="badge"
                      :class="row.option.badgeTone ? `badge-${row.option.badgeTone}` : ''"
                    >
                      {{ row.option.badge }}
                    </span>
                  </span>
                  <span v-if="row.option.description" class="ui-select-option-desc">
                    {{ row.option.description }}
                  </span>
                </span>
                <Check
                  v-if="row.option.value === (modelValue ?? '')"
                  :size="14"
                  style="flex-shrink: 0; margin-top: 2px"
                  aria-hidden="true"
                />
              </button>
            </UiTooltip>
          </template>
          <div v-if="filteredOptions.length === 0" class="ui-select-empty">
            {{ emptyLabel ?? "没有匹配项" }}
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
