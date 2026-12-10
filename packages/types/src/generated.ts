// Generated from schemas/openapi.json; SHA-256 71b080f691b79568c0a58f0c68769e7b63010c7b1fd832484068d0fa7983a261
export type JsonValue = null | boolean | number | string | Array<JsonValue> | { [key: string]: JsonValue; };

export type Health = { "status": "ok"; "protocolVersion": 1; "version": string; };

export type BridgeConfigureInput = { "revision": number; "action": "install" | "enable" | "disable" | "revoke" | "uninstall" | "rollback" | "monitoring"; "confirmed": true; "advancedMonitoring"?: boolean; };

export type BridgeConfiguration = { "revision": number; "artifactSha256": string | null; "version": string | null; "previousSha256": string | null; "enabled": boolean; "advancedMonitoring": boolean; };

export type Sha256 = string;

export type GitObjectId = string;

export type PluginId = string;

export type PluginAction = "install" | "update" | "disable" | "enable" | "uninstall" | "rollback";

export type PluginDiskState = "enabled" | "disabled" | "retained" | "uninstalled";

export type PluginCatalogVersion = { "commit": GitObjectId; "tree": GitObjectId; "version": string | null; "dependencies": { [key: string]: string; }; "lifecycleScripts": Array<string>; "licenseBlob": GitObjectId | null; };

export type PluginCatalogItem = { "id": PluginId; "name": string; "directory": string; "repository": string; "frameworks": Array<"trss" | "miao">; "license": string | null; "versions": Array<PluginCatalogVersion>; "category": string; "checkoutAvailable": boolean; "reason": string | null; "reviewedOn": string; "redistributionAllowed": false; };

export type PluginCatalog = { "source": "bundled_reviewed"; "items": Array<PluginCatalogItem>; "customSourcesSupported": false; "thirdPartyIndexesSupported": false; };

export type PluginProtectionFinding = { "id": Sha256; "advisoryId": string; "registryId": string; "pluginName": string; "instanceId": string | null; "instanceName": string | null; "path": string; "version": string; "state": "blocked" | "detected" | "identity_required" | "waiting_for_stop" | "manual_review" | "moving" | "quarantined" | "restoring" | "restored"; "reason": string; "evidence": string; "acknowledged": boolean; "withdrawn": boolean; "updatedAt": number; };

export type PluginProtectionSettings = { "automatic": boolean; };

export type PluginProtectionStatus = { "automatic": boolean; "registryConfigured": boolean; "items": Array<PluginProtectionFinding>; "cursor": number; "hasMore": boolean; };

export type PluginProtectionAction = { "id": Sha256; "action": "acknowledge" | "quarantine" | "stop_and_quarantine" | "restore"; "confirmed": true; };

export type PluginProtectionReceipt = { "id": Sha256; "taskId": string | null; };

export type MarketId = { "id": string; };

export type MarketLink = { "text": string; "url": string; };

export type MarketCoordinate = { "repository": string; "reference": string | null; "path": string | null; };

export type MarketOrigin = { "source": string; "file": string; "revision": string | null; };

export type MarketTrust = { "state": "unverified" | "verified" | "outdated" | "revoked" | "unknown" | "expired"; "mode": "repository" | "branch" | "commit" | "file_hash" | null; "recordId": string | null; "records": Array<JsonValue>; "revocations": Array<JsonValue>; };

export type MarketItem = { "id": Sha256; "name": string; "description": string; "authors": Array<MarketLink>; "homepage": string | null; "targets": Array<MarketLink>; "coordinate": MarketCoordinate | null; "type": "git" | "javascript"; "categories": Array<string>; "origins": Array<MarketOrigin>; "discontinued": boolean; "fieldSource": string; "fieldSources": JsonValue; "metadata": MarketMetadata; "catalogId": string | null; "installable": boolean; "installReason": string | null; "conflicts": Array<JsonValue>; "installations": Array<MarketInstallation>; "favorite": boolean; "personalTrust": boolean; "note": string | null; "trust": MarketTrust; "pluginSources"?: Array<PluginSource>; };

export type MarketCompatibility = { "framework": string; "version": string | null; "node": string | null; "os": string | null; "arch": string | null; "source": string; "tested": boolean; };

export type MarketMetadata = { "environment": Array<MarketCompatibility>; "installNotes": string; "risks": Array<string>; "mirrors": Array<string>; "compatibilityNotes": Array<string>; "icon": string | null; "defaultBranch": string | null; "tag": string | null; "commit": string | null; "sha256": string | null; "dependencies": { [key: string]: string; } | null; };

export type MarketInstallation = { "instanceId": ManagedId; "receipt": JsonValue; "recordedAt": number; };

export type MarketTargetInput = { "id": Sha256; "versionKind": "latest" | "branch" | "tag" | "commit"; "version"?: string | null; "confirmed": true; "sourceId"?: string | null; };

export type MarketVersion = { "kind": "branch" | "tag"; "name": string; "commit": GitObjectId; };

export type MarketTarget = { "id": Sha256; "coordinate": MarketCoordinate; "commit": string | null; "branch": string | null; "sha256": string | null; "versions": Array<MarketVersion>; "preview": string | null; "previewTruncated": boolean; "trust": MarketTrust; "resolvedAt": number; "warnings": Array<string>; "repositoryId": string | null; "ownerId": string | null; "sourceId"?: string | null; };

export type MarketChangeInput = { "marketId": Sha256; "action": PluginAction; "versionKind"?: "latest" | "branch" | "tag" | "commit" | null; "version"?: string | null; "snapshotId"?: ManagedId | null; "directory"?: string | null; "mirror"?: string | null; "installDependencies": boolean; "trustedOnly": boolean; "confirmed": true; "confirmedUnknownCompatibility": boolean; "sourceId"?: string | null; };

export type MarketChangeReview = { "marketId": Sha256; "coordinate": MarketCoordinate; "type": "git" | "javascript"; "change": JsonValue; "target": MarketTarget | null; "mirror": string | null; "installDependencies": boolean; "trustedOnly": boolean; "compatibility": "unknown"; "dependencyTrustInherited": false; "sourceId"?: string | null; };

export type MarketChangePlan = { "planId": ManagedId; "expiresAt": number; "runtimeIds": { [key: string]: string; }; "review": MarketChangeReview; };

export type MarketReceipt = { "operationId": ManagedId; "pluginId": string; "marketId": Sha256; "action": PluginAction; "state": PluginDiskState; "commit": string | null; "sha256"?: string; "actualSource"?: string; "path": string; "snapshotId": string | null; "scriptsExecuted": false; "dataRetained": true; "runtimeState": "not_observed"; "requiresRestart": true; "trust": MarketTrust; "dependencyStatus": "not_requested" | "not_required" | "manual_required" | "installed_frozen"; "sourceId"?: string | null; "coordinate"?: MarketCoordinate; };

export type MarketPage = { "cursor": number; "hasMore": boolean; "items": Array<MarketItem>; };

export type MarketDoc = { "file": string; "url": string | null; "revision": string; "sha256": Sha256; "syncedAt": number; "diagnostics": JsonValue; };

export type MarketSource = { "id": string; "kind": "guoba" | "json" | "maintainer" | "personal"; "location": string; "branch": string; "channel": "auto" | "github" | "gitee"; "enabled": boolean; "ttlSeconds": number; "count": number; "lastAttempt": number | null; "lastSuccess": number | null; "error": string | null; "documents": Array<MarketDoc>; };

export type MarketSources = { "items": Array<MarketSource>; "registryConfigured": boolean; };

export type MarketSourceInput = { "id"?: string | null; "kind": "guoba" | "json"; "location": string; "branch": string; "channel": "auto" | "github" | "gitee"; "enabled": boolean; "ttlSeconds": number; "confirmed": true; };

export type MarketSourceAction = { "sourceId": string; "confirmed": true; };

export type MarketPersonalInput = { "name": string; "url": string; "javascript": boolean; "description": string; "categories": Array<string>; "confirmed": true; };

export type MarketPreference = { "id": Sha256; "favorite": boolean; "personalTrust": boolean; "note": string; };

export type PluginScanInput = { "confirmed": true; };

export type DiskPlugin = { "id": string; "path": string; "kind": string; "state": PluginDiskState; "managed": boolean; "loaderCandidate": boolean | null; "runtimeState": "not_observed" | "unknown" | "loaded" | "failed"; "packageName": string | null; "version": string | null; "repository": string | null; "branch": string | null; "commit": string | null; "dirty": boolean | null; "sha256"?: string | null; "dependencies": Array<string>; "lifecycleScripts": Array<string>; "guobaSupportFile": string | null; "guobaSupportSha256": Sha256 | null; "snapshotId": ManagedId | null; "issues": Array<string>; };

export type PluginInventory = { "items": Array<DiskPlugin>; "bridgeFresh": boolean; };

export type PluginChangeInput = { "pluginId": PluginId; "action": PluginAction; "commit"?: GitObjectId | null; "snapshotId"?: ManagedId | null; };

export type ProjectPlanApply = { "planId": ManagedId; "confirmed": true; };

export type PluginChangeReview = { "operationId": ManagedId; "request": PluginChangeInput; "framework": "trss" | "miao"; "target": string; "repository": string; "source": PluginCatalogVersion | null; "requiresGit": boolean; "warnings": Array<string>; };

export type PluginChangePlan = { "planId": ManagedId; "expiresAt": number; "runtimeIds": { [key: string]: ManagedId; }; "review": PluginChangeReview; };

export type PluginChangeReceipt = { "operationId": ManagedId; "pluginId": PluginId; "action": PluginAction; "state": PluginDiskState; "commit": GitObjectId; "path": string; "snapshotId": ManagedId | null; "scriptsExecuted": false; "dataRetained": boolean; };

export type DependencyMode = "offline" | "officialRegistry";

export type DependencyPlanInput = { "mode": DependencyMode; "packagePath"?: ProjectRelativePath | null; };

export type DependencyChangeReview = { "revision": Sha256; "scope": "root" | "workspace" | "plugin"; "mode": DependencyMode; "packagePath": string | null; "packages": Array<string>; "packageManager": string; "nodeVersion": string; "pnpmVersion": string; "lockfileSha256": Sha256; "registryPackages": number; "lifecycleScripts": Array<string>; "warnings": Array<string>; };

export type DependencyChangePlan = { "planId": ManagedId; "expiresAt": number; "runtimeIds": { [key: string]: ManagedId; }; "review": DependencyChangeReview; };

export type DependencyInstallReceipt = { "planRevision": Sha256; "lockfileSha256": Sha256; "installedPaths": Array<string>; "scriptsExecuted": false; "reused": boolean; };

export type GuobaGrant = { "pluginId": PluginId; "sha256": Sha256; "allowSecrets": boolean; };

export type GuobaGrants = { "items": Array<GuobaGrant>; };

export type GuobaGrantInput = { "pluginId": PluginId; "sha256": Sha256; "confirmed": true; "allowSecrets": boolean; "confirmedSensitive": boolean; "enabled": boolean; };

export type GuobaGrantReceipt = { "pluginId": PluginId; "sha256": Sha256; "enabled": boolean; "allowSecrets": boolean; };

export type GuobaSelection = { "pluginId": PluginId; };

export type GuobaFieldId = string;

export type GuobaJson = null | boolean | number | string | Array<GuobaJson> | { [key: string]: GuobaJson; };

export type GuobaValues = { [key: string]: GuobaJson; };

export type GuobaChanges = { [key: string]: GuobaJson; };

export type GuobaValidationInput = { "pluginId": PluginId; "changes": GuobaChanges; };

export type GuobaTarget = "options" | "visible" | "required" | "validator";

export type GuobaResolveInput = { "pluginId": PluginId; "changes": GuobaChanges; "field": GuobaFieldId; "target": GuobaTarget; };

export type GuobaSaveInput = { "pluginId": PluginId; "changes": GuobaChanges; "revision": Sha256; "confirmed": true; "confirmedSensitive": boolean; };

export type GuobaOption = { "label": string; "value": string | number | boolean; "disabled": boolean; };

export type GuobaField = { "id": GuobaFieldId | null; "component": "input" | "textarea" | "number" | "password" | "switch" | "select" | "multi-select" | "radio" | "array" | "object" | "group" | "color" | "slider" | "date" | "unsupported"; "label": string; "description": string | null; "link": string | null; "defaultValue": GuobaJson; "sensitive": boolean; "readOnly": boolean; "visible": boolean; "required": boolean; "options": Array<GuobaOption> | null; "dynamic": Array<GuobaTarget>; "dependsOn": Array<GuobaFieldId>; "constraints": { "min": number | null; "max": number | null; "step": number | null; "minLength": number | null; "maxLength": number | null; }; "unsupportedReason": string | null; };

export type GuobaForm = { "version": 1; "plugin": { "id": PluginId; "title": string; "description": string | null; "link": string | null; }; "fields": Array<GuobaField>; "writable": boolean; };

export type GuobaConfig = { "values": GuobaValues; "masked": Array<GuobaFieldId>; "revision": Sha256; };

export type GuobaValidation = { "valid": boolean; "issues": Array<{ "field": GuobaFieldId; "code": "unknown_field" | "read_only" | "sensitive_structure" | "secret_authorization" | "hidden" | "required" | "type" | "range" | "step" | "option" | "format" | "length" | "validator"; }>; };

export type GuobaResolution = { "field": GuobaFieldId; "target": GuobaTarget; "value": boolean | Array<GuobaOption>; };

export type GuobaSaveReceipt = { "status": "saved"; "restart": "unknown"; };

export type ConfigEditReceipt = { "sha256": Sha256; "backupId": ManagedId | null; "changed": boolean; "editMode": "text"; };

export type ConfigDocumentTarget = { "path": string; "confirmedSensitive": true; };

export type ConfigDocumentEdit = { "path": string; "confirmedSensitive": true; "expectedSha256": string; "content": string; "allowFormatChange": boolean; };

export type ConfigDocumentWrite = { "confirmed": true; "edit": ConfigDocumentEdit; };

export type ConfigDocumentRestore = { "confirmed": true; "confirmedSensitive": true; "backupId": string; "expectedSha256": string; };

export type ConfigTextFormat = { "encoding": "utf-8"; "utf8Bom": boolean; "lineEndings": "crlf" | "lf" | "cr" | "none" | "mixed"; };

export type ConfigDocument = { "path": string; "syntax": "yaml" | "json" | "toml"; "editMode": "text"; "content": string; "sha256": string; "format": ConfigTextFormat; "syntaxValid": boolean; };

export type ConfigDocumentPreview = { "editMode": "text"; "previousSha256": string; "sha256": string; "previousFormat": ConfigTextFormat; "format": ConfigTextFormat; "changed": boolean; };

export type ConfigDocumentBackup = { "backupId": string; "sha256": string; "replacementSha256": string; "applied": boolean; "createdAt": number; };

export type ConfigDocumentHistory = { "items": Array<ConfigDocumentBackup>; };

export type FrameworkConfigField = { "path": string; "key": string; "category": "logging" | "browser" | "owners" | "basic" | "groups" | "redis" | "adapter"; "kind": "log_level" | "nullable_integer" | "nullable_string" | "account_list" | "boolean" | "integer" | "port"; "description": string; "default": string | boolean | number | null; "value": string | boolean | number | null; "source": "override" | "default" | "missing"; "valid": boolean | null; "sensitive": boolean; "activation": "unknown" | "restart_required"; };

export type DiagnosticCheck = { "id": "node" | "pnpm" | "git" | "redis" | "browser" | "fonts" | "abi" | "nativeModules" | "projectAccess" | "configuration" | "disk" | "port" | "databaseOwner" | "process" | "bridge" | "logs" | "proxy" | "mirrors"; "status": "ok" | "issue" | "unknown"; "code": string; "confidence": "verified" | "observed" | "recorded" | "unknown"; "evidence": boolean | number | null; "suggestion": "reviewRuntimeInventory" | "reviewNativeModuleCompatibility" | "reviewProjectAccess" | "reviewProjectConfiguration" | "reviewStorageCapacity" | "useAutomaticManagedDatabasePort" | "reviewSupervisorState" | "reviewBridgeConnectivity" | "reviewLogsLocally" | "reviewNetworkSettings" | null; };

export type DiagnosticReport = { "schemaVersion": 1; "capturedAt": number; "checks": Array<DiagnosticCheck>; };

export type DiagnosticRepairPlan = { "action": "useAutomaticManagedDatabasePort"; "expectedRevision": number; "expiresAt": number; "currentPort": number; "proposedPort": 0; "token": string; };

export type InstanceDiagnostics = { "report": DiagnosticReport; "repairPlan": DiagnosticRepairPlan | null; };

export type DiagnosticRepairInput = { "expectedRevision": number; "expiresAt": number; "token": string; "confirmed": true; };

export type DiagnosticRepairReceipt = { "action": "useAutomaticManagedDatabasePort"; "revision": number; "port": 0; };

export type LevelDbInspectInput = { "path": string; };

export type LevelDbInspection = { "layout": "leveldbManifestPointer"; "lockState": "busy" | "notObserved" | "unknown"; "lockEvidence": "windowsSharingConflict" | "posixRecordLock" | "noConflictAtProbeTime" | "lockFileUnavailable"; "access": "inspectionOnly"; };

export type InstanceRedisStatus = { "provider": "redis"; "ownership": "managed" | "external" | "disabled"; "state": "online" | "offline" | "unreachable" | "unsupported" | "disabled"; "reason": "notRunning" | "healthFailed" | "platformNotVerified" | "externalOwnership" | "databaseDisabled" | null; "observedAt": number; "info": RedisInfo | null; };

export type RedisInfo = { "version": string; "port": number; "pid": number; "uptimeSeconds": number; "memory": { "usedBytes": number; "peakBytes": number; "residentBytes": number; "limitBytes": number; }; "clients": { "connected": number; "blocked": number; }; "persistence": { "loading": boolean; "rdbSaveInProgress": boolean; "rdbLastSaveOk": boolean; "rdbLastSaveAtSeconds": number; "rdbChangesSinceLastSave": number; "aofEnabled": boolean; "aofRewriteInProgress": boolean; "aofLastWriteOk": boolean | null; }; "databases": Array<{ "index": RedisDatabaseIndex; "keys": number; "expiringKeys": number; }>; };

export type RedisDatabaseIndex = number;

export type RedisCursor = string | null;

export type RedisKeyHex = string;

export type RedisScanInput = { "database"?: RedisDatabaseIndex; "cursor"?: RedisCursor; "limit"?: number; };

export type RedisReadInput = { "database"?: RedisDatabaseIndex; "cursor"?: RedisCursor; "limit"?: number; "keyHex": RedisKeyHex; };

export type RedisKey = { "keyHex": RedisKeyHex; "keyType": "none" | "string" | "hash" | "list" | "set" | "zset" | "unsupported"; "ttlMilliseconds": string; };

export type RedisKeyPage = { "database": RedisDatabaseIndex; "keys": Array<RedisKey>; "omittedEntries": number; "nextCursor": RedisCursor; };

export type RedisValuePage = { "database": RedisDatabaseIndex; "key": RedisKey; "entries": Array<{ "fieldHex": string | null; "valueHex": string; "score": string | null; }>; "omittedEntries": number; "nextCursor": RedisCursor; };

export type RedisWriteChange = { "database"?: RedisDatabaseIndex; "keyHex": RedisKeyHex; "action": "replaceString"; "valueHex": string; } | { "database"?: RedisDatabaseIndex; "keyHex": RedisKeyHex; "action": "deleteString"; "valueHex"?: null; };

export type RedisWritePreview = { "database": RedisDatabaseIndex; "keyHex": RedisKeyHex; "action": "replaceString" | "deleteString"; "previousBytes": number; "plannedBytes": number | null; "ttlPreserved": boolean; "expiresAt": number; "token": string; };

export type RedisWriteInput = { "change": RedisWriteChange; "token": string; "expiresAt": number; "confirmed": true; };

export type RedisWriteReceipt = { "receiptId": string; "outcome": "unknown" | "applied" | "conflict"; };

export type ResourceSample = { "seq": number; "sessionId": string; "timestamp": number; "processCount": number; "residentBytes": number | null; "cpuTimeMs": number | null; "cpuCores": number | null; "processUptimeMs": number; "complete": boolean; "limitations": Array<string>; "bridgeState": "unavailable" | "connecting" | "fresh" | "stale" | "incompatible"; "bridgeSampleAt": number | null; "node": BridgeMetrics | null; "accounts": { "online": number; "offline": number; "connecting": number; "unknown": number; "longestObservedOnlineMs": number | null; } | null; "plugins": { "loaded": number; "failed": number; "unknown": number; } | null; "ready": boolean | null; "projectAvailableBytes": number | null; "redisMemoryBytes": number | null; };

export type ResourceRollup = { "seq": number; "startAt": number; "endAt": number; "samples": number; "completeSamples": number; "residentSamples": number; "residentBytesAverage": number | null; "residentBytesMax": number | null; "cpuSamples": number; "cpuCoresAverage": number | null; "cpuCoresMax": number | null; };

export type ResourceHistoryPage = RawResourceHistoryPage | HourlyResourceHistoryPage;

export type RawResourceHistoryPage = { "items": Array<ResourceSample>; "cursor": number; "hasMore": boolean; "resolution": "raw"; "sampleIntervalSeconds": 30; "rawRetentionSeconds": 86400; "hourlyRetentionSeconds": 2592000; };

export type HourlyResourceHistoryPage = { "items": Array<ResourceRollup>; "cursor": number; "hasMore": boolean; "resolution": "hourly"; "sampleIntervalSeconds": 30; "rawRetentionSeconds": 86400; "hourlyRetentionSeconds": 2592000; };

export type RunHistoryPage = { "items": Array<RunHistoryEntry>; "cursor": number; "hasMore": boolean; };

export type RunHistoryEntry = { "seq": number; "timestamp": number; "type": "instance.started" | "instance.stopped" | "instance.exited" | "instance.startFailed" | "instance.ownerInterrupted"; "classification": "started" | "automatic_recovery" | "scheduled_restart_started" | "manual_restart_started" | "start_failed" | "unknown_exit" | "unknown_cleanup" | "scheduled_restart_stop" | "manual_restart_stop" | "framework_restart_intent" | "framework_shutdown_intent" | "manual_stop" | "owner_stop" | "abnormal_exit"; "taskId": string | null; "sessionId": string | null; "reason": string | null; "exitCode": number | null; "restartAt": number | null; };

export type ScheduleRecurrence = { "kind": "interval"; "intervalSeconds": number; } | { "kind": "daily"; "hour": number; "minute": number; "utcOffsetMinutes": number; };

export type ScheduleInput = { "confirmed": true; "revision"?: number | null; "action": "restart" | "sqlite_backup"; "sqlitePath"?: SqliteDatabasePath | null; "confirmedSensitive"?: boolean; "recurrence": ScheduleRecurrence; "missedPolicy": "skip" | "run_once"; "enabled": boolean; };

export type InstanceSchedule = { "id": string; "index": number; "instanceId": string; "action": "restart" | "sqlite_backup"; "sqlitePath": SqliteDatabasePath | null; "recurrence": ScheduleRecurrence; "missedPolicy": "skip" | "run_once"; "enabled": boolean; "revision": number; "nextRunAt": number | null; "createdAt": number; "updatedAt": number; };

export type SchedulePage = { "items": Array<InstanceSchedule>; "cursor": number; "hasMore": boolean; };

export type ScheduleRun = { "seq": number; "id": string; "scheduleId": string; "revision": number; "scheduledFor": number; "observedAt": number; "missedOccurrences": number; "state": "pending" | "running" | "paused" | "cancel_requested" | "succeeded" | "failed" | "cancelled" | "interrupted" | "skipped"; "taskId": string | null; "skipReason": "missed_window" | "catch_up_expired" | "instance_busy" | "instance_not_owned_running" | "instance_forgotten" | "platform_unsupported" | "task_queue_full" | null; "errorCode": string | null; "dispatchedAt": number | null; "finishedAt": number | null; };

export type ScheduleRunPage = { "items": Array<ScheduleRun>; "cursor": number; "hasMore": boolean; };

export type SqliteDatabasePath = string;

export type SqliteSensitiveApproval = { "confirmedSensitive": true; };

export type SqliteTarget = { "path": SqliteDatabasePath; "confirmedSensitive": true; };

export type SqliteDatabaseScan = { "items": Array<{ "path": SqliteDatabasePath; "bytes": number; "journalMode": "wal" | "rollback"; }>; "limited": boolean; };

export type SqliteSchema = { "path": SqliteDatabasePath; "limited": boolean; "tables": Array<{ "name": string; "columns": Array<{ "name": string; "declaredType": string; "notNull": boolean; "primaryKeyPosition": number; }>; "indexes": Array<{ "name": string; "unique": boolean; "partial": boolean; "columns": Array<string | null>; }>; }>; };

export type SqliteQueryInput = { "path": SqliteDatabasePath; "table": string; "limit": number; "offset": number; "confirmedSensitive": true; };

export type SqliteCell = { "kind": "null" | "integer" | "real" | "text" | "text_bytes" | "blob"; "value": string | null; "truncated": boolean; };

export type SqliteOffset = number | null;

export type SqliteDataPage = { "path": SqliteDatabasePath; "table": string; "columns": Array<string>; "rows": Array<Array<SqliteCell>>; "nextOffset": SqliteOffset; };

export type SqliteExportInput = { "path": SqliteDatabasePath; "table": string; "limit": number; "offset": number; "confirmedSensitive": true; "format": "csv" | "json"; };

export type SqliteExportPage = { "format": "csv" | "json"; "content": string; "rows": number; "nextOffset": SqliteOffset; };

export type SqliteBackupManifest = { "formatVersion": 1; "backupId": string; "sourcePath": SqliteDatabasePath; "createdAt": number; "bytes": number; "sha256": string; "consistency": "sqlite_online_backup"; "artifact": "sqlite"; };

export type SqliteBackupInput = { "path": SqliteDatabasePath; "confirmed": true; "confirmedSensitive": true; };

export type SqliteBackupList = { "items": Array<SqliteBackupManifest>; };

export type SqliteRestoreTarget = { "backupId": string; "targetPath": SqliteDatabasePath; "confirmedSensitive": true; };

export type SqliteRestoreInput = { "backupId": string; "targetPath": SqliteDatabasePath; "revision": string; "confirmed": true; "confirmedSensitive": true; };

export type SqliteRestorePreview = { "backupId": string; "targetPath": SqliteDatabasePath; "sha256": string; "bytes": number; "revision": string; "conflict": "none" | "occupied"; "requiresStopped": true; };

export type SqliteRestoreReceipt = { "backupId": string; "targetPath": SqliteDatabasePath; "sha256": string; "bytes": number; "created": true; };

export type InstanceSnapshotInput = { "confirmed": true; "confirmedSensitive": true; "confirmedOffline": true; };

export type InstanceSnapshotReceipt = { "backupId": string; "sha256": string; "bytes": number; "entries": number; "redisIncluded": boolean; "createdAt": number; };

export type InstanceSnapshotList = { "items": Array<InstanceSnapshotReceipt>; };

export type InstanceSnapshotRestoreInput = { "backupId": string; "sha256": string; "name": string; "confirmed": true; "confirmedSensitive": true; };

export type InstanceSnapshotRestoreReceipt = { "backupId": string; "instanceId": string; "projectPath": string; "redisRestored": boolean; "dependenciesRequireReview": true; };

export type MigrationTarget = { "hostId": string; "target": "x86_64-pc-windows-msvc"; "formatVersion": 1; };

export type MigrationExportInput = { "targetHostId": string; "confirmed": true; "confirmedSensitive": true; "confirmedOffline": true; };

export type MigrationTicket = { "migrationId": string; "targetHostId": string; "sha256": Sha256; "handoffCode": string; };

export type MigrationImportInput = { "migrationId": string; "sha256": Sha256; "handoffCode": string; "reviewOnly": boolean; "confirmed": true; "confirmedSensitive": true; };

export type MigrationActivateInput = { "sha256": Sha256; "confirmed": true; "confirmedPathsAndDependencies": true; };

export type MigrationActivated = { "instanceId": string; "migrationId": string; "startAllowed": true; };

export type MigrationReceipt = { "migrationId": string; "instanceId"?: string; "phase": "exported" | "preview" | "held"; "sha256": Sha256; "bytes": number; "entries": number; "sourceTarget": "x86_64-pc-windows-msvc"; "targetHostId": string; "framework": "miao" | "trss"; "redisVersion": string | null; "dependenciesRequireReview": true; "pathAndPortReviewRequired": true; };

export type FrameworkConfigProfile = { "framework": "trss" | "miao"; "adapterSha256": string; "editMode": "text"; "fields": Array<FrameworkConfigField>; };

export type InstanceBridge = { "configuration": BridgeConfiguration; "runtime": BridgeStatus | null; "listenerAvailable": boolean; "bundledVersion": string; "bundledSha256": string; "lastErrorCode": string | null; "accountAdapters": Array<BridgeAdapter>; };

export type BridgeAdapter = { "id": string; "framework": "trss" | "miao"; "name": string; "source": { "repository": string; "commit": string; "path": string; "licenseEvidence": string; }; "installation": { "type": "framework_bundled" | "optional_upstream_plugin"; "runtimeIndicator": string; }; "connection": { "source": string; "unobservableState": "unknown"; }; "configuration": { "status": "external" | "unsupported" | "read_only"; "schema": JsonValue | null; "reason": string; }; "operations": { "observe": "available" | "unsupported"; "login": "unsupported"; "scan": "unsupported"; "verify": "unsupported"; "configureSigning": "unsupported"; "logout": "unsupported"; "reconnect": "unsupported"; }; "redistributionAllowed": false; };

export type BridgeStatus = { "state": "connecting" | "ready" | "stale" | "revoked" | "incompatible"; "sessionId": string; "runtimeId": string | null; "connectedAt": number | null; "lastSeenAt": number | null; "lastSnapshotAt": number | null; "seq": number | null; "revision": number; "fresh": boolean; "reason": string | null; "capabilities": Array<"runtime.snapshot" | "runtime.lifecycle" | "accounts.observe" | "accounts.challenge" | "guoba.config">; "snapshot": BridgeRuntimeSnapshot | null; "accountsObservedSince": Array<BridgeAccountObservation>; };

export type BridgeRuntimeSnapshot = { "ready": boolean | null; "plugins": Array<BridgePlugin>; "redis": "connected" | "disconnected" | "unknown"; "metrics": BridgeMetrics | null; "accounts": Array<BridgeAccount>; };

export type BridgePlugin = { "name": string; "status": "loaded" | "failed" | "unknown"; };

export type BridgeMetrics = { "uptimeSeconds": number; "rssBytes": number; "heapUsedBytes": number; "heapTotalBytes": number; "cpuUserMicros": number; "cpuSystemMicros": number; "eventLoopDelayMs": number | null; };

export type BridgeAccount = { "adapter": string; "accountId": string; "state": "online" | "offline" | "connecting" | "unknown"; "nickname": string | null; "avatarUrl": string | null; "onlineSince": number | null; };

export type BridgeAccountObservation = { "adapter": string; "accountId": string; "observedSince": number; };

export type BridgeNotice = { "revision": number; "timestamp": number; "sessionId": string; "runtimeId": string | null; "kind": string; "seq": number | null; "reason": string | null; };

export type BridgeHistoryEntry = { "seq": number; "instanceId": string; "sessionId": string; "timestamp": number; "kind": string; "data": BridgeNotice | BridgeAccountHistory; };

export type BridgeAccountHistory = { "accounts": Array<BridgeAccount>; "observedSince": Array<BridgeAccountObservation>; "fresh": boolean; };

export type BridgeHistoryPage = { "items": Array<BridgeHistoryEntry>; "cursor": number; "hasMore": boolean; };

export type Capability = { "id": string; "status": "available" | "planned" | "unsupported"; "reason"?: string; };

export type Capabilities = { "frameworkRequirements"?: Array<FrameworkRequirement>; "items": Array<Capability>; };

export type FrameworkRequirement = { "framework": "miao" | "trss"; "name": string; "repository": string; "commit": string; "nodeVersion": string; "pnpmVersion": string; "nativeAddonRequired": boolean; };

export type SetupRequest = { "token": string; "password": string; };

export type LoginRequest = { "password": string; "username"?: "admin" | RemoteUsername | null; "readOnly"?: boolean; };

export type Session = { "csrfToken": string; "expiresAt": number; "role": RemoteRole; };

export type RemoteHostId = string;

export type RemoteUsername = string;

export type RemoteRole = "admin" | "operator" | "viewer";

export type RemoteHost = { "hostId": RemoteHostId; "protocolVersion": 1; "version": string; "role": RemoteRole; "capabilities": Array<Capability>; };

export type RemoteInstance = { "id": RemoteHostId; "index": number; "name": string; "framework": string; "desiredState": "stopped" | "running"; "observedState": "unknown" | "starting" | "running" | "stopping" | "stopped" | "failed" | "backoff"; "bridgeConnectivity": "unavailable" | "connecting" | "ready" | "stale" | "incompatible"; "createdAt": number; };

export type RemoteSnapshot = { "hostId": RemoteHostId; "items": Array<RemoteInstance>; "cursor": number; };

export type RemoteEvent = { "seq": number; "timestamp": number; "type": "instance.registered" | "instance.imported" | "instance.forgotten" | "instance.starting" | "instance.started" | "instance.startFailed" | "instance.exited" | "instance.stopped" | "instance.ownerInterrupted" | "instance.stopRequested" | "instance.bridgeConnectivity"; "hostId": RemoteHostId; "instanceId": RemoteHostId; "taskId": null; "data": Record<string, never>; };

export type RemoteEventPage = { "hostId": RemoteHostId; "items": Array<RemoteEvent>; "cursor": number; "hasMore": boolean; };

export type RemoteStreamMessage = { "kind": "event"; "event": RemoteEvent; } | { "kind": "resync"; "reason": string; };

export type RemoteDirectoryInput = { "path": ProjectRelativePath; };

export type RemoteDirectory = { "hostId": RemoteHostId; "instanceId": RemoteHostId; "listing": FileList; };

export type RemoteGrant = { "instanceId": RemoteHostId; "modules": Array<"instances.read" | "events.read" | "files.list">; };

export type RemoteAccountCreate = { "role": RemoteRole; "enabled": boolean; "grants": Array<RemoteGrant>; "revision"?: null; "password": string; "confirmed": true; };

export type RemoteAccountUpdate = { "role": RemoteRole; "enabled": boolean; "grants": Array<RemoteGrant>; "revision": number; "password"?: string | null; "confirmed": true; };

export type RemoteAccount = { "username": RemoteUsername; "subject": RemoteHostId; "role": RemoteRole; "enabled": boolean; "grants": Array<RemoteGrant>; "revision": number; };

export type RemoteAccountList = { "items": Array<RemoteAccount>; };

export type RemoteAuditPage = { "cursor": number; "hasMore": boolean; "items": Array<{ "seq": number; "timestamp": number; "hostId": RemoteHostId; "subject": "owner-admin" | "local-owner" | "unknown" | RemoteHostId; "instanceId": null | RemoteHostId; "action": "account.create" | "account.change" | "auth.setup" | "auth.login" | "auth.logout" | "files.list"; "outcome": "accepted" | "denied"; "requestId": string; }>; };

export type Ok = { "ok": true; };

export type Empty = Record<string, never>;

export type RootPreference = string | null;

export type Settings = { "schemaVersion": 1; "revision": number; "locale": "zh-CN" | "en"; "theme": "system" | "light" | "dark"; "onboardingComplete": boolean; "installStrategy": "hybrid" | "portable" | "system"; "runtimeMode": "managed" | "system" | "custom"; "runtimeRoot": RootPreference; "projectRoot": RootPreference; "dataRoot": RootPreference; };

export type SettingsPatch = { "schemaVersion"?: 1; "revision"?: number; "locale"?: "zh-CN" | "en"; "theme"?: "system" | "light" | "dark"; "onboardingComplete"?: boolean; "installStrategy"?: "hybrid" | "portable" | "system"; "runtimeMode"?: "managed" | "system" | "custom"; "runtimeRoot"?: RootPreference; "projectRoot"?: RootPreference; "dataRoot"?: RootPreference; };

export type InstanceOverrides = { "locale"?: "zh-CN" | "en"; "theme"?: "system" | "light" | "dark"; "installStrategy"?: "hybrid" | "portable" | "system"; "runtimeMode"?: "managed" | "system" | "custom"; "runtimeRoot"?: RootPreference; "projectRoot"?: RootPreference; "dataRoot"?: RootPreference; };

export type InstanceInput = { "name": string; "framework": string; "projectPath": string; "overrides"?: InstanceOverrides; "executionMode"?: ExecutionMode; };

export type Instance = { "id": string; "index": number; "name": string; "framework": string; "projectPath": string; "overrides": InstanceOverrides; "effectiveSettings": Settings | null; "desiredState": "stopped" | "running"; "observedState": "unknown" | "starting" | "running" | "stopping" | "stopped" | "failed" | "backoff"; "bridgeConnectivity": "unavailable" | "connecting" | "ready" | "stale" | "incompatible"; "createdAt": number; };

export type InstancePage = { "items": Array<Instance>; "cursor": number; "hasMore": boolean; };

export type ManagedId = string;

export type InstanceName = string;

export type InstanceProjectPath = string;

export type InspectInstanceInput = { "projectPath": InstanceProjectPath; "gitRuntimeId": ManagedId; "confirmed": true; "name"?: InstanceName | null; "executionMode"?: ExecutionMode; };

export type ImportInstanceInput = { "projectPath": InstanceProjectPath; "gitRuntimeId": ManagedId; "confirmed": true; "name": InstanceName; "executionMode"?: ExecutionMode; };

export type InstancePlanInput = { "name": InstanceName; "framework": "trss" | "miao"; "projectPath": InstanceProjectPath; "gitRuntimeId": ManagedId; "nodeRuntimeId": ManagedId; "pnpmRuntimeId": ManagedId; "bridgeRequested": boolean; "prepareDependencies"?: boolean; "prepareNativeAddons"?: boolean; "installBridge"?: boolean; "managedLaunch"?: { "databaseRuntimeId": ManagedId; "browserRuntimeId": ManagedId; }; "confirmed": true; "executionMode"?: ExecutionMode; };

export type ApplyPlanInput = { "planId": ManagedId; "confirmed": true; };

export type InstanceActionInput = { "confirmed": true; };

export type OwnerShutdownInput = { "confirmed": true; "onlyIfIdle"?: true; };

export type OwnerState = { "stopping": boolean; };

export type OwnerStopping = { "stopping": true; };

export type ProjectRelativePath = string;

export type InstanceDatabase = { "mode": "disabled" | "managed" | "external"; "host": "127.0.0.1"; "port": number; };

export type RestartPolicy = { "enabled": boolean; "maxAttempts": number; "windowSeconds": number; "baseDelayMs": number; "maxDelayMs": number; "stopTimeoutMs": number; };

export type LogPolicy = { "maxBytes": number; "maxRows": number; };

export type TerminalSize = { "columns": number; "rows": number; };

export type InstanceEnvironment = { [key: string]: string; };

export type InstanceConfiguration = { "revision": number; "notes": string; "icon": string | null; "inheritEnvironment": boolean; "environment": InstanceEnvironment; "entrypoint": ProjectRelativePath | null; "arguments": Array<string>; "cwd": ProjectRelativePath | "."; "database": InstanceDatabase; "restart": RestartPolicy; "logs": LogPolicy; "terminal": TerminalSize; "bridgeRequested": boolean; };

export type ConfigurationInput = { "configuration": InstanceConfiguration; "confirmed": true; };

export type ProcessIdentity = { "pid": number; "creationToken": string; };

export type InstanceProcess = { "state": "unknown" | "starting" | "running" | "stopping" | "stopped" | "failed" | "backoff"; "desiredState": "stopped" | "running"; "frameworkPhase"?: "initializing" | "awaiting_account" | "initialized" | "initialized_without_account"; "sessionId": ManagedId | null; "generation": number; "process": ProcessIdentity | null; "databaseProcess": ProcessIdentity | null; "databasePort": number | null; "runtimeIds": Array<ManagedId>; "startedAt": number | null; "endedAt": number | null; "exitCode": number | null; "reason": string | null; "restartAt": number | null; };

export type InstanceMetrics = { "sessionId": ManagedId; "sampleAt": number; "processes": Array<ProcessIdentity>; "residentBytes": number; "cpuTimeMs": number; "uptimeMs": number; "complete": boolean; "limitations": Array<string>; };

export type InstanceLogEntry = { "seq": number; "sessionId": ManagedId; "timestamp": number; "stream": "pty"; "text": string; };

export type InstanceLogPage = { "items": Array<InstanceLogEntry>; "cursor": number; "hasMore": boolean; "earliestSeq": number | null; "gap": boolean; };

export type TerminalInput = { "sessionId": ManagedId; "input": string; "confirmed": true; };

export type ResizeInput = { "sessionId": ManagedId; "columns": number; "rows": number; "confirmed": true; };

export type TerminalSession = { "sessionId": ManagedId; };

export type TerminalInputReceipt = { "sessionId": ManagedId; "deliveryState": "unknown" | "queued" | "not_sent"; "errorCode": string | null; };

export type FileListInput = { "path": ProjectRelativePath | "."; "confirmed": true; };

export type FileReadInput = { "path": ProjectRelativePath; "confirmed": true; };

export type FileWriteInput = { "path": ProjectRelativePath; "confirmed": true; "content": string; "expectedSha256": Sha256Digest; };

export type FileList = { "entries": Array<{ "name": string; "kind": "file" | "directory"; }>; };

export type FileReadResult = { "content": string; "sha256": Sha256Digest; };

export type Sha256Digest = string;

export type FileDigest = { "sha256": Sha256Digest; };

export type ProbeInput = { "blocks"?: number; "delayMs"?: number; "resource"?: string; };

export type TaskAccepted = { "taskId": string; };

export type Task = { "id": string; "index": number; "kind": "probe.sha256" | "runtime.install" | "runtime.import" | "runtime.health" | "runtime.repair" | "runtime.uninstall" | "runtime.export" | "runtime.register" | "network.probe" | "market.sync" | "market.resolve" | "instance.protection" | "instance.marketPluginPlan" | "instance.marketPluginApply" | "instance.inspect" | "instance.import" | "instance.plan" | "instance.install" | "instance.start" | "instance.stop" | "instance.restart" | "instance.forget" | "instance.autoStart" | "instance.configEdit" | "instance.guobaSave" | "instance.pluginScan" | "instance.pluginPlan" | "instance.pluginApply" | "instance.dependencyPlan" | "instance.dependencyApply" | "instance.sqliteBackup" | "instance.sqliteRestore" | "instance.scheduledRestart" | "instance.scheduledSqliteBackup" | "instance.snapshotCreate" | "instance.snapshotRestore" | "instance.migrationExport" | "instance.migrationImport"; "state": "pending" | "running" | "paused" | "cancel_requested" | "succeeded" | "failed" | "cancelled" | "interrupted"; "attempt": number; "retryOf": string | null; "resource": string; "progress": { "completed": number; "total": number; "unit": "blocks" | "bytes" | "items"; "stage"?: string; "bytes"?: number; "totalBytes"?: number | null; "speedBytesPerSecond"?: number | null; "etaSeconds"?: number | null; }; "createdAt": number; "updatedAt": number; "result": null | { "sha256"?: string; [key: string]: JsonValue; }; "error": null | { "code": string; "message": string; "detail"?: JsonValue; "retryable"?: boolean; "diagnostics"?: JsonValue; }; };

export type TaskPage = { "items": Array<Task>; "cursor": number; "hasMore": boolean; };

export type Event = { "seq": number; "timestamp": number; "type": "settings.updated" | "instance.registered" | "task.pending" | "task.running" | "task.progress" | "task.cancel_requested" | "task.succeeded" | "task.failed" | "task.cancelled" | "task.interrupted" | "runtime.updated" | "runtime.removed" | "runtime.bindings.updated" | "network.settings.updated" | "instance.configuration" | "instance.terminalInput" | "instance.fileEdited" | "instance.imported" | "instance.forgotten" | "instance.logStorageFailed" | "instance.logTailLost" | "instance.ownerInterrupted" | "instance.stopRequested" | "instance.starting" | "instance.started" | "instance.startFailed" | "instance.exited" | "instance.stopped" | "instance.bridgeConfigured" | "instance.bridgeConnectivity" | "instance.configEdited" | "instance.guobaGrant" | "instance.guobaSaved" | "plugin.protectionChanged" | "instance.pluginChanged" | "instance.dependenciesChanged" | "instance.diagnosticRepair" | "instance.sqliteBackedUp" | "instance.sqliteRestored" | "instance.scheduleConfigured" | "instance.redisWriteReserved" | "instance.snapshotCreated" | "instance.snapshotRestored" | "instance.migrationExported" | "instance.migrationImported" | "instance.migrationActivated" | "instance.isolationChanged"; "hostId": "local" | RemoteHostId; "instanceId": string | null; "taskId": string | null; "data": { [key: string]: JsonValue; }; };

export type EventPage = { "items": Array<Event>; "cursor": number; "hasMore": boolean; };

export type Snapshot = { "cursor": number; "settings": Settings | null; "instances": Array<Instance>; "tasks": Array<Task>; };

export type StreamMessage = { "kind": "event"; "event": Event; } | { "kind": "resync"; "reason": string; } | { "kind": "telemetry"; "uptimeMs": number; "activeSessions": number; } | { "kind": "log"; "level": "info"; "message": string; };

export type ApiErrorBody = { "code": string; "message": string; "detail": JsonValue; "retryable": boolean; "suggestedActions": Array<string>; "requestId": string; };

export type ManifestProvider = "node" | "git" | "pnpm" | "redis_windows" | "valkey" | "browser" | "fonts" | "ffmpeg";

export type RuntimeTarget = { "os": string; "arch": string; "abi": string; "minimumOs": string | null; };

export type RuntimeIntegrity = { "sha256": string; "sha512Sri": string | null; "provenance": string; "evidenceUrl": string; "publisherSignature": string | null; };

export type RuntimeLicense = { "summary": string; "notices": Array<string>; "reviewStatus": string; "redistributionAllowed": boolean; "personalOfflineBackupAllowed": boolean; };

export type RuntimeManifest = { "schemaVersion": 1; "id": string; "provider": ManifestProvider; "version": string; "target": RuntimeTarget; "source": string; "mirrors": Array<string>; "archiveFormat": "zip" | "tar_gz" | "tar_xz"; "archiveBytes": number; "expandedBytes": number; "maxFiles": number; "maxExpandedBytes": number; "stripPrefix": string | null; "entrypoints": { [key: string]: string; }; "integrity": RuntimeIntegrity; "license": RuntimeLicense; "dependencies": Array<string>; "environment": Array<string>; "securityStatus": string; "reviewedAt": number; "upstreamRevision": string; };

export type RuntimeCatalog = { "items": Array<RuntimeManifest>; };

export type DetectedRuntimeComponent = { "provider": ManifestProvider; "path": string | null; "version": string | null; "status": string; "reason": string | null; };

export type PlatformReport = { "os": string; "arch": string; "processArch": string; "abi": string; "kernel": string; "libcVersion": string | null; "availableBytes": number; "writable": boolean; "nativeExecution": boolean; "desktopDependencies": Array<DetectedRuntimeComponent>; "systemCandidates": Array<DetectedRuntimeComponent>; "limitations": Array<string>; };

export type RuntimeHealthReport = { "healthy": boolean; "provider": ManifestProvider; "observedVersion": string; "checks": { [key: string]: JsonValue; }; "warnings": Array<string>; "checkedAt": number; };

export type Runtime = { "id": string; "index": number; "manifestId": string | null; "provider": string; "version": string; "target": string; "location": string; "ownership": "managed" | "system" | "custom"; "health": { [key: string]: JsonValue; } | null; "references": number; "createdAt": number; };

export type RuntimePage = { "items": Array<Runtime>; "cursor": number; "hasMore": boolean; };

export type RuntimePlanInput = { "manifestIds": Array<string>; "confirmed"?: boolean; };

export type RuntimePlan = { "manifestIds": Array<string>; "downloadBytes": number; "expandedBytes": number; "requiredBytes": number; "availableBytes": number; "runtimeRoot": string; "installStrategy": "portable" | "hybrid" | "system"; "warnings": Array<string>; };

export type RuntimeInstallInput = { "manifestIds": Array<string>; "confirmed": true; };

export type RuntimeImportInput = { "manifestId": string; "fileName": string; "confirmed": true; };

export type RuntimeActionInput = { "confirmed": true; };

export type RuntimeRegisterInput = { "provider": ManifestProvider; "ownership": "system" | "custom"; "executablePath": string; "confirmed": true; };

export type RuntimeBinding = { "provider": ManifestProvider; "runtimeId": string; };

export type RuntimeBindingsInput = { "bindings": Array<RuntimeBinding>; };

export type RuntimeBindings = { "bindings": Array<RuntimeBinding>; "effectiveBindings": Array<RuntimeBinding>; };

export type NetworkSource = "node" | "npm" | "github" | "git" | "browser" | "valkey" | "redis" | "addon" | "bridge" | "manager";

export type NetworkSourcePolicy = "officialFirst" | "mirrorFirst" | "auto" | "custom";

export type NetworkSourceOverride = { "url": string; "kind": "mirror" | "custom"; };

export type ProxyEndpoint = { "url": string; "credentialId"?: string | null; };

export type ProxySettings = { "mode": "auto" | "system" | "manual" | "direct"; "endpoint"?: ProxyEndpoint | null; };

export type GithubInstallRelay = { "prefix": string; "address"?: string; };

export type NetworkSettings = { "proxy": ProxySettings; "sourcePolicy": NetworkSourcePolicy; "sourceProxies"?: { [key: string]: ProxySettings; }; "sourcePolicies"?: { [key: string]: NetworkSourcePolicy; }; "githubInstallRelay"?: GithubInstallRelay | null; "sourceOverrides"?: { [key: string]: Array<NetworkSourceOverride>; }; };

export type NetworkConfiguration = { "manager": NetworkSettings; "runtime": NetworkSettings; };

export type NetworkProbeInput = { "source": NetworkSource; };

export type NetworkProbeReport = { "source": NetworkSource; "target": string; "route": string; "status": number; "latencyMs": number; "attempts": number; };

export type PluginSource = { "id": string; "url": string; "coordinate": MarketCoordinate; "mirrors": Array<string>; "repositoryId": string | null; "ownerId": string | null; "trust": MarketTrust; "target": MarketTarget | null; "installable"?: boolean; "risk"?: PluginSourceRisk; };

export type PluginSourceRisk = { "state": "not_configured" | "unresolved" | "no_match" | "blocked" | "identity_required"; "advisories": Array<{ "id": string; "registryId": string; "reason": string; "evidence": string; }>; };

export type ExecutionMode = "normal" | "isolated";

export type DirectoryGrant = { "path": string; "writable"?: boolean; };

export type NetworkEndpoint = { "address": string; "protocol": "tcp" | "udp"; "port": number; };

export type PortMapping = { "listenAddress": string; "protocol": "tcp" | "udp"; "hostPort": number; "guestPort": number; };

export type IsolationNetworkPolicy = { "internet": boolean; "lan": Array<NetworkEndpoint>; "host": Array<NetworkEndpoint>; "inbound": Array<PortMapping>; };

export type IsolationPolicy = { "mode": ExecutionMode; "network": IsolationNetworkPolicy; "directories": Array<DirectoryGrant>; };

export type IsolationCapabilities = { "policyVersion": 1; "platform": string; "architecture": string; "backend": string; "state": "blocked" | "available"; "available": boolean; "requirements": Array<string>; "reason": string | null; "systemChanges": Array<string>; "networkDefaults": IsolationNetworkPolicy; };

export type InstanceIsolation = { "revision": number; "policy": IsolationPolicy; "status": "normal" | "blocked" | "ready"; "capabilities": IsolationCapabilities; };

export type IsolationInput = { "revision": number; "policy": IsolationPolicy; "confirmed": true; };
