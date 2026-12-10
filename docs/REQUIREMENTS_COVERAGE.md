# Phase 10 产品需求覆盖矩阵

## R5 最新状态（2026-12-10）

新增VMware证据门禁与68项分组矩阵；宿主测试不回填客体PASS，工程未实现、真实凭据、人工GUI、生产签名及其他平台分别登记。没有提高产品整体需求完成度或给出无依据百分比。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

基线为 [36 项 PRD](PRD.md)、[原始阶段提示词](planning/prompts/)和 `schemas/openapi.json`。页面位于 `apps/frontend/src/views`，Rust 路径以 `crates/` 为基准。测试列给出可定位的入口，执行情况见[集成报告](INTEGRATION_TEST_REPORT.md)。本轮原生证据仅 Windows x64，其他架构和系统按各自验证结果开放，详见[兼容矩阵](PLATFORM_COMPATIBILITY.md)。交付状态以完整用户动作判定。

| ID | 用户动作 | 实现与 API / 能力 | 页面 | 测试入口 | 已证平台或遗留限制 |
| --- | --- | --- | --- | --- | --- |
| TS-001 | 首次向导、偏好、路径 | `core/src/writes.rs`、`settings`、`desktop_request` | WelcomeWizard、Settings | `tests/phase10/browser.mjs`、`apps/frontend/tests/stores.test.ts` | Win x64 Edge 已证真实首次认证、F5 偏好及设置写；原生路径选择动作与完整向导未全验 |
| TS-002 | 平台及环境检测 | `runtime/src/platform.rs`、`runtimes/platform` | Environment | `tests/phase02/e2e.py` | Windows 子集；Unix ABI、字体及系统库待原生验证 |
| TS-003 | 多版本、引用、修复、离线安装 | `core/src/runtimes.rs`、`runtime/src/manager.rs`、`runtime-bindings` | Environment、InstanceSettings | `core/tests/runtime_native.rs`、`runtime_recovery.rs` | 有安装事务；自定义根与系统安装缺口 |
| TS-004 | Node、Git、pnpm、Redis/Valkey、浏览器及字体 | `runtime/src/provider*.rs`、`manifests/runtimes` | Environment | `tests/phase02/puppeteer.cjs`、`runtime_catalog_review.py` | 五个 Windows 归档；Unix Git/Valkey、托管字体、FFmpeg 待证据 |
| TS-005 | 代理及镜像、协议和连通性 | `network/src/{proxy,lib}.rs`、`network/probe` | Settings、WelcomeWizard | `network/src/tests.rs`、R1 固定 Git 回退试验 | Win x64 正式框架任务实际经管理器 Git 代理访问与换源。机器人/pnpm 独立代理及凭证仍有缺口 |
| TS-006 | 下载进度、后台、取消、重试、历史 | `core/src/tasks.rs`、`network/src/cache.rs`、`tasks/*` | Tasks | `core/tests/runtime_recovery.rs`、`tests/phase02/e2e.py`、`tests/phase10/r1_install_faults.py` | 有持久化与续传。R1 实证三次网络预算、取消、失败保留和正式 GUI 新 attempt；暂停未实现 |
| TS-007 | Miao/TRSS 完整安装及默认启动 | `framework/src/{git,install,native_addon,managed_launch}.rs`、`core/src/{instances,lifecycle}.rs`、`instance.frameworkStart` | InstanceCreate、InstanceOverview | `tests/phase10/framework_defaults.py --r1-desktop`、`--r1-runtime-faults` | Windows x64 开发机两框架空目录联网固定检出及启动，Miao 正式界面创建与重试，独立 Redis/实际浏览器/Bridge/锅巴。账号登录、干净机、自定义源未验或未交付；安装任务保留 `complete:false` |
| TS-008 | 无损导入与移除 | `framework/src/inspect.rs`、`core/src/instances.rs`、`instance.inspect/import` | InstanceImport | `tests/phase03/e2e.py` | 可导入及保留文件；已有外部进程完整接管受限 |
| TS-009 | 多实例隔离 | `core/src/{instances,lifecycle,instance_database}.rs`、bindings | InstanceSettings、Overview | `core/tests/instance_contract.rs`、`tests/phase10/framework_defaults.py` | Windows x64 双真实框架使用独立 Node 进程、私有 Redis 端口及数据目录；占用端口拒绝且保持外部监听 |
| TS-010 | 进程树、退避、停止、重开 GUI | `supervisor/src/{windows,unix}.rs`、`core/src/lifecycle.rs` | Instances、InstanceOverview | `tests/phase10/framework_defaults.py --exercise-recovery --desktop <正式程序>`、`--r1-runtime-faults`、`supervisor/tests/native.rs` | Win x64 两真实 Node/Redis GUI 退/重开同身份，TRSS external 退出码 0/异常 17 与熔断，Miao 管理器重启建立新会话。Miao 主人指令、Unix 原生待证 |
| TS-011 | 日志、终端输入、调整尺寸及重连 | `core/src/instance_logs.rs`、`terminal.input/resize` | InstanceTerminal | `tests/phase03/terminal-transport.test.mjs`、`apps/frontend/tests/terminal-ws.test.ts` | 原生 IPC 与浏览器的授权范围不同 |
| TS-012 | Git 分支、dirty 保护及回滚 | `framework/src/{git,plugins}.rs`、`instance.inspect` | InstanceVersions、InstancePlugins | `framework/tests/plugins_native.rs` | 已审插件版本与回滚；框架版本切换未实现 |
| TS-013 | 项目文件浏览、CAS 与审计 | `framework/src/project*.rs`、`core/src/project_operations.rs`、`files/*` | InstanceFiles | `framework/tests/project_files.rs` | 受限相对路径；跨存储硬崩溃回滚尚无证明 |
| TS-014 | Bridge 安装、认证、心跳、重连 | `core/src/{bridge,bridge_manager}.rs`、`packages/manager-bridge/src/index.ts`、`bridge.session/configure/history` | InstanceCreate、InstanceSettings、InstanceOverview | `core/tests/{bridge_transport,bridge_upstream}.rs`、`tests/phase10/framework_defaults.py` | Win x64 两实际默认进程握手/插件观察，Miao 预登录为 connecting，账号授权/其他平台未验 |
| TS-015 | 账号、适配器、在线及登录挑战 | `packages/manager-bridge/src/index.ts`、`manifests/adapters`、`instanceBridge` | InstanceAccounts、InstanceAdapters | `tests/phase04/e2e.py` | 观察与真实账号登录分开；缺授权账号及完整适配器写操作 |
| TS-016 | 多源市场、签名信任、Git/单 JS 停机生命周期 | `market`、`core/market`、`core/market_install`、`framework/plugins` | 正式 PluginMarket、InstancePlugins、Guoba 入口 | `market/tests/multisource.rs`、`core/src/market/tests/multisource.rs`、`tests/phase10/registry-interop.mjs`、`apps/frontend/tests/market-sources.test.ts` | Registry v3 互操作及双框架 JS 跨源文件回滚通过，完整在线 Git 切源待验，见[专项](internal/phase10-multisource-isolation.md) |
| TS-017 | 项目及插件依赖、锁、原生扩展 | `framework/src/{dependencies,native_addon}.rs`、`dependencies.plan/apply` | InstanceDependencies、InstanceCreate | `framework/src/dependencies/tests.rs`、`tests/phase03/e2e.py --prepare-native-addons` | 冻结安装与 Miao 单一固定 SQLite 补件；全量原生依赖与脚本授权待验 |
| TS-018 | 框架配置与 Guoba 动态表单 | `core/src/bridge_guoba.rs`、`packages/manager-bridge/src/guoba.ts`、`config.guoba` | InstanceConfig、GuobaDynamicForm | `tests/phase05/{guoba_owner.py,guoba-upstream.mjs}` | Win x64 生产 owner 与三个真实来源回调保存/持久化再验；不是任意插件/账号兼容性保证 |
| TS-019 | YAML/JSON/TOML 文本编辑、冲突、恢复 | `core/src/config_files.rs`、`config.offline` | InstanceConfig | `tests/phase05/project_api.py` | 仅受限文件，大小、敏感值与停机要求仍生效 |
| TS-020 | Redis/Valkey 分页、类型、TTL、持久化 | `core/src/{redis_admin,redis_write,instance_database}.rs` | InstanceDatabase | `tests/phase06/{owner_operations,redis_aof_replay}.py` | 有私有 Redis RDB 与受限写；Valkey、生产 AOF 和外部 TLS 未完整 |
| TS-021 | SQLite 浏览/导出/一致备份、LevelDB | `core/src/{sqlite_data,maintenance_backup,leveldb}.rs` | InstanceDatabase、Backups | `core/tests/sqlite_maintenance.rs`、`tests/phase06/leveldb-lock.mjs` | SQLite 受限只读；LevelDB 仅检查锁/目录 |
| TS-022 | CPU/RSS、账号、会话、历史聚合 | `core/src/resource_history.rs`、`monitor.history/runHistory` | InstanceOverview、InstanceHistory | `tests/phase06/monitor_scheduler.py` | 只聚合已观测数据；账号场景待授权实测 |
| TS-023 | 整实例备份、恢复、迁移、完整性 | `core/src/instance_backup/`、`runtime/src/instance_archive.rs`、`backups.sqlite/instance/migration` | Backups、本机 CLI | `tests/phase10/instance_snapshot.py`、`tests/phase10/r3_migration.py` | 双 Windows x64 owner 离线交接、SQLite/RDB 读回、源保留及防重；真实异机、跨 OS、自动依赖重建和加密待验或未交付 |
| TS-024 | 端口诊断、修复与脱敏报告 | `core/src/diagnostics.rs`、`diagnostics.*` | Diagnostics | `tests/phase06/owner_operations.py` | 受控端口修复；深层网络和原生库诊断不足 |
| TS-025 | 定时重启、备份及错过策略 | `core/src/schedules.rs`、`schedules.*` | Schedules | `tests/phase06/monitor_scheduler.py`、`sqlite-schedules.test.mjs` | 固定 UTC 偏移、SQLite 备份；DST、更新与整实例备份待实现 |
| TS-026 | 多远程主机、断线与数据隔离 | `service/src/remote.rs`、`apps/desktop/src/remote.rs`、`remote/*` | RemoteHosts | `tests/phase07/{remote_owner,desktop_remote_native}.py` | HTTPS 受限投影、桌面轮询；凭证持久化未实现 |
| TS-027 | 角色、逐实例授权与安全审计 | `service/src/{auth,remote,web}.rs`、`auth/*` | Login、UsersAudit | `tests/phase10/browser.mjs`、`tests/phase07/desktop_remote_native.py` | Win x64 Edge admin/viewer F5、权限隔离；Rust 连接器双 HTTPS owner 与角色核对；生产 TLS 凭证及全页未验 |
| TS-028 | 单一 API、SDK、能力、事件游标 | `schemas/openapi.json`、`packages/sdk/src`、`service/src/lib.rs` | 全部页面 | `scripts/contracts.mjs --check`、`tests/phase08/*.test.mjs`、`tests/phase10/market-contract.test.mjs` | 39 份冻结、279 DTO、139 操作，多源和运行策略增量一致。其他原生引擎未测 |
| TS-029 | 托盘、关窗、自启、通知、选择器 | `apps/desktop/src/{main,shell,windows_shell,windows_autostart,windows_notifications}.rs` | Settings、WelcomeWizard、InstanceImport | `apps/desktop/tests/portable-smoke.py --notification`、`windows_autostart` 单测 | Win x64 三种关窗及 Windows Shell 通知接受，选择器完整交互、自启写入、通知实际展示未验 |
| TS-030 | 更新验签、应用及失败回滚 | `apps/desktop/src/desktop_update.rs`、`crates/local/src/desktop_update.rs`；独立 Server CLI | 正式 Vue Updates、Server 手动签名 | `tests/phase10/r3_desktop_update.py`、`apps/cli/tests/manager_update.rs` | Win x64 安装布局及便携回环签名更新、失败回滚和真实试验库升级；不允许不安全降级。生产信任、静默更新与干净机安装器待验或未交付 |
| TS-031 | Windows 安装版、便携与卸载保留 | `apps/desktop/scripts/{package_windows,stage_windows_nsis}.py`、`tauri.nsis.conf.json` | 安装器、首次启动 | `apps/desktop/tests/portable-smoke.py`、NSIS 解包 SHA-256 | Win x64 测试 ZIP 已实跑并同卷迁移；未签名 NSIS 只核对载荷，安装/升级/卸载、跨卷与 ARM64 未验 |
| TS-032 | macOS/Linux 桌面及 Linux 无桌面 Server | `apps/{desktop,server}`、`service/src/web_assets.rs`、`distribution/headless` | 启动与全部 Web 路由 | `tests/phase07/headless_smoke.py`、`tests/phase01/headless_deps.py` | Win x64 PE 优化版无 Node PATH、正式 Vue、IPC 停机；Linux musl 交叉失败，无原生 Linux/macOS 证据 |
| TS-033 | 简中英文、响应式、降级和真实页面 | `apps/frontend/src/{i18n,router,components,views}` | 全部页面 | `apps/frontend/tests`、`tests/phase10/browser.mjs` | 保留 Phase 09 设计，Win x64 Edge 桌面/移动视口截图、语言/深浅色/主题色持久与生产 CSP 子集；非全页验收 |
| TS-034 | 目录与凭证隔离、安全归档、迁移 | `core/src/layout.rs`、`local/src`、`runtime/src/{storage,archive}.rs` | Settings、Environment | `core/tests/{engine,runtime_recovery}.rs` | 第二用户、凭证库、跨盘与升级矩阵未验 |
| TS-035 | 自动化、许可、SBOM、校验与签名 | `.github/workflows`、`scripts/{release_inventory,release_scan,offline_npm_audit}.py`、`manifests/runtimes` | About、发行附件 | 契约、PE/ZIP 摘要、RustSec/OSV 与 SBOM | Win x64 445 组件锁图及 NOTICE 草案，十载荷标记扫描通过；残余公告、再发行许可、生产签名和原生 CI 未闭环 |
| TS-036 | 安全运行、目录及四类网络授权 | `core/src/isolation.rs`、`instance.isolationPolicy`、`instance.secureExecution` | 创建、导入、InstanceSettings | Core isolation 单测、`apps/frontend/tests/isolation.test.ts`、市场契约测试 | 策略持久化、停止态 revision、权限和不可用阻断通过。平台执行器与网络强制控制未实现，安全模式 unsupported |
