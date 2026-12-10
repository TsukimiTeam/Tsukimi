import { createI18n } from "vue-i18n";
import { zhCN } from "./zh-CN";
import { en } from "./en";

export type AppLocale = "zh-CN" | "en";

const LOCALE_STORAGE_KEY = "tsukimi.ui.locale";

export function detectInitialLocale(): AppLocale {
  try {
    const saved = localStorage.getItem(LOCALE_STORAGE_KEY);
    if (saved === "zh-CN" || saved === "en") return saved;
  } catch {
    // Ignore storage unavailability
  }
  return navigator.language.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
}

export function persistLocalePreference(locale: AppLocale): void {
  try {
    localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  } catch {
    // Ignore
  }
  document.documentElement.lang = locale;
}

export const i18n = createI18n({
  legacy: false,
  locale: detectInitialLocale(),
  fallbackLocale: "en",
  messages: {
    "zh-CN": zhCN,
    en,
  },
});

document.documentElement.lang = i18n.global.locale.value;
