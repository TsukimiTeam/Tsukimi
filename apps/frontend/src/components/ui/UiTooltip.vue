<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from "vue";

const props = withDefaults(
  defineProps<{
    text?: string | null | undefined;
    placement?: "top" | "bottom" | "left" | "right";
    disabled?: boolean;
    block?: boolean;
    delay?: number;
  }>(),
  {
    text: undefined,
    placement: "top",
    disabled: false,
    block: false,
    delay: 110,
  },
);

const triggerRef = ref<HTMLElement | null>(null);
const bubbleRef = ref<HTMLElement | null>(null);
const visible = ref(false);
const posStyle = ref<Record<string, string>>({});
let showTimer: ReturnType<typeof setTimeout> | null = null;

const hasText = computed(() => !props.disabled && Boolean(props.text && props.text.trim().length > 0));

function updatePosition(): void {
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const bubble = bubbleRef.value;
  const bw = bubble?.offsetWidth ?? 220;
  const bh = bubble?.offsetHeight ?? 32;
  const vw = window.innerWidth || 1280;
  const vh = window.innerHeight || 800;
  const gap = 8;

  let placement = props.placement;
  if (placement === "top" && rect.top - bh - gap < 8) placement = "bottom";
  else if (placement === "bottom" && rect.bottom + bh + gap > vh - 8) placement = "top";
  else if (placement === "left" && rect.left - bw - gap < 8) placement = "right";
  else if (placement === "right" && rect.right + bw + gap > vw - 8) placement = "left";

  let top: number;
  let left: number;
  if (placement === "top") {
    top = rect.top - bh - gap;
    left = rect.left + rect.width / 2 - bw / 2;
  } else if (placement === "bottom") {
    top = rect.bottom + gap;
    left = rect.left + rect.width / 2 - bw / 2;
  } else if (placement === "left") {
    top = rect.top + rect.height / 2 - bh / 2;
    left = rect.left - bw - gap;
  } else {
    top = rect.top + rect.height / 2 - bh / 2;
    left = rect.right + gap;
  }

  left = Math.max(8, Math.min(vw - bw - 8, left));
  top = Math.max(8, Math.min(vh - bh - 8, top));
  posStyle.value = { top: `${Math.round(top)}px`, left: `${Math.round(left)}px` };
}

function scheduleShow(): void {
  if (!hasText.value) return;
  if (showTimer) clearTimeout(showTimer);
  showTimer = setTimeout(() => {
    visible.value = true;
    void nextTick(() => {
      updatePosition();
      requestAnimationFrame(updatePosition);
    });
  }, props.delay);
}

function hide(): void {
  if (showTimer) {
    clearTimeout(showTimer);
    showTimer = null;
  }
  visible.value = false;
}

onBeforeUnmount(() => {
  if (showTimer) clearTimeout(showTimer);
});
</script>

<template>
  <span
    ref="triggerRef"
    class="ui-tooltip-trigger"
    :class="{ 'is-block': block }"
    @mouseenter="scheduleShow"
    @mouseleave="hide"
    @focusin="scheduleShow"
    @focusout="hide"
    @mousedown="hide"
  >
    <slot />
    <Teleport to="body">
      <Transition name="tooltip">
        <span
          v-if="visible && hasText"
          ref="bubbleRef"
          class="ui-tooltip-bubble"
          role="tooltip"
          :style="posStyle"
        >
          {{ text }}
        </span>
      </Transition>
    </Teleport>
  </span>
</template>
