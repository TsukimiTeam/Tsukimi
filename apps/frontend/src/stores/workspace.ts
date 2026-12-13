import { defineStore, storeToRefs } from "pinia";
import { computed, ref } from "vue";
import type { EventSyncCursor } from "@tsukimi/sdk";
import type {
  Event,
  Instance,
  NetworkConfiguration,
  PlatformReport,
  PluginCatalog,
  RemoteEvent,
  RemoteInstance,
  Runtime,
  RuntimeBindings,
  RuntimeManifest,
  Settings,
  Snapshot,
  RemoteSnapshot,
  Task,
} from "@tsukimi/types";
import { useConnectionStore } from "./connection";
import { useToastStore } from "./toast";
import { useTasksStore } from "./tasks";
import { observationDelay } from "@/utils/task-observation";
import { desktopAction } from "@/transport/tauri";
import { i18n } from "@/i18n";
import { formatErrorSummary, formatEventTitle, formatTaskKind, resolveTaskContext } from "@/utils/presentation";

export interface UnifiedInstanceSummary {
  id: string;
  index: number;
  name: string;
  framework: string;
  projectPath: string;
  desiredState: Instance["desiredState"];
  observedState: Instance["observedState"];
  bridgeConnectivity: Instance["bridgeConnectivity"];
  createdAt: number;
  isRemoteProjection: boolean;
}

const TERMINAL_TASK_STATES: ReadonlySet<Task["state"]> = new Set([
  "succeeded",
  "failed",
  "cancelled",
  "interrupted",
]);

export const useWorkspaceStore = defineStore("workspace", () => {
  const connection = useConnectionStore();
  const toast = useToastStore();

  function notifyDesktop(event: Event, notice: "taskFailed" | "instanceFailed"): void {
    if (connection.isLocalIpc && connection.desktopFeatures?.notifications
      && Date.now() - event.timestamp < 15_000 && typeof document !== "undefined" && document.hidden) {
      void desktopAction({ operation: "notify", notice }).catch(() => {});
    }
  }

  const settings = ref<Settings | null>(null);
  const instances = ref<Instance[]>([]);
  const remoteInstances = ref<RemoteInstance[]>([]);
  const taskStore = useTasksStore();
  const { tasks, taskHints, activeTasks, sortedTasks } = storeToRefs(taskStore);
  const { upsertTask, setTaskHint, clearHints } = taskStore;

  const tGlobal = (key: string, params?: Record<string, unknown>): string =>
    params ? String(i18n.global.t(key, params)) : String(i18n.global.t(key));
  const teGlobal = (key: string): boolean => i18n.global.te(key);

  function resolveInstanceName(instanceId?: string | null): string | undefined {
    if (!instanceId) return undefined;
    return unifiedInstances.value.find((i) => i.id === instanceId)?.name;
  }

  function buildEventDetail(evt: { instanceId?: string | null; taskId?: string | null; payload?: Record<string, unknown> }): string | undefined {
    const parts: string[] = [];
    const matchedTask = evt.taskId ? tasks.value.find((item) => item.id === evt.taskId) : undefined;
    const hint = evt.taskId ? taskHints.value[evt.taskId] : undefined;
    const instName =
      resolveInstanceName(evt.instanceId) ??
      (matchedTask
        ? resolveTaskContext(matchedTask, unifiedInstances.value, runtimeCatalog.value, hint, tGlobal, teGlobal).instanceName
        : hint?.instanceName);

    if (matchedTask) {
      parts.push(formatTaskKind(matchedTask.kind, tGlobal, teGlobal));
    }
    if (instName) {
      parts.push(instName);
    }
    if (hint?.targetLabel && !parts.includes(hint.targetLabel)) {
      parts.push(hint.targetLabel);
    }
    if (matchedTask?.error) {
      const error = matchedTask.error;
      parts.push(formatErrorSummary(error.code, error.message, tGlobal, teGlobal, error.detail));
    } else if (evt.payload) {
      const code = typeof evt.payload.code === "string" ? evt.payload.code : undefined;
      const msg = typeof evt.payload.message === "string"
        ? evt.payload.message
        : typeof evt.payload.reason === "string"
          ? evt.payload.reason
          : undefined;
      if (code || msg) {
        parts.push(formatErrorSummary(code, msg, tGlobal, teGlobal, evt.payload.detail));
      }
    }
    return parts.length > 0 ? parts.join(" · ") : undefined;
  }
  let generation = 0;
  function captureContext(): () => boolean {
    const current = generation;
    const scope = connection.scopeKey;
    return () => current === generation && scope === connection.scopeKey;
  }
  const cursor = ref<EventSyncCursor | null>(null);
  const stale = ref<boolean>(false);
  const lastUpdatedAt = ref<number | null>(null);
  const snapshotLoaded = ref<boolean>(false);

  // Domain caches (reset automatically on host/session switch!)
  const platformReport = ref<PlatformReport | null>(null);
  const runtimes = ref<Runtime[]>([]);
  const runtimeCatalog = ref<RuntimeManifest[]>([]);
  const runtimeBindings = ref<RuntimeBindings | null>(null);
  const networkConfig = ref<NetworkConfiguration | null>(null);
  const pluginCatalog = ref<PluginCatalog | null>(null);

  // Per-instance invalidation counters triggered by real backend events
  const instanceRevisions = ref<Record<string, number>>({});
  const runtimeRevision = ref<number>(0);
  const networkRevision = ref<number>(0);
  const protectionRevision = ref(0);

  const unifiedInstances = computed<UnifiedInstanceSummary[]>(() => {
    if (connection.isRemote) {
      return remoteInstances.value.map((item) => ({
        ...item,
        projectPath: "",
        isRemoteProjection: true,
      }));
    }
    return instances.value.map((item) => ({
      id: item.id,
      index: item.index,
      name: item.name,
      framework: item.framework,
      projectPath: item.projectPath,
      desiredState: item.desiredState,
      observedState: item.observedState,
      bridgeConnectivity: item.bridgeConnectivity,
      createdAt: item.createdAt,
      isRemoteProjection: false,
    }));
  });

  function bumpInstanceRevision(instanceId: string): void {
    instanceRevisions.value = {
      ...instanceRevisions.value,
      [instanceId]: (instanceRevisions.value[instanceId] ?? 0) + 1,
    };
  }

  function applySettingsToUi(next: Settings | null): void {
    settings.value = next;
  }

  function resetAll(): void {
    generation++;
    runtimeRevision.value = 0;
    networkRevision.value = 0;
    protectionRevision.value = 0;
    settings.value = null;
    instances.value = [];
    remoteInstances.value = [];
    tasks.value = [];
    clearHints();
    cursor.value = null;
    stale.value = false;
    lastUpdatedAt.value = null;
    snapshotLoaded.value = false;
    platformReport.value = null;
    runtimes.value = [];
    runtimeCatalog.value = [];
    runtimeBindings.value = null;
    networkConfig.value = null;
    pluginCatalog.value = null;
    instanceRevisions.value = {};
  }

  function upsertInstance(item: Instance): void {
    const idx = instances.value.findIndex((i) => i.id === item.id);
    if (idx >= 0) {
      const next = [...instances.value];
      next[idx] = item;
      instances.value = next;
    } else {
      instances.value = [...instances.value, item];
    }
  }

  async function refreshSingleTask(taskId: string): Promise<Task | null> {
    const isCurrent = captureContext();
    try {
      const fresh = await connection.getClient().task(taskId);
      if (!isCurrent()) return null;
      upsertTask(fresh);
      return fresh;
    } catch {
      return null;
    }
  }

  async function refreshSingleInstance(instanceId: string): Promise<Instance | null> {
    const isCurrent = captureContext();
    try {
      const fresh = await connection.getClient().instance(instanceId);
      if (!isCurrent()) return null;
      upsertInstance(fresh);
      bumpInstanceRevision(instanceId);
      return fresh;
    } catch {
      return null;
    }
  }

  async function refreshSettings(): Promise<Settings | null> {
    const isCurrent = captureContext();
    if (!connection.hasCapability("settings")) return null;
    try {
      const fresh = await connection.getClient().settings();
      if (!isCurrent()) return null;
      applySettingsToUi(fresh);
      return fresh;
    } catch {
      return null;
    }
  }

  async function refreshRemoteSnapshot(): Promise<void> {
    const isCurrent = captureContext();
    if (!connection.isRemote || !connection.hasCapability("remote.instances")) return;
    try {
      const snap = await connection.getClient().remoteSnapshot();
      if (!isCurrent()) return;
      remoteInstances.value = snap.items;
      lastUpdatedAt.value = Date.now();
    } catch {
      // Errors handled by connection sync loop
    }
  }

  function handleLocalSnapshot(snap: Snapshot, nextCursor: EventSyncCursor): void {
    applySettingsToUi(snap.settings);
    instances.value = snap.instances;
    remoteInstances.value = [];
    tasks.value = snap.tasks;
    protectionRevision.value++;
    cursor.value = nextCursor;
    stale.value = false;
    lastUpdatedAt.value = Date.now();
    snapshotLoaded.value = true;
  }

  function handleRemoteSnapshot(snap: RemoteSnapshot, nextCursor: EventSyncCursor): void {
    settings.value = null;
    instances.value = [];
    remoteInstances.value = snap.items;
    tasks.value = [];
    cursor.value = nextCursor;
    stale.value = false;
    lastUpdatedAt.value = Date.now();
    snapshotLoaded.value = true;
  }

  function handleLocalEvents(events: Event[], nextCursor: EventSyncCursor): void {
    cursor.value = nextCursor;
    lastUpdatedAt.value = Date.now();
    const touchedInstances = new Set<string>();
    const touchedTasks = new Set<string>();
    let settingsTouched = false;
    let runtimeTouched = false;
    let networkTouched = false;

    for (const evt of events) {
      if (evt.type === "plugin.protectionChanged") protectionRevision.value++;
      if (evt.type === "settings.updated") {
        settingsTouched = true;
      } else if (evt.type.startsWith("task.") && evt.taskId) {
        touchedTasks.add(evt.taskId);
        if (evt.type === "task.failed" || evt.type === "task.interrupted") {
          if (evt.type === "task.failed") notifyDesktop(evt, "taskFailed");
          const detail = buildEventDetail(evt);
          toast.recordActivity({
            timestamp: evt.timestamp,
            tone: "danger",
            title: formatEventTitle(evt.type, tGlobal, teGlobal),
            ...(detail ? { detail } : {}),
            taskId: evt.taskId,
            instanceId: evt.instanceId,
          });
        } else if (evt.type === "task.succeeded") {
          const detail = buildEventDetail(evt);
          toast.recordActivity({
            timestamp: evt.timestamp,
            tone: "ok",
            title: formatEventTitle(evt.type, tGlobal, teGlobal),
            ...(detail ? { detail } : {}),
            taskId: evt.taskId,
            instanceId: evt.instanceId,
          });
        }
      } else if (evt.type.startsWith("runtime.")) {
        runtimeTouched = true;
      } else if (evt.type === "network.settings.updated") {
        networkTouched = true;
      } else if (evt.type === "instance.forgotten" && evt.instanceId) {
        const forgottenName = resolveInstanceName(evt.instanceId);
        instances.value = instances.value.filter((i) => i.id !== evt.instanceId);
        bumpInstanceRevision(evt.instanceId);
        toast.recordActivity({
          timestamp: evt.timestamp,
          tone: "info",
          title: formatEventTitle(evt.type, tGlobal, teGlobal),
          ...(forgottenName ? { detail: forgottenName } : {}),
          instanceId: evt.instanceId,
        });
      } else if (evt.type.startsWith("instance.") && evt.instanceId) {
        touchedInstances.add(evt.instanceId);
        if (evt.type === "instance.startFailed") notifyDesktop(evt, "instanceFailed");
        if (
          evt.type === "instance.logTailLost" ||
          evt.type === "instance.ownerInterrupted" ||
          evt.type === "instance.startFailed" ||
          evt.type === "instance.exited"
        ) {
          const detail = buildEventDetail(evt);
          toast.recordActivity({
            timestamp: evt.timestamp,
            tone: "warn",
            title: formatEventTitle(evt.type, tGlobal, teGlobal),
            ...(detail ? { detail } : {}),
            instanceId: evt.instanceId,
          });
        }
      }
    }

    if (settingsTouched) void refreshSettings();
    if (runtimeTouched) runtimeRevision.value += 1;
    if (networkTouched) networkRevision.value += 1;
    for (const taskId of touchedTasks) void refreshSingleTask(taskId);
    for (const instanceId of touchedInstances) void refreshSingleInstance(instanceId);
  }

  function handleRemoteEvents(events: RemoteEvent[], nextCursor: EventSyncCursor): void {
    cursor.value = nextCursor;
    lastUpdatedAt.value = Date.now();
    if (events.length > 0) {
      for (const evt of events) {
        bumpInstanceRevision(evt.instanceId);
        toast.recordActivity({
          timestamp: evt.timestamp,
          tone: evt.type === "instance.startFailed" || evt.type === "instance.ownerInterrupted" ? "warn" : "info",
          title: formatEventTitle(evt.type, tGlobal, teGlobal),
          ...(resolveInstanceName(evt.instanceId) ? { detail: resolveInstanceName(evt.instanceId) as string } : {}),
          instanceId: evt.instanceId,
        });
      }
      void refreshRemoteSnapshot();
    }
  }

  /**
   * Follows a real backend 202 task until it reaches a terminal state.
   */
  async function followTask(
    taskId: string,
    options: { signal?: AbortSignal; pollMs?: number; onProgress?: (task: Task) => void } = {},
  ): Promise<Task> {
    const isCurrent = captureContext();
    const pollMs = Math.max(100, options.pollMs ?? 500);
    const client = connection.getClient(options.signal);
    for (;;) {
      if (options.signal?.aborted || !isCurrent()) {
        throw new DOMException("Task observation aborted", "AbortError");
      }
      const current = await client.task(taskId);
      if (!isCurrent() || options.signal?.aborted) throw new DOMException("Task observation aborted", "AbortError");
      upsertTask(current);
      options.onProgress?.(current);
      if (TERMINAL_TASK_STATES.has(current.state)) {
        return current;
      }
      await observationDelay(pollMs, options.signal);
    }
  }

  async function loadRuntimesBundle(signal?: AbortSignal): Promise<void> {
    const isCurrent = captureContext();
    const client = connection.getClient(signal);
    const promises: Promise<void>[] = [];
    if (connection.hasCapability("runtime.detect")) {
      promises.push(
        client.runtimePlatform().then((report) => {
          if (isCurrent() && !signal?.aborted) platformReport.value = report;
        }),
      );
    }
    if (connection.hasCapability("runtime.inventory")) {
      promises.push(
        client.runtimeCatalog().then((cat) => {
          if (isCurrent() && !signal?.aborted) runtimeCatalog.value = cat.items;
        }),
        client.runtimes({ limit: 100 }).then((page) => {
          if (isCurrent() && !signal?.aborted) runtimes.value = page.items;
        }),
      );
    }
    if (connection.hasCapability("runtime.bindings")) {
      promises.push(
        client.runtimeBindings().then((b) => {
          if (isCurrent() && !signal?.aborted) runtimeBindings.value = b;
        }),
      );
    }
    await Promise.all(promises);
  }

  async function loadNetworkConfig(signal?: AbortSignal): Promise<NetworkConfiguration | null> {
    const isCurrent = captureContext();
    if (!connection.hasCapability("network.sources")) return null;
    const cfg = await connection.getClient(signal).networkSettings();
    if (!isCurrent() || signal?.aborted) return null;
    networkConfig.value = cfg;
    return cfg;
  }

  async function loadPluginCatalog(signal?: AbortSignal): Promise<PluginCatalog | null> {
    const isCurrent = captureContext();
    if (!connection.hasCapability("plugins.catalog")) return null;
    const cat = await connection.getClient(signal).pluginCatalog();
    if (!isCurrent() || signal?.aborted) return null;
    pluginCatalog.value = cat;
    return cat;
  }

  function wireToConnection(): void {
    connection.registerSyncCallbacks({
      onLocalSnapshot: handleLocalSnapshot,
      onRemoteSnapshot: handleRemoteSnapshot,
      onLocalEvents: handleLocalEvents,
      onRemoteEvents: handleRemoteEvents,
      onStale: (isStale) => {
        stale.value = isStale;
      },
      onReset: resetAll,
    });
  }

  return {
    settings,
    instances,
    remoteInstances,
    unifiedInstances,
    tasks,
    taskHints,
    activeTasks,
    sortedTasks,
    cursor,
    stale,
    lastUpdatedAt,
    snapshotLoaded,
    platformReport,
    runtimes,
    runtimeCatalog,
    runtimeBindings,
    networkConfig,
    pluginCatalog,
    instanceRevisions,
    runtimeRevision,
    networkRevision,
    protectionRevision,
    applySettingsToUi,
    resetAll,
    upsertTask,
    setTaskHint,
    upsertInstance,
    refreshSingleTask,
    refreshSingleInstance,
    refreshSettings,
    refreshRemoteSnapshot,
    followTask,
    loadRuntimesBundle,
    loadNetworkConfig,
    loadPluginCatalog,
    wireToConnection,
  };
});
