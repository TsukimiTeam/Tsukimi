import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { InstanceIsolation } from "@tsukimi/types";
import { i18n } from "@/i18n";
import ExecutionModePicker from "@/components/instance/ExecutionModePicker.vue";
import IsolationSettings from "@/components/instance/IsolationSettings.vue";
import ConfirmModal from "@/components/ui/ConfirmModal.vue";
import UiSelect from "@/components/ui/UiSelect.vue";

const api = vi.hoisted(() => ({ isolationCapabilities: vi.fn(), instanceIsolation: vi.fn(), updateInstanceIsolation: vi.fn() }));
vi.mock("@/stores/connection", () => ({ useConnectionStore: () => ({ isLocalIpc: true, hasCapability: () => true, scopeKey: "fixture", getClient: () => api }) }));
const saved: InstanceIsolation = {
  revision: 0, status: "normal",
  policy: { mode: "normal", network: { internet: true, lan: [], host: [], inbound: [] }, directories: [] },
  capabilities: { policyVersion: 1, platform: "windows", architecture: "x86_64", backend: "windows-appcontainer-wfp", state: "blocked", available: false, requirements: ["appcontainer_lpac_executor"], reason: "ISOLATION_BACKEND_NOT_IMPLEMENTED", systemChanges: [], networkDefaults: { internet: true, lan: [], host: [], inbound: [] } },
};

describe("Execution permission controls", () => {
  beforeEach(() => vi.resetAllMocks());
  it("requires an explicit selection and shows blocked execution truthfully", async () => {
    api.isolationCapabilities.mockResolvedValue(saved.capabilities);
    const view = mount(ExecutionModePicker, { props: { modelValue: null }, global: { plugins: [i18n], stubs: { teleport: true } } });
    await flushPromises();
    expect(view.findAll<HTMLInputElement>('input[type="radio"]').every((radio) => !radio.element.checked)).toBe(true);
    await view.get('input[value="isolated"]').setValue();
    expect(view.emitted("update:modelValue")?.[0]).toEqual(["isolated"]);
    await view.setProps({ modelValue: "isolated" });
    expect(view.get('[role="status"]').text()).toContain("windows-appcontainer-wfp");
    view.unmount();
  });
  it("saves an editable Vue policy after confirmation and keeps new directories read-only", async () => {
    api.instanceIsolation.mockResolvedValue(structuredClone(saved));
    api.updateInstanceIsolation.mockImplementation(async (_id, input) => ({ ...saved, policy: input.policy, revision: 1, status: "blocked" }));
    const view = mount(IsolationSettings, { props: { instanceId: "a".repeat(32) }, global: { plugins: [i18n], stubs: { teleport: true } } });
    await flushPromises();
    view.findComponent(UiSelect).vm.$emit("update:modelValue", "isolated");
    await flushPromises();
    const add = view.findAll("button").find((button) => button.text() === i18n.global.t("isolation.addDirectory"));
    await add!.trigger("click");
    await view.get(`input[aria-label="${i18n.global.t("isolation.path")}"]`).setValue("D:\\isolated-fixture");
    const save = view.findAll("button").find((button) => button.text() === i18n.global.t("isolation.save"));
    await save!.trigger("click");
    expect(api.updateInstanceIsolation).not.toHaveBeenCalled();
    view.findComponent(ConfirmModal).vm.$emit("confirm", { confirmedSensitive: false });
    await flushPromises();
    expect(api.updateInstanceIsolation).toHaveBeenCalledWith("a".repeat(32), expect.objectContaining({ revision: 0, confirmed: true, policy: expect.objectContaining({ mode: "isolated", directories: [{ path: "D:\\isolated-fixture", writable: false }] }) }), expect.any(String));
    expect(view.find('[role="status"]').exists()).toBe(true);
    view.unmount();
  });
});
