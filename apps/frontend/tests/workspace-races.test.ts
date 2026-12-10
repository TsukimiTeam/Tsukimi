import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { reactive } from "vue";
import { useWorkspaceStore } from "@/stores/workspace";
import { observationDelay } from "@/utils/task-observation";

const client = vi.hoisted(() => ({ task: vi.fn(), settings: vi.fn(), runtimePlatform: vi.fn(), runtimeCatalog: vi.fn(), runtimes: vi.fn(), runtimeBindings: vi.fn(), networkSettings: vi.fn() }));
const connection = reactive({ scopeKey: "local:1", isRemote: false, hasCapability: () => true, getClient: () => client });
vi.mock("@/stores/connection", () => ({ useConnectionStore: () => connection }));

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

describe("Workspace session boundaries", () => {
  beforeEach(() => { setActivePinia(createPinia()); vi.resetAllMocks(); connection.scopeKey = "local:1"; });

  it("discards late settings and task responses after a reset", async () => {
    const settings = deferred<unknown>();
    const task = deferred<unknown>();
    client.settings.mockReturnValue(settings.promise);
    client.task.mockReturnValue(task.promise);
    const workspace = useWorkspaceStore();
    const requests = [workspace.refreshSettings(), workspace.refreshSingleTask("private")];
    workspace.resetAll();
    settings.resolve({ revision: 7, runtimeRoot: "private-path" });
    task.resolve({ id: "private", state: "running" });
    await Promise.all(requests);
    expect(workspace.settings).toBeNull();
    expect(workspace.tasks).toEqual([]);
  });

  it("stops observing an old host task without cancelling its backend execution", async () => {
    const task = deferred<unknown>();
    client.task.mockReturnValue(task.promise);
    const workspace = useWorkspaceStore();
    const progress = vi.fn();
    const result = workspace.followTask("private", { onProgress: progress });
    connection.scopeKey = "remote:2";
    task.resolve({ id: "private", state: "succeeded" });
    await expect(result).rejects.toMatchObject({ name: "AbortError" });
    expect(progress).not.toHaveBeenCalled();
    expect(workspace.tasks).toEqual([]);
  });

  it("does not repopulate runtime caches when a prior host replies", async () => {
    const report = deferred<unknown>();
    client.runtimePlatform.mockReturnValue(report.promise);
    client.runtimeCatalog.mockResolvedValue({ items: [] });
    client.runtimes.mockResolvedValue({ items: [] });
    client.runtimeBindings.mockResolvedValue({});
    const workspace = useWorkspaceStore();
    const load = workspace.loadRuntimesBundle();
    workspace.resetAll();
    report.resolve({ os: "windows", runtimeRoot: "private" });
    await load;
    expect(workspace.platformReport).toBeNull();
    expect(workspace.runtimeBindings).toBeNull();
  });

  it("removes abort listeners when polling waits complete normally", async () => {
    const controller = new AbortController();
    const add = vi.spyOn(controller.signal, "addEventListener");
    const remove = vi.spyOn(controller.signal, "removeEventListener");
    await observationDelay(1, controller.signal);
    expect(add).toHaveBeenCalledTimes(1);
    expect(remove).toHaveBeenCalledWith("abort", add.mock.calls[0]?.[1]);
  });
});
