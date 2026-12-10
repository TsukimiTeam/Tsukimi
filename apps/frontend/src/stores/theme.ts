import { defineStore } from "pinia";
import { computed, onScopeDispose, ref } from "vue";
import type { Settings } from "@tsukimi/types";

export type ThemePreference = Settings["theme"];
export type ResolvedTheme = "light" | "dark";
export type AccentPreset = "indigo" | "silver" | "jade" | "wisteria" | "amber" | "sakura";

export const ACCENT_PRESETS: readonly AccentPreset[] = [
  "indigo",
  "silver",
  "jade",
  "wisteria",
  "amber",
  "sakura",
];

const THEME_KEY = "tsukimi.ui.theme";
const ACCENT_KEY = "tsukimi.ui.accent";
const MOTION_KEY = "tsukimi.ui.motion";
const SIDEBAR_KEY = "tsukimi.ui.sidebarCollapsed";

function readStorage(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Ignore storage unavailability in restricted contexts
  }
}

export const useThemeStore = defineStore("theme", () => {
  const initialTheme = readStorage(THEME_KEY);
  const preference = ref<ThemePreference>(
    initialTheme === "light" || initialTheme === "dark" || initialTheme === "system"
      ? initialTheme
      : "system",
  );

  const initialAccent = readStorage(ACCENT_KEY);
  const accent = ref<AccentPreset>(
    ACCENT_PRESETS.includes(initialAccent as AccentPreset)
      ? (initialAccent as AccentPreset)
      : "indigo",
  );

  const motionEnabled = ref(readStorage(MOTION_KEY) !== "off");
  const sidebarCollapsed = ref<boolean>(readStorage(SIDEBAR_KEY) === "true");

  const mediaQuery =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-color-scheme: dark)")
      : null;

  const systemDark = ref<boolean>(mediaQuery ? mediaQuery.matches : true);

  const resolvedTheme = computed<ResolvedTheme>(() => {
    if (preference.value === "system") {
      return systemDark.value ? "dark" : "light";
    }
    return preference.value;
  });

  function applyToDom(): void {
    const root = document.documentElement;
    root.dataset.motion = motionEnabled.value ? "system" : "off";
    root.dataset.theme = resolvedTheme.value;
    root.dataset.accent = accent.value;
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) {
      meta.setAttribute("content", resolvedTheme.value === "dark" ? "#0C1018" : "#F3F5F9");
    }
  }

  function setPreference(next: ThemePreference): void {
    preference.value = next;
    writeStorage(THEME_KEY, next);
    applyToDom();
  }

  function setAccent(next: AccentPreset): void {
    accent.value = next;
    writeStorage(ACCENT_KEY, next);
    applyToDom();
  }

  function toggleSidebar(): void {
    sidebarCollapsed.value = !sidebarCollapsed.value;
    writeStorage(SIDEBAR_KEY, String(sidebarCollapsed.value));
  }

  function setMotionEnabled(enabled: boolean): void {
    motionEnabled.value = enabled;
    writeStorage(MOTION_KEY, enabled ? "system" : "off");
    applyToDom();
  }

  const listener = (event: MediaQueryListEvent) => {
    systemDark.value = event.matches;
    applyToDom();
  };
  let initialized = false;
  function init(): void {
    applyToDom();
    if (initialized) return;
    initialized = true;
    mediaQuery?.addEventListener("change", listener);
  }
  onScopeDispose(() => mediaQuery?.removeEventListener("change", listener));

  return {
    motionEnabled,
    setMotionEnabled,
    preference,
    accent,
    sidebarCollapsed,
    resolvedTheme,
    setPreference,
    setAccent,
    toggleSidebar,
    applyToDom,
    init,
  };
});
