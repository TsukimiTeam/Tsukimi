import { flushPromises, mount } from "@vue/test-utils";
import { reactive } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/i18n";
import InstanceCreateView from "@/views/InstanceCreateView.vue";

const client = vi.hoisted(() => ({ planInstance: vi.fn(), installInstance: vi.fn(), followTask: vi.fn(), loadRuntimesBundle: vi.fn(), push: vi.fn() }));
const connection = reactive({
  scopeKey: "local", hasCapability: () => true, getClient: () => client, resyncNow: vi.fn(),
  frameworkRequirements: [{ framework: "trss", nodeVersion: "24.99.0", pnpmVersion: "11.99.0" }],
});
const workspace = reactive({
  runtimes: ["git", "node", "pnpm", "redis_windows", "browser"].map(provider => ({ id: provider, provider, ownership: "managed", health: { healthy: true }, version: provider === "node" ? "24.99.0" : provider === "pnpm" ? "11.99.0" : "1.0.0" })),
  runtimeCatalog: [], followTask: client.followTask, loadRuntimesBundle: client.loadRuntimesBundle,
});
vi.mock("@/stores/connection", () => ({ useConnectionStore: () => connection }));
vi.mock("@/stores/workspace", () => ({ useWorkspaceStore: () => workspace }));
vi.mock("@/stores/toast", () => ({ useToastStore: () => ({ push: vi.fn() }) }));
vi.mock("vue-router", async (original) => ({ ...await original<typeof import("vue-router")>(), useRouter: () => ({ push: client.push }) }));

const global = { plugins: [i18n], stubs: {
  NativePathButton: true, TaskProgressCard: true,
  ExecutionModePicker: { emits: ["update:modelValue"], template: '<button data-mode @click="$emit(\'update:modelValue\', \'normal\')">normal</button>' },
} };
const completed = () => ({ state: "succeeded", result: { planId: "reviewed-plan", expiresAt: Date.now() + 60000,
  review: { details: { target: "D:\\新实例", dependenciesSupported: true, framework: { name: "TRSS-Yunzai", commit: "a".repeat(40) } }, managedLaunch: {} } } });
beforeEach(() => {
  vi.resetAllMocks(); connection.scopeKey = "local"; i18n.global.locale.value = "zh-CN";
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
  it("uses owner requirements and invalidates a reviewed plan after any input changes", async () => {
    const view = await prepare();
    expect(view.get("#create-node").element).toHaveProperty("value", "node");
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
