import { flushPromises, mount } from "@vue/test-utils";
import { reactive } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/i18n";
import ExistingRuntimePicker from "@/components/instance/ExistingRuntimePicker.vue";
import InstanceImportView from "@/views/InstanceImportView.vue";

const mocks = vi.hoisted(() => ({
  registerRuntime: vi.fn(), importInstance: vi.fn(), inspectInstance: vi.fn(),
  instanceConfiguration: vi.fn(), updateInstanceConfiguration: vi.fn(), updateInstanceRuntimeBindings: vi.fn(),
  followTask: vi.fn(), loadRuntimesBundle: vi.fn(), push: vi.fn(), resyncNow: vi.fn(),
}));
const connection = reactive({ scopeKey: "local", isLocalIpc: true, hasCapability: () => true, getClient: () => mocks, resyncNow: mocks.resyncNow });
const workspace = reactive({
  runtimes: [] as { id: string; provider: string; version: string; ownership: string; location: string; health: { healthy: boolean } }[],
  platformReport: { systemCandidates: [{ provider: "git", path: "D:\\Git\\cmd\\git.exe" }] },
  runtimeBindings: { bindings: [] as { provider: string; runtimeId: string }[] },
  followTask: mocks.followTask, loadRuntimesBundle: mocks.loadRuntimesBundle,
});
vi.mock("@/stores/connection", () => ({ useConnectionStore: () => connection }));
vi.mock("@/stores/workspace", () => ({ useWorkspaceStore: () => workspace }));
vi.mock("@/stores/toast", () => ({ useToastStore: () => ({ push: vi.fn() }) }));
vi.mock("vue-router", async (importOriginal) => ({ ...await importOriginal<typeof import("vue-router")>(), useRouter: () => ({ push: mocks.push }) }));

const runtime = (provider: string) => ({ id: `${provider}-id`, provider, version: "1.0.0", ownership: "system", location: `D:\\${provider}\\${provider}.exe`, health: { healthy: true } });
const global = { plugins: [i18n], stubs: {
  NativePathButton: true, TaskProgressCard: true,
  CapabilityGate: { template: "<div><slot /></div>" },
  ExecutionModePicker: { props: ["modelValue"], emits: ["update:modelValue"], template: '<button data-mode @click="$emit(\'update:modelValue\', \'normal\')">normal</button>' },
} };

beforeEach(() => {
  vi.resetAllMocks();
  i18n.global.locale.value = "zh-CN";
  connection.scopeKey = "local";
  workspace.runtimes = [];
  workspace.runtimeBindings.bindings = [];
  mocks.loadRuntimesBundle.mockResolvedValue(undefined);
});

describe("Existing runtime selection", () => {
  it("verifies a detected path, waits for success and selects the real registered runtime", async () => {
    mocks.registerRuntime.mockResolvedValue({ taskId: "register" });
    mocks.followTask.mockImplementation(async () => {
      workspace.runtimes = [runtime("git")];
      return { state: "succeeded", result: { runtimeId: "git-id" } };
    });
    const view = mount(ExistingRuntimePicker, { props: { provider: "git", modelValue: "" }, global });
    await view.findAll("button").find((b) => b.text() === "验证并使用此环境")!.trigger("click");
    await flushPromises();
    expect(mocks.registerRuntime).toHaveBeenCalledWith({ provider: "git", ownership: "system", executablePath: "D:\\Git\\cmd\\git.exe", confirmed: true }, expect.any(String));
    expect(mocks.followTask).toHaveBeenCalledWith("register");
    expect(view.emitted("update:modelValue")).toEqual([["git-id"]]);
    expect(view.text()).toContain("D:\\git\\git.exe");
    view.unmount();
  });

  it("keeps a failed verification unselected and displays the failure", async () => {
    mocks.registerRuntime.mockResolvedValue({ taskId: "failed" });
    mocks.followTask.mockResolvedValue({ state: "failed", error: new Error("Selected Git cannot run") });
    const view = mount(ExistingRuntimePicker, { props: { provider: "git", modelValue: "" }, global });
    await view.findAll("button").find((b) => b.text() === "验证并使用此环境")!.trigger("click");
    await flushPromises();
    expect(view.emitted("update:modelValue")).toBeUndefined();
    expect(view.text()).toContain("Selected Git cannot run");
    view.unmount();
  });

  it("does not select a local result after switching hosts", async () => {
    let finish!: (value: unknown) => void;
    mocks.registerRuntime.mockResolvedValue({ taskId: "register" });
    mocks.followTask.mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    const view = mount(ExistingRuntimePicker, { props: { provider: "git", modelValue: "" }, global });
    await view.findAll("button").find((b) => b.text() === "验证并使用此环境")!.trigger("click");
    await flushPromises();
    connection.scopeKey = "remote";
    finish({ state: "succeeded", result: { runtimeId: "git-id" } });
    await flushPromises();
    expect(view.emitted("update:modelValue")).toBeUndefined();
    expect(mocks.loadRuntimesBundle).not.toHaveBeenCalled();
    view.unmount();
  });
});

describe("Existing project import", () => {
  async function prepare() {
    workspace.runtimes = [runtime("git"), runtime("node")];
    mocks.importInstance.mockResolvedValue({ taskId: "import" });
    mocks.followTask.mockResolvedValue({ state: "succeeded", result: { instanceId: "existing-project" } });
    mocks.instanceConfiguration.mockResolvedValue({ revision: 0, database: { mode: "disabled" }, entrypoint: null, inheritEnvironment: false });
    const view = mount(InstanceImportView, { global });
    await flushPromises();
    await view.get("[data-mode]").trigger("click");
    await view.get("#imp-path").setValue("D:\\我的云崽");
    await view.get("#imp-name").setValue("已有云崽");
    return view;
  }

  it("imports using existing Git and binds Node with an explicit entrypoint, without installing anything", async () => {
    const view = await prepare();
    await view.get("#imp-entrypoint").setValue("main.js");
    await view.get("button.btn-primary").trigger("click");
    await flushPromises();
    expect(mocks.importInstance).toHaveBeenCalledWith(expect.objectContaining({ projectPath: "D:\\我的云崽", gitRuntimeId: "git-id", confirmed: true }), expect.any(String));
    expect(mocks.updateInstanceRuntimeBindings).toHaveBeenCalledWith("existing-project", { bindings: [{ provider: "git", runtimeId: "git-id" }, { provider: "node", runtimeId: "node-id" }] }, expect.any(String));
    expect(mocks.updateInstanceConfiguration).toHaveBeenCalledWith("existing-project", { confirmed: true, configuration: expect.objectContaining({ entrypoint: "main.js", inheritEnvironment: true, database: { mode: "disabled" } }) }, expect.any(String));
    expect(mocks.push).toHaveBeenCalledWith("/instances/existing-project");
    view.unmount();
  });

  it("retries failed launch configuration without importing the same project twice", async () => {
    mocks.updateInstanceConfiguration.mockRejectedValueOnce(new Error("save unavailable")).mockResolvedValueOnce({});
    const view = await prepare();
    await view.get("button.btn-primary").trigger("click");
    await flushPromises();
    expect(view.text()).toContain("项目已经导入，但启动设置保存失败");
    expect(mocks.push).not.toHaveBeenCalled();
    await view.get("button.btn-primary").trigger("click");
    await flushPromises();
    expect(mocks.importInstance).toHaveBeenCalledTimes(1);
    expect(mocks.updateInstanceConfiguration).toHaveBeenCalledTimes(2);
    expect(mocks.push).toHaveBeenCalledWith("/instances/existing-project");
    view.unmount();
  });
});
