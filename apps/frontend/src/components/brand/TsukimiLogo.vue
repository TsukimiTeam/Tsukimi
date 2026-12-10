<script setup lang="ts">
withDefaults(
  defineProps<{
    size?: number;
    monochrome?: boolean;
  }>(),
  {
    size: 28,
    monochrome: false,
  },
);
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 64 64"
    fill="none"
    aria-hidden="true"
    class="tsukimi-logo-mark"
  >
    <template v-if="monochrome">
      <path
        d="M37.8 11.5C26.2 12 17 21.5 17 33.2C17 45.2 26.8 55 38.8 55C45.2 55 50.9 52.2 54.8 47.8C52.1 48.8 49.2 49.4 46.1 49.4C34.5 49.4 25.1 40 25.1 28.4C25.1 21.4 28.6 15.2 34 11.4C35.3 11.4 36.5 11.4 37.8 11.5Z"
        fill="currentColor"
      />
      <circle cx="44.2" cy="22.4" r="4.8" fill="currentColor" />
    </template>
    <template v-else>
      <rect x="2" y="2" width="60" height="60" rx="15" class="tsukimi-mark-bg" />
      <rect
        x="2.75"
        y="2.75"
        width="58.5"
        height="58.5"
        rx="14.25"
        class="tsukimi-mark-ring"
        stroke-width="1.5"
      />
      <path
        d="M37.8 14.5C27.2 14.9 19 23.6 19 34.2C19 45.1 27.8 53.9 38.7 53.9C44.5 53.9 49.7 51.4 53.3 47.4C50.9 48.3 48.2 48.8 45.4 48.8C34.9 48.8 26.4 40.3 26.4 29.8C26.4 23.4 29.6 17.8 34.5 14.4C35.6 14.4 36.7 14.4 37.8 14.5Z"
        class="tsukimi-mark-moon"
      />
      <circle cx="43.5" cy="24.5" r="7.5" class="tsukimi-mark-halo" stroke-width="1.5" />
      <circle cx="43.5" cy="24.5" r="4.2" class="tsukimi-mark-beacon" />
    </template>
  </svg>
</template>

<style scoped>
.tsukimi-logo-mark {
  display: inline-block;
  flex-shrink: 0;
}

.tsukimi-mark-bg {
  fill: #13192b;
}

.tsukimi-mark-ring {
  stroke: rgba(140, 160, 248, 0.28);
}

.tsukimi-mark-moon {
  fill: #e8eeff;
}

.tsukimi-mark-halo {
  stroke: var(--accent);
  stroke-opacity: 0.42;
}

.tsukimi-mark-beacon {
  fill: var(--accent);
}
</style>
