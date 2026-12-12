<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { ShieldAlert, Copy, Check, Terminal } from "lucide-vue-next";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import { useConnectionStore } from "@/stores/connection";
import { desktopAction, isTauriDesktop, type DesktopUpdateStatus } from "@/transport/tauri";

const { t } = useI18n();
const connection = useConnectionStore();
const copied = ref(false);
const status = ref<DesktopUpdateStatus | null>(null);
const loadError = ref(false);
const clickPending = ref(false);
const reviewed = ref(false);
const localDesktop = computed(() => isTauriDesktop() && !connection.isRemote);
const busy = computed(() => clickPending.value || ["checking", "downloading", "stopping", "snapshotting", "probing", "restarting"].includes(status.value?.phase ?? ""));
let poll: ReturnType<typeof setInterval> | undefined;
let refreshing = false;

async function refresh(): Promise<void> {
  if (!localDesktop.value || refreshing) return;
  refreshing = true;
  try {
    status.value = await desktopAction({ operation: "updateStatus" });
    loadError.value = false;
  } catch {
    loadError.value = true;
  } finally {
    refreshing = false;
  }
}

async function checkForUpdates(): Promise<void> {
  reviewed.value = false;
  clickPending.value = true;
  try { status.value = await desktopAction({ operation: "updateCheck" }); }
  catch { loadError.value = true; }
  finally { clickPending.value = false; }
}

async function apply(): Promise<void> {
  const revision = status.value?.revision;
  if (!revision || !reviewed.value || busy.value) return;
  clickPending.value = true;
  reviewed.value = false;
  try { await desktopAction({ operation: "updateApply", revision, confirmed: true }); }
  catch { loadError.value = true; }
  finally { await refresh(); clickPending.value = false; }
}

async function cancelDownload(): Promise<void> {
  try { await desktopAction({ operation: "updateCancel" }); }
  catch { loadError.value = true; }
  finally { await refresh(); }
}

onMounted(() => {
  if (!isTauriDesktop()) return;
  void refresh();
  poll = setInterval(() => void refresh(), 400);
});
onUnmounted(() => { if (poll !== undefined) clearInterval(poll); });

const cliSnippet =
  "tsukimi verify-manager-update --bundle-dir <absolute-path> --manager-key <trusted-public-key-hex> --component server --channel stable --installed-version <current-version>";

async function copySnippet(): Promise<void> {
  try {
    await navigator.clipboard.writeText(cliSnippet);
    copied.value = true;
    setTimeout(() => {
      copied.value = false;
    }, 2000);
  } catch {
    // Ignore
  }
}
</script>

<template>
  <div class="page-shell">
    <header class="page-header">
      <div class="page-header-main">
        <h1 class="page-title">{{ t("updates.title") }}</h1>
        <p class="page-subtitle">{{ t("updates.subtitle") }}</p>
      </div>
    </header>

    <div class="grid-2">
      <div class="metric-tile">
        <span class="metric-label">{{ t("updates.currentVersion") }}</span>
        <span class="metric-value mono">{{ (localDesktop ? status?.currentVersion : null) ?? connection.version ?? "—" }}</span>
      </div>
      <div class="metric-tile">
        <span class="metric-label">{{ t("updates.protocolVersion") }}</span>
        <span class="metric-value mono">v{{ connection.protocolVersion }}</span>
      </div>
    </div>

    <section v-if="localDesktop && status?.enabled" class="panel panel-body stack" aria-labelledby="desktop-update-title">
      <h2 id="desktop-update-title" class="panel-title">{{ t("updates.desktopChannel") }}</h2>
      <p class="text-sm text-secondary">{{ t(`updates.strategy.${status.flavor}`) }}</p>
      <div role="status" aria-live="polite" class="stack">
        <span id="desktop-update-phase">{{ t(`updates.phase.${status.phase}`) }}</span>
        <span v-if="status.version" class="mono">{{ status.version }}</span>
        <progress v-if="status.phase === 'downloading' && status.totalBytes" :value="status.bytes" :max="status.totalBytes" :aria-label="t('updates.downloadProgress')" />
        <span v-if="status.errorCode" class="text-sm text-secondary">{{ status.errorCode === 'OWNER_UPDATE_BUSY' ? t('updates.idleRequired') : t('updates.failureProtect') }} <code>{{ status.errorCode }}</code></span>
      </div>
      <p v-if="loadError" role="alert">{{ t("updates.statusError") }}</p>
      <label v-if="status.phase === 'available'" class="row-wrap">
        <input id="desktop-update-confirm" v-model="reviewed" type="checkbox" />
        {{ t("updates.confirmRestart") }}
      </label>
      <div class="row-wrap">
        <button id="desktop-update-check" type="button" class="btn" :disabled="busy" @click="checkForUpdates">{{ t("updates.check") }}</button>
        <UiTooltip v-if="status.phase === 'available'" :text="!reviewed && !busy ? t('common.confirmCheckboxFirst') : undefined">
          <button id="desktop-update-apply" type="button" class="btn btn-primary" :disabled="!reviewed || busy" @click="apply">{{ t("updates.apply") }}</button>
        </UiTooltip>
        <button v-if="status.phase === 'downloading'" id="desktop-update-cancel" type="button" class="btn" @click="cancelDownload">{{ t("updates.cancelDownload") }}</button>
      </div>
    </section>
    <div v-else class="banner banner-warn">
      <ShieldAlert :size="16" class="banner-icon" aria-hidden="true" />
      <div class="banner-body">
        <div class="row-wrap">
          <span class="banner-title">{{ t("updates.desktopChannel") }}</span>
          <StatusBadge status="unsupported" />
        </div>
        <span class="banner-text">{{ t(loadError ? "updates.statusError" : "updates.autoUpdateUnsupported") }}</span>
      </div>
    </div>

    <section class="panel panel-body stack">
      <div class="row-between">
        <h2 class="panel-title">
          <Terminal :size="15" aria-hidden="true" />
          {{ t("updates.manualVerifyTitle") }}
        </h2>
        <button type="button" class="btn btn-sm" @click="copySnippet">
          <Check v-if="copied" :size="13" aria-hidden="true" />
          <Copy v-else :size="13" aria-hidden="true" />
          {{ copied ? t("actions.copied") : t("actions.copy") }}
        </button>
      </div>
      <p class="text-sm text-secondary" style="margin: 0">{{ t("updates.manualVerifyDesc") }}</p>
      <pre class="code-block text-xs">{{ cliSnippet }}</pre>
    </section>
  </div>
</template>
