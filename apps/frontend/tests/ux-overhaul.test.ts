import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { InstanceBridge, RuntimeManifest, Task } from "@tsukimi/types";
import { i18n } from "@/i18n";
import UiSelect from "@/components/ui/UiSelect.vue";
import UiTooltip from "@/components/ui/UiTooltip.vue";
import UiSplitButton from "@/components/ui/UiSplitButton.vue";
import SourcePlatformIcon from "@/components/ui/SourcePlatformIcon.vue";
import InstanceAdaptersView from "@/views/instance/InstanceAdaptersView.vue";
import InstanceConfigView from "@/views/instance/InstanceConfigView.vue";
import {
  formatErrorSummary,
  formatEventTitle,
  formatTaskKind,
  parseTaskStage,
  resolveTaskContext,
} from "@/utils/presentation";

const routeState = vi.hoisted(() => ({ params: { id: "inst-1" }, query: {} as Record<string, string> }));
const routerPush = vi.hoisted(() => vi.fn());
const api = vi.hoisted(() => ({
  instanceBridge: vi.fn(),
  instanceBridgeHistory: vi.fn(),
  configureBridge: vi.fn(),
  restartInstance: vi.fn(),
  startInstance: vi.fn(),
  stopInstance: vi.fn(),
  instanceConfigProfile: vi.fn(),
  frameworkConfigProfile: vi.fn(),
  guobaGrants: vi.fn(),
  instancePlugins: vi.fn(),
  readConfigDocument: vi.fn(),
  writeConfigDocument: vi.fn(),
  configDocumentHistory: vi.fn(),
}));

vi.mock("vue-router", () => ({
  useRoute: () => routeState,
  useRouter: () => ({ push: routerPush }),
}));

vi.mock("@/stores/connection", () => ({
  useConnectionStore: () => ({
    isLocalIpc: true,
    isRemote: false,
    syncState: "live",
    hasCapability: () => true,
    getCapability: (id: string) => ({ id, status: "available" }),
    getClient: () => api,
  }),
}));

vi.mock("@/stores/workspace", () => ({
  useWorkspaceStore: () => ({
    instanceRevisions: {} as Record<string, number>,
    unifiedInstances: [
      {
        id: "inst-1",
        name: "MiaoBot",
        framework: "miao-yunzai",
        observedState: "running",
        desiredState: "running",
      },
    ],
    followTask: vi.fn(async () => ({ state: "succeeded" })),
    refreshSingleInstance: vi.fn(),
  }),
}));

const sampleCatalog: RuntimeManifest[] = [
  {
    id: "node-24.14.1-win-x64",
    provider: "node",
    version: "24.14.1",
    target: "windows-x86_64",
    archiveKind: "zip",
    entryRelativePath: "node.exe",
    downloadSizeBytes: 30_000_000,
    unpackedSizeBytes: 80_000_000,
    sha256: "a".repeat(64),
    sources: [],
    recommended: true,
  } as unknown as RuntimeManifest,
];

describe("Presentation helpers (localized task/event/stage labels)", () => {
  it("formats dotted task kinds and event titles without raw keys", () => {
    const t = i18n.global.t as (key: string, params?: Record<string, unknown>) => string;
    const te = i18n.global.te as (key: string) => boolean;
    expect(formatTaskKind("instance.start", t, te)).not.toContain("instance.start");
    expect(formatTaskKind("runtime.install", t, te)).not.toContain("runtime.install");
    expect(formatTaskKind("instance.marketPluginApply", t, te)).not.toContain("marketPluginApply");
    expect(formatTaskKind("instance.dependencyApply", t, te)).not.toContain("dependencyApply");
    expect(formatEventTitle("task.succeeded", t, te)).not.toBe("task.succeeded");
    expect(formatEventTitle("instance.bridgeConnected", t, te)).not.toBe("instance.bridgeConnected");
  });

  it("parses structured runtime install stages and resolves owning instance + item", () => {
    const t = i18n.global.t as (key: string, params?: Record<string, unknown>) => string;
    const te = i18n.global.te as (key: string) => boolean;
    const parsed = parseTaskStage("runtime:2/4:node-24.14.1-win-x64:downloading", sampleCatalog, t, te);
    expect(parsed).not.toBeNull();
    expect(parsed?.itemLabel).toContain("Node.js 24.14.1");
    expect(parsed?.stepText).toBe("2/4");

    const task: Task = {
      id: "task-1",
      index: 1,
      kind: "runtime.install",
      resource: "runtime",
      state: "running",
      progress: {
        stage: "runtime:1/2:node-24.14.1-win-x64:extracting",
        completed: 50,
        total: 100,
        unit: "bytes",
      },
      attempt: 1,
      retryOf: null,
      createdAt: 1,
      updatedAt: 2,
      result: null,
      error: null,
    };
    const ctx = resolveTaskContext(task, [], sampleCatalog, undefined, t, te);
    expect(ctx.targetLabel).toContain("Node.js 24.14.1");

    const instTask: Task = {
      ...task,
      kind: "instance.start",
      resource: "instance:inst-1",
      progress: { stage: "starting", completed: 0, total: 1, unit: "items" },
    };
    const instCtx = resolveTaskContext(
      instTask,
      [{ id: "inst-1", name: "MiaoBot" } as never],
      sampleCatalog,
      undefined,
      t,
      te,
    );
    expect(instCtx.instanceId).toBe("inst-1");
    expect(instCtx.instanceName).toBe("MiaoBot");
    expect(instCtx.resourceLabel).toBe("MiaoBot");
    expect(formatErrorSummary(null, "Raw connection error", t, te)).toBe("Raw connection error");
  });
});

describe("Modern UI primitives", () => {
  it("UiSelect opens listbox and emits selected value while skipping disabled options", async () => {
    const view = mount(UiSelect, {
      props: {
        modelValue: "a",
        options: [
          { value: "a", label: "Alpha" },
          { value: "b", label: "Beta" },
          { value: "c", label: "Gamma", disabled: true, disabledReason: "Locked" },
        ],
      },
      global: { stubs: { teleport: true } },
    });
    await view.get("button.ui-select-trigger").trigger("click");
    const opts = view.findAll('button[role="option"]');
    expect(opts).toHaveLength(3);
    await opts[2]!.trigger("click");
    expect(view.emitted("update:modelValue")).toBeUndefined();
    await opts[1]!.trigger("click");
    expect(view.emitted("update:modelValue")?.[0]).toEqual(["b"]);
    view.unmount();
  });

  it("UiTooltip shows explanation on hover even around a disabled button", async () => {
    vi.useFakeTimers();
    const view = mount(UiTooltip, {
      props: { text: "Stop the instance first", delay: 0 },
      slots: { default: '<button type="button" disabled>Uninstall</button>' },
      global: { stubs: { teleport: true } },
    });
    await view.get(".ui-tooltip-trigger").trigger("mouseenter");
    vi.runAllTimers();
    await flushPromises();
    expect(view.get('[role="tooltip"]').text()).toBe("Stop the instance first");
    vi.useRealTimers();
    view.unmount();
  });

  it("UiSplitButton fires primary click and secondary dropdown action", async () => {
    const view = mount(UiSplitButton, {
      props: {
        label: "直接修改（热更新）",
        actions: [
          { id: "stopAndWrite", label: "停机修改" },
          { id: "writeAndRestart", label: "修改后重启" },
        ],
      },
      global: { stubs: { teleport: true } },
    });
    await view.get(".ui-split-btn-main").trigger("click");
    expect(view.emitted("click")).toHaveLength(1);
    await view.get(".ui-split-btn-toggle").trigger("click");
    const items = view.findAll('button[role="menuitem"]');
    expect(items).toHaveLength(2);
    await items[1]!.trigger("click");
    expect(view.emitted("action")?.[0]).toEqual(["writeAndRestart"]);
    view.unmount();
  });

  it("SourcePlatformIcon renders inline CSP-safe SVG for GitHub, Gitee, and GitCode", () => {
    for (const url of [
      "https://github.com/TsukimiTeam/Tsukimi-Plugin-Registry",
      "https://gitee.com/example/plugin",
      "https://gitcode.com/example/plugin",
    ]) {
      const view = mount(SourcePlatformIcon, { props: { url } });
      expect(view.find("svg").exists()).toBe(true);
      expect(view.find("img").exists()).toBe(false);
      view.unmount();
    }
  });
});

describe("Bridge UX & Config Hot-Reload views", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    setActivePinia(createPinia());
  });

  it("hides primary Install button when Bridge is already installed at bundled version and shows Reconnect when disconnected", async () => {
    const installedDisconnectedBridge: InstanceBridge = {
      bundledVersion: "1.2.0",
      configuration: {
        enabled: true,
        version: "1.2.0",
        artifactSha256: "f".repeat(64),
        previousVersion: null,
        advancedMonitoring: false,
      },
      runtime: {
        state: "disconnected",
        fresh: false,
        sessionId: null,
        capabilities: [],
        lastHeartbeatAt: null,
      },
      activeSession: null,
    } as unknown as InstanceBridge;

    api.instanceBridge.mockResolvedValue(installedDisconnectedBridge);
    api.instanceBridgeHistory.mockResolvedValue({ items: [], cursor: 0, hasMore: false });

    const view = mount(InstanceAdaptersView, {
      global: { plugins: [i18n], stubs: { teleport: true } },
    });
    await flushPromises();

    // Primary "Install Bridge" button must NOT appear when already installed at bundled version
    expect(view.text()).not.toContain(i18n.global.t("adapters.actionInstall"));
    // Installed version badge and disconnected reconnect banner MUST appear
    expect(view.text()).toContain("1.2.0");
    expect(view.text()).toContain(i18n.global.t("adapters.reconnectHint"));
    expect(view.text()).toContain(i18n.global.t("adapters.restartToReconnect"));
    view.unmount();
  });

  it("shows hot-reload banner and split button options in InstanceConfigView offline editor", async () => {
    api.frameworkConfigProfile.mockResolvedValue({ fields: [] });
    api.instanceBridge.mockResolvedValue(null);
    api.guobaGrants.mockResolvedValue({ items: [] });
    api.instancePlugins.mockResolvedValue({ items: [] });
    api.readConfigDocument.mockResolvedValue({
      path: "config/config/bot.yaml",
      content: "log_level: info\n",
      sha256: "a".repeat(64),
      format: {
        encoding: "utf-8",
        utf8Bom: false,
        lineEndings: "lf",
      },
    });
    api.configDocumentHistory.mockResolvedValue({ items: [] });

    const view = mount(InstanceConfigView, {
      global: { plugins: [i18n], stubs: { teleport: true } },
    });
    await flushPromises();

    // Switch to Offline / Hot-Reload tab and load config document
    const tabs = view.findAll('button[role="tab"]');
    await tabs[2]!.trigger("click");
    await flushPromises();

    const readBtn = view
      .findAll("button")
      .find((b) => b.text().includes(i18n.global.t("config.offlineReadBtn")));
    await readBtn!.trigger("click");
    await flushPromises();

    expect(view.text()).toContain(i18n.global.t("config.hotReloadBanner"));
    const splitBtn = view.findComponent(UiSplitButton);
    expect(splitBtn.exists()).toBe(true);
    expect(splitBtn.props("label")).toBe(i18n.global.t("config.offlineWriteBtn"));
    const actions = splitBtn.props("actions") as Array<{ id: string }>;
    expect(actions.map((a) => a.id)).toEqual(["hot", "stop", "restart"]);
    view.unmount();
  });
});
