import { defineStore } from "pinia";
import { computed, ref, shallowRef } from "vue";
import {
  ApiError,
  DesktopRemoteError,
  EventSyncError,
  TsukimiClient,
  listDesktopRemoteHosts,
  openEventStream,
  openRemoteEventStream,
  watchEvents,
  withRequestOptions,
  type DesktopRemoteCredentials,
  type DesktopRemoteRegistration,
  type EventSyncCursor,
} from "@tsukimi/sdk";
import type {
  Capability,
  FrameworkRequirement,
  Event,
  Health,
  RemoteEvent,
  RemoteHost,
  RemoteRole,
  RemoteSnapshot,
  Session,
  Snapshot,
  StreamMessage,
} from "@tsukimi/types";
import {
  createDesktopRemoteBundle,
  createPrimaryTransport,
  type TransportBundle,
  type TransportKind,
} from "@/transport/factory";
import type { Transport } from "@tsukimi/sdk";
import { desktopAction, getDesktopRemoteInvoke, isTauriDesktop, type DesktopFeatures } from "@/transport/tauri";

export type SyncState =
  | "idle"
  | "connecting"
  | "live"
  | "reconnecting"
  | "resyncing"
  | "auth_required"
  | "offline"
  | "error";

export interface SyncCallbacks {
  onLocalSnapshot: (snapshot: Snapshot, cursor: EventSyncCursor) => void;
  onRemoteSnapshot: (snapshot: RemoteSnapshot, cursor: EventSyncCursor) => void;
  onLocalEvents: (events: Event[], cursor: EventSyncCursor) => void;
  onRemoteEvents: (events: RemoteEvent[], cursor: EventSyncCursor) => void;
  onStale: (stale: boolean) => void;
  onReset: () => void;
}

export const useConnectionStore = defineStore("connection", () => {
  const bundle = shallowRef<TransportBundle | null>(null);
  const kind = ref<TransportKind>("web-loopback");
  const isDesktopShell = ref<boolean>(isTauriDesktop());
  const desktopFeatures = shallowRef<DesktopFeatures | null>(null);
  const testModeIsRemote = ref<boolean>(false);
  const testModeRole = ref<"local" | RemoteRole | null>(null);

  const health = ref<Health | null>(null);
  const remoteHostInfo = ref<RemoteHost | null>(null);
  const capabilities = ref<Capability[]>([]);
  const frameworkRequirements = ref<FrameworkRequirement[]>([]);
  const role = ref<"local" | RemoteRole | null>(null);
  const sessionExpiresAt = ref<number | null>(null);
  const hasMemoryCsrf = ref<boolean>(false);

  const activeHostName = ref<string>("local");
  const activeHostId = ref<string>("local");
  const sessionEpoch = ref<number>(0);

  const syncState = ref<SyncState>("idle");
  const reconnectAttempt = ref<number>(0);
  const lastError = ref<unknown>(null);
  const wsConnected = ref<boolean>(false);

  const desktopRemoteHosts = ref<DesktopRemoteRegistration[]>([]);
  const desktopRemoteMap = shallowRef<Map<string, TransportBundle>>(new Map());

  let syncController: AbortController | null = null;
  let wsController: AbortController | null = null;
  let callbacks: SyncCallbacks | null = null;
  let bootstrapRevision = 0;
  let selectionRevision = 0;

  const scopeKey = computed(() => `${kind.value}:${activeHostId.value}:${sessionEpoch.value}`);

  const capabilityMap = computed(() => {
    const map = new Map<string, Capability>();
    for (const item of capabilities.value) {
      map.set(item.id, item);
    }
    return map;
  });

  const isRemote = computed(
    () =>
      kind.value === "web-remote-https" ||
      kind.value === "desktop-remote" ||
      (kind.value === "custom-test" && testModeIsRemote.value),
  );

  const isLocalIpc = computed(
    () =>
      kind.value === "desktop-local" ||
      (kind.value === "custom-test" && testModeRole.value === "local"),
  );

  const isAuthenticated = computed(() => {
    if (kind.value === "desktop-local") return syncState.value !== "offline" && health.value !== null;
    if (kind.value === "custom-test") return syncState.value === "live";
    if (kind.value === "desktop-remote") return remoteHostInfo.value !== null;
    return role.value !== null;
  });

  const isReadOnly = computed(() => role.value === "viewer" || isRemote.value);

  const version = computed(() => health.value?.version ?? remoteHostInfo.value?.version ?? null);
  const protocolVersion = computed(
    () => health.value?.protocolVersion ?? remoteHostInfo.value?.protocolVersion ?? 1,
  );

  function getCapability(id: string): Capability | undefined {
    return capabilityMap.value.get(id);
  }

  function hasCapability(id: string): boolean {
    return capabilityMap.value.get(id)?.status === "available";
  }

  function getClient(signal?: AbortSignal): TsukimiClient {
    const current = bundle.value;
    if (!current) {
      throw new Error("Transport has not been initialized");
    }
    if (!signal) return current.client;
    return new TsukimiClient(withRequestOptions(current.transport, { signal }));
  }

  function registerSyncCallbacks(next: SyncCallbacks): void {
    callbacks = next;
  }

  function stopSync(): void {
    if (syncController) {
      syncController.abort();
      syncController = null;
    }
    if (wsController) {
      wsController.abort();
      wsController = null;
    }
    wsConnected.value = false;
  }

  function bumpSessionScope(): void {
    bootstrapRevision++;
    selectionRevision++;
    frameworkRequirements.value = [];
    stopSync();
    sessionEpoch.value += 1;
    callbacks?.onReset();
  }

  function handleSession(session: Session): void {
    role.value = session.role;
    sessionExpiresAt.value = session.expiresAt;
    hasMemoryCsrf.value = Boolean(session.csrfToken);
  }

  async function refreshDesktopRemoteRegistrations(): Promise<DesktopRemoteRegistration[]> {
    const invoke = getDesktopRemoteInvoke();
    if (!invoke) return [];
    const list = await listDesktopRemoteHosts(invoke);
    desktopRemoteHosts.value = list;
    return list;
  }

  async function initialize(options?: {
    transport?: Transport;
    remote?: boolean;
    role?: "local" | RemoteRole;
  }): Promise<void> {
    bumpSessionScope();
    lastError.value = null;
    syncState.value = "connecting";

    testModeIsRemote.value = Boolean(options?.remote);
    testModeRole.value = options?.role ?? null;

    const created = createPrimaryTransport({
      onSession: (session) => { if (bundle.value === created) handleSession(session); },
      ...(options?.transport ? { injectedTransport: options.transport } : {}),
    });

    bundle.value = created;
    kind.value = created.kind;
    activeHostName.value = "local";
    activeHostId.value = "local";
    health.value = null;
    remoteHostInfo.value = null;
    capabilities.value = [];
    role.value = null;
    sessionExpiresAt.value = null;
    hasMemoryCsrf.value = false;

    if (isDesktopShell.value && !options?.transport) {
      desktopFeatures.value = await desktopAction({ operation: "capabilities" }).catch(() => null);
      try {
        await refreshDesktopRemoteRegistrations();
      } catch {
        // Ignore if remote host registry is empty or unsupported
      }
    }

    if (bundle.value === created) await bootstrapConnection();
  }

  async function bootstrapConnection(): Promise<void> {
    const current = bundle.value;
    if (!current) return;
    const revision = ++bootstrapRevision;
    const isCurrent = () => bundle.value === current && revision === bootstrapRevision;
    stopSync();
    lastError.value = null;
    syncState.value = "connecting";

    try {
      if (current.kind === "web-loopback" || current.kind === "web-remote-https") {
        try {
          await current.client.resumeSession();
        } catch (error) {
          if (!(error instanceof ApiError) || !(
            error.status === 404 || error.status === 400 && error.body.code === "invalid_request"
          )) throw error;
        }
      }
      if (!isCurrent()) return;
      if (isRemote.value) {
        const host = await current.client.remoteHost();
        if (!isCurrent()) return;
        remoteHostInfo.value = host;
        activeHostId.value = host.hostId;
        role.value = host.role;
        capabilities.value = host.capabilities;
        health.value = null;
        startEventSync();
        return;
      }

      const [healthRes, capsRes] = await Promise.all([
        current.client.health(),
        current.client.capabilities(),
      ]);
      if (!isCurrent()) return;
      health.value = healthRes;
      capabilities.value = capsRes.items;
      frameworkRequirements.value = capsRes.frameworkRequirements ?? [];
      remoteHostInfo.value = null;
      activeHostId.value = "local";

      if (kind.value === "desktop-local") {
        role.value = "local";
      } else if (kind.value === "custom-test") {
        role.value = testModeRole.value ?? "local";
      } else if (role.value === null) {
        // Loopback Web cookie already active from previous request: infer admin vs viewer from capabilities
        const hasSettings = capsRes.items.some(
          (c) => c.id === "settings" && c.status === "available",
        );
        role.value = hasSettings ? "admin" : "viewer";
      }
      startEventSync();
    } catch (error) {
      if (!isCurrent()) return;
      if (
        (error instanceof ApiError && error.status === 401) ||
        (error instanceof DesktopRemoteError &&
          (error.status === 401 || error.code === "REMOTE_AUTHENTICATION_REQUIRED"))
      ) {
        bumpSessionScope();
        role.value = null;
        sessionExpiresAt.value = null;
        hasMemoryCsrf.value = false;
        capabilities.value = [];
        health.value = null;
        remoteHostInfo.value = null;
        syncState.value = "auth_required";
        lastError.value = null;
        return;
      }
      lastError.value = error;
      syncState.value = "offline";
    }
  }

  async function webSetup(token: string, password: string): Promise<void> {
    const current = bundle.value;
    if (!current) throw new Error("Transport unavailable");
    bumpSessionScope();
    const epoch = sessionEpoch.value;
    const session = await current.client.setup({ token, password });
    if (current !== bundle.value || epoch !== sessionEpoch.value) return;
    handleSession(session);
    await bootstrapConnection();
  }

  async function webLogin(input: {
    password: string;
    username?: string;
    readOnly?: boolean;
  }): Promise<void> {
    const current = bundle.value;
    if (!current) throw new Error("Transport unavailable");
    bumpSessionScope();
    const epoch = sessionEpoch.value;
    const payload: { password: string; username?: string | null; readOnly?: boolean } = {
      password: input.password,
    };
    if (input.username && input.username.trim().length > 0) {
      payload.username = input.username.trim();
    }
    if (input.readOnly !== undefined) {
      payload.readOnly = input.readOnly;
    }
    const session = await current.client.login(payload);
    if (current !== bundle.value || epoch !== sessionEpoch.value) return;
    handleSession(session);
    await bootstrapConnection();
  }

  async function webLogout(): Promise<void> {
    const current = bundle.value;
    const epoch = sessionEpoch.value;
    if (current) {
      try {
        await current.client.logout({});
      } catch (error) {
        if (current !== bundle.value || epoch !== sessionEpoch.value) return;
        if (!(error instanceof ApiError && error.status === 401)) {
          lastError.value = error;
          throw error;
        }
      }
    }
    if (current !== bundle.value || epoch !== sessionEpoch.value) return;
    bumpSessionScope();
    role.value = null;
    sessionExpiresAt.value = null;
    hasMemoryCsrf.value = false;
    remoteHostInfo.value = null;
    capabilities.value = [];
    health.value = null;
    syncState.value = "auth_required";
  }

  function getOrCreateDesktopRemote(name: string): TransportBundle {
    let existing = desktopRemoteMap.value.get(name);
    if (!existing) {
      existing = createDesktopRemoteBundle(name);
      const nextMap = new Map(desktopRemoteMap.value);
      nextMap.set(name, existing);
      desktopRemoteMap.value = nextMap;
    }
    return existing;
  }

  async function probeDesktopRemoteHost(name: string): Promise<{ observedHostId: string; authenticated: false }> {
    const target = getOrCreateDesktopRemote(name);
    if (!target.desktopRemote) throw new Error("Desktop remote transport missing");
    const result = await target.desktopRemote.probe();
    await refreshDesktopRemoteRegistrations().catch(() => undefined);
    return result;
  }

  async function connectDesktopRemoteHost(name: string, credentials: DesktopRemoteCredentials): Promise<void> {
    const selection = ++selectionRevision;
    const target = getOrCreateDesktopRemote(name);
    if (!target.desktopRemote) throw new Error("Desktop remote transport missing");
    const hostInfo = await target.desktopRemote.login(credentials);
    if (selection !== selectionRevision) return;

    bumpSessionScope();
    bundle.value = target;
    kind.value = "desktop-remote";
    activeHostName.value = name;
    activeHostId.value = hostInfo.hostId;
    remoteHostInfo.value = hostInfo;
    role.value = hostInfo.role;
    capabilities.value = hostInfo.capabilities;
    health.value = null;
    lastError.value = null;
    const epoch = sessionEpoch.value;
    await refreshDesktopRemoteRegistrations().catch(() => undefined);
    if (epoch === sessionEpoch.value && bundle.value === target) startEventSync();
  }

  async function disconnectDesktopRemoteHost(name: string): Promise<void> {
    const target = desktopRemoteMap.value.get(name);
    if (target?.desktopRemote) {
      await target.desktopRemote.disconnect().catch(() => undefined);
    }
    await refreshDesktopRemoteRegistrations().catch(() => undefined);
    if (kind.value === "desktop-remote" && activeHostName.value === name) {
      await returnToLocalDesktop();
    }
  }

  async function returnToLocalDesktop(): Promise<void> {
    await initialize();
  }

  function startOptionalWebSocketHint(cursor: number): void {
    // Only browser HTTP/HTTPS supports same-origin cookie WebSockets (not Desktop IPC / Desktop Remote / Mock)
    if (kind.value !== "web-loopback" && kind.value !== "web-remote-https") return;
    if (wsController) {
      wsController.abort();
      wsController = null;
    }
    const controller = new AbortController();
    wsController = controller;
    try {
      const onFrame = (frame: StreamMessage) => {
        if (controller.signal.aborted) return;
        if (frame.kind === "resync") {
          wsConnected.value = false;
          // Trigger authoritative resync
          resyncNow();
        }
      };
      const socket =
        kind.value === "web-remote-https"
          ? openRemoteEventStream(activeHostId.value, cursor, onFrame, { signal: controller.signal })
          : openEventStream(cursor, onFrame, { signal: controller.signal });
      socket.addEventListener("open", () => {
        if (!controller.signal.aborted) wsConnected.value = true;
      });
      socket.addEventListener("close", () => {
        if (!controller.signal.aborted) wsConnected.value = false;
      });
      socket.addEventListener("error", () => {
        if (!controller.signal.aborted) wsConnected.value = false;
      });
    } catch {
      wsConnected.value = false;
    }
  }

  function startEventSync(): void {
    const current = bundle.value;
    if (!current) return;
    stopSync();

    const controller = new AbortController();
    syncController = controller;
    const remote = isRemote.value;
    const target = remote
      ? ({ kind: "remote", hostId: activeHostId.value } as const)
      : ({ kind: "local" } as const);

    const canWatchEvents = remote
      ? hasCapability("remote.instances") && hasCapability("remote.events")
      : hasCapability("events.snapshot") && hasCapability("events.read");

    void (async () => {
      try {
        if (!canWatchEvents) {
          // Read-only snapshot fallback without calling unauthorized /events
          if (remote && hasCapability("remote.instances")) {
            const snap = await current.client.remoteSnapshot();
            if (controller.signal.aborted) return;
            callbacks?.onRemoteSnapshot(snap, { hostId: snap.hostId, position: snap.cursor });
            syncState.value = "live";
            callbacks?.onStale(false);
          } else if (!remote && hasCapability("events.snapshot")) {
            const snap = await current.client.snapshot();
            if (controller.signal.aborted) return;
            callbacks?.onLocalSnapshot(snap, { hostId: "local", position: snap.cursor });
            syncState.value = "live";
            callbacks?.onStale(false);
          } else {
            syncState.value = "live";
          }
          return;
        }

        // In injected custom-test mode, pull one snapshot cleanly
        const isTest = kind.value === "custom-test";
        const stream = watchEvents(current.transport, target, {
          signal: controller.signal,
          pageSize: 100,
          pollIntervalMs: isTest ? 60000 : 1200,
          maxRetries: isTest ? 0 : 6,
        });

        let wsOpened = false;
        for await (const update of stream) {
          if (controller.signal.aborted) break;
          if (update.kind === "snapshot") {
            reconnectAttempt.value = 0;
            lastError.value = null;
            syncState.value = "live";
            callbacks?.onStale(false);
            if (remote) {
              callbacks?.onRemoteSnapshot(update.snapshot as RemoteSnapshot, update.cursor);
            } else {
              callbacks?.onLocalSnapshot(update.snapshot as Snapshot, update.cursor);
            }
            if (!wsOpened && !isTest) {
              wsOpened = true;
              startOptionalWebSocketHint(update.cursor.position);
            }
            if (isTest) break;
          } else if (update.kind === "events") {
            reconnectAttempt.value = 0;
            syncState.value = "live";
            callbacks?.onStale(false);
            if (remote) {
              callbacks?.onRemoteEvents(update.items as RemoteEvent[], update.cursor);
            } else {
              callbacks?.onLocalEvents(update.items as Event[], update.cursor);
            }
          } else if (update.kind === "reconnecting") {
            syncState.value = "reconnecting";
            reconnectAttempt.value = update.attempt;
            callbacks?.onStale(true);
          } else if (update.kind === "resync") {
            syncState.value = "resyncing";
            callbacks?.onStale(true);
          }
        }
      } catch (error) {
        if (controller.signal.aborted) return;
        callbacks?.onStale(true);
        if (
          (error instanceof ApiError && error.status === 401) ||
          (error instanceof DesktopRemoteError &&
            (error.status === 401 || error.code === "REMOTE_AUTHENTICATION_REQUIRED")) ||
          (error instanceof EventSyncError && error.code === "EVENT_SCOPE_CHANGED")
        ) {
          bumpSessionScope();
          role.value = null;
          sessionExpiresAt.value = null;
          hasMemoryCsrf.value = false;
          capabilities.value = [];
          health.value = null;
          remoteHostInfo.value = null;
          syncState.value = "auth_required";
          lastError.value = error;
          return;
        }
        lastError.value = error;
        syncState.value = "error";
      }
    })();
  }

  function resyncNow(): void {
    if (!bundle.value) return;
    startEventSync();
  }

  const needsWriteReauth = computed(
    () =>
      (kind.value === "web-loopback" || kind.value === "web-remote-https") &&
      role.value !== null &&
      role.value !== "viewer" &&
      !hasMemoryCsrf.value,
  );

  return {
    bundle,
    kind,
    isDesktopShell,
    desktopFeatures,
    health,
    remoteHostInfo,
    capabilities,
    frameworkRequirements,
    role,
    sessionExpiresAt,
    hasMemoryCsrf,
    needsWriteReauth,
    activeHostName,
    activeHostId,
    sessionEpoch,
    scopeKey,
    syncState,
    reconnectAttempt,
    lastError,
    wsConnected,
    desktopRemoteHosts,
    isRemote,
    isLocalIpc,
    isAuthenticated,
    isReadOnly,
    version,
    protocolVersion,
    getCapability,
    hasCapability,
    getClient,
    registerSyncCallbacks,
    stopSync,
    initialize,
    bootstrapConnection,
    webSetup,
    webLogin,
    webLogout,
    refreshDesktopRemoteRegistrations,
    probeDesktopRemoteHost,
    connectDesktopRemoteHost,
    disconnectDesktopRemoteHost,
    returnToLocalDesktop,
    resyncNow,
  };
});
