# Tsukimi（月见）前端交接 · API v1

2026-12-10：`capabilities()` 增加可选 `frameworkRequirements`（280 DTO / 139 操作）。创建页使用后台固定框架的 Node/pnpm 要求；缺失字段时不猜版本。路由仍保留原深链，导航分组/任务抽屉/动效不新增写权限。计划在输入变化或过期后失效，跨主机和卸载只中止观察，不取消已受理任务。[契约兼容与决定](decisions/0026-windows-release-and-navigation.md) · [实际验证](internal/windows-first-release.md)。

Phase 08 交付后端和开发入口，不包含正式 UI。接手先读 [能力矩阵](GUI_CAPABILITIES.md)、[事件同步](EVENTS.md)、[状态机](STATE_MACHINES.md)、[错误处理](ERROR_CODES.md)、[安全](SECURITY.md) 和 [发行门槛](RELEASE_READINESS.md)。支持范围以目标 owner 上的能力、实例状态和 [原生证据](acceptance/phase-08.md) 为准，接口存在不代表功能可执行。

## 五分钟启动

从仓库根，用 `.node-version` 的 Node 24.6.0、pnpm 11.25.0、Rust 1.100.0 和 Python 3；完整工具链、Tauri 前置条件及平台命令见 [构建与运维](BUILD.md)。已有锁定依赖可跳过 `install`。

```powershell
pnpm install --frozen-lockfile --ignore-scripts
pnpm build
pnpm dev:mock empty
pnpm dev:mock local
pnpm dev:mock viewer
pnpm dev:mock remote
pnpm dev:mock offline
cargo +stable build --locked --workspace
python -B -X utf8 scripts/dev-owner.py daemon
```

`dev:mock` 是可运行的内存 SDK 场景，不监听端口，也没有会通过的登录或安装。前端测试/开发入口可显式从 `@tsukimi/mock/handoff` 选择 `createHandoffMock("development", "local")` 后传给 `new TsukimiClient(...)`；`fixtureInstanceId`、`fixtureHostId` 只在开发夹具有效。未声明路由即报错，可用 `createDevelopmentMock("development", scenarios, {hostPlatform:"windows"})` 补齐页面的显式 fixture。查询字符串与方法、路径一并匹配。正式 bundle 不能导入 mock 或连接失败后自动切换到 mock。

真实 daemon 前台启动后，在第二个终端运行 `target/debug/tsukimi.exe health --data-dir "$root"`；`$root` 是启动器输出的 `development_data_dir`。这走当前用户 IPC，直接返回 `{status:200,body:{status:"ok",protocolVersion:1,version:…}}`。按 Ctrl+C 正常停止。其他系统去掉 `.exe`。`python -B -X utf8 scripts/dev-owner.py web` 启动另一隔离的 Server；用它输出的精确 `listening=http://127.0.0.1:…`，真实鉴权和一次性测试账号见 [本地联调](BUILD.md#本地联调)。切勿在开发目录复用生产凭证。Server 同时拥有该根的 IPC，不要启动第二个 daemon 使用同一根。

```powershell
cargo +stable build --locked --manifest-path apps/desktop/Cargo.toml
python -B -X utf8 scripts/dev-owner.py desktop
```

脚本在新临时目录组合两个真实二进制；当前只打开内嵌开发验证页。关窗隐藏，托盘“退出界面”保留后台，“停止实例与后台并退出”需原生确认。脚本不删除开发数据。需要真实 HTTPS 多主机或自动化测试账号时，用 [Phase 08 原生复现](acceptance/phase-08.md)，不更改系统信任库、不用公网。

本机桌面在「设置 → 网络」配置安装反代，在「设置 → 插件防护」读写自动隔离选项和查看记录。全局弹窗使用签名通报的持久记录，确认已读、停机隔离和恢复分别提交并读回。旧 owner 由 capability 降级。参见[安装反代与插件防护](internal/phase10-install-protection.md)。

## SDK 与连接上下文

- 使用生成的 [方法签名](../packages/sdk/src/generated.ts) 和 [DTO](../packages/types/src/generated.ts)，请求 URL/请求体/响应/角色来自 [OpenAPI](../schemas/openapi.json) 和 [API 说明](API.md)。本页示例只截取关键响应字段；完整形状以 DTO 为准。`id` 来自实例读回，`runtimeId` 来自已安装清单，`manifestId` 是 manifest slug，`taskId` 来自 202；`key` 指同一动作的独立 `crypto.randomUUID()`，不是同一页面共用的常量。读型 POST 也按 SDK 签名带操作键。
- **本机桌面 L**：`new DesktopTransport(invoke)`；`invoke` 来自 Tauri 当前窗口，仅允许 `api_request`。先 `health/capabilities`，无需 Web 登录，也不拿 IPC 凭证。**回环网页 H**：`new HttpTransport({baseUrl: location.origin})`，先 `setup` 或 `login`，admin/viewer 权限不同。**远程 HTTPS R**：同源 `login → remoteHost`，只走 `remote*` 投影；按精确 `hostId`、模块、实例授权工作，不把远程 admin 当 `local`。桌面远程 **D**：`listDesktopRemoteHosts(invoke)` 只列当前启动已经审阅的登记；`new DesktopRemoteTransport(invoke, name)`，用它的 `login/probe/poll/disconnect`；只有受限读取，无远端文件/WSS。不要把桌面本机、回环页和 HTTPS `/api/v1/*` 当同一权限。
- 按主机登记、服务身份和当前会话分区缓存；主机切换/注销/权限撤销后中止请求、重置游标、清空敏感内容。`new TsukimiClient(withRequestOptions(transport,{signal}))` 可用于切页；`RequestAbortedError.dispatched` 为 `true` 时操作结果未知，**不等于后端取消**。显示 `ApiError.body.code/requestId` 的本地化提示，不渲染原始异常、完整路径或凭证。详细动作见 [错误表](ERROR_CODES.md)。

## 所有页面共用的状态规则

1. 等待：保留安全的上次读取并标为加载/过期；首次查询显示骨架，未授权或未探测和“无记录”分开。空集合显示下一步；`runtime:null`、`info:null`、`SESSION_NOT_ACTIVE`、未知状态不填零、不画在线。`unsupported/planned` 或能力缺失时显示原因、仅可在现有路由下降级，不向未知端点发请求。
2. 错误：401 清空当前用户敏感状态并重新登录；403 只提示权限不足；409 重读对象和 revision，不静默覆盖。断线禁用依赖 owner 的变更，复连先重校身份/能力；有意结束刷新不当作后台失败。分页用回应 `cursor/hasMore`；不同列表、日志、Redis 和事件的游标绝不混用。
3. 任务：202 仅受理。用 `task(taskId)` 与 `task.*` 同步，显示真实 stage/bytes/attempt，`totalBytes:null` 显示不确定进度；成功后再读目标对象。取消是 `cancelTask(id,{},key)` 请求，重试是 `retryTask` 新 attempt；已提交结果、失败回执、禁止重试的敏感操作均保留。见 [任务状态机](STATE_MACHINES.md) 和 [事件](EVENTS.md)。
4. 副作用：确认弹窗说明对象、范围及保存/停止/删除影响；不保留永久的通用同意。禁止串用“确认”与“同意读取/修改敏感数据”。终端、数据库、配置、路径及账号页面默认不打点正文、不缓存凭证，不把外部数据渲染成 HTML。

## 全局页面

以下 route 是前端路由名建议，不是 HTTP API；L/H/R/D 指上面的 transport。每行列出主要请求 → 响应和确认/刷新点，所有页面继承上述空/等待/错/断线规则。

| Route / 用途 | SDK：典型调用 → 关键响应 | 授权、按钮和状态 |
| --- | --- | --- |
| `/login` · Web 认证 | `setup({token,password})` 或 `login({username?,password,readOnly?})` → `{csrfToken,expiresAt,role}`；`logout({})` → `{ok:true}` | H/R，仅 R 支持命名账号。引导 token 来自当前用户私有根；不记住 token/CSRF/口令。成功时同请求里的旧会话失效，失败则保留原会话。L 无登录页；D 用传输专用登录，不经过本机 IPC 认证 API。 |
| `/` · 首页/概览 | L/H `health()`,`capabilities()`,`snapshot()` → `{cursor,settings,instances,tasks}`；单页 `instances({limit:50})`；R/D `remoteHost()`,`remoteSnapshot()` → `{hostId,items,cursor}` | H viewer 的设置为 null，私有任务被筛除；R/D 只读允许的投影。按权限订阅，实例/任务事件后失效相关小块；切主机不合并同名实例。 |
| `/welcome` · 首次向导 | `settings()` → `Settings`；`updateSettings({revision,onboardingComplete:true,locale:"zh-CN"},key)` → 新 `Settings` | L/H admin 的 `settings`。跳过只保存标志，不装依赖；可回设置。`runtimePlatform()` 能探测但不改系统。viewer/远端直接进主页。 |
| `/instances/new`、`/instances/import` · 创建和导入 | `inspectInstance({projectPath,gitRuntimeId,confirmed:true},key)`/`importInstance({projectPath,name,gitRuntimeId,confirmed:true},key)` → `{taskId}`；新建 `planInstance({name,framework,projectPath,gitRuntimeId,nodeRuntimeId,pnpmRuntimeId,bridgeRequested:false,confirmed:true},key)` → task `result.planId`；`installInstance({planId,confirmed:true},key)` → task | L `instance.inspect/import/plan/checkout`；目标路径是目标主机的真实绝对路径，确认只读导入或空目标 checkout。checkout 成功仍是 `complete:false`，不是可运行安装。H admin 只有 `registerInstance({name,framework,projectPath},key)` → 元数据 201，不检查或导入目录；R/D 无动作。不自动启 Bridge 或装依赖。 |
| `/environment` · 环境与绑定 | `runtimePlatform()`,`runtimeCatalog()`,`runtimes({limit:50})`,`runtime(runtimeId)`；`planRuntimes({manifestIds},key)` → `{requiredBytes,availableBytes,warnings,…}`；`runtimeBindings()` → `{bindings,effectiveBindings}` | L/H admin `runtime.detect/inventory/install/bindings`。审阅平台、来源、空间后 `installRuntimes({manifestIds,confirmed:true},key)`；同页提供 `importRuntime({manifestId,fileName,confirmed:true},key)`（owner inbox 校验归档）、health/repair/uninstall/export（`(runtimeId,{confirmed:true},key)`，202）。仅 L `registerRuntime({provider,ownership,executablePath,confirmed:true},key)` 和外部 health；解除引用不解除运行期租约。非本机不能用本机路径选择器；外部卸载仅移除登记。 |
| `/downloads` · 下载与任务 | `tasks({after,limit:50})` → `{items,cursor,hasMore}`，`task(taskId)` → `Task`，`cancelTask(taskId,{},key)` → `Task`，`retryTask(taskId,{},key)` → `{taskId}` | L/H 列表，H admin 可对允许任务操作；实例任务只 L。跟随 `task.*`，区分受理、真正终态和已提交 checkpoint。无暂停，不显示 dev probe 按钮；不盲重试未知写入。 |
| `/market` · 插件市场 | `pluginCatalog()` → `{source:"bundled_reviewed",items,…}`；按 `id/category/frameworks` 客户端过滤 | L/H 可读这个固定目录。可操作实例才导航到实例插件页审阅 commit/计划；标为归档下载而非发布许可。没有任意仓库 URL、三方索引或在线检索。R/D 无目录 API。 |
| `/hosts`、`/hosts/:hostId` · 远程主机 | D `listDesktopRemoteHosts(invoke)` → 登记列表，`probe()`，`poll({host,hostId,position})` → 远端事件页；R `remoteHost()` + `remoteSnapshot()`/`remoteEvents({after,limit:50})` | D 独立信任/身份/连接；不提供编辑任意 endpoint/CA、持久保管口令或 SSH。R 仅当前同源主机，`remote.files` 开放时 `listRemoteProjectDirectory(id,{path:"."},key)` → `listing.entries`，只元数据。D 不显示该按钮。断开时清会话，不接受自动替换 host。 |
| `/backups`、`/instances/:id/backups` · 备份/恢复 | `listInstanceSqliteBackups(id,{confirmedSensitive:true},key)` → `{items}`；`createInstanceSqliteBackup(id,{path,confirmed:true,confirmedSensitive:true},key)` → `{taskId}`；`previewInstanceSqliteRestore(id,{backupId,targetPath,confirmedSensitive:true},key)` → `{revision,requiresStopped,conflict,…}` | L Windows `backups.sqlite`；全局页先选择同一实例。停机、目标未占用且批准后 `restoreInstanceSqliteBackup(id,{backupId,targetPath,revision,confirmed:true,confirmedSensitive:true},key)`；恢复不覆盖，禁止盲重放。备份可能含私密数据，非加密、非整实例、非跨主机，不自动删。 |
| `/settings` · 管理器与网络 | `settings()` / `updateSettings({revision,theme:"system"},key)` → `Settings`；`networkSettings()`/`updateNetworkSettings({manager,runtime},key)` → `NetworkConfiguration`；`probeNetwork({source:"node"},key)` → task | L/H admin `settings/network.sources/network.probe`；路径偏好不是迁移，系统安装未开放，机器人代理注入/代理凭证未接。只 probe 固定来源；按 `Settings/NetworkConfiguration` Schema 校验。桌面退出走原生菜单，不在 Web 暴露关 owner。 |

## 实例与运维页面

| Route / 用途 | SDK：典型调用 → 关键响应 | 授权、按钮和状态 |
| --- | --- | --- |
| `/instances/:id` · 概况 | `instance(id)` → `Instance`；L `instanceProcess(id)`,`instanceMetrics(id)`,`instanceBridge(id)`；`startInstance/stopInstance/restartInstance(id,{confirmed:true},key)` → `{taskId}` | L `instance.lifecycle/metrics`，启动还需已核准启动方式与绑定；默认框架启动未交付。停止只归属进程及私有库。H 显示登记/观测投影不控制；R/D 仅 `remoteSnapshot().items`，无本机路径与 PID。按 `instance.*` 刷新。 |
| `/instances/:id/terminal` · 日志与交互 | `instanceLogs(id,{after,limit:64})` → `{items,cursor,earliestSeq,gap,hasMore}`；`sendTerminalInput(id,{sessionId,input,confirmed:true},key)` → `{sessionId,deliveryState,errorCode}`；`resizeTerminal(id,{sessionId,columns,rows,confirmed:true},key)` → `{sessionId}` | 仅 L `instance.logs/terminal.input/terminal.resize`，显式用户授权。当前 session 才可输入；断线/换 session 清空未投递输入，不重放。日志 gap 或 `instance.logTailLost` 显示不完整，不拼接跨 session 的交互。见下文终端接线。 |
| `/instances/:id/accounts` · 机器人账号 | `instanceBridge(id)` → `{runtime,accountAdapters,…}`；`runtime` 可为 null，非空时读取 `fresh/snapshot/accountsObservedSince` | L `bridge.session`；账户观察和登录授权不是一回事。过期/空即未知，敏感 ID 必要时遮蔽；`accounts.login` 是 unsupported，不伪造二维码、登录、注销或重连按钮。与管理器账号页不同。 |
| `/instances/:id/adapters` · Bridge/适配器 | `instanceBridge(id)` → `accountAdapters/configuration/lastErrorCode`；`instanceBridgeHistory(id,{after,limit:50})`；`configureInstanceBridge(id,{revision,action:"enable",confirmed:true},key)` → `BridgeConfiguration` | L `bridge.configure/history`。分别显示安装、启用、运行会话；授权仅当前实例/版本并在允许状态操作。可用动作 `install/enable/disable/revoke/uninstall/rollback/monitoring`，不要视启用为在线。未知/外部适配器指向上游配置说明，不请求账户秘密。 |
| `/instances/:id/plugins` · 项目插件 | `scanPlugins(id,{confirmed:true},key)` → task `PluginInventory`；`planPluginChange(id,{pluginId,action,commit?,snapshotId?},key)` → task `PluginChangePlan`；`applyPluginChange(id,{planId,confirmed:true},key)` → task receipt | L `plugins.scan`，实际变更要求 Windows `plugins.lifecycle`、停机、已审来源；展示 Git dirty/同名/备份与运行时 fresh 观察。安装/更新/启停/卸载/回滚均看计划，不热切换，不把磁盘状态当已加载。 |
| `/instances/:id/config` · 框架/离线/Guoba | `frameworkConfigProfile(id)` → 框架字段；`readConfigDocument(id,{path,confirmedSensitive:true},key)` → `{content,sha256,format,…}`；`previewConfigDocument(id,edit,key)` → `ConfigDocumentPreview`；`writeConfigDocument(id,{confirmed:true,edit},key)`、`restoreConfigDocument(id,{backupId,expectedSha256,confirmed:true,confirmedSensitive:true},key)` → task；`configDocumentHistory(id,{path,confirmedSensitive:true},key)` → `{items}` | L `config.profile/offline`。`edit={path,content,expectedSha256,allowFormatChange,confirmedSensitive:true}`，SHA CAS、8 KiB、格式保持、停机写。Guoba 走独立 `guobaGrants/setGuobaGrant/guobaForm/readGuobaConfig/resolveGuobaField/validateGuobaConfig/saveGuobaConfig`，只 fresh + `guoba.config`。见 [表单接线](GUOBA_SCHEMA.md)，未知回执须读回；禁止浏览器执行 JS。 |
| `/instances/:id/dependencies` · 冻结依赖 | `planDependencies(id,{mode:"offline",packagePath?},key)` → task `DependencyChangePlan`；`applyDependencies(id,{planId,confirmed:true},key)` → task | L Windows `dependencies.plan/apply`，用户审阅 scope、锁、包来源及脚本。`officialRegistry` 是限定直连官方源；停机、只冻结、不重锁/不执行脚本或 native addon。busy/锁变化后重新取计划。 |
| `/instances/:id/database` · Redis/SQLite/LevelDB | `instanceRedisStatus(id)` → `{state,info,…}`；`scanInstanceRedis(id,{database:0,limit:16},key)` → `{keys,nextCursor,…}`；`readInstanceRedisKey(id,{keyHex},key)` → `RedisValuePage`；`scanInstanceSqlite(id,{confirmedSensitive:true},key)`、`instanceSqliteSchema(id,{path,confirmedSensitive:true},key)`、`queryInstanceSqlite(id,{path,table,offset:0,limit,confirmedSensitive:true},key)` → `SqliteDataPage`；`inspectLevelDb(id,{path},key)` → `LevelDbInspection` | L，按 `database.redisRead/Write/sqlite/leveldbInspect` 单独判断。Redis 仅归属且已认证，见下文风险确认；SQLite 仅受限普通表，`exportInstanceSqlite(id,{path,table,offset,limit,format:"csv",confirmedSensitive:true},key)` 按页导出，CSV 处置见 [安全](SECURITY.md)。LevelDB 只核对锁/清单，不提供打开、快照或浏览记录。 |
| `/instances/:id/files` · 安全文件 | `listInstanceFiles(id,{path:".",confirmed:true},key)` → `{entries}`；`readInstanceFile(id,{path,confirmed:true},key)` → `{content,sha256}`；`writeInstanceFile(id,{path,content,expectedSha256,confirmed:true},key)` → `{sha256}` | L `instance.files`，只允许安全相对路径，已有 UTF-8 小文本，停机 CAS。不能编辑隐藏/数据/配置/凭证文件。R 只读许可名称/类型，无读正文、编辑和下载；D 不支持。 |
| `/instances/:id/versions` · 版本 | `inspectInstance({projectPath,gitRuntimeId,confirmed:true},key)` → task 的实际源码、dirty 与分支信息；`pluginCatalog()` 供对比已审插件版本 | L `instance.inspect`，只读，不 fetch/切换分支。`instance.update` 不可用；不要把插件快照回滚当框架更新或自动更新。R/D 仅框架元数据。 |
| `/instances/:id/history` · 资源/运行历史 | `instanceRunHistory(id,{after,limit:50})` → `RunHistoryPage`；`instanceResourceHistory(id,{after,limit:50,resolution:"hourly"})` → `ResourceHistoryPage` | L `monitor.runHistory/history`，原始采样与 UTC 小时聚合分别缓存、独立分页；过期/重启缺样不补零。账号观察持续时间不是进程 uptime。 |
| `/instances/:id/settings` · 运行参数 | `instanceConfiguration(id)`、`updateInstanceConfiguration(id,{configuration,confirmed:true},key)` → 更新结构及 revision；`instanceRuntimeBindings(id)`、`updateInstanceRuntimeBindings(id,{bindings},key)`；`forgetInstance(id,{confirmed:true},key)` → task | L `instance.configuration` 与允许的 binding；端口/entrypoint/参数/环境有独立校验，不提供 shell 字符串。runtime leases 和显式绑定分别显示。移除登记需要停机，只保留项目/数据/备份，不提供永久删除。 |
| `/schedules`、`/instances/:id/schedules` · 调度 | `instanceSchedules(id,{limit:50})` → `SchedulePage`；`createInstanceSchedule(id,{confirmed:true,action:"restart",recurrence:{kind:"interval",intervalSeconds:300},missedPolicy:"skip",enabled:true},key)` → `InstanceSchedule`；`updateInstanceSchedule(id,scheduleId,{…input,revision},key)`；`instanceScheduleRuns(id,scheduleId,{after,limit:50})` | L `schedules.restart/sqliteBackup`；备份动作追加已审 `sqlitePath` 和 `confirmedSensitive:true`。每日固定 UTC 偏移，不自动 DST；忙跳过、禁用不撤回已派发任务。显示执行回执而不是推测成功；无计划检查更新。 |
| `/diagnostics`、`/instances/:id/diagnostics` · 诊断 | `instanceDiagnostics(id)` → `{report,repairPlan}`；`exportInstanceDiagnostics(id)` → `DiagnosticReport`；`applyDiagnosticRepair(id,{expectedRevision,expiresAt,token,confirmed:true},key)` → `{action,revision,port:0}` | L `diagnostics.inspect/export/repair`；修复只为停机 Windows 托管 Redis 自动端口，需当前 plan，不能终止端口占用者。分享前检查脱敏报告；未知不显示为健康。 |
| `/users`、`/audit` · 管理器用户/权限 | `remoteAccounts()` → `{items}`，`remoteAudit({after,limit:50})` → page；`createRemoteAccount(username,{role,enabled,grants,password,confirmed:true},key)` → 201；`updateRemoteAccount(username,{role,enabled,grants,revision,confirmed:true},key)` → 更新账号 | 仅 HTTPS owner 的 **L** `remote.accounts`，不是 R admin。按实例授予 `instances.read/events.read/files.list`，viewer 无目录权，admin grants 为空。口令只收本次，不回显。更改立即使旧远端会话失效；操作键一次性，409 重读。 |
| `/updates` · 管理器更新 | Windows x64 桌面走 `desktop_request` 的 `updateStatus`、`updateCheck`、`updateApply`、`updateCancel`；无 REST 更新接口 | 可信渠道配置后显示真实下载、快照、探活和失败；下载可取消，停机后不盲目降级。无渠道及 Web/远程降级，独立 Server CLI 不更新桌面。 |

R3 备份页按 `backups.migration` 显示本机 CLI 入口，执行走五个本机 SDK 操作；原快照入口不变。见 [R3 报告](internal/phase10-r3-migration-update.md)。

## 终端、数据库与表单细则

- xterm.js 绑定实例及 `sessionId` 后再启用 `onData`；按 UTF-8 字节切分 ≤4096 的输入，使用有界串行队列和每次独立 key，显示 `queued/not_sent/unknown`。`queued` 不表示业务命令成功；未知不重放。`onResize` 去抖，仅当前会话允许列 20–500、行 5–200。出站不发送 shell 命令模板、操作隐式按键或后台自动输入。只写授权的历史至终端；打印 ANSI 不允许未确认外部链接/剪贴板集成。轮转后以 `earliestSeq` 与服务端 cursor 处理 gap，并对实例日志结束状态读回。
- Redis 写只支持既有小 String。`previewInstanceRedisWrite(id,{database:0,keyHex,action:"replaceString",valueHex},key)` → `{token,expiresAt,ttlPreserved,…}`；显示原、新大小和 TTL 后 `applyInstanceRedisWrite(id,{change,token,expiresAt,confirmed:true},key)`；`unknown/conflict` 时检查实际值，不自动发送新写入。删除必须独立确认 `deleteString`。不传入任意 Redis/SQL 命令，不把值放 URL 或日志。
- 编辑表单从 [独立 Schema](../schemas/guoba-form.schema.json) 及 [Guoba 兼容约定](GUOBA_SCHEMA.md) 驱动。插件标签/说明用纯文本。`masked` 字段保留原值时**省略**，不是提交掩码；不缓存动态权限，响应晚到或换 session 丢弃。应用配置/计划遇到 revision/摘要变化重新获取原文与确认，不合成猜测值。

## 提交边界与版本变更

本轮仅冻结交接，不增设 Vue 项目。后续前端可负责 `apps/frontend`、`packages/ui`、UI 测试与 i18n；以 Vue 3/TS/Vite/xterm.js、键盘/焦点、小屏及简中/英文为目标。计划产物 `apps/frontend/dist`；桌面当前 `apps/desktop/ui`、server 当前 `phase01.html` 是开发页。正式切换 `frontendDist`、内嵌资产路由/同源 CSP 和打包脚本需要单独评审和原生复验；不要现在指向不存在的目录或关闭同源约束来接 Vite。

`crates/**`、daemon/server/desktop Rust、Bridge、`schemas/**`、SDK/types 生成物和 Mock 合约由后端负责人维护。接口缺口先提交变更说明（route、请求/响应、权限、错误/事件、旧客户端兼容和验收），后端同步 schema → 生成 SDK/types/mock → 真服务与契约测试 → 明确审批后更新 [v1 freeze](../schemas/v1.freeze.json)。禁止仅手改生成文件。v1 破坏性变更需另行版本决议；`pnpm generate` 不更新冻结摘要。

## 2026-12-10 多源及运行策略增量

市场 `pluginSources` 提供来源 ID、坐标、独立信任、镜像和可安装状态。可选 `risk` 给出缓存目标的签名风险与通报原因，`no_match` 表示该缓存版本未命中已接受通报，实际操作仍重新核验。解析目标及安装/更新请求可带 `sourceId`，省略时遵循既有来源选择。切换来源清除旧目标和计划，并重新确认。安装回执新增可选 `sourceId` 与 `coordinate`，旧回执按已有坐标恢复。

`isolationCapabilities()`、`instanceIsolation(id)`、`updateInstanceIsolation(id, {revision,policy,confirmed:true}, key)` 均为当前用户 IPC。模式 normal/isolated，旧请求省略 executionMode 时兼容普通运行，正式创建和导入页面要求显式选择。策略保存并不代表后端可执行，当前 available 为 false。`ISOLATION_UNAVAILABLE` 显示平台未就绪，`REVISION_CONFLICT` 重新读取，`INSTANCE_ACTIVE/INSTANCE_BUSY` 等待实例和任务停止。双语入口保留既有设计系统。

## 已有环境集成修复（2026-12-10）

导入页与 ExistingRuntimePicker 使用现有 SDK，不新增 DTO。后端已接受外部 Git 导入和显式入口的外部 Node 启动；默认托管启动门禁保留。运行环境登记不再藏在离线标签中，验证完成才选用；首次引导说明检测与选用的区别。见 [实现与验证](internal/existing-environment-launcher.md)。
