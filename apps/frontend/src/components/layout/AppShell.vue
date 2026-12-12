<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  LayoutDashboard,
  Boxes,
  Cpu,
  Download,
  Store,
  Wrench,
  Settings,
  PanelLeftClose,
  PanelLeftOpen,
  Menu,
  X,
  Search,
  Bell,
  Sun,
  Moon,
  Monitor,
  Languages,
  LogOut,
  RefreshCw,
  WifiOff,
} from "lucide-vue-next";
import type { Component } from "vue";
import TsukimiLogo from "@/components/brand/TsukimiLogo.vue";
import StatusBadge from "@/components/ui/StatusBadge.vue";
import CommandPalette from "./CommandPalette.vue";
import TasksDrawer from "./TasksDrawer.vue";
import { isToolsPath } from "@/router/navigation";
import NotificationsDrawer from "./NotificationsDrawer.vue";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useThemeStore } from "@/stores/theme";
import { useToastStore } from "@/stores/toast";
import { persistLocalePreference, type AppLocale } from "@/i18n";

interface NavItem {
  to: string;
  labelKey: string;
  icon: Component;
  badge?: number | undefined;
  visible?: boolean | undefined;
}

const route = useRoute();
const router = useRouter();
const { t, locale } = useI18n();
const connection = useConnectionStore();
const workspace = useWorkspaceStore();
const theme = useThemeStore();
const toast = useToastStore();

const mobileMenuOpen = ref(false);
const paletteOpen = ref(false);
const notificationsOpen = ref(false);
const tasksOpen = ref(false);
watch(() => connection.scopeKey, () => { tasksOpen.value = false; notificationsOpen.value = false; paletteOpen.value = false; });
watch(() => route.path, () => { mobileMenuOpen.value = false; });

const unreadCount = computed(() => toast.notifications.filter((n) => !n.read).length);

const coreNav = computed<NavItem[]>(() => [
  { to: "/", labelKey: "nav.overview", icon: LayoutDashboard },
  {
    to: "/instances",
    labelKey: "nav.instances",
    icon: Boxes,
    badge: workspace.unifiedInstances.length || undefined,
  },
  {
    to: "/environment",
    labelKey: "nav.environment",
    icon: Cpu,
    visible: !connection.isRemote,
  },
  {
    to: "/market",
    labelKey: "nav.market",
    icon: Store,
    visible: !connection.isRemote,
  },
  { to: "/tools", labelKey: "shell.tools", icon: Wrench },
]);

const systemNav = computed<NavItem[]>(() => [
  { to: "/settings", labelKey: "nav.settings", icon: Settings, visible: !connection.isRemote },
]);

const transportLabel = computed(() => {
  switch (connection.kind) {
    case "desktop-local":
      return t("brand.desktopBadge");
    case "desktop-remote":
      return `${t("brand.desktopRemoteBadge")} · ${connection.activeHostName}`;
    case "web-remote-https":
      return t("brand.webRemoteBadge");
    default:
      return t("brand.webLoopbackBadge");
  }
});

const syncBadgeStatus = computed(() => {
  switch (connection.syncState) {
    case "live":
      return "ok";
    case "connecting":
    case "reconnecting":
    case "resyncing":
      return "reconnecting";
    case "auth_required":
      return "authenticationRequired";
    case "offline":
    case "error":
      return "offline";
    default:
      return "unknown";
  }
});

const syncLabel = computed(() => {
  switch (connection.syncState) {
    case "live":
      return t("connection.live");
    case "connecting":
      return t("connection.syncing");
    case "reconnecting":
      return t("connection.reconnecting", { attempt: connection.reconnectAttempt });
    case "resyncing":
      return t("connection.resyncing");
    case "auth_required":
      return t("status.authenticationRequired");
    default:
      return t("connection.offline");
  }
});

const themeIcon = computed(() => {
  if (theme.preference === "light") return Sun;
  if (theme.preference === "dark") return Moon;
  return Monitor;
});

function cycleTheme(): void {
  const order = ["system", "light", "dark"] as const;
  const idx = order.indexOf(theme.preference);
  const next = order[(idx + 1) % order.length] ?? "system";
  theme.setPreference(next);
}

function toggleLocale(): void {
  const next: AppLocale = locale.value === "zh-CN" ? "en" : "zh-CN";
  locale.value = next;
  persistLocalePreference(next);
}

async function handleSignOut(): Promise<void> {
  if (connection.kind === "desktop-remote") {
    await connection.disconnectDesktopRemoteHost(connection.activeHostName);
    await router.push("/");
    return;
  }
  try {
    await connection.webLogout();
    await router.push("/login");
  } catch {
    toast.push("warn", t("auth.logoutUnconfirmed"));
  }
}

function isNavActive(to: string): boolean {
  if (to === "/tools") return isToolsPath(route.path);
  if (to === "/") return route.path === "/";
  return route.path === to || route.path.startsWith(`${to}/`);
}

function navigateTo(to: string): void {
  mobileMenuOpen.value = false;
  void router.push(to);
}

function onGlobalKeydown(event: KeyboardEvent): void {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
    event.preventDefault();
    paletteOpen.value = !paletteOpen.value;
  }
}

window.addEventListener("keydown", onGlobalKeydown);
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onGlobalKeydown);
});
</script>

<template>
  <a href="#main-content" class="skip-link">{{ t("nav.skipToContent") }}</a>

  <div class="app-frame" :class="{ 'sidebar-collapsed': theme.sidebarCollapsed }">
    <!-- Mobile backdrop -->
    <div
      v-if="mobileMenuOpen"
      class="mobile-backdrop"
      aria-hidden="true"
      @click="mobileMenuOpen = false"
    />

    <!-- Navigation Rail -->
    <aside
      class="app-sidebar"
      :class="{ 'mobile-open': mobileMenuOpen }"
      :aria-label="t('shell.primaryNavigation')"
    >
      <div class="sidebar-brand">
        <button type="button" class="brand-link" @click="navigateTo('/')">
          <TsukimiLogo :size="28" />
          <div v-if="!theme.sidebarCollapsed" class="brand-text">
            <span class="brand-name">{{ t("brand.shortName") }}</span>
            <span class="brand-context truncate">{{ transportLabel }}</span>
          </div>
        </button>
        <button
          type="button"
          class="btn btn-icon btn-ghost btn-sm mobile-close-btn"
          :aria-label="t('actions.close')"
          @click="mobileMenuOpen = false"
        >
          <X :size="16" aria-hidden="true" />
        </button>
      </div>

      <nav class="sidebar-nav">
        <div class="nav-group">
          <template v-for="item in coreNav" :key="item.to">
            <button
              v-if="item.visible !== false"
              type="button"
              class="nav-item"
              :class="{ active: isNavActive(item.to) }"
              :aria-current="isNavActive(item.to) ? 'page' : undefined"
              :title="theme.sidebarCollapsed ? t(item.labelKey) : undefined"
              @click="navigateTo(item.to)"
            >
              <component :is="item.icon" :size="17" class="nav-icon" aria-hidden="true" />
              <span v-if="!theme.sidebarCollapsed" class="nav-label truncate">{{ t(item.labelKey) }}</span>
              <span v-if="!theme.sidebarCollapsed && item.badge" class="nav-badge tabular">{{ item.badge }}</span>
            </button>
          </template>
        </div>
      </nav>

      <div class="sidebar-footer">
        <div class="nav-group">
          <template v-for="item in systemNav" :key="item.to">
            <button
              v-if="item.visible !== false"
              type="button"
              class="nav-item"
              :class="{ active: isNavActive(item.to) }"
              :aria-current="isNavActive(item.to) ? 'page' : undefined"
              :title="theme.sidebarCollapsed ? t(item.labelKey) : undefined"
              @click="navigateTo(item.to)"
            >
              <component :is="item.icon" :size="17" class="nav-icon" aria-hidden="true" />
              <span v-if="!theme.sidebarCollapsed" class="nav-label truncate">{{ t(item.labelKey) }}</span>
            </button>
          </template>
        </div>

        <button
          type="button"
          class="btn btn-ghost btn-sm sidebar-collapse-btn"
          :aria-label="theme.sidebarCollapsed ? t('nav.expandSidebar') : t('nav.collapseSidebar')"
          @click="theme.toggleSidebar()"
        >
          <PanelLeftOpen v-if="theme.sidebarCollapsed" :size="16" aria-hidden="true" />
          <PanelLeftClose v-else :size="16" aria-hidden="true" />
          <span v-if="!theme.sidebarCollapsed">{{ t("nav.collapseSidebar") }}</span>
        </button>
      </div>
    </aside>

    <!-- Main Column -->
    <div class="app-main-col">
      <!-- Top Utility Bar -->
      <header class="app-topbar">
        <div class="topbar-left">
          <button
            type="button"
            class="btn btn-icon btn-ghost mobile-menu-btn"
            :aria-label="t('nav.openMenu')"
            @click="mobileMenuOpen = true"
          >
            <Menu :size="18" aria-hidden="true" />
          </button>

          <button
            type="button"
            class="command-trigger"
            :aria-label="t('nav.commandPalette')"
            @click="paletteOpen = true"
          >
            <Search :size="14" aria-hidden="true" />
            <span class="command-trigger-text">{{ t("nav.commandPalette") }}</span>
            <kbd class="kbd">Ctrl K</kbd>
          </button>
        </div>

        <div class="topbar-right">
          <!-- Connection & Role pill -->
          <div class="row">
            <StatusBadge :status="syncBadgeStatus" :label="syncLabel" />
            <span v-if="connection.role" class="badge role-pill">
              {{ connection.role }}
            </span>
          </div>

          <button
            v-if="connection.syncState === 'offline' || connection.syncState === 'error'"
            type="button"
            class="btn btn-sm"
            @click="connection.bootstrapConnection()"
          >
            <RefreshCw :size="13" aria-hidden="true" />
            {{ t("actions.reconnect") }}
          </button>

          <button v-if="!connection.isRemote" type="button" class="btn btn-icon btn-ghost relative-btn" :aria-label="t('shell.tasks')" @click="tasksOpen = true">
            <Download :size="16" aria-hidden="true" /><span v-if="workspace.activeTasks.length" class="notif-dot tabular">{{ workspace.activeTasks.length }}</span>
          </button>
          <!-- Notifications -->
          <button
            type="button"
            class="btn btn-icon btn-ghost relative-btn"
            :aria-label="t('nav.notifications')"
            @click="notificationsOpen = true"
          >
            <Bell :size="16" aria-hidden="true" />
            <span v-if="unreadCount > 0" class="notif-dot tabular">{{ unreadCount > 9 ? "9+" : unreadCount }}</span>
          </button>

          <!-- Theme cycle -->
          <button
            type="button"
            class="btn btn-icon btn-ghost"
            :title="theme.preference"
            :aria-label="t('welcome.themeLabel')"
            @click="cycleTheme"
          >
            <component :is="themeIcon" :size="16" aria-hidden="true" />
          </button>

          <!-- Locale switch -->
          <button
            type="button"
            class="btn btn-ghost btn-sm"
            :aria-label="t('welcome.languageLabel')"
            @click="toggleLocale"
          >
            <Languages :size="15" aria-hidden="true" />
            <span>{{ locale === "zh-CN" ? "EN" : "中文" }}</span>
          </button>

          <!-- Sign out / Disconnect (Web & Desktop Remote only) -->
          <button
            v-if="connection.kind === 'web-loopback' || connection.kind === 'web-remote-https' || connection.kind === 'desktop-remote'"
            type="button"
            class="btn btn-ghost btn-sm"
            :aria-label="t('actions.signOut')"
            :title="t('actions.signOut')"
            @click="handleSignOut"
          >
            <LogOut :size="14" aria-hidden="true" />
            <span class="hide-sm">{{ t("actions.signOut") }}</span>
          </button>
        </div>
      </header>

      <!-- CSRF cleared after browser reload notice -->
      <div
        v-if="connection.needsWriteReauth && connection.syncState === 'live'"
        class="stale-strip"
        role="status"
      >
        <span>{{ t("connection.csrfReloadNotice") }}</span>
        <button type="button" class="btn btn-sm" @click="router.push({ path: '/login', query: { redirect: route.fullPath } })">
          {{ t("connection.reauthForWrites") }}
        </button>
      </div>

      <!-- Stale / Offline status bar -->
      <div
        v-if="workspace.stale && connection.syncState !== 'live'"
        class="stale-strip"
        role="status"
      >
        <WifiOff :size="14" aria-hidden="true" />
        <span>{{ t("connection.staleNotice") }}</span>
        <button type="button" class="btn btn-sm" @click="connection.resyncNow()">
          {{ t("actions.resyncNow") }}
        </button>
      </div>

      <!-- Main Route Viewport -->
      <main id="main-content" class="app-content" tabindex="-1">
        <slot />
      </main>
    </div>
  </div>

  <!-- Modals / Drawers / Toasts -->
  <CommandPalette :open="paletteOpen" @close="paletteOpen = false" />
  <TasksDrawer :open="tasksOpen" @close="tasksOpen = false" />
  <NotificationsDrawer :open="notificationsOpen" @close="notificationsOpen = false" />

  <div class="toast-stack" aria-live="polite" aria-atomic="false">
    <div
      v-for="item in toast.toasts"
      :key="item.id"
      class="toast-item"
      :class="`toast-item-${item.tone}`"
    >
      <div class="stack-sm" style="flex: 1; min-width: 0">
        <span style="font-weight: 600">{{ item.title }}</span>
        <span v-if="item.message" class="text-xs text-secondary">{{ item.message }}</span>
      </div>
      <button
        type="button"
        class="btn btn-icon btn-ghost btn-sm"
        :aria-label="t('actions.close')"
        @click="toast.dismiss(item.id)"
      >
        <X :size="14" aria-hidden="true" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.app-frame {
  display: grid;
  grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
  height: 100vh;
  width: 100vw;
  overflow: hidden;
  background: var(--bg-canvas);
}

.app-frame.sidebar-collapsed {
  grid-template-columns: var(--sidebar-collapsed-width) minmax(0, 1fr);
}

.app-sidebar {
  display: flex;
  flex-direction: column;
  background: var(--bg-shell);
  border-right: 1px solid var(--border-subtle);
  min-width: 0;
  overflow: hidden;
  z-index: var(--z-sidebar);
}

.sidebar-brand {
  height: var(--topbar-height);
  padding: 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
  gap: 8px;
}

.brand-link {
  display: flex;
  align-items: center;
  gap: 10px;
  background: transparent;
  border: 0;
  padding: 4px;
  min-width: 0;
  text-align: left;
  border-radius: var(--radius-sm);
}

.brand-text {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.brand-name {
  font-family: var(--font-display);
  font-size: 14px;
  font-weight: 650;
  letter-spacing: -0.01em;
  color: var(--text-primary);
  line-height: 1.2;
}

.brand-context {
  font-size: 11px;
  color: var(--text-muted);
  line-height: 1.2;
}

.sidebar-nav {
  flex: 1;
  overflow-y: auto;
  padding: 10px 8px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.nav-group {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.nav-group-label {
  padding: 2px 10px 4px;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: var(--text-muted);
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  min-height: 42px;
  position: relative;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid transparent;
  background: transparent;
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 500;
  text-align: left;
  transition: background var(--duration-fast) var(--ease-standard),
    color var(--duration-fast) var(--ease-standard);
}

.sidebar-collapsed .nav-item {
  justify-content: center;
  padding: 0;
}

.nav-item:hover {
  background: var(--bg-surface-hover);
  color: var(--text-primary);
}

.nav-item.active {
  background: var(--bg-surface);
  color: var(--text-primary);
  box-shadow: var(--shadow-sm);
  font-weight: 600;
}

.nav-item.active::before { content: ""; position: absolute; left: 0; top: 12px; bottom: 12px; width: 3px; background: var(--accent); border-radius: 3px; }

.nav-icon {
  flex-shrink: 0;
}

.nav-label {
  flex: 1;
}

.nav-badge {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: var(--bg-surface);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
}

.sidebar-footer {
  padding: 8px;
  border-top: 1px solid var(--border-subtle);
}

.sidebar-collapse-btn {
  width: 100%;
  justify-content: flex-start;
}

.sidebar-collapsed .sidebar-collapse-btn {
  justify-content: center;
}

.app-main-col {
  display: flex;
  flex-direction: column;
  min-width: 0;
  height: 100vh;
  overflow: hidden;
}

.stale-strip {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 6px 12px;
  background: var(--status-warn-bg);
  border-bottom: 1px solid var(--status-warn-border);
  color: var(--status-warn);
  font-size: 12.5px;
}

.app-topbar {
  height: var(--topbar-height);
  flex-shrink: 0;
  padding: 0 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-subtle);
}

.topbar-left,
.topbar-right {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.command-trigger {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 30px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-inset);
  color: var(--text-muted);
  font-size: 12.5px;
  min-width: 220px;
  justify-content: space-between;
}

.command-trigger:hover {
  border-color: var(--border-strong);
  color: var(--text-secondary);
}

.command-trigger-text {
  flex: 1;
  text-align: left;
}

.relative-btn {
  position: relative;
}

.notif-dot {
  position: absolute;
  top: 2px;
  right: 2px;
  min-width: 15px;
  height: 15px;
  padding: 0 3px;
  border-radius: var(--radius-pill);
  background: var(--accent);
  color: var(--accent-fg);
  font-size: 10px;
  font-weight: 700;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.role-pill {
  text-transform: uppercase;
  font-size: 10.5px;
  letter-spacing: 0.03em;
}

.app-content {
  flex: 1;
  overflow-y: auto;
  overflow-x: hidden;
  min-height: 0;
}

.mobile-menu-btn,
.mobile-close-btn,
.mobile-backdrop {
  display: none;
}

@media (max-width: 860px) {
  .app-frame,
  .app-frame.sidebar-collapsed {
    grid-template-columns: minmax(0, 1fr);
  }

  .app-sidebar {
    position: fixed;
    top: 0;
    left: 0;
    bottom: 0;
    width: 260px;
    transform: translateX(-100%);
    transition: transform var(--duration-normal) var(--ease-standard);
    box-shadow: var(--shadow-lg);
  }

  .app-sidebar.mobile-open {
    transform: translateX(0);
  }

  .mobile-backdrop {
    display: block;
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-sidebar) - 1);
    background: var(--bg-overlay);
  }

  .mobile-menu-btn,
  .mobile-close-btn {
    display: inline-flex;
  }

  .sidebar-footer {
    display: none;
  }

  .command-trigger {
    min-width: auto;
  }

  .command-trigger-text,
  .command-trigger .kbd,
  .hide-sm {
    display: none;
  }
}
</style>
