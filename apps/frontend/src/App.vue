<script setup lang="ts">
import { computed, onMounted, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import RouteViewport from "@/components/layout/RouteViewport.vue";
import AppShell from "@/components/layout/AppShell.vue";
import ProtectionAlert from "@/components/market/ProtectionAlert.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useThemeStore } from "@/stores/theme";
import { desktopAction, isTauriDesktop } from "@/transport/tauri";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const theme = useThemeStore();

const isBareLayout = computed(() => route.meta.layout === "bare");
let checkedFirstRunRedirect = false;

watch(
  () => connection.kind === "desktop-local" && connection.syncState === "live"
    ? `${t("brand.shortName")} · ${t("desktop.connectedLocal")}`
    : t("brand.shortName"),
  (title) => { document.title = title; },
  { immediate: true },
);

onMounted(() => {
  theme.init();
  workspace.wireToConnection();
  void connection.initialize();
  if (isTauriDesktop()) void router.isReady().then(() => desktopAction({ operation: "updateUiReady" })).catch(() => undefined);
});

watch(
  () => connection.syncState,
  (state) => {
    if (
      state === "auth_required" &&
      (connection.kind === "web-loopback" || connection.kind === "web-remote-https") &&
      route.path !== "/login"
    ) {
      void router.replace({ path: "/login", query: { redirect: route.fullPath } });
    } else if (state === "live" && route.path === "/login") {
      const target = typeof route.query.redirect === "string" && route.query.redirect.startsWith("/")
        ? route.query.redirect
        : "/";
      void router.replace(target);
    }
  },
);

watch(
  () => workspace.snapshotLoaded,
  (loaded) => {
    if (
      loaded &&
      !checkedFirstRunRedirect &&
      !connection.isRemote &&
      !connection.isReadOnly &&
      workspace.settings &&
      workspace.settings.onboardingComplete === false &&
      route.path === "/"
    ) {
      checkedFirstRunRedirect = true;
      void router.replace("/welcome");
    }
  },
);
</script>

<template>
  <RouteViewport v-if="isBareLayout" />
  <AppShell v-else>
    <RouteViewport />
  </AppShell>
  <ProtectionAlert />
</template>
