<script setup lang="ts">
import { computed } from "vue";

export interface ChartPoint {
  timestamp: number;
  value: number | null;
  stale?: boolean;
}

const props = withDefaults(
  defineProps<{
    points: readonly ChartPoint[];
    height?: number;
    unit?: string;
    color?: string;
    emptyLabel?: string;
    formatValue?: ((val: number) => string) | undefined;
  }>(),
  {
    height: 112,
    unit: "",
    color: "var(--accent)",
    emptyLabel: "No samples",
    formatValue: undefined,
  },
);

const width = 420;
const padX = 8;
const padY = 10;

const numericValues = computed(() =>
  props.points
    .map((p) => p.value)
    .filter((v): v is number => v !== null && Number.isFinite(v)),
);

const bounds = computed(() => {
  if (numericValues.value.length === 0) return { min: 0, max: 1 };
  const min = Math.min(...numericValues.value);
  const max = Math.max(...numericValues.value);
  if (max === min) return { min: Math.max(0, min - 1), max: max + 1 };
  return { min: Math.min(0, min), max: max * 1.1 };
});

const segments = computed<Array<{ path: string; area: string }>>(() => {
  if (props.points.length < 2) return [];
  const { min, max } = bounds.value;
  const span = max - min || 1;
  const innerW = width - padX * 2;
  const innerH = props.height - padY * 2;
  const toX = (i: number) => padX + (i / (props.points.length - 1)) * innerW;
  const toY = (v: number) => padY + innerH - ((v - min) / span) * innerH;

  const result: Array<{ path: string; area: string }> = [];
  let current: Array<{ x: number; y: number }> = [];

  const flush = () => {
    if (current.length >= 2) {
      const path = current
        .map((pt, idx) => `${idx === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
        .join(" ");
      const first = current[0];
      const last = current[current.length - 1];
      if (first && last) {
        const baseline = (props.height - padY).toFixed(1);
        const area = `${path} L${last.x.toFixed(1)},${baseline} L${first.x.toFixed(1)},${baseline} Z`;
        result.push({ path, area });
      }
    }
    current = [];
  };

  for (let i = 0; i < props.points.length; i++) {
    const pt = props.points[i];
    if (!pt || pt.value === null || !Number.isFinite(pt.value) || pt.stale) {
      flush();
    } else {
      current.push({ x: toX(i), y: toY(pt.value) });
    }
  }
  flush();
  return result;
});

const latestDisplay = computed(() => {
  const last = [...props.points].reverse().find((p) => p.value !== null && !p.stale);
  if (!last || last.value === null) return "—";
  if (props.formatValue) return props.formatValue(last.value);
  return `${last.value.toFixed(1)}${props.unit}`;
});

const gapCount = computed(() => props.points.filter((p) => p.value === null || p.stale).length);
</script>

<template>
  <div class="sparkline-box">
    <div v-if="numericValues.length === 0" class="sparkline-empty text-xs text-muted">
      {{ emptyLabel }}
    </div>
    <template v-else>
      <svg
        :viewBox="`0 0 ${width} ${height}`"
        class="sparkline-svg"
        preserveAspectRatio="none"
        role="img"
        :aria-label="latestDisplay"
      >
        <line
          :x1="padX"
          :y1="height - padY"
          :x2="width - padX"
          :y2="height - padY"
          class="sparkline-axis"
        />
        <line
          :x1="padX"
          :y1="height / 2"
          :x2="width - padX"
          :y2="height / 2"
          class="sparkline-grid"
        />
        <template v-for="(seg, idx) in segments" :key="idx">
          <path :d="seg.area" class="sparkline-area" :fill="color" />
          <path :d="seg.path" class="sparkline-line" :stroke="color" />
        </template>
      </svg>
      <div class="row-between text-xs text-muted tabular">
        <span>{{ latestDisplay }}</span>
        <span v-if="gapCount > 0">{{ gapCount }} gaps</span>
      </div>
    </template>
  </div>
</template>

<style scoped>
.sparkline-box {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.sparkline-svg {
  width: 100%;
  height: 100px;
  display: block;
}

.sparkline-axis {
  stroke: var(--border-default);
  stroke-width: 1;
}

.sparkline-grid {
  stroke: var(--border-subtle);
  stroke-width: 1;
  stroke-dasharray: 3 4;
}

.sparkline-area {
  fill-opacity: 0.12;
}

.sparkline-line {
  fill: none;
  stroke-width: 1.75;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.sparkline-empty {
  height: 100px;
  display: flex;
  align-items: center;
  justify-content: center;
  border: 1px dashed var(--border-default);
  border-radius: var(--radius-sm);
}
</style>
