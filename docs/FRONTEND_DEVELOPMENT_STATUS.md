# Tsukimi（月见）前端开发状态与页面能力矩阵

2026-12-10 Windows 增量：主导航/工具页、任务抽屉、快速开始、实例常用/更多页签、计划摘要、统一动效和焦点策略已实现，前端 52/52 测试通过。引导/安装/导入/实例动作与连接 bootstrap 均补主机会话边界；后台下发可选环境要求，生产无 Mock fallback。完整原生 GUI/键盘/DPI/切换动画仍待实际复验。[记录与未完成范围](internal/windows-first-release.md)。

> **更新日期**：2026-12-08  
> **当前阶段**：Phase 09 — 正式前端开发完成（Windows Web 实机联调与浏览器视觉/E2E 验收通过；桌面静态嵌入与多平台实机待 Phase 10 联调）  
> **前端工程路径**：[apps/frontend/](../apps/frontend/)（生产产物输出至 `apps/frontend/dist/`）  
> **关联文档**：[设计系统](FRONTEND_DESIGN_SYSTEM.md) · [后端问题清单](FRONTEND_BACKEND_ISSUES.md) · [测试报告](FRONTEND_TEST_REPORT.md) · [Phase 09 验收](acceptance/phase-09.md)

---

## 1. 总体交付状态

- **24 个正式业务视图全部落地**（12 个全局视图 + 12 个实例子视图），共用同一套 Vue 3 + TypeScript + Pinia + `@tsukimi/sdk` 代码基线，无 `@tsukimi/mock` 生产依赖或硬编码假数据。
- **Transport 与安全契约完整接入**：统一经 [src/transport/factory.ts](../apps/frontend/src/transport/factory.ts) 调度 `DesktopTransport`（Tauri IPC）、`DesktopRemoteTransport`（桌面多主机远程）、`HttpTransport`（本机回环 / 同源 HTTPS Web），并接入 `watchEvents` 增量游标、WebSocket 实时推送、409 快照重同步、401 登录跳转与刷新后 CSRF 重认证提示。
- **能力矩阵驱动 UI（Capability-Driven UI）**：所有操作按钮、表单与子页面均实时读取后端 `/api/v1/capabilities`（本机 82 项 / 远程按账号与模块裁剪），后端未支持或当前权限不足时显式降级并给出原因，绝不伪造成功或静默隐藏错误。

---

## 2. 全局页面与真实接口映射表

| 页面 / 路由 | 源码文件 | 关联真实 API / SDK 方法 | 依赖 Capability | 真实联调状态 | 说明与当前后端限制 |
| --- | --- | --- | --- | --- | --- |
| 登录与首次引导 `/login` | [LoginView.vue](../apps/frontend/src/views/LoginView.vue) | `setup`, `login`, `logout`, `health`, `capabilities` | `auth.session` | **已实测通过**（真实 `tsukimi-server.exe` + Chromium） | 支持一次性 `bootstrap.secret` 初始化、密码登录、只读 `viewer` 登录、远程用户名登录；桌面 IPC 模式自动跳过。 |
| 首次使用向导 `/welcome` | [WelcomeWizardView.vue](../apps/frontend/src/views/WelcomeWizardView.vue) | `settings`, `updateSettings`, `networkSettings`, `updateNetworkSettings`, `probeNetwork`, `runtimePlatform` | `settings`, `onboarding`, `network.sources`, `runtime.detect` | **已实测通过**（真实后端 + Chromium 5 步全走通） | 含语言/主题/主题色、三目录与三种安装模式、代理/7890 实测/镜像策略、真实平台检测、4 入口分流及随时跳过。 |
| 首页与全局概览 `/` | [HomeView.vue](../apps/frontend/src/views/HomeView.vue) | `snapshot`, `remoteSnapshot`, `health`, `runtimePlatform`, `runtimes`, `tasks` | `events.snapshot`, `remote.instances` | **已实测通过**（浅色/深色/390px 移动端） | 真实实例/运行中/任务/运行时统计、快速操作、真实平台信息；未观测数据显示 `—` 或 `未知`。 |
| 多实例管理 `/instances` | [InstancesView.vue](../apps/frontend/src/views/InstancesView.vue) | `instances`, `remoteInstances`, `startInstance`, `stopInstance`, `restartInstance` | `instances.read`, `instance.lifecycle`, `remote.instances` | **已实测通过** | 支持按名称/框架/状态筛选；启停重启按 `instance.lifecycle` 能力启用并需二次确认；Web/Remote 模式下清晰展示权限边界。 |
| 新建 / 登记实例 `/instances/new` | [InstanceCreateView.vue](../apps/frontend/src/views/InstanceCreateView.vue) | `planInstance`, `installInstance`, `registerInstance`, `runtimes`, `task` | `instance.plan`, `instance.checkout`, `instances.register` | **Web 登记已实测通过**；桌面 Plan+Checkout 已对接 SDK | 桌面 `local` 走两阶段预检计划 + 签出任务；Web `admin` 走元数据登记；`instance.install`（依赖全装）依后端能力降级提示。 |
| 导入已有实例 `/instances/import` | [InstanceImportView.vue](../apps/frontend/src/views/InstanceImportView.vue) | `inspectInstance`, `importInstance`, `runtimes` | `instance.inspect`, `instance.import` | **已对接 SDK**（本机 IPC 专属，Web 模式正确降级） | 先只读检查框架/Git/锁信息，再经确认无损登记；绝不覆盖或修改原项目目录。 |
| 运行环境管理 `/environment` | [EnvironmentView.vue](../apps/frontend/src/views/EnvironmentView.vue) | `runtimePlatform`, `runtimeCatalog`, `runtimes`, `runtimeBindings`, `planRuntimeInstall`, `installRuntime`, `repairRuntime`, `uninstallRuntime`, `importOfflineRuntime`, `registerExternalRuntime`, `setRuntimeBinding` | `runtime.detect`, `runtime.catalog`, `runtime.inventory`, `runtime.install`, `runtime.bindings`, `runtime.offline`, `runtime.external` | **平台探测与 5 项目录已实测通过**；安装/绑定/离线/外部登记已对接 SDK | 涵盖 Node.js / Git / pnpm / Windows redis-windows / 浏览器；Linux/macOS Valkey 与托管字体（`runtime.fonts`）依后端 capability 诚实标注不支持。 |
| 任务与下载中心 `/downloads` | [TasksView.vue](../apps/frontend/src/views/TasksView.vue) | `tasks`, `task`, `cancelTask`, `retryTask` | `tasks.read`, `tasks.cancel`, `tasks.retry` | **已实测通过** | 展示阶段、真实字节/速率/ETA、不确定进度条、来源与错误分类、取消/重试；后端 `tasks.pause` 为 `unsupported` 显式说明。 |
| 插件市场 `/market` | [PluginMarketView.vue](../apps/frontend/src/views/PluginMarketView.vue) | `pluginCatalog` | `plugins.catalog` | **已实测通过**（真实加载 4 项内置审核目录） | 展示仓库、兼容框架、许可、审核日期与固定提交列表，可跳转至目标实例执行停机安装；自定义索引按后端能力提示未开放。 |
| 备份与恢复 `/backups` | [BackupsView.vue](../apps/frontend/src/views/BackupsView.vue) | `sqliteBackups`, `createSqliteBackup`, `previewSqliteRestore`, `applySqliteRestore` | `backups.sqlite` | **已对接 SDK**（本机 IPC 专属，Web 模式正确降级） | SQLite 在线一致快照列表、创建、预览与停机空路径确认恢复；整实例/加密/迁移能力诚实标注不支持。 |
| 计划任务 `/schedules` | [SchedulesView.vue](../apps/frontend/src/views/SchedulesView.vue) | `schedules`, `createSchedule`, `updateSchedule`, `deleteSchedule`, `scheduleRuns` | `schedules.restart`, `schedules.sqliteBackup` | **已对接 SDK**（本机 IPC 专属，Web 模式正确降级） | 支持固定间隔与每日固定 UTC 偏移、错过策略（`skip`/`run_once`）与执行回执历史；明确标注不支持 DST 与计划更新检查。 |
| 故障诊断与修复 `/diagnostics` | [DiagnosticsView.vue](../apps/frontend/src/views/DiagnosticsView.vue) | `diagnostics`, `exportDiagnostics`, `repairDiagnostics` | `diagnostics.inspect`, `diagnostics.repair` | **已对接 SDK**（本机 IPC 专属，Web 模式正确降级） | 展示 18 项真实检查结果、一键脱敏 JSON 报告导出，以及仅在检测到托管端口冲突时可用的受控修复确认。 |
| 远程主机管理 `/hosts` | [RemoteHostsView.vue](../apps/frontend/src/views/RemoteHostsView.vue) | `listDesktopRemoteHosts`, `DesktopRemoteTransport.{probe,login,logout}`, `remoteHost` | `remote.host` | **已对接 SDK 与 Store 隔离测试** | 桌面端列出启动参数审阅登记的远程主机、探测 TLS/hostId、认证切换与返回本机；切换主机自动清空旧缓存与游标。 |
| 用户、权限与审计 `/users` | [UsersAuditView.vue](../apps/frontend/src/views/UsersAuditView.vue) | `remoteAccounts`, `createRemoteAccount`, `updateRemoteAccount`, `rotateRemoteAccountPassword`, `revokeRemoteAccount`, `audit` | `remote.accounts`, `audit.read` | **已对接 SDK**（本机 HTTPS Server IPC / 审计能力门控） | 管理员可管理远程账号角色与实例/模块授权、轮换密码、撤销会话，以及分页查看审计日志。 |
| 软件更新 `/updates` | [UpdatesView.vue](../apps/frontend/src/views/UpdatesView.vue) | `health`, `capabilities` | `updates.verify`, `updates.apply` | **已实测通过** | 如实呈现 `updates.apply = unsupported`，提供 `tsukimi verify-manager-update` 离线 Ed25519 验签说明与手动通道指引，不伪造下载进度。 |
| 软件设置 `/settings` | [SettingsView.vue](../apps/frontend/src/views/SettingsView.vue) | `settings`, `updateSettings`, `networkSettings`, `updateNetworkSettings`, `probeNetwork`, `ownerState` | `settings`, `network.sources`, `network.probe`, `owner.shutdown` | **已实测通过**（深浅色、主题色、语言、revision 递增均通过） | 分外观、目录与安装策略、网络/代理/镜像/实测探测、桌面与后台行为 4 个页签；主题色为本地持久化，其余与后端设置同步。 |
| 关于与能力矩阵 `/about` | [AboutView.vue](../apps/frontend/src/views/AboutView.vue) | `health`, `capabilities`, `runtimePlatform` | `health`, `capabilities` | **已实测通过**（82 项实时能力检索与状态筛选） | 品牌说明、宿主平台与内核信息、可实时搜索筛选的完整后端能力矩阵。 |

---

## 3. 实例子页面与真实接口映射表

统一嵌套在 [InstanceLayout.vue](../apps/frontend/src/components/layout/InstanceLayout.vue)（路由前缀 `/instances/:id`）：

| 子页签 | 源码文件 | 关联真实 API / SDK 方法 | 依赖 Capability | 状态与降级说明 |
| --- | --- | --- | --- | --- |
| 运行概况 `/overview` | [InstanceOverviewView.vue](../apps/frontend/src/views/instance/InstanceOverviewView.vue) | `instanceProcess`, `instanceMetrics`, `instanceBridge`, `instanceMetricsHistory`, `instanceRunHistory` | `instance.process`, `monitor.history`, `monitor.runHistory`, `bridge.session` | 独立呈现进程观测态、Bridge 态与数据库态；分别展示进程运行时长与账号观测时长；无数据或过期时 SVG 趋势图断线不造假。 |
| 日志与实时终端 `/terminal` | [InstanceTerminalView.vue](../apps/frontend/src/views/instance/InstanceTerminalView.vue) | `instanceLogs`, `sendTerminalInput`, `resizeTerminal` | `instance.logs`, `terminal.input`, `terminal.resize` | 集成 `@xterm/xterm` + Fit + Search；默认只读锁定，解锁后按 UTF-8 ≤4096B 串行发送并附 UUID 幂等键，展示 `queued` / `unknown` 收据、断线提示与 `logTailLost` 缺口横幅。 |
| 机器人账号 `/accounts` | [InstanceAccountsView.vue](../apps/frontend/src/views/instance/InstanceAccountsView.vue) | `instanceBridge` | `bridge.session`, `accounts.login` | 展示 Bridge 观测到的真实账号列表与过期时间；`accounts.login` 为 `unsupported` 时诚实提示引导至授权终端交互，绝不伪造扫码或在线态。 |
| 适配器与 Bridge `/adapters` | [InstanceAdaptersView.vue](../apps/frontend/src/views/instance/InstanceAdaptersView.vue) | `instanceBridge`, `configureBridge`, `revokeBridge`, `bridgeHistory` | `bridge.session`, `bridge.configure`, `bridge.history` | 展示观测到的适配器列表、Bridge 握手/版本/能力、启用或撤销配置（需确认）及历史记录。 |
| 插件管理 `/plugins` | [InstancePluginsView.vue](../apps/frontend/src/views/instance/InstancePluginsView.vue) | `instancePlugins`, `scanInstancePlugins`, `installPlugin`, `updatePlugin`, `togglePlugin`, `uninstallPlugin`, `rollbackPlugin` | `plugins.scan`, `plugins.lifecycle` | 对比已安装与 Bridge 已加载状态，支持扫描、从目录安装、更新、启停、归档卸载（保留数据确认）与回滚。 |
| 依赖管理 `/dependencies` | [InstanceDependenciesView.vue](../apps/frontend/src/views/instance/InstanceDependenciesView.vue) | `planDependencies`, `applyDependencies` | `dependencies.plan`, `dependencies.apply` | 支持 root / workspace / plugin 三种作用域的冻结依赖预检计划与确认执行，明确声明不改原锁、不执行生命周期脚本。 |
| 配置管理 `/config` | [InstanceConfigView.vue](../apps/frontend/src/views/instance/InstanceConfigView.vue) | `instanceConfigProfile`, `guobaSchemas`, `guobaValues`, `guobaSave`, `guobaCallback`, `guobaGrants`, `updateGuobaGrant`, `offlineConfigFiles`, `readOfflineConfig`, `saveOfflineConfig`, `offlineConfigBackups`, `restoreOfflineConfig` | `config.profile`, `config.guoba`, `config.offline` | 三页签：框架本体只读配置、Guoba 中立动态表单（含敏感项掩码与授权管理）、离线 YAML/JSON/TOML 文本编辑（含行级 Diff、SHA-256 CAS、备份与恢复）。 |
| 数据库管理 `/database` | [InstanceDatabaseView.vue](../apps/frontend/src/views/instance/InstanceDatabaseView.vue) | `redisStatus`, `redisScan`, `redisKey`, `previewRedisWrite`, `applyRedisWrite`, `redisSnapshot`, `sqliteDatabases`, `sqliteSchema`, `sqliteRows`, `sqliteExport`, `leveldbInspect` | `database.redisRead`, `database.redisWrite`, `database.sqlite`, `database.leveldbInspect`, `database.valkey` | 完整覆盖托管 Redis 状态/SCAN/键值/60 秒预览确认编辑/RDB 快照、SQLite 敏感授权只读浏览与 CSV/JSON 导出、LevelDB 锁探测；Valkey 依能力降级。 |
| 文件管理 `/files` | [InstanceFilesView.vue](../apps/frontend/src/views/instance/InstanceFilesView.vue) | `listInstanceFiles`, `readInstanceFile`, `writeInstanceFile`, `remoteInstanceFiles` | `files.read`, `files.write`, `remote.files` | 本机支持受限相对路径（≤8 KiB UTF-8）停机 CAS 读写；远程 HTTPS 自动切换至 `remote.files` 只读目录列表。 |
| 版本与 Git `/versions` | [InstanceVersionsView.vue](../apps/frontend/src/views/instance/InstanceVersionsView.vue) | `inspectInstance` | `instance.inspect`, `instance.update` | 只读检查分支、commit、工作区脏状态；诚实提示 `instance.update` 未开放。 |
| 运行历史 `/history` | [InstanceHistoryView.vue](../apps/frontend/src/views/instance/InstanceHistoryView.vue) | `instanceRunHistory`, `instanceMetricsHistory` | `monitor.runHistory`, `monitor.history` | 分别展示启停/崩溃恢复分类明细、24 小时 30 秒原始采样与 30 天 UTC 小时聚合表。 |
| 实例设置 `/settings` | [InstanceSettingsView.vue](../apps/frontend/src/views/instance/InstanceSettingsView.vue) | `instanceConfig`, `updateInstanceConfig`, `instanceBindings`, `setInstanceBinding`, `instanceLeases`, `forgetInstance` | `instance.configuration`, `runtime.bindings`, `instance.leases`, `instance.forget` | 完整编辑启动参数/环境变量/数据库/重启退避/日志与终端策略、可视化全局继承/实例覆盖绑定、实时运行期租约，以及移除登记二次确认（保留磁盘文件）。 |

---

## 4. 平台与环境验证矩阵

| 目标环境 / 形态 | 验证状态 | 说明 |
| --- | --- | --- |
| Windows x64 + Chromium（Web 回环模式，直连真实 `tsukimi-server.exe`） | **已实机验证通过** | 完整完成首次引导、向导、实例登记、运行环境、插件市场、设置保存、深浅色与主题色切换、中英切换、82 项能力矩阵、Desktop `1280×800` 与 Mobile `390×844` 抽屉及无横向溢出核查。 |
| Windows x64 + Real WebSocket / Named Pipe Daemon IPC | **已实机验证通过** | 通过 [tests/phase09/live-backend.mjs](../tests/phase09/live-backend.mjs) 实测真实 `tsukimi-server.exe` WS 推送 + 断线重连续读，以及 `tsukimi-daemon.exe` + `tsukimi.exe health` IPC。 |
| Windows x64 Tauri 桌面壳构建与 Rust 测试 | **已构建并跑通现有套件** | `cargo +stable test --locked --manifest-path apps/desktop/Cargo.toml --all-features`（3 passed, 0 failed, 1 ignored）与 `build` 通过；正式 Vue 产物切换替换 `apps/desktop/ui` 需后端在 Phase 10 调整 `tauri.conf.json`（见 `FBI-002`）。 |
| Linux Headless Web Server 原生实机 / macOS WKWebView / Linux WebKitGTK / Windows ARM64 | **未实测（受限于当前主机环境）** | 代码遵循标准 Web API、无运行时 CSS 注入、支持触控与窄屏，但未在目标操作系统原生运行，不宣称已通过对应平台实机验收。 |
