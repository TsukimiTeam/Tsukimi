import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, expect, it, vi } from "vitest";
import type { MarketItem, MarketTarget, MarketTrust } from "@tsukimi/types";
import { i18n } from "@/i18n";
import MarketBrowser from "@/components/market/MarketBrowser.vue";

const api = vi.hoisted(() => ({ marketPlugins: vi.fn(), marketPlugin: vi.fn(), marketSources: vi.fn(), resolveMarketTarget: vi.fn() }));
const followTask = vi.hoisted(() => vi.fn());
const id = "a".repeat(64);
vi.mock("@/stores/connection", () => ({ useConnectionStore: () => ({ scopeKey: "fixture", isLocalIpc: true, hasCapability: () => true, getClient: () => api }) }));
vi.mock("@/stores/workspace", () => ({ useWorkspaceStore: () => ({ unifiedInstances: [{ id: "b".repeat(32), name: "Fixture", framework: "trss", observedState: "stopped" }], followTask, setTaskHint: vi.fn() }) }));
vi.mock("@/stores/toast", () => ({ useToastStore: () => ({ push: vi.fn() }) }));
vi.mock("vue-router", () => ({ useRouter: () => ({ push: vi.fn() }), useRoute: () => ({ query: { plugin: "a".repeat(64) } }) }));

const trust: MarketTrust = { state: "unverified", mode: null, recordId: null, records: [], revocations: [] };
const item: MarketItem = {
  id, name: "Inert multi-source fixture", description: "Fixture", authors: [], homepage: null, targets: [],
  coordinate: { repository: "https://github.com/fixture/plugin", reference: null, path: null },
  type: "git", categories: [], origins: [], discontinued: false, fieldSource: "maintainer", fieldSources: {},
  metadata: { environment: [], installNotes: "", risks: [], mirrors: [], compatibilityNotes: [], icon: null, defaultBranch: null, tag: null, commit: null, sha256: null, dependencies: null },
  catalogId: null, installable: true, installReason: null, conflicts: [], installations: [], favorite: false, personalTrust: false, note: null, trust,
  pluginSources: ["primary", "gitee"].map((source) => ({
    id: source, url: `https://${source === "primary" ? "github" : "gitee"}.com/fixture/plugin`,
    coordinate: { repository: `https://${source === "primary" ? "github" : "gitee"}.com/fixture/plugin`, reference: null, path: null },
    mirrors: [], repositoryId: null, ownerId: null, trust, target: null, installable: true,
    risk: source === "primary" ? { state: "unresolved", advisories: [] } : { state: "blocked", advisories: [{ id: "test", registryId: "test", reason: "Inert advisory", evidence: "<img src=x>" }] },
  })),
};

beforeEach(() => {
  vi.resetAllMocks();
  api.marketPlugins.mockResolvedValue({ items: [item], cursor: 1, hasMore: false });
  api.marketPlugin.mockResolvedValue(item);
  api.marketSources.mockResolvedValue({ items: [], registryConfigured: true });
});

it("binds resolution to the selected source and clears previous consent and target on switching", async () => {
  const target: MarketTarget = {
    id, sourceId: "gitee", coordinate: item.pluginSources![1]!.coordinate, commit: "c".repeat(40), branch: "main", sha256: null,
    versions: [], preview: null, previewTruncated: false, trust, resolvedAt: 1, warnings: [], repositoryId: null, ownerId: null,
  };
  api.resolveMarketTarget.mockResolvedValue({ taskId: "test" });
  followTask.mockResolvedValue({ id: "test", state: "succeeded", result: target });
  const view = mount(MarketBrowser, { global: { plugins: [i18n], stubs: { teleport: true, TaskProgressCard: true } } });
  await flushPromises();
  async function pickSource(text: string) {
    await view.get("#market-plugin-source").trigger("click");
    await flushPromises();
    const opt = view.findAll('[role="option"]').find((el) => el.text().includes(text));
    expect(opt).toBeTruthy();
    await opt!.trigger("click");
    await flushPromises();
  }
  await pickSource("gitee");
  expect(view.get("[data-source-risk]").text()).toContain("Inert advisory");
  expect(view.get("[data-source-risk]").text()).toContain("<img src=x>");
  expect(view.find("[data-source-risk] img").exists()).toBe(false);
  const consent = view.findAll("label").find((label) => label.text() === i18n.global.t("market.unknownConsent"))!.get<HTMLInputElement>("input");
  await consent.setValue(true);
  await view.findAll("button").find((button) => button.text() === i18n.global.t("market.resolve"))!.trigger("click");
  await flushPromises();
  expect(api.resolveMarketTarget).toHaveBeenCalledWith({ id, sourceId: "gitee", versionKind: "latest", confirmed: true }, expect.any(String));
  expect(view.get("[data-market-target-pin]").text()).toBe(target.commit);
  await pickSource("primary");
  expect(view.find("[data-market-target-pin]").exists()).toBe(false);
  const currentConsent = view.findAll("label").find((label) => label.text() === i18n.global.t("market.unknownConsent"))!.get<HTMLInputElement>("input");
  expect(currentConsent.element.checked).toBe(false);
  view.unmount();
});
