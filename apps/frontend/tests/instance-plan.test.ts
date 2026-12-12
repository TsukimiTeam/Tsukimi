import { flushPromises, mount } from "@vue/test-utils";
import { reactive } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { suggestedFolder, validInstallPath } from "@/utils/installation-path";
import { i18n } from "@/i18n";
import InstanceCreateView from "@/views/InstanceCreateView.vue";

const client = vi.hoisted(() => ({ planInstance: vi.fn(), installInstance: vi.fn(), planRuntimes: vi.fn(), installRuntimes: vi.fn(), followTask: vi.fn(), loadRuntimesBundle: vi.fn(), push: vi.fn() }));
const connection = reactive({
  scopeKey: "local", hasCapability: () => true, getClient: () => client, resyncNow: vi.fn(),
  frameworkRequirements: ["trss", "miao"].map(framework => ({ framework, nodeVersion: "24.99.0", pnpmVersion: "11.99.0", nativeAddonRequired: framework === "miao" })),
});
const workspace = reactive({
  runtimes: ["git", "node", "pnpm", "redis_windows", "browser"].map(provider => ({ id: provider, provider, ownership: "managed", health: { healthy: true }, version: provider === "node" ? "24.99.0" : provider === "pnpm" ? "11.99.0" : "1.0.0" })),
  settings: { projectRoot: "D:\\机器人" },
  runtimeCatalog: [{ id: "node-package", provider: "node", version: "24.99.0" }],
  followTask: client.followTask, loadRuntimesBundle: client.loadRuntimesBundle,
});
vi.mock("@/stores/connection", () => ({ useConnectionStore: () => connection }));
vi.mock("@/stores/workspace", () => ({ useWorkspaceStore: () => workspace }));
vi.mock("@/stores/toast", () => ({ useToastStore: () => ({ push: vi.fn() }) }));
vi.mock("vue-router", async (original) => ({ ...await original<typeof import("vue-router")>(), useRouter: () => ({ push: client.push }) }));

const global = { plugins: [i18n], stubs: {
  NativePathButton: { emits: ["selected"], template: '<button data-pick @click="$emit(\'selected\', \'E:/上级目录\')">pick</button>' }, TaskProgressCard: true,
  ExecutionModePicker: { emits: ["update:modelValue"], template: '<button data-mode @click="$emit(\'update:modelValue\', \'normal\')">normal</button>' },
} };
const completed = () => ({ state: "succeeded", result: { planId: "reviewed-plan", expiresAt: Date.now() + 60000,
  review: { details: { target: "D:\\新实例", dependenciesSupported: true, framework: { name: "TRSS-Yunzai", commit: "a".repeat(40) } }, managedLaunch: {} } } });
beforeEach(() => {
  vi.resetAllMocks(); connection.scopeKey = "local"; i18n.global.locale.value = "zh-CN";
  workspace.runtimes.find(rt => rt.provider === "node")!.health.healthy = true;
  client.planInstance.mockResolvedValue({ taskId: "plan" });
  client.followTask.mockResolvedValue(completed());
});
async function prepare() {
  const view = mount(InstanceCreateView, { global });
  await flushPromises();
  await view.get("[data-mode]").trigger("click");
  await view.get("#create-name").setValue("新实例");
  await view.get("#create-path").setValue("D:\\新实例");
  return view;
}
describe("Installation plan ownership", () => {
  it("suggests a new child of a chosen parent, preserving a manual path and explicit consent", async () => {
    const view = mount(InstanceCreateView, { global });
    await flushPromises();
    const path = view.get<HTMLTextAreaElement>("#create-path");
    await view.get("#create-name").setValue("测试机器人");
    expect(path.element.value).toBe("D:\\机器人\\测试机器人");
    await view.get("[data-pick]").trigger("click");
    expect(path.element.value).toBe("E:\\上级目录\\测试机器人");
    expect(view.get("#create-continue").attributes("disabled")).toBeDefined();
    await path.setValue("D:\\手动指定");
    await view.get("#create-name").setValue("改名");
    expect(path.element.value).toBe("D:\\手动指定");
    await view.get(".reset-path").trigger("click");
    expect(path.element.value).toBe("E:\\上级目录\\改名");
    expect(suggestedFolder("..", "trss")).toBe("TRSS-Yunzai");
    expect(suggestedFolder("CON", "miao")).toBe("Miao-Yunzai");
    expect(validInstallPath("D:\\机器人\\..\\other")).toBe(false);
    expect(validInstallPath("relative")).toBe(false);
    view.unmount();
  });

  it("reviews only missing components and discards an old download review on framework change", async () => {
    workspace.runtimes.find(rt => rt.provider === "node")!.health.healthy = false;
    client.planRuntimes.mockResolvedValue({ manifestIds: ["node-package"], runtimeRoot: "D:\\tools", warnings: [], downloadBytes: 1024, requiredBytes: 2048 });
    const view = await prepare();
    await view.get(".create-side button.btn-primary").trigger("click");
    await flushPromises();
    expect(client.planRuntimes).toHaveBeenCalledWith({ manifestIds: ["node-package"] }, expect.any(String));
    expect(view.get(".download-review").text()).toContain("Node.js 24.99.0");
    expect(client.installRuntimes).not.toHaveBeenCalled();
    await view.get("#create-fw").trigger("click");
    const miaoOption = Array.from(document.body.querySelectorAll('[role="option"]')).find((el) =>
      el.textContent?.includes("Miao-Yunzai"),
    ) as HTMLElement | undefined;
    expect(miaoOption).toBeTruthy();
    miaoOption!.click();
    await flushPromises();
    expect(view.find(".download-review").exists()).toBe(false);
    view.unmount();
  });

  it("includes Miao SQLite and explicit Bridge, then returns from review without installing", async () => {
    const view = await prepare();
    await view.get("#create-fw").trigger("click");
    const miaoOption = Array.from(document.body.querySelectorAll('[role="option"]')).find((el) =>
      el.textContent?.includes("Miao-Yunzai"),
    ) as HTMLElement | undefined;
    miaoOption!.click();
    await flushPromises();
    await view.get("#create-bridge").setValue(true);
    await view.get("#create-continue").trigger("click");
    await flushPromises();
    expect(client.planInstance).toHaveBeenCalledWith(expect.objectContaining({ framework: "miao", prepareNativeAddons: true, installBridge: true }), expect.any(String));
    await view.get(".review .btn").trigger("click");
    expect(view.find(".review").exists()).toBe(false);
    expect(view.get<HTMLInputElement>("#create-bridge").element.checked).toBe(true);
    expect(client.installInstance).not.toHaveBeenCalled();
    view.unmount();
  });

  it("uses owner requirements and invalidates a reviewed plan after any input changes", async () => {
    const view = await prepare();
    expect(view.get("#create-node").text()).toContain("24.99.0");
    await view.get("fieldset.panel button.btn-primary").trigger("click");
    await flushPromises();
    expect(client.planInstance).toHaveBeenCalledWith(expect.objectContaining({ prepareDependencies: true, managedLaunch: { databaseRuntimeId: "redis_windows", browserRuntimeId: "browser" } }), expect.any(String));
    expect(view.findComponent({ name: "InstallationReview" }).exists()).toBe(true);
    await view.get("#create-name").setValue("另一个实例");
    expect(view.findComponent({ name: "InstallationReview" }).exists()).toBe(false);
    expect(client.installInstance).not.toHaveBeenCalled();
    view.unmount();
  });

  it("does not observe or install a response received after switching hosts", async () => {
    let finish!: (value: { taskId: string }) => void;
    client.planInstance.mockReturnValue(new Promise(resolve => { finish = resolve; }));
    const view = await prepare();
    await view.get("fieldset.panel button.btn-primary").trigger("click");
    connection.scopeKey = "remote";
    finish({ taskId: "private-local-task" });
    await flushPromises();
    expect(client.followTask).not.toHaveBeenCalled();
    expect(client.installInstance).not.toHaveBeenCalled();
    view.unmount();
  });

  it("refuses an expired plan without dispatching an install", async () => {
    const task = completed(); task.result.expiresAt = Date.now() - 1;
    client.followTask.mockResolvedValue(task);
    const view = await prepare();
    await view.get("fieldset.panel button.btn-primary").trigger("click");
    await flushPromises();
    await view.findAll("button").find(button => button.text() === i18n.global.t("instances.confirmPreparation"))!.trigger("click");
    expect(client.installInstance).not.toHaveBeenCalled();
    expect(view.text()).toContain(i18n.global.t("setup.changed"));
    view.unmount();
  });
});
