<script setup lang="ts">
import { computed, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { Lock, KeyRound, Languages, Sun, Moon, Monitor, Shield } from "lucide-vue-next";
import TsukimiLogo from "@/components/brand/TsukimiLogo.vue";
import ErrorBanner from "@/components/ui/ErrorBanner.vue";
import { useConnectionStore } from "@/stores/connection";
import { useThemeStore } from "@/stores/theme";
import { persistLocalePreference, type AppLocale } from "@/i18n";
import { validatePassword } from "@/utils/validation";

const route = useRoute();
const router = useRouter();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const theme = useThemeStore();

const mode = ref<"login" | "setup">("login");
const username = ref("");
const bootstrapToken = ref("");
const password = ref("");
const readOnly = ref(false);
const submitting = ref(false);
const error = ref<unknown>(null);

const isHttpsRemote = computed(() => connection.kind === "web-remote-https");
const isDesktopLocal = computed(() => connection.kind === "desktop-local");

const passwordError = computed(() => {
  if (mode.value !== "setup" || !password.value) return null;
  return validatePassword(password.value);
});

const canSubmit = computed(() => {
  if (submitting.value || !password.value) return false;
  if (mode.value === "setup") {
    return bootstrapToken.value.trim().length > 0 && passwordError.value === null;
  }
  return true;
});

function toggleLocale(): void {
  const next: AppLocale = locale.value === "zh-CN" ? "en" : "zh-CN";
  locale.value = next;
  persistLocalePreference(next);
}

function cycleTheme(): void {
  const order = ["system", "light", "dark"] as const;
  const idx = order.indexOf(theme.preference);
  theme.setPreference(order[(idx + 1) % order.length] ?? "system");
}

async function onSubmit(): Promise<void> {
  if (!canSubmit.value) return;
  submitting.value = true;
  error.value = null;
  try {
    if (mode.value === "setup") {
      await connection.webSetup(bootstrapToken.value.trim(), password.value);
    } else {
      const loginPayload: { password: string; username?: string; readOnly?: boolean } = {
        password: password.value,
        readOnly: readOnly.value,
      };
      if (isHttpsRemote.value && username.value.trim()) {
        loginPayload.username = username.value.trim();
      }
      await connection.webLogin(loginPayload);
    }
    // Immediately wipe secrets from reactive memory
    password.value = "";
    bootstrapToken.value = "";

    const requestedRedirect =
      typeof route.query.redirect === "string" && route.query.redirect.startsWith("/")
        ? route.query.redirect
        : null;
    const target =
      mode.value === "setup" && (!requestedRedirect || requestedRedirect === "/")
        ? "/welcome"
        : requestedRedirect ?? "/";
    await router.replace(target);
  } catch (err) {
    error.value = err;
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <div class="auth-page">
    <div class="auth-toolbar">
      <button
        type="button"
        class="btn btn-ghost btn-sm"
        :aria-label="t('welcome.themeLabel')"
        :title="theme.preference"
        @click="cycleTheme"
      >
        <Sun v-if="theme.preference === 'light'" :size="15" aria-hidden="true" />
        <Moon v-else-if="theme.preference === 'dark'" :size="15" aria-hidden="true" />
        <Monitor v-else :size="15" aria-hidden="true" />
      </button>
      <button type="button" class="btn btn-ghost btn-sm" @click="toggleLocale">
        <Languages :size="15" aria-hidden="true" />
        <span>{{ locale === "zh-CN" ? "English" : "简体中文" }}</span>
      </button>
    </div>

    <main class="auth-card panel">
      <div class="auth-brand">
        <TsukimiLogo :size="40" />
        <div class="stack-sm" style="gap: 3px">
          <h1 class="auth-title">{{ t("auth.title") }}</h1>
          <p class="text-sm text-secondary" style="margin: 0">
            {{ isHttpsRemote ? t("auth.subtitleRemote") : t("auth.subtitleLoopback") }}
          </p>
        </div>
      </div>

      <div v-if="isDesktopLocal" class="stack">
        <div class="banner banner-info">
          <Shield :size="16" class="banner-icon" aria-hidden="true" />
          <div class="banner-body">
            <span class="banner-text">{{ t("auth.notNeededDesktop") }}</span>
          </div>
        </div>
        <button type="button" class="btn btn-primary btn-lg" @click="router.replace('/')">
          {{ t("auth.goHome") }}
        </button>
      </div>

      <template v-else>
        <div class="auth-mode-switch" role="tablist">
          <button
            type="button"
            role="tab"
            class="auth-mode-btn"
            :class="{ active: mode === 'login' }"
            :aria-selected="mode === 'login'"
            @click="mode = 'login'; error = null"
          >
            <Lock :size="14" aria-hidden="true" />
            <span>{{ t("auth.modeLogin") }}</span>
          </button>
          <button
            type="button"
            role="tab"
            class="auth-mode-btn"
            :class="{ active: mode === 'setup' }"
            :aria-selected="mode === 'setup'"
            @click="mode = 'setup'; error = null"
          >
            <KeyRound :size="14" aria-hidden="true" />
            <span>{{ t("auth.modeSetup") }}</span>
          </button>
        </div>

        <ErrorBanner
          v-if="error"
          :error="error"
          :hide-network-shortcut="true"
          :hide-relogin="true"
          @retry="onSubmit"
        />

        <form class="stack" @submit.prevent="onSubmit">
          <div v-if="mode === 'setup'" class="field">
            <label class="field-label" for="bootstrap-token">{{ t("auth.bootstrapToken") }}</label>
            <input
              id="bootstrap-token"
              v-model="bootstrapToken"
              type="password"
              class="input mono"
              autocomplete="one-time-code"
              required
            />
            <span class="field-hint">{{ t("auth.bootstrapHint") }}</span>
          </div>

          <div v-if="mode === 'login' && isHttpsRemote" class="field">
            <label class="field-label" for="remote-username">{{ t("auth.username") }}</label>
            <input
              id="remote-username"
              v-model="username"
              type="text"
              class="input"
              :placeholder="t('auth.usernamePlaceholder')"
              autocomplete="username"
            />
          </div>

          <div class="field">
            <label class="field-label" for="auth-password">{{ t("auth.password") }}</label>
            <input
              id="auth-password"
              v-model="password"
              type="password"
              class="input"
              :autocomplete="mode === 'setup' ? 'new-password' : 'current-password'"
              required
            />
            <span v-if="mode === 'setup'" class="field-hint">
              {{ t("auth.passwordSetupHint") }}
            </span>
            <span v-if="passwordError" class="field-error">
              {{ t("auth.passwordSetupHint") }}
            </span>
          </div>

          <label v-if="mode === 'login'" class="checkbox-row">
            <input v-model="readOnly" type="checkbox" />
            <span class="stack-sm" style="gap: 2px">
              <span>{{ t("auth.readOnlyMode") }}</span>
              <span class="text-xs text-muted">{{ t("auth.readOnlyHint") }}</span>
            </span>
          </label>

          <button
            type="submit"
            class="btn btn-primary btn-lg"
            :disabled="!canSubmit"
            style="width: 100%; margin-top: 4px"
          >
            {{
              submitting
                ? t("actions.processing")
                : mode === "setup"
                  ? t("auth.submitSetup")
                  : t("auth.submitLogin")
            }}
          </button>
        </form>
      </template>
    </main>
  </div>
</template>

<style scoped>
.auth-page {
  min-height: 100vh;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 24px 16px;
  background: var(--bg-canvas);
  position: relative;
}

.auth-toolbar {
  position: fixed;
  top: 14px;
  right: 16px;
  display: flex;
  align-items: center;
  gap: 6px;
}

.auth-card {
  width: min(440px, 100%);
  padding: 26px 24px;
  display: flex;
  flex-direction: column;
  gap: 18px;
}

.auth-brand {
  display: flex;
  align-items: center;
  gap: 14px;
}

.auth-title {
  margin: 0;
  font-family: var(--font-display);
  font-size: 19px;
  font-weight: 650;
  color: var(--text-primary);
}

.auth-mode-switch {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-inset);
  border: 1px solid var(--border-subtle);
}

.auth-mode-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 32px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 500;
}

.auth-mode-btn.active {
  background: var(--bg-surface);
  color: var(--text-primary);
  box-shadow: var(--shadow-sm);
}
</style>
