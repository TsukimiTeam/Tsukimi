# 开发状态

## Windows 运行环境安装与故障提示（2026-12-14）

在 Windows 11 虚拟机定位并修复下载校验后缓存文件名异常。独立测试目录中完成 Node.js 在线安装和四项运行环境复测。开始向导提供混合模式、便携模式和系统环境的中英文说明，任务中心按真实原因显示缺文件、网络连接失败等提示。[验收记录](acceptance/phase-10.md#windows-运行环境安装与故障提示2026-12-14)

## Windows 安装版启动修复（2026-12-13）

在 Windows 11 虚拟机确认 0.0.2 从默认安装目录启动时没有出现窗口。新启动路径将安装文件和数据分开，沿用旧数据根并对启动失败给出系统对话框。 [复现和验证](internal/windows-desktop-startup.md)

## Windows 便携版实例修复（2026-12-13）

本地构建已在 Windows x64 验证新建实例的环境检查、安装确认和已有 TRSS 项目的管理连接。界面按语言显示简称，关于页保留全称。测试范围和限制见[验证记录](internal/portable-instance-repair.md)与 [ADR 0027](decisions/0027-portable-instance-compatibility.md)。未发布新版本。

## Windows 0.0.1 测试预览（2026-12-10）

程序版本统一为 `0.0.1`。私有仓库 `TsukimiTeam/Tsukim` 的预发行仅由 `v0.0.1` 触发；它不使用正式更新渠道，不改动插件 Registry。正常 Windows 会话下，Node 回归 93 通过/1 跳过、前端 52 通过、Rust 主 workspace 190 通过/25 忽略、独立 Desktop 6 通过/1 忽略；干净 Windows 安装、完整账号及隔离能力仍有未完成项。[验证与待发布事项](internal/windows-preview-0.0.1.md) · [测试版说明](../.github/release-notes/0.0.1-preview.md)。

## Windows 完整首发实施（2026-12-10，部分交付）

已落实 Windows 检查/候选/独立签名验收/标签发布和 Pages 更新基础设施，主导航、快速开始、计划摘要、任务侧栏、切换动效和跨主机响应清理。安装版本要求由 Rust 后台提供，39 契约/280 DTO/139 操作。前端 52 测试、构建及专项检查通过；完整 Node/Rust 回归仍有失败。后端规划尚未补齐，不满足正式首发；无远端提交、标签或发行。[实施与验证](internal/windows-first-release.md) · [发行流程](WINDOWS_RELEASE.md)。

## 首次引导修复（2026-12-10）

已修复长内容无法滚动及未告知默认具体路径的问题，并将重建的 Windows 程序更新到本机 `local-deployment/`，保留原程序及用户数据。前端 35 项单测、类型/lint、Desktop fmt/Clippy/4 项单测和 release 构建通过；WebView 实机因执行环境拒绝访问及审批超时未完成。[修复、交付与验证边界](internal/onboarding-scroll-paths.md)。

## 本机部署（2026-12-10，等待运行验证）

已在 `local-deployment/` 放置并校验 R5 四个程序、许可、SBOM 和启动/使用说明；已有 WebView2。受限环境拒绝本机 IPC/回环连接并无法解析下载域名，正常会话自动审批两次超时，运行时和实例尚未安装。本次没有完成完整部署验证，见[部署记录](internal/local-deployment-2026-12-10.md)。

## R5 最新状态（2026-12-10）

R5已交付内部VMware工具、正式候选与文档；默认Rust186+Desktop4、Node92、Vue31、Registry5通过，另6个原生忽略用例通过、1个missing-pin专项因宿主DNS前置失败。修复发行SBOM可选依赖误收录。客体认证仍BLOCKED_CREDENTIAL，未运行客体测试。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

## 当前状态：Phase 10 部分交付，未满足发行条件

**多源市场与安全隔离，部分交付。** Registry v3、多源选择、逐源信任及通报、恢复点来源核对已实现，签名历史互操作与两框架无害 JS 文件生命周期回归通过。运行策略、显式模式选择及不可用阻断已实现，三个平台的安全执行器、网络强制控制和系统准备流程尚未实现。开工基线为本体 `master` 与 Registry `main` 均无提交。实测结果与未完成项见[专项记录](internal/phase10-multisource-isolation.md)。

**GitHub 安装反代与插件防护。** 两个独立本地工作树已就位。安装器支持用户指定 GitHub 前缀，维护者 Registry v2 支持签名恶意通报与撤回。当前用户 IPC、正式设置页、跨页告警、停机隔离和手动恢复已接入。原生与网络验收边界见[专项记录](internal/phase10-install-protection.md)。

**R4 安全、许可及发行工程：部分交付。** 管理器 SQLite `3.54.1` 与 npm 测试链更新，仍有 Vue I18n、外部依赖及许可门禁。最新 Windows x64 便携包/SBOM/NOTICE 及 Linux x64 静态交叉 ELF 已生成，NSIS 623 未生成新安装器，干净机未验。见 [R4 实证和剩余项](internal/phase10-r4-security-release.md)。

**R3 迁移与桌面更新：Windows x64 隔离验收。** 双 owner 离线迁移保留原实例、SQLite、插件及私有 Redis，目标单独审阅后才可启动。从隔离回环源在正式 WebView2 实际升级两种桌面布局及配对 Daemon，回归篡改、占用、进程中断和失败撤回。迁库前快照已验，不允许旧程序自动打开新库。与独立 Server 激活分开取证；真实跨主机/跨 OS、生产信任材料和干净 NSIS 生命周期尚未验。见 [R3 报告](internal/phase10-r3-migration-update.md)。

**R2 插件市场：部分验收。** 两站五分类、402 规范身份、缓存与三次回退、正式嵌入市场、双真实框架的 Git/单 JS 管理和 Miao Guoba 有本机证据。独立 Registry、信任与防回放已实现并以隔离密钥测试；未配置生产签名或地址，未在正式市场授予任何真实插件验证。见 [R2 进度](internal/phase10-r2-progress.md) 和 [测试与恢复点](internal/phase10-r2-test-report.md)。

Windows x64 开发机通过 [Phase 10-R1 专项](internal/phase10-r1-miao-installation.md)。正式 WebView2 发起 Miao 在线冷装，伴随 Git 故障按三次预算停止，界面重试从空路径成功。两真实默认入口、独立 Redis、受管 Chromium 实际截图、进程内 Bridge、实际锅巴读改恢复与 GUI 后台接管已证。Miao 实际 Redis 端口冲突、Chromium 启动失败后恢复及管理器重启通过；TRSS external 重启、异常恢复与熔断已回归。已交付停止态项目＋Redis 快照、新实例恢复、Windows 通知与独立 Server 本地签名激活子集。真实账号、干净机安装/升级/卸载、残余安全告警和发行签名仍是独立门槛，无 Release Ready 平台。

[子阶段进度](PHASE10_PROGRESS.md) · [实跑与失败](INTEGRATION_TEST_REPORT.md) · [35 项需求覆盖](REQUIREMENTS_COVERAGE.md) · [剩余任务](internal/phase10-remaining-tasks-report.md) · [发行制品与阻塞](RELEASE_READINESS.md) · [验收](acceptance/phase-10.md)。v1 冻结门禁仍启用；最新增量见 ADR [0015](decisions/0015-phase10-managed-framework-launch.md)、[0016](decisions/0016-phase10-stopped-instance-snapshots.md)。

## Phase 09 正式前端开发（历史）

2026-12-08，Phase 09 **正式前端交付完成（前端开发与 Windows Web 实机联调通过；产品整体验收仍为 partial，待 Phase 10 静态嵌入、SDK 修复与跨平台实机联调）**。Git 为无提交的 `master`；未修改任何 Rust 后端、`packages/sdk/**`、`schemas/**` 或冻结契约，未发布或修改系统环境。[09 验收](acceptance/phase-09.md) · [设计系统](FRONTEND_DESIGN_SYSTEM.md) · [页面能力矩阵](FRONTEND_DEVELOPMENT_STATUS.md) · [后端问题清单](FRONTEND_BACKEND_ISSUES.md) · [测试报告](FRONTEND_TEST_REPORT.md)。

| 状态 | 实际成果与影响 |
| --- | --- |
| completed（前端与设计） | 在 `apps/frontend/` 落地完整 Vue 3 + TypeScript + Vite 8 + Pinia + vue-i18n + xterm.js 正式前端：原创“Quiet Lunar Precision（静月精工）”设计系统与弯月/托盘/Favicon 矢量图标、月白浅色 / 静夜深色 / 跟随系统 + 6 套可访问主题色、中英双语、24 个全局与实例业务视图、14 种 Guoba 中立动态表单控件与全部安全二次确认/脱敏诊断组件。 |
| completed（本机检查与联调） | `vite build`（1.12s，主 CSS `6.41 kB` gz，xterm 懒加载 `71.16 kB` gz）、`vue-tsc` 0 错、`eslint --max-warnings=0` 0 错、`vitest` 24/24 通过；v1 冻结契约零漂移、Phase 01–08 回归 83/83 通过（含真实 Rust owner 与 `apps/` 零 Mock 静态检查）；`tests/phase09/live-backend.mjs` 实测真实 `tsukimi-server.exe` 全流程、真实 WebSocket 实时推送与断线重连续读及 `tsukimi-daemon.exe` Named Pipe IPC；桌面 Rust `test`/`build` 通过。 |
| completed（Chromium 实机 E2E） | 经真实隔离后端 + Vite 同源精确代理完成浏览器端到端与视觉审查（首次引导、5 步向导、首页、实例登记与详情、运行环境 5 项目录、插件市场 4 项、设置与深浅色/青瓷/语言切换、82 项能力搜索、Desktop `1280×800` 与 Mobile `390×844` 抽屉零横向溢出，控制台 0 未捕获 JS 错误）。 |
| partial / blocked（移交 10） | 实机发现并登记 `FBI-001`（`@tsukimi/sdk` `HttpTransport` 在 Chromium 中 `this.#send` 触发 `Illegal invocation`，前端已在 `factory.ts` 临时规避待后端修复）、`FBI-002`（Tauri `frontendDist` 与 `web.rs` 切换嵌入 `apps/frontend/dist`、SPA 路由、CSP 与替换 `build.rs` 占位图标）、`FBI-003`（桌面原生选择器/通知/关窗偏好/自启 IPC）、`FBI-004`（Web 刷新后 CSRF 恢复）及 Linux/macOS/ARM64 原生实机未测。等待用户指令进入 Phase 10。 |

## Phase 08 交付记录：后端审计与前端交接（历史）

2026-12-08，Phase 08 **交接完成（产品验收 partial）**。Git 为无提交的 `master`；本机普通用户、专用目录及回环验证。未制作正式 UI、修改系统环境或发布。[验收](acceptance/phase-08.md) · [前端入口](FRONTEND_HANDOFF.md) · [发行门槛](RELEASE_READINESS.md)。

| 状态 | 实际成果与影响 |
| --- | --- |
| completed（本机检查） | Rust 140 通过/19 ignored、桌面 3 通过/1 ignored（远端单跑通过），fmt/Clippy/default build 通过；pnpm 83/83，含真实 owner 回环，五个明确 Mock 场景已运行。 |
| completed（交接） | v1 冻结 34 份、226 DTO/112 操作，真实 Bridge capability、SDK 中止和快照恢复、开发启动和页面权限地图；无提交可填入 `sourceCommit`，不暗示发布。 |
| partial（功能） | 会话替换、实例收尾和 Guoba 未知结果修复；Windows 默认 owner 双实例、GUI 重连、Redis/SQLite/Guoba、真实 HTTPS/桌面远端、只读 Headless PE、未签名 ZIP 与手动验签。保留不支持项。 |
| blocked（发行/原生） | 其他原生平台与第二 Windows 用户、默认框架完整安装与 PM2/Unix exec、真实账号授权、NSIS/跨卷、全备份、生产签名/许可/SBOM 与自动更新。CI 未远程执行。 |
| planned | 用户授权后才进入 Phase 09；前端使用冻结 SDK 和已实测入口，正式 Vue 静态嵌入/同源 CSP 另验。 |

开工计划与风险（保留）：

| 计划 | 前置依赖 | 风险与判据 |
| --- | --- | --- |
| 复核 00–07 和当前 Windows 基线 | 阶段验收、已锁工具、审核归档及固定源码缓存 | 独立记录历史与本轮实跑；不触碰生产项目，不把 Windows/交叉检查作其他原生证据 |
| 审查权限、所有权、任务与数据边界 | 生产入口、私有 SQLite/Redis、真实 Windows 进程与 Bridge | 优先修正已确认的越权、丢数据或生命周期缺陷；用限定范围的防御性回归，不放宽不支持的能力 |
| 冻结契约与验证交接入口 | 生成 Schema/SDK/Mock，真实 HTTP/IPC 和受限开发夹具 | 不做生产 Mock；断线、取消、重连与未执行结果分别表示，不猜接口或把阻塞改为完成 |
| 复跑检查并发布本地交接文档 | Rust/pnpm 适用套件、真实 Windows E2E、目标平台及授权证据 | 不创建发布物或新提交；P0/P1 和可复验缺口明确标注，待用户授权后才进入 09 |

## Phase 07 交付记录：远程安全桌面与发行（partial）

2026-12-08，Windows x64 当前用户。**本机关键链路通过，阶段整体部分验收。** 无提交的 `master`，仅隔离目录/回环验证，不上线公网、不改变系统环境、不发布。[验收与复现](acceptance/phase-07.md) · [ADR 0009](decisions/0009-remote-and-distribution.md) · [API/SDK](API.md#phase-07-远程-https-桌面与发行) · [前端交接](FRONTEND_PHASE07.md)。

| 状态 | 实际成果 / 影响 |
| --- | --- |
| partial | HTTPS 安全边界、三角色和实例/模块授权、两个同名主机隔离、目录投影、WSS 撤销与重连实测；远端不给 `local`，不提供公网管理、远程写/执行、内置 SSH 或持久客户端密码 |
| partial | Windows 原生桌面 TLS 多主机轮询和 WebView 本机生命周期；未签名 ZIP 解包、中文路径同卷移动、SQLite 校验通过；缺 NSIS/Tauri CLI，不声称安装/卸载通过。通知、通用选择器、主题/窗口状态、自启未完成 |
| partial | 实际 PE 的独立 Ed25519 手动验签（不替换）、独立 Headless PE 依赖审计和认证静态路由；Linux GNU/musl/ARM64、macOS 和签名/移植仍未验 |
| completed（本机检查） | 前置原生接口 12 项、SQLite 8→9 旧数据保留和 host ID 持久；主 Rust 138 通过、19 忽略，桌面 3 通过、1 原生入口另跑通过；JS 68 通过，226 DTO、112 操作，17 个生产响应严格验证 |
| blocked / unsupported | OS vault/持久登记、生产网络证书、签名、更新应用与回滚、完整 NSIS/其他平台、正式 SBOM/NOTICE 和再发行；仅编写手动 CI，未远程执行。等待明确授权 Phase 08 |

开工计划与前置风险（保留）：

| 计划 | 前置依赖 | 主要风险与验收边界 |
| --- | --- | --- |
| 重跑 Phase 06 关键回归 | 已锁工具、私有 runtime/项目、真实 IPC | 保留既有本机权限；不打开用户项目 |
| 接入 HTTPS、作用域鉴权与主机隔离 | 单 owner、受信端点、私有凭证、同一核心 | 禁止把远端主体等同 local；细粒度权限与断线逐项实测 |
| 扩展桌面壳、安装和更新基础 | 已有 Tauri/owner 生命周期、已审工具链与发行物 | 不静默自启/安装，不捆绑未授权依赖，不自替换未验证二进制 |
| 同步契约、验收与交接 | Rust/pnpm、原生测试、构建产物与证据 | 缺平台或生产密钥时只标测试产物或阻塞，不上报虚假通过 |

## Phase 06 交付记录：数据库监控备份与诊断（partial）

2026-12-08，Windows x64 当前用户。已获 Phase 06 授权，实际完成本机运维子集，未进入 Phase 07。测试仅用隔离目录和回环。Git 为无提交的 `master`，保留既有工作。[验收、原始日志与复现](acceptance/phase-06.md) · [ADR 0008](decisions/0008-data-operations.md) · [API/SDK](API.md#phase-06-数据库监控备份与诊断)。

| 状态 | 成果与影响 |
| --- | --- |
| partial | 托管 Redis 8.12.1 INFO、五类值/SCAN/TTL、既有小 String 确认改删、RDB。生产 IPC 写入及重启读回通过；仅独立探针验证同版 AOF 重放，生产 AOF/跨版本、Valkey 和外部 TLS/ACL 未完成 |
| partial | SQLite 受限只读与 WAL 一致快照，防覆盖恢复，实测审计/提交故障补偿；计划快照也可列出与预览。LevelDB 只检查真锁。未交付全实例备份、加密、自动保留、跨平台迁移或 LevelDB 数据访问 |
| partial | 实际 Job/Redis/卷状态与持久历史，过期 Bridge 不造值。定时重启/SQLite 快照、忙跳过、owner 重开防重已验；固定 UTC 偏移，IANA/DST 和检查更新未做 |
| partial | 脱敏离线诊断及自动端口修复，实际 listener 和项目不受影响。无任意修复，未知 addon 与网络保持未知 |
| completed（本机检查） | 桥接/实例前置 23 项及两配置生产入口回归；Rust 134 通过、19 ignored（新增原生 Redis 另跑通过），JS 61 通过。209 DTO、102 操作；两组共 31 个真实 IPC 回包通过 Schema |
| blocked / planned | Linux/macOS/ARM、第二 Windows 身份、签名及分发授权仍独立验收；不把 Windows Headless feature 编译当作 Linux 证明。等待 Phase 07 明确授权 |

开工计划与前置风险（保留）：

| 计划 | 前置依赖 | 风险与验证边界 |
| --- | --- | --- |
| 复核 Phase 05 和实例所有权 | 已验 owner、运行时归档、锁和本地 IPC；复跑适用的基线 | 不使用用户项目、库或账号；不以以前的日志代替本轮回归 |
| 实现各数据库的受限访问和一致快照 | 固定 Redis/Valkey provider、受控项目根、SQLite WAL、LevelDB 上游实际连接语义 | 不把共享库作为实例私有库；不打开持锁 LevelDB，不把单文件复制视为 WAL 备份 |
| 接入监控、备份恢复、调度及脱敏诊断 | 同一 owner、实例互斥、持久历史、可信生成物 | 无观测保持未知，恢复需确认且不默认覆盖；不执行诊断中的任意命令 |
| 同步 API、SDK、测试和验收 | 固定 Rust/Node/pnpm、隔离测试和真实 transport | Windows 原生与其他平台、真实上游与 fixture 分开计证；只记录实际结果 |

## Phase 05 交付记录：插件依赖与锅巴配置（partial）

2026-12-08，已获 Phase 05 授权；不进入 06。Git 为无提交的 `master`，保留现有工作树。仅在授权的私有试验项目、当前用户权限和回环端口下验证，无发布、全局安装或生产项目修改。

Windows x64 已通过停机插件主链路、受限冻结依赖、离线配置，以及实际锅巴支持文件的生产 IPC/Bridge 回调验收；**不是完整 Phase 05 或多平台完成**。[验收、原始日志与复现](acceptance/phase-05.md) · [ADR 0007](decisions/0007-project-changes-and-guoba.md) · [前端表单交接](GUOBA_SCHEMA.md)。

| 状态 | 实际成果 / 影响 |
| --- | --- |
| partial | `planet-plugin` 两真实固定提交，安装/更新/启停/归档式卸载/回滚；两份真实上游 loader 实测候选排除，dirty 与同名保护；仅内置审核目录，客户端可筛选 |
| partial | Windows 根/workspace/独立插件冻结安装，官方 HTTPS 与独立离线缓存，严守原锁及 no-scripts；生产 API 在线 19、离线 7 个真实响应通过 Schema，重开后计划和收据验过。任意重锁/代理/更新/ABI 构建未开放 |
| partial | 两固定框架真实配置默认/覆盖、敏感遮蔽；已有 YAML/JSON/TOML 精确文本、8 KiB/安全解析、CAS/备份/补偿。真实配置 API 无需 Bridge；未知框架或生效时机不猜测 |
| partial | 生产 owner 连接固定框架模块宿主，真实 Guoba 支持文件读/写；三份实际支持文件另有独立 callback 证据。动态行为与敏感授权使用受控 fixture，不能推断全量组件、账号或默认框架启动 |
| completed（本机检查） | Rust 125 通过、18 显式 ignored；JS 55 通过；156 DTO、79 操作、SDK/types/开发 Mock 和 Wire 已同步。Headless feature 检查不是 Linux 原生结果 |
| blocked / unsupported | 自定义/第三方索引、热切换、未审脚本、全量锅巴、Linux/macOS/ARM/Valkey 原生及发行授权；Guoba 回调可能在超时后提交，需读回核对而非重放 |
| planned | Phase 06 仅在用户明确授权后开始；先核查受管数据库/数据根、私有备份和凭证排除、恢复判据及任务互斥 |

开工计划与风险保留如下：

| 计划 | 前置条件 | 失败边界 |
| --- | --- | --- |
| 复核依赖和修复相关前置缺陷 | 00–04 原生证据、固定源码和已安装工具，重新核查 Bridge 握手与会话投影 | Phase 04 缺阶段验收报告，真实两框架运行未通过不得补标成功 |
| 实现插件管理、冻结依赖和离线配置 | 框架目录、Git 与锁版本必须可核查；复用实例权限、任务和安全路径 | 不自动执行代码或脚本；未知来源、带链接目录和不可恢复写入拒绝或降级 |
| 审计并打通可用的 Guoba 运行时接口 | 两个固定上游源码和真实插件支持文件；独立 Bridge 授权 | 非沙盒，不传 JS、凭证或任意 RPC；不复制 GPL 实现，不承诺通用兼容 |
| 校验契约，运行真实 Windows 验收 | Rust、pnpm、原生隔离试验及独立 fixture | 区分真实上游、受控测试与跨平台阻塞，失败留证 |

## Phase 04 前置复核：Bridge 与账号适配器（partial）

2026-12-08，Phase 05 前置工作复查实际 Phase 04 证据，补记[验收](acceptance/phase-04.md)。当前两固定框架真实加载、重连和生产 API 可复现；账号授权、完整默认启动及非 Windows 原生仍受限。此处保留最初的 Phase 04 计划作为历史，不是当前停止点。

| 本轮计划 | 前置依赖 / 验证 | 风险与降级 |
| --- | --- | --- |
| 核实 00–03、修正 owner 停止确认 | 生产源码 checkout、锁定 Rust 套件、桌面/daemon 最终收据 | 候选锁成功不等于默认安装可用；失败证据照实保留 |
| 接入独立本地 Bridge 部署和协议 | 两固定框架项目、Node 24、严格 per-session 认证及有界 WebSocket | 默认关闭；Bridge 故障不改变基础管理和进程归属；不是沙盒 |
| 验证实际进程快照、会话与账号边界 | 上游源码审计、框架运行、可控账号/挑战 fixture | 不复用生产账号；未验证的动作与重启来源明确降级 |
| 同步契约、验收及证据 | Rust + pnpm、原生回归、SDK、权限/坏帧测试 | 不把源码/fixture 当作实机平台登录或跨平台支持，不发布 |

## Phase 03 交付记录：实例与进程守护

2026-12-08，用户已明确授权 **Phase 03**，范围限框架安装/无损导入、实例配置、运行期引用、数据库与进程生命周期、终端日志、安全文件和基础监控；不进入 04，不发布或修改系统环境。开工 Git 为无提交 `master`，既有未跟踪文件全部保留。下方 02/00/01 是交付历史，不作为本轮停止点。

当前验收收尾状态：**partial**。真实 Windows 双实例/Redis/终端/租约链路已通过；两框架已完成固定源码及新候选锁的冻结依赖试验，但生产完整安装和默认框架启动仍未开放。最新修复后的全 workspace、HTTP/WS 和 GUI 结合实例的复验以[03 验收](acceptance/phase-03.md)的最终记录为准，不能沿用旧二进制结果。设计见 [ADR 0006](decisions/0006-instances-lifecycle.md)。

| 实际交付 | 已有证据 / 当前边界 |
| --- | --- |
| 实例持久化、配置、只读导入、forget、受限文件 | migration 5 与真实 v4 备份、路径大小写去重、文件 CAS 和 SQLite 失败字节补偿；不修改用户项目、不删除数据库 |
| Windows supervisor 与数据库 owner | Job/ConPTY、创建身份、运行期引用、独立 Redis/端口/密码、真实资源采样和日志；fixture 双实例启停/重启/持久化/崩溃退避通过，fixture 不是框架启动证据 |
| 前置缺陷修复 | 运行时 Win32 深路径已用 >350 字符文件操作及真实 Node/pnpm/Redis 归档重验；旧失败日志保留 |
| 安全审查修复 | 私有实例事件过滤、终端 unknown 单次收据、IPC 客户端超时不取消已授权提交；8 核心/8 本地回归通过；树回收/日志排空另有实进程检查并参与最终套件 |
| 契约/SDK/桌面 | 89 DTO/57 操作、38 JS 测试通过；真实 WebView 关窗隐藏、退出 GUI 后 daemon 存活、重新附着、停止 owner 通过；运行中实例日志恢复组合复验另记 |
| 框架试验 | 固定两框架/Miao 插件真实 checkout；pnpm 11 冻结安装失败保留，Node24.14.1/pnpm10.32.1 新候选锁两冻结安装成功且脚本禁用；原生 addon/无账号启动逐项补验，不预报成功 |
| 尚未完成 | 默认框架生命周期、PM2/外部接管、更新备份、日志高级搜索/下载、资源限制/自启、Unix/macOS/ARM/第二身份；生产签名/再发行继承 blocked；Bridge/账号仍 planned Phase 04 |

| 本轮计划 | 前置依赖 / 实际验证 | 风险与边界 |
| --- | --- | --- |
| 复核 02/01 的原生 Runtime/API/SDK 与鉴权基线 | 固定 Rust 1.100.0、Node 24.6.0、pnpm 11.25.0、已审缓存；默认与 dev-probes 构建串行 | 不用旧日志冒充复跑；保留失败并优先修复影响本阶段的缺陷 |
| 固定两框架和必需配套插件，实现计划、安装和只读导入 | 固定真实 commit/源码/锁，显式 Node/pnpm 与脚本授权；仅专用中文空格测试根 | 上游缺 pin、原生模块/生命周期副作用及网络可能阻塞；不改框架核心、不自动换锁、不执行用户生产项目 |
| 实现进程树所有权、终端日志、数据库独立生命周期 | Windows Job + ConPTY；实例运行期引用、端口/句柄归属、私有 Redis 数据/凭证；关闭 GUI/重连/重启/停止和崩溃循环真实测试 | daemon 崩溃默认不承诺无损保活，不接管未知外部 PID，不注册服务，不关闭沙箱 |
| 接入事务任务/事件、实例配置与安全文件/监控 | 同一 core owner、幂等/锁/补偿、路径身份与冲突检查、真实 CPU/RSS | 任意启动/输入/脚本有独立当前用户授权，Web 不能执行任意本机命令；未实现项显式降级 |
| 同步契约/SDK/Mock 与阶段验收 | Rust/pnpm 适用检查、真实两实例端到端、证据一致性与 Git 核对 | Linux/macOS/ARM、第二身份、发行签名/许可继承 blocked；完整结果出来前不写通过 |

## Phase 02 交付记录：运行环境与网络

2026-12-08，当前用户已明确授权 **Phase 02**。本轮交付是 **partial：Windows x64 主链路验收通过，完整阶段能力尚有未完成/平台阻塞**，不能标为全平台 completed 或稳定发行。当前指令优先于下方保留的独立 Phase 00 复核历史；该历史不会把本次工作回退到 00。原 Git 无提交 `master`，原有文件、01 实现及复核证据全部保留；没有提交/推送/发布/注册服务/改系统 PATH/全局安装，也没有启动用户 Yunzai 项目。

[02 验收与逐项复现](acceptance/phase-02.md) · [真实 API/SDK](evidence/phase-02/native-api-final.log) · [运行时](evidence/phase-02/runtime-native-all-providers.log) · [网络](evidence/phase-02/network.md) · [ADR 0005](decisions/0005-runtime-network.md)。

| 状态 | 本轮实际成果 | 影响、限制与后续条件 |
| --- | --- | --- |
| completed（Windows） | 生产 reqwest/rustls 下载器、来源/代理、可信摘要、三次总预算、Retry-After/ETag/Range、缓存复验/取消、25 网络测试；HTTP/SOCKS5/auto 真实 7890→官方 HTTPS；Node 36,358,527 字节真正下载 | 未把测试 TLS fixture 当真实镜像；core 私有凭证填写及机器人子进程注入尚缺，明确 unsupported |
| completed（Windows） | 固定 provider、开发 Ed25519 catalog、有效期/水位、平台检测、安全解压、同卷 generation、文件 rehash；Node/MinGit/pnpm/redis-windows/CfT 五归档真实安装/健康 | 开发身份不是生产签名；Node OpenPGP、每个 DLL/归档许可与再发行仍 blocked，所有归档不允许自动再发行 |
| completed（Windows） | migration 4、inventory、全局/实例 provider 继承绑定、引用保护、生产任务/分阶段进度、修复保留旧版、离线往返、解压中取消、卸载 DB 故障后幂等恢复、checkpoint 保留 | 当前 references 是显式绑定行，不是机器人执行期租约；没有暂停或批量无引用清理 UI |
| completed | 外部 executable 执行 local-only、retry/延后执行复验、pnpm Node 绑定/rehash、健康失败清除陈旧状态；真实 owner 根授权回归和 4 个明确 SQLite fixture 恢复测试 | Web admin 不可执行任意路径；没有任意 shell/RPC；正式授权/安装 UI 尚未交付 |
| completed | 54 DTO/37 操作、生成 Schema/SDK/types/显式 Mock、25 JS 测试、14 个 Runtime SDK 真响应；7 个只读 Node/pnpm 版本解析回归 | 不从 lockfileVersion 猜版本；两个固定 Yunzai 缺 pnpm pin，实际项目依赖/生命周期脚本/native addon 未实现 |
| completed | Rust fmt、全 workspace targets/features Clippy、71 测试通过；独立桌面格式/Clippy/build/test（0 tests）、Headless PE/187 normal crate 依赖审计、无 Web 组合；01 收尾真实回归后恢复默认构建 | 没有把 0 tests 算 GUI 冒烟；常规 4 个 native ignored（runtime 3/core 1）均已另行显式真实执行，见 02 验收 |
| completed（Windows） | 生产 API 安装的 Node 24.14.1 + CfT 158.0.8127.107 + Puppeteer Core 26.0.0 真正中文截图；external Node 的 local 核心登记/幂等/health、admin/retry 拒绝、只移除登记均实跑 | 字体是宿主 Microsoft YaHei；完整 inventory 重启复验实测 20.271 秒，首轮 12 秒超时失败保留；不是已实现正式框架适配器 |
| partial | portable/hybrid/system 偏好、显式托管/系统/custom 登记及 provider bindings | 优先系统自动决策、系统安装授权、自定义根迁移、每项运行策略与进程使用未完整交付；custom root 明确 `CUSTOM_RUNTIME_ROOT_BLOCKED` |
| unsupported | Noto CJK/Emoji/Fontconfig、项目依赖应用、代理凭证填写/机器人注入、暂停 | 有明确 capability 原因；当前截图使用 Windows 系统雅黑，不伪造字体安装或脚本通过 |
| blocked | Linux/macOS/ARM 原生、Unix Git/Valkey 自维护 ABI、第二 Windows 身份、AOF/跨版本/跨盘数据库、生产签名/许可/NOTICE/SBOM | 需要独立原生 runner/已授权身份/审定归档与固定版本证据；复现命令和判据在 02 验收，不用 Docker/WSL/假包绕过 |
| planned | Phase 03 实例与守护 | 本轮不进入。须用户明确授权，先复跑 02/01，固定框架/pnpm/Node，补运行期租约、私有数据库/PM2 与安全进程树，分别验证实际重启和手动停止 |

### 本轮发现并修复

Windows verbatim 路径和 Win32 rename UTF-16 终止符、Node JS 入口及浏览器临时树清理曾导致真实安装失败，保留全部失败日志并经完整原生套件复跑通过。外部路径执行授权、Git 来源类别、批量空间预算/结果 checkpoint、陈旧健康/卸载数据库故障恢复均从根因修正。SDK 的 Capability 条件 Schema 曾被严格 Ajv 拒绝，修复 schema 而未降低严格检查。Python SQL fault 注入句柄改用 closing，最终临时树清理 retries=0；没有删除用户数据或有效测试。

下方 00/01/02 开工记录是原始历史，不作为当前阶段完成或停止声明。

## 2026-12-08 · Phase 00 复核

本轮只执行 Phase 00 技术验证与架构设计。工作区已有下列 01/02 的代码与记录，本轮全部保留，不续做或重新验收后续阶段。已核对总纲、AGENTS、PRD、架构、00 验收与三份 Phase 00 ADR；产品需求的交付状态与独立探针结果分别管理。

本轮计划：审查已归档的原始运行结果，复跑 Windows 进程与 Headless 探针，校验独立阶段的文档与证据，更新已解除的 Valkey 归档阻塞和下一阶段门槛。依赖为已有 Windows x64 普通用户会话、固定 Rust/Node 版本和锁定依赖缓存；只在临时目录和回环端点验证。原生 Linux/macOS、第二 Windows 身份与发行授权仍不具备；不把交叉构建或来源核查算作原生通过。

范围内实跑通过：Windows 关窗重连、Job 正常/异常回收、ConPTY 中文输入输出、Headless 回环与 musl ELF 检查、五份归档复验及 Redis 双轮持久化。此前 Valkey 官方归档校验阻塞已解除，**目标系统原生执行仍待验**。详见 [Phase 00 验收](acceptance/phase-00.md)与[原始证据及本轮输出](evidence/phase-00/revalidation-2026-12-08.md)。本轮止于 00。

Phase 00 [最终证据检查](evidence/phase-00/closeout-audit-2026-12-08.log)退出 0，需求、文档引用、既有实验记录及探针语法一致；这是本次 00 请求的独立收尾，不改变上方另行记录的 01/02 产品进展，也不授权继续后续阶段。

## Phase 02 开工记录（保留）

2026-12-08，用户已明确授权 **Phase 02，in-progress**。范围仅运行环境、网络和安装任务，不进入 03。Git 仍为无提交 `master`，全部既有文件未跟踪，保留所有内容。已读取总纲、02 提示词、长期规范、需求、架构、00/01 验收；01 的已运行记录与平台阻塞分别保留。

| 计划 | 前置依赖与验收方法 | 风险与边界 |
| --- | --- | --- |
| 复跑 01 原生进程/SDK 基线，修复影响本阶段的缺陷 | 固定 Rust/Node/pnpm、已有依赖缓存；真实 Server/Daemon/CLI 与 SQLite | 沙箱无法进入中文工作目录/创建当前用户 ACL 时，仅以现有普通用户复跑，不放宽生产 ACL |
| 实现网络策略、下载缓存与恢复 | reqwest/rustls、实际 HTTPS 源；回环故障服务器验证三次总预算、镜像、Range/ETag、TLS、取消和校验 | 新依赖/上游网络可能阻塞；不关闭 TLS，不用镜像自报摘要 |
| 实现固定 provider、manifest、安全提取与原子安装 | 已核验上游版本；重新验证归档；中文空格私有目录真实执行 Node/Git/pnpm/Redis 与浏览器 | Linux/macOS 无原生机器、生产 catalog 签名身份和逐组件再发行审核尚缺，不伪造支持或签名 |
| 接入生产任务、运行时清单/引用/健康/修复/离线与设置 | 01 唯一引擎/事务/事件/幂等；安装计划、分阶段真实进度、取消与失败补偿 | 引用中禁止删除；仅管理自有目录，不修改系统环境或用户项目 |
| 同步 OpenAPI/Schema/SDK/开发 Mock、测试与验收 | 全部适用 Rust/pnpm 检查和真实 API 安装流程 | 明确已运行、源码检查、blocked；本阶段结束等待 03 授权 |

## Phase 01 交付记录

2026-12-08 收尾，Windows x64。**Phase 01 completed（有条件验收）。** [01 实际命令与证据](acceptance/phase-01.md) · [API/SDK](API.md) · [ADR 0004](decisions/0004-foundation-contract.md)。产品整体仍在开发，`completed` 只描述表内交付，不代表 35 项需求全部完成或已经可发行。

| 状态 | 实际交付 | 限制、影响或剩余工作 |
| --- | --- | --- |
| completed | Cargo/pnpm workspace、工具/依赖锁、独立桌面 workspace、CI 基础 | 原生 CI 已写入但未触发；签名、SBOM/NOTICE、发行与正式前端不在 01 |
| completed | 唯一数据根 owner、私有发现/随机认证、Windows Named Pipe、daemon/server/CLI | Windows 本机实跑；Unix 实现仅交叉检查，第二 Windows 身份仍待独立授权环境 |
| completed | SQLite 3 次 schema migration、事务/幂等/审计、WAL 备份、设置继承/目录偏好、实例登记 | 不执行/导入/修改用户项目；dataRoot 偏好不热迁移 active state；环境/统计/会话基础表不代表业务实现 |
| completed | 回环 Web、一次性初始化、强哈希、过期会话/CSRF/Host/Origin/WS、viewer 投影 | 只限当前单机；多用户、远程 TLS、登录安全审计与凭证轮换仍待后续阶段 |
| completed | 开发双门控真实 SHA-256 任务、并发锁、取消/新 attempt、事件快照/续订/resync、异常 owner 恢复 | 实际进程 E2E 通过；不是下载器，pause unsupported；历史无保留期清理 |
| completed | 25 DTO / 18 操作 OpenAPI、生成 TS SDK/types、开发 Mock 隔离、JSON Schema | 固定 Node 24.6.0 下 14/14 JS 测试、8 个真实 SDK 响应校验通过；输入按字节/主机平台规则校验；Bridge Schema 为 planned |
| completed | Rust workspace fmt/Clippy/test、独立 Headless 构建和实际 PE/依赖闭包审计 | 26 项 Rust 测试通过；核心无 GUI/Node 依赖，不代表 Linux 原生运行通过 |
| completed | Tauri 默认构建/Clippy；两次真实 WebView→SDK→daemon、GUI 关闭/重开附着、私有测试树清理 | 首次 Crashpad 延迟释放已通过有界清理重试修正，完整复跑 exit 0；桌面默认产物已恢复，不包含测试隐藏开关 |
| blocked | Linux/macOS 原生、Windows ARM64/第二身份、完整 musl Server | 无对应机器/账号；musl SQLite 缺目标 C 编译器。可复现 CI/命令及判据已登记，不改系统环境绕过 |
| planned | Phase 02–10 | 等候用户逐阶段指令；Windows redis-windows、Linux/macOS Valkey 及许可/完整性约束继续有效 |

## Phase 01 开工记录

用户已明确授权 01。基线为无提交的 `master`，仅有未跟踪的既有文档和隔离探针，无产品 workspace。保留所有既有内容。计划：复核 00 证据；定义 v1 契约；建立同一数据根的独占所有者、IPC、SQLite 与任务/事件；实现鉴权 Web、CLI 和轻量桌面壳；用 SDK 及原生进程复测；按实际结果登记门槛。依赖为已有 Rust/Node 工具链、受信软件源和普通用户临时目录。风险为依赖缓存/网络、第二身份 ACL、原生 Linux/macOS 与桌面系统库；未经验证不标支持。本轮不实现环境下载、机器人进程管理或正式前端。

## Phase 00 交付记录

2026-12-07，Windows x64。以下为 **Phase 00 交付时的历史快照**，此处 `completed` 指探针或文档，并非产品交付；“01 才实现”等文字是当时的门槛，当前进展以上表为准。[验收与实际命令](acceptance/phase-00.md) · [风险及复现方案](FEASIBILITY.md) · [全部 35 项产品需求](PRD.md)。

| 状态 | 工作 / 证据 | 尚缺什么或影响 |
| --- | --- | --- |
| completed | AGENTS、PRD 追踪、架构、3 份 ADR、阶段计划及证据 | 01 才建立正式 workspace、数据库、API、SDK 和对应契约测试 |
| completed | Windows x64 未提升用户、当前 SID 管道、原生窗口退出重连、Job 正常/异常关闭、ConPTY 中文输入输出 | 第二身份拒绝、Tauri 托盘、实际多实例进程树和 ARM64 不能由此推断 |
| completed | 五份固定归档核查；Windows `redis-windows` 8.12.1 MSYS2 两次无服务启动，实测鉴权、RDB 保存及重启后读回；校验与解压改用同一份归档字节后[复跑通过](evidence/phase-00/runtime-redis-verified.jsonl) | Cygwin、服务变体、AOF、干净无 .NET 主机、跨盘/版本兼容尚未实测；不捆绑未审核 DLL |
| completed | TRSS/Miao 原始插件 loader、Bridge 探针重连、两份锅巴与 miao-plugin 的实读写。TRSS Windows external 经真实 stdin 和上游分派器处理 `#重启`、`#停机`，验证[退出原因、OS 退出码和 Redis 记录](evidence/phase-00/framework-dispatch.ndjson) | 不是完整冷启动、退出后的重新拉起、平台账号消息、Miao PM2 安全接管或生产安全验收 |
| completed | Windows 上运行不含桌面依赖的 HTTP 探针，交叉构建并检查 x86-64 musl ELF；Edge 中文字体、实际 Node 原生扩展 | 没有 Linux 用户态或 macOS 运行证明 |
| blocked | Linux 原生 glibc/musl、macOS Intel/ARM、Windows ARM 和跨账号测试 | 需要独立普通用户 runner/第二个受权测试身份；不启用 WSL、不用容器替代 |
| blocked | 当时 Valkey 官方 Linux 包校验及原生运行、Windows 再发行审查 | 首轮 HTTPS 校验文件下载失败；[官方归档后续已校验](evidence/phase-00/valkey-recheck-2026-12-08.log)。原生运行、逐组件许可证和 NOTICE 仍需验证，不因验包成功而放开分发 |
| blocked | Miao 指令与 PM2 切换、TRSS 退出后重新拉起、Unix exec、真实账号、平台签名/公证 | 需隔离的完整框架运行环境、私有 PM2/数据库及相应授权；不影响单机基础契约的开发，不宣称已支持 |
| planned | Phase 01–10 全部产品开发 | 用户发出对应阶段指令并满足下表门槛才开始 |

## 分阶段门槛

| 阶段 | 承接条件 | 验收关口 |
| --- | --- | --- |
| 01 基础契约 | 已获明确授权，已复核 00 证据与冻结的所有权/transport 方向 | 单 owner、认证/权限、设置持久化、事件/任务重连、SDK 真调用、桌面关闭重连、Headless 独立构建已实测；有条件通过，平台限制见当前记录 |
| 02 环境与网络 | 01 真实任务/配置/鉴权入口；可信来源、runtime 提取/校验和许可记录 | 真实安装/健康、离线、代理三次预算、失败/取消不伤旧环境；平台具体报告 |
| 03 实例与守护 | 02 真实运行时可用；按固定 commit 准备两套隔离框架和数据库 | 安装/无损导入、多实例、关闭 GUI/重连、真实指令与手动停止分清、外部进程不误管 |
| 04 Bridge 与账号 | 明确进程所有权与可复现框架版本；无账号能力先做，授权另计 | 真实加载、拒绝坏 token/版本、重连对账；未观察状态显示 unknown/stale |
| 05 插件、依赖与配置 | 04 运行时加载/权限接口，可信插件样本及私有目录 | 安装/回滚保留数据；动态配置、离线 YAML 与并发冲突 |
| 06 数据与运维 | 私有数据库、受限读写、备份恢复存储、已验证实例标识 | 四类数据库分别验收；统计、备份回滚、迁移、诊断、互斥计划任务 |
| 07 远程与发行基础 | 安全契约、平台 runner、明确的构建/签名身份边界 | 逐主机 RBAC、桌面与独立 Headless、更新校验、安装/卸载保留数据；不自动发布 |
| 08 后端审计 | 01–07 实际能力、约束、文档与契约均可检查 | 完整性审计、冻结契约和 SDK、真实与 Mock 的分离、可独立复现的前端交接 |
| 09 正式前端 | 08 的真实支持矩阵和 API/SDK 交接 | Vue UI、移动端、中英与无障碍、能力降级和真实联调；不擅改后端契约 |
| 10 最终联调 | 前后端交付与平台条件满足；发布另行授权 | 安装/升级/卸载、跨平台、安全、许可与恢复 E2E；未通过不得标稳定或自动发布 |

## 2026-12-07 · Phase 00 开工记录（历史）

仓库基线为尚无提交的 `master`，`docs/planning/prompts/` 已存在且整体未跟踪。已完整读取总纲。前置输入为现有 Windows 用户会话、只读上游资料和隔离的临时工作目录，前序验收不适用。

| 工作 | 开工状态 | 验证计划与依赖 | 主要风险 |
| --- | --- | --- | --- |
| Windows 进程与终端 | in-progress | 当前用户运行独立进程，观察客户端退出、重连、Job Object、崩溃及 ConPTY 中文输入输出 | 宿主 Job、桌面会话与权限可能限制原生 API |
| 运行环境与数据库 | in-progress | 查阅发布源和许可，检查实际归档，在私有目录测试 Windows Redis 前台运行、持久化与关闭 | 网络、缺失架构产物、运行库与许可差异 |
| Yunzai、Bridge、Guoba、账号 | in-progress | 锁定两个框架和两个锅巴上游，从源码和可运行探针分别验证生命周期、协议与能力 | npm 依赖、上游框架副作用、账号授权及原生模块 |
| Headless 与跨平台 | in-progress | 检查宿主及可用目标，验证可执行文件与依赖，编写 Linux/macOS 原生验收步骤 | 缺少目标系统、双架构硬件或签名身份 |
| 产品与架构基线 | in-progress | 建立需求追踪、架构、ADR、证据索引与阶段验收 | 错将源码或局部 PoC 推断为产品支持 |
| Phase 01–10 | planned | 等候逐阶段指令及相应验收门槛 | 本轮不启动产品实现或发行 |

## 2026-12-10：已有环境启动器流程修复

已打通检测候选→明确验证选用→原地导入→保存 Node/Git 绑定和 JS 入口→手动启动。已有 Git/Node 的普通启动不再要求安装整套托管环境，项目文件/依赖不变。Windows 实际系统 Git（含硬链接）+ Node 的隔离启动器测试通过；这不是完整上游机器人登录验收。详细检查、部署及环境限制见 [修复记录](internal/existing-environment-launcher.md)。

## 2026-12-10：Web 首次设置终端提示

交互式命令行启动 Server 时直接显示访问地址、一次性设置代码与 15 分钟有效期；已初始化不再显示，重定向不泄漏代码。Web 中英表单提示同步。7 项 service 测试通过，覆盖真实认证器的屏幕代码、重启换码、过期、重复使用、已初始化及日志降级。见 [修复记录](internal/web-setup-console.md)。
