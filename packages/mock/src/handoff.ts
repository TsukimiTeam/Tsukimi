import type { Transport } from "@tsukimi/sdk";
import type { Capabilities, Instance, InstanceProcess, Settings } from "@tsukimi/types";
import { createDevelopmentMock, type MockScenario } from "./index.js";

export const handoffScenarios = ["empty", "local", "viewer", "remote", "offline"] as const;
export type HandoffScenario = typeof handoffScenarios[number];
export const fixtureInstanceId = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
export const fixtureHostId = "dddddddddddddddddddddddddddddddd";

const settings: Settings = {
  schemaVersion: 1, revision: 1, locale: "zh-CN", theme: "system", onboardingComplete: false,
  installStrategy: "hybrid", runtimeMode: "managed", runtimeRoot: null, dataRoot: null, projectRoot: null,
};
const instance: Instance = {
  id: fixtureInstanceId, index: 1, name: "月见 · 开发场景（非真实实例）", framework: "trss",
  projectPath: "C:\\tsukimi-development-fixture\\project", overrides: {}, effectiveSettings: settings,
  desiredState: "stopped", observedState: "unknown", bridgeConnectivity: "unavailable", createdAt: 1,
};
const process: InstanceProcess = {
  state: "unknown", desiredState: "stopped", sessionId: null, generation: 0, process: null,
  databaseProcess: null, databasePort: null, runtimeIds: [], startedAt: null, endedAt: null,
  exitCode: null, reason: null, restartAt: null,
};
const emptyPage = { items: [], cursor: 0, hasMore: false };

const get = (path: string, reply: unknown): MockScenario => ({ method: "GET", path: `/api/v1/${path}`, reply });
const failure = (method: "GET" | "POST", path: string, status: number, code: string, message: string): MockScenario => ({
  method, path: `/api/v1/${path}`,
  error: { status, body: { code, message, detail: null, retryable: false, suggestedActions: [], requestId: "development-fixture" } },
});

export function createHandoffMock(mode: "development" | "test", scenario: HandoffScenario): Transport {
  if (!handoffScenarios.includes(scenario)) throw new Error("Unknown handoff development scenario");
  let routes: MockScenario[];
  if (scenario === "remote") {
    const snapshot = { hostId: fixtureHostId, items: [], cursor: 0 };
    const page = { hostId: fixtureHostId, ...emptyPage };
    routes = [get("remote/host", { hostId: fixtureHostId, protocolVersion: 1, version: "0.1.0",
      role: "viewer", capabilities: [{ id: "remote.instances", status: "available" }, { id: "remote.events", status: "available" },
        { id: "remote.files", status: "unsupported", reason: "remote_scope_required" }] }),
    get("remote/snapshot", snapshot), get("remote/instances", snapshot), get("remote/events", page),
    get("remote/events?after=0&limit=50", page), get("remote/events?after=0&limit=100", page)];
  } else if (scenario === "offline") {
    routes = [failure("GET", "health", 503, "storage_unavailable", "Synthetic development error; no owner was contacted.")];
  } else {
    const viewer = scenario === "viewer";
    const instances = scenario === "empty" ? [] : [viewer ? { ...instance, effectiveSettings: null } : instance];
    const capabilities: Capabilities = { items: [{ id: "instances.read", status: "available" },
      { id: "events.read", status: "available" }, { id: "events.snapshot", status: "available" },
      { id: "settings", status: viewer ? "unsupported" : "available", ...(viewer ? { reason: "permission_denied" } : {}) },
      { id: "instance.frameworkStart", status: "unsupported", reason: "fixed_framework_launch_requires_verified_single_owner_profile" },
      { id: "backups.migration", status: "unsupported", reason: "requires_windows_x64_local_ipc" }] };
    // An explicit empty metadata set models an older/unavailable planner, never a runnable installation.
    capabilities.frameworkRequirements = [];
    routes = [get("health", { status: "ok", protocolVersion: 1, version: "0.1.0" }), get("capabilities", capabilities),
      get("snapshot", { cursor: 0, settings: viewer ? null : settings, instances, tasks: [] }),
      get("instances", { items: instances, cursor: instances.length, hasMore: false }),
      get("events", emptyPage), get("events?after=0&limit=50", emptyPage), get("events?after=0&limit=100", emptyPage), get("tasks", emptyPage),
      viewer ? failure("GET", "settings", 403, "forbidden", "Synthetic viewer denial.") : get("settings", settings),
    ];
    if (instances[0]) routes.push(get(`instances/${instance.id}`, instances[0]), viewer
      ? failure("GET", `instances/${instance.id}/process`, 403, "LOCAL_AUTHORIZATION_REQUIRED", "Synthetic IPC-only denial.")
      : get(`instances/${instance.id}/process`, process));
    if (scenario === "local") {
      const protection = { automatic: true, registryConfigured: false, ...emptyPage };
      capabilities.items.push({ id: "plugins.protection", status: "available" });
      const isolation = { policyVersion: 1, platform: "windows", architecture: "x86_64", backend: "windows-appcontainer-wfp", state: "blocked", available: false, requirements: ["appcontainer_lpac_executor", "wfp_policy_helper", "native_file_and_network_verification"], reason: "ISOLATION_BACKEND_NOT_IMPLEMENTED", systemChanges: [], networkDefaults: { internet: true, lan: [], host: [], inbound: [] } };
      capabilities.items.push({ id: "instance.isolationPolicy", status: "available" }, { id: "instance.secureExecution", status: "unsupported", reason: "isolation_backend_not_implemented" });
      routes.push(get("isolation/capabilities", isolation), get(`instances/${instance.id}/isolation`, { revision: 0, policy: { mode: "normal", network: isolation.networkDefaults, directories: [] }, status: "normal", capabilities: isolation }));
      routes.push(get("plugins/market/protection", protection), get("plugins/market/protection?after=0&limit=10", protection));
    }
    if (viewer) routes.push(failure("GET", "plugins/market/protection", 403, "LOCAL_AUTHORIZATION_REQUIRED", "Local IPC is required."));
    if (scenario === "local") routes.push(failure("POST", `instances/${instance.id}/start`, 503,
      "TASK_EXECUTOR_UNAVAILABLE", "Development fixtures do not execute processes."));
    routes.push(failure("GET", "migrations/target", viewer ? 403 : 503,
      "LOCAL_AUTHORIZATION_REQUIRED", "An offline transfer requires a real native owner."));
  }
  return createDevelopmentMock(mode, routes, { hostPlatform: "windows" });
}
