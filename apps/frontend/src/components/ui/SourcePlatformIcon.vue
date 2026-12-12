<script setup lang="ts">
import { computed } from "vue";

export type SourcePlatform = "github" | "gitee" | "gitcode" | "js" | "git";

const props = withDefaults(
  defineProps<{
    platform?: SourcePlatform | string | null | undefined;
    url?: string | null | undefined;
    sourceId?: string | null | undefined;
    size?: number;
    showLabel?: boolean;
  }>(),
  {
    platform: undefined,
    url: undefined,
    sourceId: undefined,
    size: 14,
    showLabel: false,
  },
);

function detectPlatform(
  platform: string | null | undefined,
  url: string | null | undefined,
  sourceId: string | null | undefined,
): SourcePlatform {
  const hint = `${platform ?? ""} ${url ?? ""} ${sourceId ?? ""}`.toLowerCase();
  if (hint.includes("gitcode")) return "gitcode";
  if (hint.includes("gitee")) return "gitee";
  if (hint.includes("github") || hint.includes("tsukimi-plugin-registry") || hint.includes("official")) {
    return "github";
  }
  if (hint.includes("single_js") || hint.includes("single-js") || hint.endsWith(".js") || hint.trim() === "js") {
    return "js";
  }
  return "git";
}

const resolved = computed<SourcePlatform>(() => detectPlatform(props.platform, props.url, props.sourceId));

const label = computed(() => {
  switch (resolved.value) {
    case "github":
      return "GitHub";
    case "gitee":
      return "Gitee";
    case "gitcode":
      return "GitCode";
    case "js":
      return "JS";
    default:
      return "Git";
  }
});
</script>

<template>
  <span
    class="platform-icon"
    :class="`platform-icon-${resolved}`"
    :title="label"
    :aria-label="label"
  >
    <!-- GitHub Octocat mark -->
    <svg
      v-if="resolved === 'github'"
      :width="size"
      :height="size"
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden="true"
    >
      <path
        d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.56 0-.28-.01-1.02-.02-2-3.2.69-3.88-1.54-3.88-1.54-.52-1.33-1.28-1.68-1.28-1.68-1.05-.72.08-.71.08-.71 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.71 1.26 3.37.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.68 0-1.26.45-2.28 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.18 1.18a11.1 11.1 0 0 1 5.79 0c2.21-1.49 3.18-1.18 3.18-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.83 1.19 3.09 0 4.41-2.69 5.39-5.26 5.67.42.36.79 1.07.79 2.15 0 1.55-.01 2.8-.01 3.18 0 .31.21.68.8.56A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z"
      />
    </svg>

    <!-- Gitee emblem -->
    <svg
      v-else-if="resolved === 'gitee'"
      :width="size"
      :height="size"
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden="true"
    >
      <path
        d="M12 1.5C6.2 1.5 1.5 6.2 1.5 12S6.2 22.5 12 22.5 22.5 17.8 22.5 12 17.8 1.5 12 1.5Zm5.58 9.28h-6.12a.72.72 0 0 0-.72.72v1.8a.72.72 0 0 0 .72.72h3.67a.72.72 0 0 1 .72.72v.36a2.16 2.16 0 0 1-2.16 2.16H9.3a.72.72 0 0 1-.72-.72V11.5a2.16 2.16 0 0 1 2.16-2.16h6.84a.72.72 0 0 0 .72-.72V6.82a.72.72 0 0 0-.72-.72H10.74A5.4 5.4 0 0 0 5.34 11.5v5.76a1.44 1.44 0 0 0 1.44 1.44h6.92a4.68 4.68 0 0 0 4.68-4.68v-2.52a.72.72 0 0 0-.8-.72Z"
      />
    </svg>

    <!-- GitCode emblem -->
    <svg
      v-else-if="resolved === 'gitcode'"
      :width="size"
      :height="size"
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
    >
      <rect x="2" y="2" width="20" height="20" rx="5.5" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.8" />
      <path
        d="M15.4 9.1A4.4 4.4 0 1 0 16.2 14h-4.1v-2.1h6.2c.1.5.1 1 .1 1.4a6.4 6.4 0 1 1-1.9-4.5"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>

    <!-- Single JS emblem -->
    <svg
      v-else-if="resolved === 'js'"
      :width="size"
      :height="size"
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
    >
      <rect x="2" y="2" width="20" height="20" rx="4.5" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.8" />
      <path d="M9.5 8.5v5.8a1.9 1.9 0 0 1-3.3 1.3" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" />
      <path
        d="M17.2 10c-.3-.9-1.1-1.4-2.1-1.4-1.2 0-2 .6-2 1.6 0 1 .7 1.4 2 1.7l.7.2c1.2.3 1.9.9 1.9 1.9 0 1.2-1 2.1-2.5 2.1-1.3 0-2.3-.6-2.7-1.7"
        stroke="currentColor"
        stroke-width="1.8"
        stroke-linecap="round"
      />
    </svg>

    <!-- Generic Git branch mark -->
    <svg
      v-else
      :width="size"
      :height="size"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <circle cx="6" cy="6" r="2.5" />
      <circle cx="18" cy="6" r="2.5" />
      <circle cx="6" cy="18" r="2.5" />
      <path d="M6 8.5v7M18 8.5a6.5 6.5 0 0 1-6.5 6.5H6" />
    </svg>

    <span v-if="showLabel" class="text-xs">{{ label }}</span>
  </span>
</template>
