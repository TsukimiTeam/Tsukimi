<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { ChevronDown } from "lucide-vue-next";
import UiTooltip from "./UiTooltip.vue";

export interface SplitAction {
  id: string;
  label: string;
  description?: string | undefined;
  badge?: string | undefined;
  danger?: boolean | undefined;
  disabled?: boolean | undefined;
  disabledReason?: string | undefined;
}

const props = withDefaults(
  defineProps<{
    label: string;
    actions: SplitAction[];
    variant?: "primary" | "default" | "soft" | "danger";
    size?: "sm" | "md";
    disabled?: boolean;
    disabledReason?: string | undefined;
    loading?: boolean;
  }>(),
  {
    variant: "primary",
    size: "md",
    disabled: false,
    disabledReason: undefined,
    loading: false,
  },
);

const emit = defineEmits<{
  click: [];
  action: [id: string];
}>();

const open = ref(false);
const wrapRef = ref<HTMLElement | null>(null);
const menuRef = ref<HTMLElement | null>(null);
const menuStyle = ref<Record<string, string>>({});

function btnVariantClass(): string {
  if (props.variant === "primary") return "btn-primary";
  if (props.variant === "soft") return "btn-soft";
  if (props.variant === "danger") return "btn-danger";
  return "";
}

function updatePosition(): void {
  const wrap = wrapRef.value;
  if (!wrap) return;
  const rect = wrap.getBoundingClientRect();
  const vw = window.innerWidth || 1280;
  const vh = window.innerHeight || 800;
  const menuW = 260;
  const estH = props.actions.length * 54 + 14;
  const openUp = vh - rect.bottom < estH + 12 && rect.top > estH + 12;
  const left = Math.max(8, Math.min(vw - menuW - 8, rect.right - menuW));

  if (openUp) {
    menuStyle.value = {
      left: `${Math.round(left)}px`,
      bottom: `${Math.round(vh - rect.top + 6)}px`,
    };
  } else {
    menuStyle.value = {
      left: `${Math.round(left)}px`,
      top: `${Math.round(rect.bottom + 6)}px`,
    };
  }
}

function toggleMenu(): void {
  if (props.disabled || props.loading) return;
  open.value = !open.value;
  if (open.value) {
    void nextTick(updatePosition);
  }
}

function choose(item: SplitAction): void {
  if (item.disabled) return;
  open.value = false;
  emit("action", item.id);
}

function onOutsideClick(event: MouseEvent): void {
  if (!open.value) return;
  const target = event.target as HTMLElement | null;
  if (!target) return;
  if (wrapRef.value?.contains(target) || menuRef.value?.contains(target)) return;
  open.value = false;
}

function onEscape(event: KeyboardEvent): void {
  if (event.key === "Escape") open.value = false;
}

watch(open, (isOpen) => {
  if (isOpen) {
    window.addEventListener("mousedown", onOutsideClick, true);
    window.addEventListener("keydown", onEscape);
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, true);
  } else {
    window.removeEventListener("mousedown", onOutsideClick, true);
    window.removeEventListener("keydown", onEscape);
    window.removeEventListener("resize", updatePosition);
    window.removeEventListener("scroll", updatePosition, true);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("mousedown", onOutsideClick, true);
  window.removeEventListener("keydown", onEscape);
  window.removeEventListener("resize", updatePosition);
  window.removeEventListener("scroll", updatePosition, true);
});
</script>

<template>
  <UiTooltip :text="disabled ? disabledReason : undefined">
    <div ref="wrapRef" class="ui-split-btn">
      <button
        type="button"
        class="btn ui-split-btn-main"
        :class="[btnVariantClass(), size === 'sm' ? 'btn-sm' : '']"
        :disabled="disabled || loading"
        @click="emit('click')"
      >
        <slot name="icon" />
        <span>{{ label }}</span>
      </button>
      <button
        type="button"
        class="btn ui-split-btn-toggle"
        :class="[btnVariantClass(), size === 'sm' ? 'btn-sm' : '']"
        :disabled="disabled || loading || actions.length === 0"
        :aria-expanded="open"
        aria-haspopup="menu"
        :aria-label="label"
        @click="toggleMenu"
      >
        <ChevronDown
          :size="size === 'sm' ? 13 : 14"
          class="ui-select-chevron"
          :style="open ? 'transform: rotate(180deg); color: inherit' : 'color: inherit'"
          aria-hidden="true"
        />
      </button>
    </div>
  </UiTooltip>

  <Teleport to="body">
    <Transition name="popover">
      <div
        v-if="open"
        ref="menuRef"
        class="ui-split-menu"
        :style="menuStyle"
        role="menu"
      >
        <UiTooltip
          v-for="item in actions"
          :key="item.id"
          :text="item.disabled ? item.disabledReason : undefined"
          block
          placement="left"
        >
          <button
            type="button"
            role="menuitem"
            class="ui-split-menu-item"
            :class="{ 'is-danger': item.danger }"
            :disabled="item.disabled"
            @click="choose(item)"
          >
            <span class="ui-split-menu-head">
              <span>{{ item.label }}</span>
              <span v-if="item.badge" class="badge">{{ item.badge }}</span>
            </span>
            <span v-if="item.description" class="ui-split-menu-desc">
              {{ item.description }}
            </span>
          </button>
        </UiTooltip>
      </div>
    </Transition>
  </Teleport>
</template>
