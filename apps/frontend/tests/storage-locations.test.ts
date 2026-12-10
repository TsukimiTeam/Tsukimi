import { flushPromises, mount } from "@vue/test-utils";
import { reactive } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/i18n";
import StorageLocations from "@/components/settings/StorageLocations.vue";
import type { DesktopStoragePaths } from "@/transport/tauri";

const mock = vi.hoisted(() => ({ action: vi.fn() }));
const connection = reactive({ isLocalIpc: true, scopeKey: "local", desktopFeatures: { storagePaths: true } });
vi.mock("@/stores/connection", () => ({ useConnectionStore: () => connection }));
vi.mock("@/transport/tauri", () => ({ desktopAction: mock.action }));

const paths: DesktopStoragePaths = {
  dataRoot: "D:\\月见 测试\\portable\\data",
  runtimeRoot: "D:\\月见 测试\\portable\\data\\runtimes",
  projectRoot: "D:\\月见 测试\\portable\\data\\instances",
};
const mountLocations = () => mount(StorageLocations, { global: { plugins: [i18n] } });

describe("Default storage location disclosure", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    connection.isLocalIpc = true;
    connection.scopeKey = "local";
    connection.desktopFeatures.storagePaths = true;
    i18n.global.locale.value = "zh-CN";
  });

  it("shows the complete native paths without replacing null preferences or implying migration", async () => {
    mock.action.mockResolvedValue(paths);
    const view = mountLocations();
    await flushPromises();
    expect(mock.action).toHaveBeenCalledWith({ operation: "storagePaths" });
    for (const [key, value] of Object.entries(paths)) {
      expect(view.get(`[data-storage-path="${key}"]`).text()).toBe(value);
    }
    expect(view.text()).toContain("不会自动迁移");
    expect(view.text()).toContain("创建或导入时选择");
    expect(view.text()).toContain("自定义运行环境根目录尚未开放");
    view.unmount();
  });

  it("does not guess local paths for Web or older desktop shells", async () => {
    for (const [local, supported] of [[false, true], [true, false]]) {
      connection.isLocalIpc = local!;
      connection.desktopFeatures.storagePaths = supported!;
      const view = mountLocations();
      await flushPromises();
      expect(mock.action).not.toHaveBeenCalled();
      expect(view.find("[data-storage-path]").exists()).toBe(false);
      expect(view.text()).toContain("无法提供本机绝对路径");
      view.unmount();
    }
  });

  it("discards an in-flight local path response after switching to a remote host", async () => {
    let resolve!: (paths: DesktopStoragePaths) => void;
    mock.action.mockReturnValue(new Promise<DesktopStoragePaths>((done) => { resolve = done; }));
    const view = mountLocations();
    connection.isLocalIpc = false;
    connection.scopeKey = "remote";
    await flushPromises();
    resolve(paths);
    await flushPromises();
    expect(view.find("[data-storage-path]").exists()).toBe(false);
    expect(view.text()).not.toContain(paths.dataRoot);
    view.unmount();
  });

  it("keeps failures explicit and allows retrying the native read", async () => {
    mock.action.mockRejectedValueOnce(new Error("unavailable")).mockResolvedValueOnce(paths);
    const view = mountLocations();
    await flushPromises();
    expect(view.text()).toContain("未能读取实际路径");
    expect(view.find("[data-storage-path]").exists()).toBe(false);
    await view.get("button").trigger("click");
    await flushPromises();
    expect(view.get('[data-storage-path="dataRoot"]').text()).toBe(paths.dataRoot);
    view.unmount();
  });
});
