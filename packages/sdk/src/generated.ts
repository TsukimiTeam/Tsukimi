// Generated from schemas/openapi.json; SHA-256 71b080f691b79568c0a58f0c68769e7b63010c7b1fd832484068d0fa7983a261
import type * as Types from "@tsukimi/types";
import { withQuery, type Transport } from "./transport.js";

export class TsukimiClient {
  constructor(readonly transport: Transport) {}

  health(): Promise<Types.Health> {
    return this.transport.request<Types.Health>({ method: "GET", path: "/api/v1/health" });
  }

  capabilities(): Promise<Types.Capabilities> {
    return this.transport.request<Types.Capabilities>({ method: "GET", path: "/api/v1/capabilities" });
  }

  setup(body: Types.SetupRequest): Promise<Types.Session> {
    return this.transport.request<Types.Session>({ method: "POST", path: "/api/v1/auth/setup", body });
  }

  login(body: Types.LoginRequest): Promise<Types.Session> {
    return this.transport.request<Types.Session>({ method: "POST", path: "/api/v1/auth/login", body });
  }

  resumeSession(): Promise<Types.Session> {
    return this.transport.request<Types.Session>({ method: "GET", path: "/api/v1/auth/session" });
  }

  remoteHost(): Promise<Types.RemoteHost> {
    return this.transport.request<Types.RemoteHost>({ method: "GET", path: "/api/v1/remote/host" });
  }

  remoteSnapshot(): Promise<Types.RemoteSnapshot> {
    return this.transport.request<Types.RemoteSnapshot>({ method: "GET", path: "/api/v1/remote/snapshot" });
  }

  remoteInstances(): Promise<Types.RemoteSnapshot> {
    return this.transport.request<Types.RemoteSnapshot>({ method: "GET", path: "/api/v1/remote/instances" });
  }

  remoteEvents(query: { after?: number; limit?: number } = {}): Promise<Types.RemoteEventPage> {
    return this.transport.request<Types.RemoteEventPage>({ method: "GET", path: withQuery("/api/v1/remote/events", query) });
  }

  listRemoteProjectDirectory(id: string, body: Types.RemoteDirectoryInput, idempotencyKey: string): Promise<Types.RemoteDirectory> {
    return this.transport.request<Types.RemoteDirectory>({ method: "POST", path: `/api/v1/remote/instances/${encodeURIComponent(id)}/files/list`, body, idempotencyKey });
  }

  remoteAccounts(): Promise<Types.RemoteAccountList> {
    return this.transport.request<Types.RemoteAccountList>({ method: "GET", path: "/api/v1/remote/accounts" });
  }

  createRemoteAccount(username: string, body: Types.RemoteAccountCreate, idempotencyKey: string): Promise<Types.RemoteAccount> {
    return this.transport.request<Types.RemoteAccount>({ method: "POST", path: `/api/v1/remote/accounts/${encodeURIComponent(username)}`, body, idempotencyKey });
  }

  updateRemoteAccount(username: string, body: Types.RemoteAccountUpdate, idempotencyKey: string): Promise<Types.RemoteAccount> {
    return this.transport.request<Types.RemoteAccount>({ method: "PUT", path: `/api/v1/remote/accounts/${encodeURIComponent(username)}`, body, idempotencyKey });
  }

  remoteAudit(query: { after?: number; limit?: number } = {}): Promise<Types.RemoteAuditPage> {
    return this.transport.request<Types.RemoteAuditPage>({ method: "GET", path: withQuery("/api/v1/remote/audit", query) });
  }

  settings(): Promise<Types.Settings> {
    return this.transport.request<Types.Settings>({ method: "GET", path: "/api/v1/settings" });
  }

  updateSettings(body: Types.SettingsPatch, idempotencyKey: string): Promise<Types.Settings> {
    return this.transport.request<Types.Settings>({ method: "PUT", path: "/api/v1/settings", body, idempotencyKey });
  }

  instances(query: { after?: number; limit?: number } = {}): Promise<Types.InstancePage> {
    return this.transport.request<Types.InstancePage>({ method: "GET", path: withQuery("/api/v1/instances", query) });
  }

  registerInstance(body: Types.InstanceInput, idempotencyKey: string): Promise<Types.Instance> {
    return this.transport.request<Types.Instance>({ method: "POST", path: "/api/v1/instances", body, idempotencyKey });
  }

  instance(id: string): Promise<Types.Instance> {
    return this.transport.request<Types.Instance>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}` });
  }

  tasks(query: { after?: number; limit?: number } = {}): Promise<Types.TaskPage> {
    return this.transport.request<Types.TaskPage>({ method: "GET", path: withQuery("/api/v1/tasks", query) });
  }

  task(id: string): Promise<Types.Task> {
    return this.transport.request<Types.Task>({ method: "GET", path: `/api/v1/tasks/${encodeURIComponent(id)}` });
  }

  createProbe(body: Types.ProbeInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/tasks/probe", body, idempotencyKey });
  }

  cancelTask(id: string, body: Types.Empty, idempotencyKey: string): Promise<Types.Task> {
    return this.transport.request<Types.Task>({ method: "POST", path: `/api/v1/tasks/${encodeURIComponent(id)}/cancel`, body, idempotencyKey });
  }

  retryTask(id: string, body: Types.Empty, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/tasks/${encodeURIComponent(id)}/retry`, body, idempotencyKey });
  }

  events(query: { after?: number; limit?: number } = {}): Promise<Types.EventPage> {
    return this.transport.request<Types.EventPage>({ method: "GET", path: withQuery("/api/v1/events", query) });
  }

  snapshot(): Promise<Types.Snapshot> {
    return this.transport.request<Types.Snapshot>({ method: "GET", path: "/api/v1/snapshot" });
  }

  logout(body: Types.Empty): Promise<Types.Ok> {
    return this.transport.request<Types.Ok>({ method: "POST", path: "/api/v1/auth/logout", body });
  }

  runtimeCatalog(): Promise<Types.RuntimeCatalog> {
    return this.transport.request<Types.RuntimeCatalog>({ method: "GET", path: "/api/v1/runtimes/catalog" });
  }

  runtimePlatform(): Promise<Types.PlatformReport> {
    return this.transport.request<Types.PlatformReport>({ method: "GET", path: "/api/v1/runtimes/platform" });
  }

  runtimes(query: { after?: number; limit?: number } = {}): Promise<Types.RuntimePage> {
    return this.transport.request<Types.RuntimePage>({ method: "GET", path: withQuery("/api/v1/runtimes", query) });
  }

  runtime(id: string): Promise<Types.Runtime> {
    return this.transport.request<Types.Runtime>({ method: "GET", path: `/api/v1/runtimes/${encodeURIComponent(id)}` });
  }

  planRuntimes(body: Types.RuntimePlanInput, idempotencyKey: string): Promise<Types.RuntimePlan> {
    return this.transport.request<Types.RuntimePlan>({ method: "POST", path: "/api/v1/runtimes/plan", body, idempotencyKey });
  }

  installRuntimes(body: Types.RuntimeInstallInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/runtimes/install", body, idempotencyKey });
  }

  importRuntime(body: Types.RuntimeImportInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/runtimes/import", body, idempotencyKey });
  }

  registerRuntime(body: Types.RuntimeRegisterInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/runtimes/register", body, idempotencyKey });
  }

  checkRuntimeHealth(id: string, body: Types.RuntimeActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/runtimes/${encodeURIComponent(id)}/health`, body, idempotencyKey });
  }

  repairRuntime(id: string, body: Types.RuntimeActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/runtimes/${encodeURIComponent(id)}/repair`, body, idempotencyKey });
  }

  uninstallRuntime(id: string, body: Types.RuntimeActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/runtimes/${encodeURIComponent(id)}/uninstall`, body, idempotencyKey });
  }

  exportRuntime(id: string, body: Types.RuntimeActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/runtimes/${encodeURIComponent(id)}/export`, body, idempotencyKey });
  }

  runtimeBindings(): Promise<Types.RuntimeBindings> {
    return this.transport.request<Types.RuntimeBindings>({ method: "GET", path: "/api/v1/runtime-bindings" });
  }

  updateRuntimeBindings(body: Types.RuntimeBindingsInput, idempotencyKey: string): Promise<Types.RuntimeBindings> {
    return this.transport.request<Types.RuntimeBindings>({ method: "PUT", path: "/api/v1/runtime-bindings", body, idempotencyKey });
  }

  instanceRuntimeBindings(id: string): Promise<Types.RuntimeBindings> {
    return this.transport.request<Types.RuntimeBindings>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/bindings` });
  }

  updateInstanceRuntimeBindings(id: string, body: Types.RuntimeBindingsInput, idempotencyKey: string): Promise<Types.RuntimeBindings> {
    return this.transport.request<Types.RuntimeBindings>({ method: "PUT", path: `/api/v1/instances/${encodeURIComponent(id)}/bindings`, body, idempotencyKey });
  }

  networkSettings(): Promise<Types.NetworkConfiguration> {
    return this.transport.request<Types.NetworkConfiguration>({ method: "GET", path: "/api/v1/network/settings" });
  }

  updateNetworkSettings(body: Types.NetworkConfiguration, idempotencyKey: string): Promise<Types.NetworkConfiguration> {
    return this.transport.request<Types.NetworkConfiguration>({ method: "PUT", path: "/api/v1/network/settings", body, idempotencyKey });
  }

  ownerState(): Promise<Types.OwnerState> {
    return this.transport.request<Types.OwnerState>({ method: "GET", path: "/api/v1/owner/state" });
  }

  shutdownOwner(body: Types.OwnerShutdownInput, idempotencyKey: string): Promise<Types.OwnerStopping> {
    return this.transport.request<Types.OwnerStopping>({ method: "POST", path: "/api/v1/owner/shutdown", body, idempotencyKey });
  }

  inspectInstance(body: Types.InspectInstanceInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/instances/inspect", body, idempotencyKey });
  }

  importInstance(body: Types.ImportInstanceInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/instances/import", body, idempotencyKey });
  }

  planInstance(body: Types.InstancePlanInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/instances/plan", body, idempotencyKey });
  }

  installInstance(body: Types.ApplyPlanInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/instances/install", body, idempotencyKey });
  }

  startInstance(id: string, body: Types.InstanceActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/start`, body, idempotencyKey });
  }

  stopInstance(id: string, body: Types.InstanceActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/stop`, body, idempotencyKey });
  }

  restartInstance(id: string, body: Types.InstanceActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/restart`, body, idempotencyKey });
  }

  forgetInstance(id: string, body: Types.InstanceActionInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/forget`, body, idempotencyKey });
  }

  instanceConfiguration(id: string): Promise<Types.InstanceConfiguration> {
    return this.transport.request<Types.InstanceConfiguration>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/configuration` });
  }

  updateInstanceConfiguration(id: string, body: Types.ConfigurationInput, idempotencyKey: string): Promise<Types.InstanceConfiguration> {
    return this.transport.request<Types.InstanceConfiguration>({ method: "PUT", path: `/api/v1/instances/${encodeURIComponent(id)}/configuration`, body, idempotencyKey });
  }

  instanceBridge(id: string): Promise<Types.InstanceBridge> {
    return this.transport.request<Types.InstanceBridge>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/bridge` });
  }

  configureInstanceBridge(id: string, body: Types.BridgeConfigureInput, idempotencyKey: string): Promise<Types.BridgeConfiguration> {
    return this.transport.request<Types.BridgeConfiguration>({ method: "PUT", path: `/api/v1/instances/${encodeURIComponent(id)}/bridge`, body, idempotencyKey });
  }

  instanceBridgeHistory(id: string, query: { after?: number; limit?: number } = {}): Promise<Types.BridgeHistoryPage> {
    return this.transport.request<Types.BridgeHistoryPage>({ method: "GET", path: withQuery(`/api/v1/instances/${encodeURIComponent(id)}/bridge/history`, query) });
  }

  pluginCatalog(): Promise<Types.PluginCatalog> {
    return this.transport.request<Types.PluginCatalog>({ method: "GET", path: "/api/v1/plugins/catalog" });
  }

  marketPlugins(query: { after?: number; limit?: number; search?: string; category?: string; source?: string; type?: "git" | "javascript"; verified?: "true" | "false"; installed?: "true" | "false"; favorite?: "true" | "false"; trustMode?: "repository" | "branch" | "commit" | "file_hash"; framework?: "miao" | "trss" | "unknown" } = {}): Promise<Types.MarketPage> {
    return this.transport.request<Types.MarketPage>({ method: "GET", path: withQuery("/api/v1/plugins/market", query) });
  }

  marketPlugin(id: string): Promise<Types.MarketItem> {
    return this.transport.request<Types.MarketItem>({ method: "GET", path: `/api/v1/plugins/market/items/${encodeURIComponent(id)}` });
  }

  pluginProtection(query: { after?: number; limit?: number } = {}): Promise<Types.PluginProtectionStatus> {
    return this.transport.request<Types.PluginProtectionStatus>({ method: "GET", path: withQuery("/api/v1/plugins/market/protection", query) });
  }

  updatePluginProtection(body: Types.PluginProtectionSettings, idempotencyKey: string): Promise<Types.PluginProtectionSettings> {
    return this.transport.request<Types.PluginProtectionSettings>({ method: "PUT", path: "/api/v1/plugins/market/protection", body, idempotencyKey });
  }

  pluginProtectionAction(body: Types.PluginProtectionAction, idempotencyKey: string): Promise<Types.PluginProtectionReceipt> {
    return this.transport.request<Types.PluginProtectionReceipt>({ method: "POST", path: "/api/v1/plugins/market/protection/action", body, idempotencyKey });
  }

  marketSources(): Promise<Types.MarketSources> {
    return this.transport.request<Types.MarketSources>({ method: "GET", path: "/api/v1/plugins/market/sources" });
  }

  setMarketSource(body: Types.MarketSourceInput, idempotencyKey: string): Promise<Types.MarketId> {
    return this.transport.request<Types.MarketId>({ method: "PUT", path: "/api/v1/plugins/market/sources", body, idempotencyKey });
  }

  syncMarketSource(body: Types.MarketSourceAction, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/plugins/market/sync", body, idempotencyKey });
  }

  resolveMarketTarget(body: Types.MarketTargetInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/plugins/market/resolve", body, idempotencyKey });
  }

  planMarketPluginChange(id: string, body: Types.MarketChangeInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/market-plugins/plan`, body, idempotencyKey });
  }

  applyMarketPluginChange(id: string, body: Types.ProjectPlanApply, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/market-plugins/apply`, body, idempotencyKey });
  }

  removeMarketSource(body: Types.MarketSourceAction, idempotencyKey: string): Promise<Types.MarketId> {
    return this.transport.request<Types.MarketId>({ method: "POST", path: "/api/v1/plugins/market/remove-source", body, idempotencyKey });
  }

  clearMarketCache(body: Types.MarketSourceAction, idempotencyKey: string): Promise<Types.MarketId> {
    return this.transport.request<Types.MarketId>({ method: "POST", path: "/api/v1/plugins/market/clear-cache", body, idempotencyKey });
  }

  addPersonalPlugin(body: Types.MarketPersonalInput, idempotencyKey: string): Promise<Types.MarketId> {
    return this.transport.request<Types.MarketId>({ method: "PUT", path: "/api/v1/plugins/market/personal", body, idempotencyKey });
  }

  setMarketPreference(body: Types.MarketPreference, idempotencyKey: string): Promise<Types.MarketId> {
    return this.transport.request<Types.MarketId>({ method: "PUT", path: "/api/v1/plugins/market/preferences", body, idempotencyKey });
  }

  scanPlugins(id: string, body: Types.PluginScanInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/plugins/scan`, body, idempotencyKey });
  }

  planPluginChange(id: string, body: Types.PluginChangeInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/plugins/plan`, body, idempotencyKey });
  }

  applyPluginChange(id: string, body: Types.ProjectPlanApply, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/plugins/apply`, body, idempotencyKey });
  }

  planDependencies(id: string, body: Types.DependencyPlanInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/dependencies/plan`, body, idempotencyKey });
  }

  applyDependencies(id: string, body: Types.ProjectPlanApply, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/dependencies/apply`, body, idempotencyKey });
  }

  guobaGrants(id: string): Promise<Types.GuobaGrants> {
    return this.transport.request<Types.GuobaGrants>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/config/guoba/grants` });
  }

  setGuobaGrant(id: string, body: Types.GuobaGrantInput, idempotencyKey: string): Promise<Types.GuobaGrantReceipt> {
    return this.transport.request<Types.GuobaGrantReceipt>({ method: "PUT", path: `/api/v1/instances/${encodeURIComponent(id)}/config/guoba/grants`, body, idempotencyKey });
  }

  guobaForm(id: string, body: Types.GuobaSelection, idempotencyKey: string): Promise<Types.GuobaForm> {
    return this.transport.request<Types.GuobaForm>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/guoba/schema`, body, idempotencyKey });
  }

  readGuobaConfig(id: string, body: Types.GuobaSelection, idempotencyKey: string): Promise<Types.GuobaConfig> {
    return this.transport.request<Types.GuobaConfig>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/guoba/read`, body, idempotencyKey });
  }

  validateGuobaConfig(id: string, body: Types.GuobaValidationInput, idempotencyKey: string): Promise<Types.GuobaValidation> {
    return this.transport.request<Types.GuobaValidation>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/guoba/validate`, body, idempotencyKey });
  }

  resolveGuobaField(id: string, body: Types.GuobaResolveInput, idempotencyKey: string): Promise<Types.GuobaResolution> {
    return this.transport.request<Types.GuobaResolution>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/guoba/resolve`, body, idempotencyKey });
  }

  saveGuobaConfig(id: string, body: Types.GuobaSaveInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/guoba/save`, body, idempotencyKey });
  }

  instanceDiagnostics(id: string): Promise<Types.InstanceDiagnostics> {
    return this.transport.request<Types.InstanceDiagnostics>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/diagnostics` });
  }

  exportInstanceDiagnostics(id: string): Promise<Types.DiagnosticReport> {
    return this.transport.request<Types.DiagnosticReport>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/diagnostics/export` });
  }

  applyDiagnosticRepair(id: string, body: Types.DiagnosticRepairInput, idempotencyKey: string): Promise<Types.DiagnosticRepairReceipt> {
    return this.transport.request<Types.DiagnosticRepairReceipt>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/diagnostics/repair`, body, idempotencyKey });
  }

  inspectLevelDb(id: string, body: Types.LevelDbInspectInput, idempotencyKey: string): Promise<Types.LevelDbInspection> {
    return this.transport.request<Types.LevelDbInspection>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/leveldb/inspect`, body, idempotencyKey });
  }

  instanceRedisStatus(id: string): Promise<Types.InstanceRedisStatus> {
    return this.transport.request<Types.InstanceRedisStatus>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/database/redis/status` });
  }

  scanInstanceRedis(id: string, body: Types.RedisScanInput, idempotencyKey: string): Promise<Types.RedisKeyPage> {
    return this.transport.request<Types.RedisKeyPage>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/redis/scan`, body, idempotencyKey });
  }

  readInstanceRedisKey(id: string, body: Types.RedisReadInput, idempotencyKey: string): Promise<Types.RedisValuePage> {
    return this.transport.request<Types.RedisValuePage>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/redis/read`, body, idempotencyKey });
  }

  previewInstanceRedisWrite(id: string, body: Types.RedisWriteChange, idempotencyKey: string): Promise<Types.RedisWritePreview> {
    return this.transport.request<Types.RedisWritePreview>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/redis/write-preview`, body, idempotencyKey });
  }

  applyInstanceRedisWrite(id: string, body: Types.RedisWriteInput, idempotencyKey: string): Promise<Types.RedisWriteReceipt> {
    return this.transport.request<Types.RedisWriteReceipt>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/redis/write`, body, idempotencyKey });
  }

  instanceResourceHistory(id: string, query: { after?: number; limit?: number; resolution?: "raw" | "hourly" } = {}): Promise<Types.ResourceHistoryPage> {
    return this.transport.request<Types.ResourceHistoryPage>({ method: "GET", path: withQuery(`/api/v1/instances/${encodeURIComponent(id)}/resource-history`, query) });
  }

  instanceRunHistory(id: string, query: { after?: number; limit?: number } = {}): Promise<Types.RunHistoryPage> {
    return this.transport.request<Types.RunHistoryPage>({ method: "GET", path: withQuery(`/api/v1/instances/${encodeURIComponent(id)}/run-history`, query) });
  }

  instanceSchedules(id: string, query: { after?: number; limit?: number } = {}): Promise<Types.SchedulePage> {
    return this.transport.request<Types.SchedulePage>({ method: "GET", path: withQuery(`/api/v1/instances/${encodeURIComponent(id)}/schedules`, query) });
  }

  createInstanceSchedule(id: string, body: Types.ScheduleInput, idempotencyKey: string): Promise<Types.InstanceSchedule> {
    return this.transport.request<Types.InstanceSchedule>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/schedules`, body, idempotencyKey });
  }

  updateInstanceSchedule(id: string, scheduleId: string, body: Types.ScheduleInput, idempotencyKey: string): Promise<Types.InstanceSchedule> {
    return this.transport.request<Types.InstanceSchedule>({ method: "PUT", path: `/api/v1/instances/${encodeURIComponent(id)}/schedules/${encodeURIComponent(scheduleId)}`, body, idempotencyKey });
  }

  instanceScheduleRuns(id: string, scheduleId: string, query: { after?: number; limit?: number } = {}): Promise<Types.ScheduleRunPage> {
    return this.transport.request<Types.ScheduleRunPage>({ method: "GET", path: withQuery(`/api/v1/instances/${encodeURIComponent(id)}/schedules/${encodeURIComponent(scheduleId)}/runs`, query) });
  }

  scanInstanceSqlite(id: string, body: Types.SqliteSensitiveApproval, idempotencyKey: string): Promise<Types.SqliteDatabaseScan> {
    return this.transport.request<Types.SqliteDatabaseScan>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/sqlite/scan`, body, idempotencyKey });
  }

  instanceSqliteSchema(id: string, body: Types.SqliteTarget, idempotencyKey: string): Promise<Types.SqliteSchema> {
    return this.transport.request<Types.SqliteSchema>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/sqlite/schema`, body, idempotencyKey });
  }

  queryInstanceSqlite(id: string, body: Types.SqliteQueryInput, idempotencyKey: string): Promise<Types.SqliteDataPage> {
    return this.transport.request<Types.SqliteDataPage>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/sqlite/query`, body, idempotencyKey });
  }

  exportInstanceSqlite(id: string, body: Types.SqliteExportInput, idempotencyKey: string): Promise<Types.SqliteExportPage> {
    return this.transport.request<Types.SqliteExportPage>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/database/sqlite/export`, body, idempotencyKey });
  }

  listInstanceSqliteBackups(id: string, body: Types.SqliteSensitiveApproval, idempotencyKey: string): Promise<Types.SqliteBackupList> {
    return this.transport.request<Types.SqliteBackupList>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/backups/sqlite/list`, body, idempotencyKey });
  }

  createInstanceSqliteBackup(id: string, body: Types.SqliteBackupInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/backups/sqlite/create`, body, idempotencyKey });
  }

  previewInstanceSqliteRestore(id: string, body: Types.SqliteRestoreTarget, idempotencyKey: string): Promise<Types.SqliteRestorePreview> {
    return this.transport.request<Types.SqliteRestorePreview>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/backups/sqlite/preview`, body, idempotencyKey });
  }

  restoreInstanceSqliteBackup(id: string, body: Types.SqliteRestoreInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/backups/sqlite/restore`, body, idempotencyKey });
  }

  listInstanceSnapshots(id: string, body: Types.SqliteSensitiveApproval, idempotencyKey: string): Promise<Types.InstanceSnapshotList> {
    return this.transport.request<Types.InstanceSnapshotList>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/backups/instance/list`, body, idempotencyKey });
  }

  createInstanceSnapshot(id: string, body: Types.InstanceSnapshotInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/backups/instance/create`, body, idempotencyKey });
  }

  restoreInstanceSnapshot(id: string, body: Types.InstanceSnapshotRestoreInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/backups/instance/restore`, body, idempotencyKey });
  }

  migrationTarget(): Promise<Types.MigrationTarget> {
    return this.transport.request<Types.MigrationTarget>({ method: "GET", path: "/api/v1/migrations/target" });
  }

  exportInstanceMigration(id: string, body: Types.MigrationExportInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/migration/export`, body, idempotencyKey });
  }

  instanceMigrationTicket(id: string, body: Types.SqliteSensitiveApproval, idempotencyKey: string): Promise<Types.MigrationTicket> {
    return this.transport.request<Types.MigrationTicket>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/migration/ticket`, body, idempotencyKey });
  }

  importInstanceMigration(body: Types.MigrationImportInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/migrations/import", body, idempotencyKey });
  }

  activateInstanceMigration(id: string, body: Types.MigrationActivateInput, idempotencyKey: string): Promise<Types.MigrationActivated> {
    return this.transport.request<Types.MigrationActivated>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/migration/activate`, body, idempotencyKey });
  }

  frameworkConfigProfile(id: string): Promise<Types.FrameworkConfigProfile> {
    return this.transport.request<Types.FrameworkConfigProfile>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/config/profile` });
  }

  readConfigDocument(id: string, body: Types.ConfigDocumentTarget, idempotencyKey: string): Promise<Types.ConfigDocument> {
    return this.transport.request<Types.ConfigDocument>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/files/read`, body, idempotencyKey });
  }

  previewConfigDocument(id: string, body: Types.ConfigDocumentEdit, idempotencyKey: string): Promise<Types.ConfigDocumentPreview> {
    return this.transport.request<Types.ConfigDocumentPreview>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/files/preview`, body, idempotencyKey });
  }

  writeConfigDocument(id: string, body: Types.ConfigDocumentWrite, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/files/write`, body, idempotencyKey });
  }

  configDocumentHistory(id: string, body: Types.ConfigDocumentTarget, idempotencyKey: string): Promise<Types.ConfigDocumentHistory> {
    return this.transport.request<Types.ConfigDocumentHistory>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/files/history`, body, idempotencyKey });
  }

  restoreConfigDocument(id: string, body: Types.ConfigDocumentRestore, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/config/files/restore`, body, idempotencyKey });
  }

  instanceProcess(id: string): Promise<Types.InstanceProcess> {
    return this.transport.request<Types.InstanceProcess>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/process` });
  }

  instanceMetrics(id: string): Promise<Types.InstanceMetrics> {
    return this.transport.request<Types.InstanceMetrics>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/metrics` });
  }

  instanceLogs(id: string, query: { after?: number; limit?: number } = {}): Promise<Types.InstanceLogPage> {
    return this.transport.request<Types.InstanceLogPage>({ method: "GET", path: withQuery(`/api/v1/instances/${encodeURIComponent(id)}/logs`, query) });
  }

  sendTerminalInput(id: string, body: Types.TerminalInput, idempotencyKey: string): Promise<Types.TerminalInputReceipt> {
    return this.transport.request<Types.TerminalInputReceipt>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/terminal/input`, body, idempotencyKey });
  }

  resizeTerminal(id: string, body: Types.ResizeInput, idempotencyKey: string): Promise<Types.TerminalSession> {
    return this.transport.request<Types.TerminalSession>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/terminal/resize`, body, idempotencyKey });
  }

  listInstanceFiles(id: string, body: Types.FileListInput, idempotencyKey: string): Promise<Types.FileList> {
    return this.transport.request<Types.FileList>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/files/list`, body, idempotencyKey });
  }

  readInstanceFile(id: string, body: Types.FileReadInput, idempotencyKey: string): Promise<Types.FileReadResult> {
    return this.transport.request<Types.FileReadResult>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/files/read`, body, idempotencyKey });
  }

  writeInstanceFile(id: string, body: Types.FileWriteInput, idempotencyKey: string): Promise<Types.FileDigest> {
    return this.transport.request<Types.FileDigest>({ method: "POST", path: `/api/v1/instances/${encodeURIComponent(id)}/files/write`, body, idempotencyKey });
  }

  probeNetwork(body: Types.NetworkProbeInput, idempotencyKey: string): Promise<Types.TaskAccepted> {
    return this.transport.request<Types.TaskAccepted>({ method: "POST", path: "/api/v1/network/probe", body, idempotencyKey });
  }

  instanceIsolation(id: string): Promise<Types.InstanceIsolation> {
    return this.transport.request<Types.InstanceIsolation>({ method: "GET", path: `/api/v1/instances/${encodeURIComponent(id)}/isolation` });
  }

  updateInstanceIsolation(id: string, body: Types.IsolationInput, idempotencyKey: string): Promise<Types.InstanceIsolation> {
    return this.transport.request<Types.InstanceIsolation>({ method: "PUT", path: `/api/v1/instances/${encodeURIComponent(id)}/isolation`, body, idempotencyKey });
  }

  isolationCapabilities(): Promise<Types.IsolationCapabilities> {
    return this.transport.request<Types.IsolationCapabilities>({ method: "GET", path: "/api/v1/isolation/capabilities" });
  }
}
