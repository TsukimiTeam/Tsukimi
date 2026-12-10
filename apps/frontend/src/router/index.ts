import { createRouter, createWebHashHistory, createWebHistory, type RouteRecordRaw } from "vue-router";
import { isTauriDesktop } from "@/transport/tauri";
import InstanceLayout from "@/components/layout/InstanceLayout.vue";

const routes: RouteRecordRaw[] = [
  {
    path: "/login",
    name: "login",
    component: () => import("@/views/LoginView.vue"),
    meta: { layout: "bare", public: true },
  },
  {
    path: "/welcome",
    name: "welcome",
    component: () => import("@/views/WelcomeWizardView.vue"),
    meta: { layout: "bare" },
  },
  {
    path: "/",
    name: "home",
    component: () => import("@/views/HomeView.vue"),
  },
  {
    path: "/instances",
    name: "instances",
    component: () => import("@/views/InstancesView.vue"),
  },
  {
    path: "/instances/new",
    name: "instance-new",
    component: () => import("@/views/InstanceCreateView.vue"),
  },
  {
    path: "/instances/import",
    name: "instance-import",
    component: () => import("@/views/InstanceImportView.vue"),
  },
  {
    path: "/instances/:id",
    component: InstanceLayout,
    children: [
      {
        path: "",
        name: "instance-overview",
        component: () => import("@/views/instance/InstanceOverviewView.vue"),
      },
      {
        path: "terminal",
        name: "instance-terminal",
        component: () => import("@/views/instance/InstanceTerminalView.vue"),
      },
      {
        path: "accounts",
        name: "instance-accounts",
        component: () => import("@/views/instance/InstanceAccountsView.vue"),
      },
      {
        path: "adapters",
        name: "instance-adapters",
        component: () => import("@/views/instance/InstanceAdaptersView.vue"),
      },
      {
        path: "plugins",
        name: "instance-plugins",
        component: () => import("@/views/instance/InstancePluginsView.vue"),
      },
      {
        path: "dependencies",
        name: "instance-dependencies",
        component: () => import("@/views/instance/InstanceDependenciesView.vue"),
      },
      {
        path: "config",
        name: "instance-config",
        component: () => import("@/views/instance/InstanceConfigView.vue"),
      },
      {
        path: "database",
        name: "instance-database",
        component: () => import("@/views/instance/InstanceDatabaseView.vue"),
      },
      {
        path: "files",
        name: "instance-files",
        component: () => import("@/views/instance/InstanceFilesView.vue"),
      },
      {
        path: "versions",
        name: "instance-versions",
        component: () => import("@/views/instance/InstanceVersionsView.vue"),
      },
      {
        path: "history",
        name: "instance-history",
        component: () => import("@/views/instance/InstanceHistoryView.vue"),
      },
      {
        path: "backups",
        name: "instance-backups",
        component: () => import("@/views/BackupsView.vue"),
      },
      {
        path: "schedules",
        name: "instance-schedules",
        component: () => import("@/views/SchedulesView.vue"),
      },
      {
        path: "diagnostics",
        name: "instance-diagnostics",
        component: () => import("@/views/DiagnosticsView.vue"),
      },
      {
        path: "settings",
        name: "instance-settings",
        component: () => import("@/views/instance/InstanceSettingsView.vue"),
      },
    ],
  },
  { path: "/tools", name: "tools", component: () => import("@/views/ToolsView.vue") },
  {
    path: "/environment",
    name: "environment",
    component: () => import("@/views/EnvironmentView.vue"),
  },
  {
    path: "/downloads",
    name: "downloads",
    component: () => import("@/views/TasksView.vue"),
  },
  {
    path: "/market",
    name: "market",
    component: () => import("@/views/PluginMarketView.vue"),
  },
  {
    path: "/backups",
    name: "backups",
    component: () => import("@/views/BackupsView.vue"),
  },
  {
    path: "/schedules",
    name: "schedules",
    component: () => import("@/views/SchedulesView.vue"),
  },
  {
    path: "/diagnostics",
    name: "diagnostics",
    component: () => import("@/views/DiagnosticsView.vue"),
  },
  {
    path: "/hosts",
    name: "hosts",
    component: () => import("@/views/RemoteHostsView.vue"),
  },
  {
    path: "/hosts/:hostId",
    name: "host-detail",
    component: () => import("@/views/RemoteHostsView.vue"),
  },
  {
    path: "/users",
    name: "users",
    component: () => import("@/views/UsersAuditView.vue"),
  },
  {
    path: "/audit",
    redirect: "/users",
  },
  {
    path: "/updates",
    name: "updates",
    component: () => import("@/views/UpdatesView.vue"),
  },
  {
    path: "/settings",
    name: "settings",
    component: () => import("@/views/SettingsView.vue"),
  },
  {
    path: "/about",
    name: "about",
    component: () => import("@/views/AboutView.vue"),
  },
  {
    path: "/:pathMatch(.*)*",
    redirect: "/",
  },
];

export function createAppRouter() {
  return createRouter({
    // Hash history works reliably inside Tauri custom protocol AND embedded static servers without SPA rewrite rules
    history: isTauriDesktop() ? createWebHashHistory() : createWebHistory(),
    routes,
    scrollBehavior() {
      return { top: 0 };
    },
  });
}
