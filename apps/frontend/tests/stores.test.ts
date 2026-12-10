import { describe, expect, it, beforeEach } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { ApiError, type ApiRequest, type Transport } from "@tsukimi/sdk";
import type { Capabilities, Instance, RemoteHost, RemoteSnapshot, Settings, Snapshot } from "@tsukimi/types";
import { useConnectionStore } from "@/stores/connection";
import { useWorkspaceStore } from "@/stores/workspace";
import { useThemeStore } from "@/stores/theme";
import { createPrimaryTransport } from "@/transport/factory";

const FIXTURE_INSTANCE_ID = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const FIXTURE_HOST_ID = "dddddddddddddddddddddddddddddddd";

const baseSettings: Settings = {
  schemaVersion: 1,
  revision: 1,
  locale: "zh-CN",
  theme: "system",
  onboardingComplete: false,
  installStrategy: "hybrid",
  runtimeMode: "managed",
  runtimeRoot: null,
  projectRoot: null,
  dataRoot: null,
};

const baseInstance: Instance = {
  id: FIXTURE_INSTANCE_ID,
  index: 1,
  name: "Test Instance",
  framework: "trss",
  projectPath: "C:\\tsukimi-test\\project",
  overrides: {},
  effectiveSettings: baseSettings,
  desiredState: "stopped",
  observedState: "unknown",
  bridgeConnectivity: "unavailable",
  createdAt: 1,
};

function createStubTransport(routes: Record<string, () => unknown>): Transport {
  return {
    async request<Result>(req: ApiRequest): Promise<Result> {
      const handler = routes[`${req.method} ${req.path}`];
      if (!handler) {
        throw new Error(`No test route for ${req.method} ${req.path}`);
      }
      return handler() as Result;
    },
  };
}

async function waitForCondition(predicate: () => boolean, timeoutMs = 2000): Promise<void> {
  const start = Date.now();
  while (!predicate()) {
    if (Date.now() - start > timeoutMs) {
      throw new Error("Timed out waiting for store condition");
    }
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
}

describe("Connection & Workspace stores host partitioning and role isolation", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("discards late bootstrap capabilities from a previous connection", async () => {
    const conn = useConnectionStore();
    let finish!: (value: Capabilities) => void;
    const delayed = new Promise<Capabilities>(resolve => { finish = resolve; });
    const old = conn.initialize({ transport: createStubTransport({
      "GET /api/v1/health": () => ({ status: "ok", protocolVersion: 1, version: "0.1.0" }),
      "GET /api/v1/capabilities": () => delayed,
    }), role: "local" });
    await Promise.resolve();
    await conn.initialize({ transport: createStubTransport({
      "GET /api/v1/health": () => ({ status: "ok", protocolVersion: 1, version: "0.2.0" }),
      "GET /api/v1/capabilities": () => ({ items: [{ id: "new-host", status: "available" }] }),
    }), role: "viewer" });
    finish({ items: [{ id: "private-old-host", status: "available" }] });
    await old;
    expect(conn.version).toBe("0.2.0");
    expect(conn.capabilities.map(item => item.id)).toEqual(["new-host"]);
    expect(conn.role).toBe("viewer");
    conn.stopSync();
  });

  it("loads local snapshot with settings, instance, and capabilities", async () => {
    const conn = useConnectionStore();
    const ws = useWorkspaceStore();
    ws.wireToConnection();

    const caps: Capabilities = {
      items: [
        { id: "instances.read", status: "available" },
        { id: "events.read", status: "available" },
        { id: "events.snapshot", status: "available" },
        { id: "settings", status: "available" },
        { id: "instance.frameworkStart", status: "unsupported", reason: "fixed_framework_launch_requires_verified_single_owner_profile" },
      ],
    };
    const snap: Snapshot = { cursor: 0, settings: baseSettings, instances: [baseInstance], tasks: [] };

    const transport = createStubTransport({
      "GET /api/v1/health": () => ({ status: "ok", protocolVersion: 1, version: "0.1.0" }),
      "GET /api/v1/capabilities": () => caps,
      "GET /api/v1/snapshot": () => snap,
      "GET /api/v1/events?after=0&limit=100": () => ({ items: [], cursor: 0, hasMore: false }),
    });

    await conn.initialize({ transport, role: "local" });
    await waitForCondition(() => ws.snapshotLoaded);

    expect(conn.syncState).toBe("live");
    expect(conn.hasCapability("instances.read")).toBe(true);
    expect(conn.hasCapability("instance.frameworkStart")).toBe(false);
    expect(ws.instances.length).toBe(1);
    expect(ws.instances[0]?.id).toBe(FIXTURE_INSTANCE_ID);
    expect(ws.settings?.onboardingComplete).toBe(false);
    conn.stopSync();
  });

  it("enforces viewer isolation (settings=null, settings capability unsupported)", async () => {
    const conn = useConnectionStore();
    const ws = useWorkspaceStore();
    ws.wireToConnection();

    const caps: Capabilities = {
      items: [
        { id: "instances.read", status: "available" },
        { id: "events.read", status: "available" },
        { id: "events.snapshot", status: "available" },
        { id: "settings", status: "unsupported", reason: "permission_denied" },
      ],
    };
    const snap: Snapshot = {
      cursor: 0,
      settings: null,
      instances: [{ ...baseInstance, effectiveSettings: null }],
      tasks: [],
    };

    const transport = createStubTransport({
      "GET /api/v1/health": () => ({ status: "ok", protocolVersion: 1, version: "0.1.0" }),
      "GET /api/v1/capabilities": () => caps,
      "GET /api/v1/snapshot": () => snap,
      "GET /api/v1/events?after=0&limit=100": () => ({ items: [], cursor: 0, hasMore: false }),
    });

    await conn.initialize({ transport, role: "viewer" });
    await waitForCondition(() => ws.snapshotLoaded);

    expect(conn.role).toBe("viewer");
    expect(conn.hasCapability("settings")).toBe(false);
    expect(ws.settings).toBeNull();
    conn.stopSync();
  });

  it("loads remote projection with exact hostId and clears prior state on host switch", async () => {
    const conn = useConnectionStore();
    const ws = useWorkspaceStore();
    ws.wireToConnection();

    const localTransport = createStubTransport({
      "GET /api/v1/health": () => ({ status: "ok", protocolVersion: 1, version: "0.1.0" }),
      "GET /api/v1/capabilities": () => ({
        items: [
          { id: "events.snapshot", status: "available" },
          { id: "events.read", status: "available" },
        ],
      }),
      "GET /api/v1/snapshot": () => ({ cursor: 0, settings: baseSettings, instances: [baseInstance], tasks: [] }),
    });

    await conn.initialize({ transport: localTransport, role: "local" });
    await waitForCondition(() => ws.snapshotLoaded);
    expect(ws.instances.length).toBe(1);

    const remoteHost: RemoteHost = {
      hostId: FIXTURE_HOST_ID,
      protocolVersion: 1,
      version: "0.1.0",
      role: "viewer",
      capabilities: [
        { id: "remote.instances", status: "available" },
        { id: "remote.events", status: "available" },
        { id: "remote.files", status: "unsupported", reason: "remote_scope_required" },
      ],
    };
    const remoteSnap: RemoteSnapshot = { hostId: FIXTURE_HOST_ID, items: [], cursor: 0 };

    const remoteTransport = createStubTransport({
      "GET /api/v1/remote/host": () => remoteHost,
      "GET /api/v1/remote/snapshot": () => remoteSnap,
    });

    await conn.initialize({ transport: remoteTransport, remote: true, role: "viewer" });
    await waitForCondition(() => ws.snapshotLoaded);

    expect(conn.isRemote).toBe(true);
    expect(conn.activeHostId).toBe(FIXTURE_HOST_ID);
    expect(ws.instances.length).toBe(0);
    expect(ws.settings).toBeNull();
    expect(conn.hasCapability("remote.instances")).toBe(true);
    expect(conn.hasCapability("remote.files")).toBe(false);
    conn.stopSync();
  });

  it("reports honest offline state without fabricating fallback data", async () => {
    const conn = useConnectionStore();
    const ws = useWorkspaceStore();
    ws.wireToConnection();

    const offlineTransport = createStubTransport({
      "GET /api/v1/health": () => {
        throw new ApiError(503, {
          code: "storage_unavailable",
          message: "Backend offline",
          detail: null,
          retryable: true,
          suggestedActions: ["reconnect"],
          requestId: "req-off",
        });
      },
      "GET /api/v1/capabilities": () => ({ items: [] }),
    });

    await conn.initialize({ transport: offlineTransport, role: "local" });
    expect(conn.syncState).toBe("offline");
    expect(conn.lastError).not.toBeNull();
    expect(ws.instances.length).toBe(0);
    conn.stopSync();
  });

  it("manages theme and accent preferences cleanly", () => {
    const theme = useThemeStore();
    theme.setPreference("dark");
    theme.setAccent("jade");
    expect(theme.resolvedTheme).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(document.documentElement.dataset.accent).toBe("jade");

    theme.setPreference("light");
    expect(theme.resolvedTheme).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("binds globalThis.fetch safely for browser HttpTransport (prevents Chromium Illegal invocation)", async () => {
    const originalFetch = globalThis.fetch;
    let invokedWithWrongThis = false;
    globalThis.fetch = function (this: unknown) {
      if (this !== globalThis && this !== undefined) {
        invokedWithWrongThis = true;
        throw new TypeError("Failed to execute 'fetch' on 'Window': Illegal invocation");
      }
      return Promise.resolve(
        new Response(JSON.stringify({ status: "ok", protocolVersion: 1, version: "0.1.0" }), {
          status: 200,
          headers: { "content-type": "application/json" },
        }),
      );
    } as typeof globalThis.fetch;

    try {
      const bundle = createPrimaryTransport({});
      const health = await bundle.client.health();
      expect(invokedWithWrongThis).toBe(false);
      expect(health.status).toBe("ok");
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});
