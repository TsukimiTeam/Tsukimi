import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PluginProtectionFinding } from "@tsukimi/types";
import { i18n } from "@/i18n";
import ProtectionAlert from "@/components/market/ProtectionAlert.vue";
import ProtectionSettings from "@/components/market/ProtectionSettings.vue";
import { actionsFor, useProtectionStore } from "@/stores/protection";

const api = vi.hoisted(() => ({
  pluginProtection: vi.fn(), updatePluginProtection: vi.fn(), pluginProtectionAction: vi.fn(),
}));
vi.mock("@/stores/connection", () => ({
  useConnectionStore: () => ({ isLocalIpc: true, syncState: "live", hasCapability: () => true, getClient: () => api }),
}));
vi.mock("@/stores/workspace", () => ({ useWorkspaceStore: () => ({ protectionRevision: 1 }) }));

const finding: PluginProtectionFinding = {
  id: "a".repeat(64), advisoryId: "review", registryId: "signed-test", pluginName: "Isolated plugin",
  instanceId: "1".repeat(32), instanceName: "Bot", path: "plugins/fixture.js", version: "b".repeat(64),
  state: "waiting_for_stop", reason: "Inert test finding", evidence: "<b>evidence</b>", withdrawn: false,
  acknowledged: false, updatedAt: 10,
};
const status = (item: PluginProtectionFinding, automatic = true) => ({ automatic, registryConfigured: true, items: [item], hasMore: false, cursor: 1 });

describe("Signed plugin warnings", () => {
  beforeEach(() => vi.resetAllMocks());
  it("displays a durable finding once, even with automatic moves disabled", async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    api.pluginProtection.mockResolvedValue(status(finding, false));
    const view = mount(ProtectionAlert, { global: { plugins: [pinia, i18n], stubs: { teleport: true } } });
    await flushPromises();
    expect(view.findAll('[role="dialog"]')).toHaveLength(1);
    expect(view.text()).toContain(finding.reason);
    expect(view.text()).toContain(finding.evidence);
    expect(view.find("b").exists()).toBe(false);
    const store = useProtectionStore();
    await store.refresh();
    expect(view.findAll('[role="dialog"]')).toHaveLength(1);
    api.pluginProtection.mockResolvedValue(status({ ...finding, acknowledged: true }, false));
    await store.act(finding, "acknowledge");
    expect(api.pluginProtectionAction).toHaveBeenCalledWith({ id: finding.id, action: "acknowledge", confirmed: true }, expect.any(String));
    expect(view.find('[role="dialog"]').exists()).toBe(false);
    view.unmount();
  });
  it("shows the saved automatic setting and requires a withdrawal before offering restore", async () => {
    const pinia = createPinia();
    setActivePinia(pinia);
    api.pluginProtection.mockResolvedValue(status(finding));
    const store = useProtectionStore();
    await store.refresh();
    const view = mount(ProtectionSettings, { global: { plugins: [pinia, i18n] } });
    const checkbox = view.get<HTMLInputElement>('input[type="checkbox"]');
    expect(checkbox.element.checked).toBe(true);
    api.pluginProtection.mockResolvedValue(status(finding, false));
    await checkbox.setValue(false);
    await flushPromises();
    expect(api.updatePluginProtection).toHaveBeenCalledWith({ automatic: false }, expect.any(String));
    expect(checkbox.element.checked).toBe(false);
    expect(actionsFor(finding)).toContain("stop_and_quarantine");
    expect(actionsFor({ ...finding, state: "quarantined" })).not.toContain("restore");
    expect(actionsFor({ ...finding, state: "quarantined", withdrawn: true })).toContain("restore");
    view.unmount();
  });
});
