# Tsukimi（月见）技术白皮书与功能实现报告 · 完整合并版

本文件由审计索引及01～16章完整合并，不增加独立的实现结论。证据分级、源码截点、并行改动和发行限制以索引及16章为准。原始分章仍可单独阅读；源码/测试引用为仓库相对位置，不包含本机账号或凭据。

---

# Tsukimi（月见）源码技术审计与软件白皮书

本报告面向项目所有者，回答当前软件**怎样运作、哪些路径已实现、证据能证明到哪里、还有哪些实质缺口**，不批准新开发或发布。审阅日期2026-12-08，代码来源为当前工作区；`git status --short --branch` 为 `No commits yet on master`，无可引用HEAD。原有文件均未跟踪，不能当作本审计改动。另有开发方并行改动，源码/测试截点、一次短暂契约漂移及其后无漂移复核见 [16](16-审计方法与源码证据索引.md)。

## 总体结论

1. **有实质实现，不是只写界面的原型。** 一个数据根只由一个Daemon或Server owner持有，Desktop只做OS UI与私有IPC；真实任务、环境安装、固定Git/pnpm、进程树、UTF-8日志、有限插件事务、Bridge/Guoba、Redis/SQLite运维及计划任务已经有相应代码和Windows受控实跑证据。
2. **不是全部产品功能都已交付。** 「一键完整安装/登录」、三种运行模式全部分支、任意框架版本/仓库、完整社区市场、真实扫码登录、通用native addon、Valkey/Unix资产、整实例备份/迁移、远端写、系统通知/自启与自动更新应用仍有缺口。没有用接口、Mock、标记或测试夹具计算完成率。
3. **最新默认框架启动需要按新证据判断。** 2026-12-08 21:10 的开发方留存显示 TRSS 单框架固定 profile 走完初始化、Bridge 就绪、external 重启、停机 RDB 与清理；Miao 重试在安装/启动链以 `TOOL_TIMEOUT` 结束，尚无通过证据。安装仍不自动启动、不证明账号在线；不能把 TRSS 单框架子集外推为双框架、GUI 或干净机验收。
4. **托管不等于沙盒。** Job/ConPTY、PTY/组、私有home/profile和目录检查提供管理隔离，不收回系统账户本来权限。第三方插件和Guoba模块是真执行代码；同一进程内的报告签名也不证明插件可信。网页admin或远端身份不会获得本机IPC执行权限。
5. **Windows x64有内部续测基础，没有公开发行结论。** 已知开发机的正式Vue便携包、单owner重连、同卷迁移和NSIS载荷核验不证明干净安装/升级/卸载或前置依赖/跨账户/跨卷安全；Mac/Linux/ARM原生与许可/签名/漏洞/SBOM闭环仍不足。不把缺机器与根本未开发混为一谈。

## 报告索引

| 文件 | 核心问题 |
| --- | --- |
| [01-软件总体架构.md](01-软件总体架构.md) | Monorepo/crate/package、单owner、依赖和进程关系、任务/SQLite、结构性代价 |
| [02-软件启动与首次使用.md](02-软件启动与首次使用.md) | 双击启动、数据根、发现/防重复、向导、托盘、关窗与Web首次认证 |
| [03-运行环境管理.md](03-运行环境管理.md) | 各环境检测/版本/下载/安装/健康/离线及六个平台矩阵 |
| [04-Yunzai安装与导入.md](04-Yunzai安装与导入.md) | 两固定框架的真实准备时序、命令、依赖/补件/Bridge、已有项目无损登记 |
| [05-Yunzai托管与生命周期.md](05-Yunzai托管与生命周期.md) | 模式/绑定、默认preload、TRSS external/Miao PM2适配、终端/回收/重启状态机 |
| [06-插件市场与插件管理.md](06-插件市场与插件管理.md) | 4项本地初始目录、真实来源、两阶段事务、启停/dirty保护/保留式卸载 |
| [07-依赖与配置管理.md](07-依赖与配置管理.md) | root/workspace/插件依赖、Guoba实际回调/组件、profile和文本CAS/备份 |
| [08-Bridge与机器人账号.md](08-Bridge与机器人账号.md) | 构建与安装、握手/心跳/恢复、账号/adapter数据、登录能力边界 |
| [09-数据库与高级运维.md](09-数据库与高级运维.md) | Redis/SQLite/LevelDB、监控统计、快照/恢复、定时、诊断和其它高级能力 |
| [10-网络代理与镜像源.md](10-网络代理与镜像源.md) | system→7890真实目标探测、源策略、三次预算、续传/缓存及不生效路径 |
| [11-前后端通信与安全.md](11-前后端通信与安全.md) | Tauri/IPC/HTTP/WS/远端/Bridge、登录/CSRF/Origin/RBAC/TLS和分级风险 |
| [12-跨平台构建与发行.md](12-跨平台构建与发行.md) | Vue/Tauri/Server静态内嵌、ZIP/NSIS/Linux配方、五CI、验签不等于更新 |
| [13-数据存储与目录结构.md](13-数据存储与目录结构.md) | 各平台实际根、私有数据树、项目/缓存/日志/凭据/备份和保留规则 |
| [14-功能完成度与风险审计.md](14-功能完成度与风险审计.md) | 35需求全矩阵、文档差异、20 ignored分类、平台与发行缺口、技术债 |
| [15-第三方依赖与外部资源来源.md](15-第三方依赖与外部资源来源.md) | 精确归档/仓库/工具地址与pins、许可、动态清单边界和维护责任 |
| [16-审计方法与源码证据索引.md](16-审计方法与源码证据索引.md) | 实际受审范围、全路径定位、本轮与历史证据分层、复验前提/命令 |
| [TSUKIMI_TECHNICAL_REPORT.md](TSUKIMI_TECHNICAL_REPORT.md) | 本索引及全部16章的完整合并版，可从头连续阅读 |

补充物料：`SOURCE_SNAPSHOT.json` 记录仅仓库相对路径、源码长度及SHA-256，无本机目录、凭据或源码原文；不是Git提交或原子文件系统快照。`assemble-reports.mjs` 只在审计目录合并/校验文稿和写源码指纹，不修改业务文件。根简报 `TECHNICAL_AUDIT_SUMMARY.md` 是另一个入口，不覆盖原项目README。

## 证据、风险与阅读建议

「源码」证明实现路径存在；「测试定义」说明断言/前置条件；「历史实跑」只覆盖记录中目标、入口、样本与当时版本；「本轮检查」是审计实际执行；未实跑/不支持/外部阻塞均不能视为通过。正式前端、运行环境、框架、数据与发行是分别验证的门禁，不能拿某层成功替其它层认证。

本审计先登记计划、依赖与风险，随后按GUI→SDK→后端→OS核对，并复查模块/测试/契约/图/链接/敏感字段。依赖是现有源码、锁、清单和留存证据；主要风险是混用旧二进制、探针、Mock/unsupported能力和新并行源码。此次只新增审计文稿、合并物和指纹，不改业务/架构/原有报告，不跑正式安装器、不使用真实机器人数据/账号、不发布。建议先读01、02、05、14，再沿需要追踪到功能章；重要实现均提供路径/符号，未确认的行为写明复验判据。

---

# 01 · 软件总体架构

**给项目所有者。** 月见的窗口不是机器人宿主。真正打开管理数据库、下载组件、启动或停止机器人的，是某个数据根的唯一 **owner**：桌面通常由 Daemon 担任；独立 Web 部署由 Server 担任。Server 不需要再启动一个 Daemon。每个托管实例可有一棵 Node 进程树和单独的托管数据库进程；浏览器只有业务实际调用时才会出现。Bridge 是加载进 Node 的模块，不是额外服务。外部导入但未由 owner 启动的进程不获得托管控制权。

```mermaid
flowchart LR
  GUI[Vue 桌面 WebView] --> SDK[共享 TypeScript SDK]
  WEB[浏览器 Vue] --> SDK
  SDK -->|Tauri invoke| SHELL[Tauri 壳]
  SHELL -->|本机受鉴权 IPC| D[Daemon 或已有 Server owner]
  CLI[CLI health] -->|本机 IPC| D
  SDK -->|同源 REST / WS| S[Server owner]
  D --> E[共享 Service 与 Engine]
  S --> E
  E --> Q[(管理 SQLite)]
  E --> R[Runtime 与 Network]
  E --> F[Framework 与 Supervisor]
  F --> N[实例 Node 进程树]
  F --> DB[私有 Redis 进程]
  N -->|可选 Bridge 主动连回环| E
```

```text
apps/{frontend,desktop,daemon,server,cli}  界面、壳与三个入口工具
crates/{core,service,local,framework,supervisor,runtime,network}
packages/{types,sdk,mock,manager-bridge}
schemas/        OpenAPI、消息和对象 Schema、v1 冻结摘要
manifests/      runtimes、frameworks、adapters、plugins
distribution/   运维样例与更新格式；桌面打包器另位于 apps/desktop/scripts/
scripts/        契约生成、开发 owner、release inventory、Headless 打包
.github/        原生/契约检查定义（定义不等于已运行）
tests/          Phase 00–10 独立探针、fixture、API/原生/浏览器回归
docs/           设计、验收、历史证据和本报告
```

| Rust 工程 | 真实职责、依赖和入口 |
| --- | --- |
| `apps/daemon` | `src/main.rs::main → service::daemon`；托管 engine，无面向浏览器的监听。 |
| `apps/server` | `src/main.rs::main → service::server`；`headless` 功能接入同一 owner、IPC、Axum、静态文件、认证和流。 |
| `apps/desktop` | 独立 Cargo 工作区；`src/main.rs::main` 建原生窗口/托盘、通过 `local` 找 owner、转发；`src/remote.rs` 单独处理桌面远端 HTTPS；不链接业务 engine。 |
| `apps/cli` | `src/main.rs` 分派 `health` 和 `verify-manager-update`；前者 IPC 探活，后者独立验签/验载荷，无常驻进程。 |
| `crates/core` | `Engine`、SQLite、任务与所有业务状态；调用 framework/runtime/supervisor/network；包含 DB 运维、Bridge、调度、审计、历史。 |
| `crates/service` | `src/lib.rs::Service::dispatch` 将 HTTP 或 IPC 转成业务请求；`web/auth/remote/tls/web_assets` 由 `headless` 引入，不是第二个数据库引擎。 |
| `crates/local` | `LocalOwner`、`LocalRequest`、discover、协议帧、目录保护、单根锁、平台客户端、启动同目录 Daemon。 |
| `crates/framework` | `types/inspect/install/git/native_runtime/native_lifecycle` 处理固定框架证据与启动模型；`plugins/dependencies/project` 管理源码、依赖和有限文件事务。 |
| `crates/supervisor` | `src/lib.rs` 的进程会话、退出与资源入口；`windows.rs` Job/ConPTY，`unix.rs` PTY/组控制。 |
| `crates/runtime` | 平台检测、可信清单、版本要求、provider 安装/探测、代际目录及运行时/DB/Bridge/配置/SQLite 文件边界。 |
| `crates/network` | 下载计划、代理检测、HTTP 客户端、校验、缓存和续传；Git/pnpm 有自己的执行及网络约束。 |
| `tests/phase00/{headless,windows}` | 排除出根 Workspace 的独立 Rust 探针；不构成安装版的业务。 |

| JS/TS 工程 | 职责与边界 |
| --- | --- |
| `apps/frontend` | Vue/Vite，Pinia、Vue Router、双语、xterm；`src/App.vue` 初始化，`stores/connection.ts` 和 `workspace.ts` 编排，能力而非框架名驱动操作开关。 |
| `packages/types` | `src/generated.ts` 定义 wire DTO，`src/index.ts` 公共类型；不是服务端实现。 |
| `packages/sdk` | `TsukimiClient` 和生成方法；`transport.ts`、`stream.ts`、`watch-events.ts`、`desktop-remote.ts` 实现 transport、鉴权、续订和错误转换。 |
| `packages/manager-bridge` | `src/index.ts` 的 Node 运行时模块及 `guoba.ts`，编译后由 `build.mjs` 合入 `artifact/index.js`。没有独立 Guoba package。 |
| `packages/mock` | `handoff.ts`/`generated.ts` 给开发测试的显式内存场景；正式入口 `transport/factory.ts` 走 Tauri 或当前同源，测试注入不构成自动回退。 |

## 所有权与初始化

`apps/{daemon,server}/src/main.rs → crates/service/src/lib.rs::open → crates/local/src/lib.rs::LocalOwner::acquire → crates/core/src/lib.rs::Engine::open`。先锁定私有根并拥有发现端点，后打开 `state/manager.sqlite`。SQLite 开启 foreign keys、WAL、FULL synchronous，池最多四连接，busy/acquire 5 秒；核心 `writer` 互斥协调关键业务写事务。`migrate` 校验 `user_version` 和历次 SQL 的 SHA-256，识别旧库后先 `VACUUM INTO`，事务升级至 9 并补默认设置；拒绝未知或超前模式。可选 Bridge 监听失败只降级。随后依次 `recover_runtimes / recover / recover_instances / recover_bridge`，启任务消费、进程与 Bridge 观察、资源统计和定时计划。Server 的 TLS/远端服务及 HTTP 监听在 engine 打开后初始化。关键目录和数据保留见 [13](13-数据存储与目录结构.md)。

```mermaid
flowchart TB
  Start[打开桌面] --> Shell[Desktop 和系统 WebView]
  Shell -->|探测及必要时启动；不持有实例| Owner[单数据根 owner]
  Server[或单独启动 Server] -->|同一个所有权位置| Owner
  Owner --> NodeA[实例 A Node 及业务子进程]
  Owner --> RedisA[实例 A 托管数据库]
  Owner --> NodeB[实例 B Node 及业务子进程]
  NodeA --> BridgeA[进程内 Bridge]
  Shell -.退出窗口不终止.-> Owner
  External[外部进程] -.只读观察.-> Owner
```

### 任务怎样执行

有副作用的慢操作通常先获得持久任务 ID，再查询或订阅状态。`crates/core/src/writes.rs::mutate` 与相应业务模块在事务内做幂等、资源约束、事件和任务入队；`tasks.rs::{start_scheduler,claim,should_stop,recover,change_state}` 消费任务，按 `runtime.*`、`instance.*` 等类型分派，另有资源/计划调度器，不等于即时每任务一个独立服务。取消是协作式；提交边界之后不能把结果说成已撤销；恢复有已提交结果和被中断任务两类。`paused` 是状态词汇，不等于正式暂停动作。事件经 SQLite 顺序号续读；非实时入口按轮询，Web 可走 WS。`packages/sdk/src/watch-events.ts` 管懂缺口、去重、回读和快照，`stores/connection.ts` 按上下文清理。详见 [11](11-前后端通信与安全.md)。

## 平台与结构性代价

Windows 是主要留存实跑环境：WebView2、SID 管道、窗口激活与 Job/ConPTY；macOS 壳依赖 WKWebView，Linux 桌面依赖 WebKitGTK 等系统库，两者共用 Unix IPC/PTY，不能继承 Windows 特有壳功能或实机结果。Linux Server 只用 HTTP/Rust/SQLite 路径，运行管理界面不是在宿主运行 Node 或浏览器；机器人所需依赖仍由实例承担。构建与证据层级见 [12](12-跨平台构建与发行.md)。

**设计取舍与风险。** 一个引擎避开桌面和 Web 的两套业务账本；但有本机入口、同源回环、HTTPS 投影、桌面远端翻译及 Bridge 五层边界，能力、参数及错误形状须同步（`scripts/contracts.mjs` 只证明有覆盖的契约）。中央 `Engine::call`/`Service::dispatch` 和巨型 `Settings/Capability` 路由增长，修改一个能力可能跨多个适配层；`Engine::open` 启动多个定期观察循环，SQLite 单 writer 和轮询/事件读回、渲染日志重试在多实例高频 IO 下可能成瓶颈，当前没有容量基准。独立进程带来托盘留存和故障隔离，也带来 owner 身份、退出收据及迁移协调成本。测试：`crates/core/tests/engine.rs`、`crates/local/src/tests.rs`、`tests/phase01/e2e.py`、`tests/phase08/sdk-events.test.mjs` 定义了核心路径；历史 Phase 10 是少量实例/主机证据，不据此外推吞吐量。

---

# 02 · 软件启动与首次使用

**给项目所有者。** 双击桌面程序先找可用的本机后台，再显示内嵌页面。首次使用并不是自动装全套环境；向导可跳过，先进入主页。Web 另需建立管理员和登录会话；它不是给 Daemon 加一个 Vite 端口。

```mermaid
sequenceDiagram
  actor User as 用户
  participant D as Desktop
  participant L as 本机 IPC / 数据根
  participant O as owner
  participant V as Vue WebView
  User->>D: 双击安装版或便携版
  D->>D: 解析数据根；Windows 查 GUI 激活锁
  D->>L: discover + 受鉴权 health
  alt 已有 owner
    L-->>D: 200，复用
  else owner 不存在或端点已失效
    D->>O: 启动同目录 Daemon，固定数据根
    O->>L: owner.lock、发布发现记录、启动引擎
    D->>L: 等待受鉴权 health
  end
  D->>V: 建托盘及主窗口，加载 dist
  V->>O: IPC 读取 health、能力与初始快照
  alt 主页可写、本机且 onboardingComplete=false
    V-->>User: 进入可跳过的向导
  else 已完成、只读或远程
    V-->>User: 正常目标页
  end
```

| 步骤 | 真实路径与行为 |
| --- | --- |
| 应用位置 | 程序按 `current_exe()` 的实际位置定位同目录 Daemon，不靠系统 PATH 寻找。NSIS 打包配置允许安装器选择目录；便携 ZIP 解压位置即应用位置。程序目录不等于实例目录。 |
| 数据根 | `crates/local/src/lib.rs::{resolve_root,resolve_with_executable}` 优先 `--data-dir`，再检查可执行文件旁普通文件 `tsukimi.portable` → `data/`，否则 Windows `%LOCALAPPDATA%/Tsukimi`、macOS `~/Library/Application Support/Tsukimi`、Linux `${XDG_DATA_HOME:-$HOME/.local/share}/tsukimi`。Linux 实现也先要求 `HOME`。标记被链接/替换为目录时不是悄悄回退。 |
| 单实例 | `crates/local/src/lib.rs::LocalOwner::acquire` 以 `owner.lock` 保证同根唯一，原子写 `discovery.json`（协议、进程 ID、代际、端点及凭据）。Windows `apps/desktop/src/windows_shell.rs::Activation` 再防同根开两个 GUI，并通知现有窗口显示；Unix 没有这条 Windows GUI 激活路径，不能把唯一 owner 扩展为唯一窗口。 |
| 启动与复用 | `ensure_daemon` 探 `/api/v1/health`，用既有 200；只在缺失、拒连、断管、重置类故障尝试脱离 GUI 启动 sibling，空 stdio，最多 15 秒等待，轮询 80 ms；鉴权失败不改走其他后端。并发可竞争启动但最终由根锁裁决；Server 可提供同根 IPC，不需另一个 Daemon。 |
| 窗口与 IPC | `apps/desktop/src/main.rs::{main,api_request}` 建 `main` WebView（profile 在 `desktop-webview/`），限制导航；`apps/frontend/src/transport/factory.ts::createPrimaryTransport` 选 `DesktopTransport`，Vue 从 `stores/connection.ts::bootstrapConnection` 读能力/健康，再取工作区快照。 |
| 系统托盘 | `apps/desktop/src/main.rs::{tray_image,menu_action,stop_and_exit}` 创建含显示、隐藏、退出 GUI 和停后台的原生菜单；Windows 加打开数据目录，支持持久关闭偏好和确认停 owner。非 Windows 无这个停机按钮的同等接入，默认窗口关闭走隐藏；图标、点击/菜单的原生表现仍需各平台实跑。 |

## 向导、默认值与退出

`crates/core/src/lib.rs::migrate` 用 `Settings::default` 插入设置行（`crates/core/src/model.rs`）：`zh-CN`、系统主题、`onboardingComplete=false`、`hybrid` 安装策略、`managed` 实例运行模式，路径偏好未设置，默认网络另由 `NetworkSettings` 决定。Vue `App.vue` 在快照装载、处于 `/`、本地且非只读时首跳 `/welcome`。`views/WelcomeWizardView.vue` 五步为欢迎与语言/主题、路径与策略、网络、平台/环境检测、新建/导入/进入主页。`completeWizard` 用 revision 读改写；跳过只设置 `onboardingComplete=true`，不自动装或配置运行库；正式保存偏好与网络是两个请求，并非整体事务。`dataRoot` 是偏好，不对正在运行的 owner 自动搬家。未配置 Node 等不阻拦跳转主页，但会约束具体任务。另见 `SettingsView.vue`、`stores/theme.ts`，语言/主题/强调色会跨刷新保存，偏好与后端权限不是同一状态。

默认关闭隐藏到托盘；退出界面保留后台。选停后台时，`shutdown_owner` 固定本次 owner 身份、发专用 IPC 并等收据，`Engine::shutdown` 停调度/任务、结算托管进程、关闭 Bridge 与 SQLite 后才写结果。错误或超时有单独反馈，不能等同于所有实例已停。重开 GUI 复用 owner、重新取快照和事件，不接管外部机器人。Web 关标签不终止 Server。Daemon/Server 收 Ctrl+C，Unix 另收 SIGTERM（`service/src/lib.rs::stop_signal`）。

## Web 首用是两道门

`service::server → web::router → Auth::open`：默认回环 HTTP；本机未初始化时生成私有一次性引导文件，`LoginView.vue` 经 SDK setup 设置管理员凭据，`Auth::setup` 校验后写 Argon2 密码摘要并清引导文件，签发 Cookie 和 CSRF。HTTPS 使用预置 TLS 及单独远端身份投影，但 setup/login 在该分支之前；持有合法本机引导令牌的已授权操作者也可经同源 HTTPS 页面完成首次认证，匿名远端不能读到该文件或自行生成身份。已初始化时 `login` 正常登录；F5 经同源 `auth/session` 恢复身份、CSRF 与权限后才开放允许的写入。普通只读/远端投影不走本机业务设置向导。这些认证不是简单记一个 `localStorage` 字段，服务重启后内存会话不延续。

**证据与差异。** `tests/phase10/browser.mjs` 的真实同源浏览器路径、`apps/desktop/tests/portable-smoke.py` 的独立 Windows 路径及 `docs/INTEGRATION_TEST_REPORT.md` 记录测试范围。旧 `docs/FRONTEND_HANDOFF.md` 中开发页是阶段历史；默认发行的 `tauri.conf.json` 和 Headless build 均指正式 `dist`。未完成：干净 Windows 普通用户首装/升级/卸载、自定义根全流程、窗口选择器/关闭偏好全部交互及 Unix 原生同等行为。

---

# 03 · 运行环境管理

**给项目所有者。** 月见已有真实的下载、校验、私有目录安装和健康检查，并不只是画出一份目录清单；但可信资产非常有限：四个 Windows x64 二进制包，加一个跨平台的 pnpm JavaScript 包。Windows Redis 确实来自 Yunzai-Bot.com 推荐的 `redis-windows/redis-windows`。这不代表已经具备所有平台的环境安装能力，更不代表安装完这些包就能启动正式 Yunzai。

## 真实入口与安装链

`apps/frontend/src/views/EnvironmentView.vue::{refreshAll,buildPlan}` → `packages/sdk/src/generated.ts` 的 runtime 方法 → `crates/core/src/runtimes.rs::{read_runtime,mutate_runtime,enqueue_runtime,execute_runtime,runtime_operation}` → `tsukimi_network::Downloader` → `crates/runtime/src/manager.rs::RuntimeManager::install_archive`。界面有已安装、目录、绑定、平台检测、离线页签；安装前选择清单、看空间预算、确认，再取得任务 ID。不是点击后启动第三方安装向导。

```mermaid
flowchart TD
  Select[选择内置清单并确认] --> Trust[验清单签名、序号、有效期]
  Trust --> Plan[检查原生架构、OS、空间与写权限]
  Plan --> Archive{私有缓存 / inbox 已有归档?}
  Archive -->|没有| Download[下载器：来源、代理、重试、SHA256]
  Archive -->|有| Verify[锁定资源；快照并验大小、SHA256、可选 SRI]
  Download --> Verify
  Verify --> Stage[私有 staging 安全解压]
  Stage --> Health[固定 provider 健康命令]
  Health --> Hash[逐文件哈希及所有权记录]
  Hash --> Commit[原子 rename 到版本和代际目录]
  Commit --> Inventory[事务登记 inventory、checkpoint、事件]
  Stage -.失败或取消.-> Cleanup[只清本次 staging；已提交版本保留]
  Health -.失败.-> Cleanup
```

定位：`crates/runtime/src/manager.rs:57` 的 `RuntimeManager` 实现，`plan`、`install_archive`、`health_path`、`validate_owned`；`crates/runtime/src/archive.rs::{snapshot,extract,Extraction::entry}`；`crates/core/src/runtimes.rs:831` 的 `runtime_operation`。任务可取消、有资源锁；批次按 Node → 其他 → pnpm 排序，不是整体全有或全无。前序已经提交的版本会保留并写入结果。

## 当前真正可选的资产

安装时读取 `crates/runtime/src/catalog.rs::bundled_catalog_checked` 中 `include_bytes!` 的签名 `manifests/runtimes/catalog.json`。`reviewed-manifests.json` 是可读审查底稿，不能修改它就改变正式安装选择。清单渠道为 `development-reviewed`，当前 sequence 为 1，验签使用内置 Ed25519 公钥，并验证密钥期限、清单期限、序号防回退和字段边界。没有运行时在线查询最新版本、自动拉取新清单或用户任意 URL 安装功能。

| 组件 / 清单 ID | 固定版本、真实来源和包型 | 关键入口 / 限制 |
| --- | --- | --- |
| Node / `node-24-14-1-win-x64` | `24.14.1`；`https://nodejs.org/dist/v24.14.1/node-v24.14.1-win-x64.zip` | ZIP 中 `node.exe` 和 `node_modules/npm/bin/npm-cli.js`；Windows x64，最低 OS 清单值 `10.0.17763`。 |
| Git / `git-2-56-1-windows-2-win-x64` | `2.56.1.windows.2`；`https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip` | MinGit 的 `cmd/git.exe`，检查 HTTPS helper 和 CA；不是安装完整系统 Git。 |
| pnpm / `pnpm-10-32-1-node` | `10.32.1`；`https://registry.npmjs.org/pnpm/-/pnpm-10.32.1.tgz` | `bin/pnpm.cjs`，由选定 Node 执行；target 为 `any/any/node`，并非 Windows 专用 EXE。 |
| Windows Redis / `redis-windows-8-12-1-msys2-win-x64` | `8.12.1`；`https://github.com/redis-windows/redis-windows/releases/download/8.12.1/Redis-8.12.1-Windows-x64-msys2.zip` | `redis-server.exe` / `redis-cli.exe` 和随包 MSYS2 DLL；无 WSL、Docker 或系统服务前置。 |
| Browser / `browser-cft-158-0-8127-107-win-x64` | `158.0.8127.107`；`https://storage.googleapis.com/chrome-for-testing-public/158.0.8127.107/win64/chrome-headless-shell-win64.zip` | Chrome for Testing **headless shell**，不是完整 Google Chrome 桌面安装器，也不是另一个 Chromium 分发包。 |

所有清单 `mirrors=[]`，`publisherSignature=null`，`redistributionAllowed=false`；个人离线备份允许值为 true。Node 的 SHA-256 来源为官方 SHASUMS，Git/Redis 为 GitHub release asset 摘要，pnpm 再验 SHA-512 SRI；CfT 是明确审核后的本地测量摘要，**不是上游发布者签名**。目录签名只能证明审核清单未变，不能补成每个上游资产都已验发行者签名。详见 [15](15-第三方依赖与外部资源来源.md)。

## 24 个安装问题的公共答案

下表适用于上述五个真实 provider；不存在的托管资产不能套用这些流程宣称已支持。

| 问题 | 源码实际行为 | 定位与边界 |
| --- | --- | --- |
| 1. 已安装检测 | 管理器扫描带所有权记录的 generation；系统候选从绝对 PATH 目录找普通文件，Windows 另找浏览器/字体固定位置。 | `manager.rs::inventory`、`platform.rs:76::candidates`；发现文件不等于健康。 |
| 2. 版本获取 | 显式登记或健康操作执行固定版本命令；初始 PATH 检测多数 `version:null,status:detected_unverified`。 | `provider.rs:115::health_external`、`:157::version_health`。 |
| 3. 兼容判断 | 托管版必须与清单观测版本完全一致；检查目标 OS/原生架构/最低 OS；项目 Node/pnpm 另做语义版本交集。 | `managed_health`、`RuntimeManager::plan`、`requirements.rs::resolve_project_versions`。 |
| 4–7. 版本、URL、硬编码、动态清单 | 从已签内置清单和显式绑定选；固定框架再要求指定版本。URL 固定，不能在运行时自行用 `latest` 或 GitHub API替换。 | `catalog.rs::{verify_catalog,trusted}`；每次新增版本需要审核清单和管理器交付。 |
| 8–9. 镜像和代理 | 通用下载器有分类源策略及代理；当前运行库没有镜像 URL，选择 mirror 策略不会凭空产生镜像。 | `core/runtimes.rs::download_archive`；详见 [10](10-网络代理与镜像源.md)。 |
| 10. 校验 | 归档必须精确大小及 SHA-256；pnpm 额外 SRI；之后对安装树再逐文件哈希。 | `archive.rs::snapshot`、`manager.rs::validate_owned`。 |
| 11. 解压 | ZIP / tar.gz / tar.xz；拒绝穿越、链接、设备、加密 ZIP、大小/条目越界及大小写碰撞；每个文件按声明长度写入并 sync。 | `archive.rs::Extraction::entry`、`storage.rs` 和原生 storage。 |
| 12. 目录 | `<数据根>/runtimes/<provider>/<version>/<os>-<arch>-<abi>/<随机代际>/`。 | `install_archive`；不写入 Program Files 或全局 npm 目录。 |
| 13–14. PATH / 注册表 | 只对自己创建的子进程构造环境；没有系统 PATH/环境变量写入。WebView2 检测只以 KEY_READ 读注册表。 | `provider.rs:22::command`、`platform.rs::desktop_dependencies`。 |
| 15–17. 管理员 / 包管理器 / 向导 | provider 私有归档安装用当前用户权限，不提升、不调用 apt/brew/winget、不调用 MSI/EXE 安装向导。 | 产品 runtime 路径与 CI 构建依赖安装、NSIS 程序安装必须区分。 |
| 18. 安装后健康 | 每个 provider 固定命令与功能探针，见下表；失败不提交 generation。 | `provider.rs:248::managed_health`。 |
| 19. 失败回滚 | StageGuard 删除自有 staging；原版本不覆盖；新文件已提交但登记失败时删本次新代际；批次已提交项保留。 | `manager.rs::StageGuard`、`core/runtimes.rs::save_installed`。 |
| 20. 多版本 | 目录按版本和随机 generation 独立；repair 安装新代际、保留旧代际。 | `runtime_operation` 的 `runtime.repair`。当前公开清单每 provider 只有一个版本，机制不等于已有多版本目录服务。 |
| 21. 实例共享 | 全局 binding + 实例覆盖；引用数包含 binding、运行期 lease、项目操作 lease，阻止使用中卸载。 | `core/runtimes.rs::{bindings,inventory_row}`；共享的是运行库文件，不是自动共享私有 Redis 数据。 |
| 22. 系统复用 | 用户显式授权 system/custom 绝对入口后执行 health，登记并绑定；不自动接纳 PATH 命中。 | `mutate_runtime(runtime.register)`、`authorize_external_execution`；仅本机 local IPC 可授权外部执行。 |
| 23. 卸载 | 确认且引用为零，托管版校验所有权后删该代际；system/custom 只删登记，不删外部程序。 | `manager.rs::remove`、`runtime_operation(runtime.uninstall)`；repair/uninstall 都再检查引用。 |
| 24. 离线 | 将可信摘要名 `<sha256>.archive` 放入私有 `inbox/`，指定 manifestId 并确认后走同一校验/健康/提交。导出只取可信缓存至 `exports/`。 | `mutate_runtime(runtime.import)`、`RuntimeManager::export_cached`；没有任意离线包导入，不包括完整框架/插件/依赖离线仓库。 |

`RuntimeManager::plan` 空间预算为归档两份 + maxExpandedBytes + 64 MiB；检查可用空间而不是只看下载大小。`archive::snapshot` 把归档完整装入内存再解压，这让修改中的源文件不替换校验结果，但最大 384 MiB 资产和并发任务会带来内存压力。`inventory/resolve_entry/health` 完整复验安装树，可保证篡改拒绝，也会增加启动和启动实例的 I/O；已有历史重开观测约 20 秒，不能宣称大目录瞬时恢复。

## 分组件检测、健康与缺口

| 组件 | 检测 / 版本与健康 | 选择、安装和限制 |
| --- | --- | --- |
| Node.js | PATH 普通文件；`node --version`；托管再执行 `-p JSON.stringify({arch,platform,modules,napi})`。 | Node ZIP 私有安装；项目版本求交集而非默认复用系统最新版。受审固定框架用 24.14.1。ABI 输出只是记录，仍需 native addon 实测。 |
| Git | PATH；`git --version`；托管 MinGit 校验 `git-remote-https.exe` / `ca-bundle.crt`，在 scratch `init --bare probe.git`。 | 本地仓库健康不证明目标网络 fetch 可达；Unix 自维护 Git helper/CA 资产未交付。不会自动启用全局 Git hooks。 |
| pnpm | PATH 可能命中 `.cmd`，只报告候选；登记真正 Node+JS 脚本时由选定 Node 执行 `<pnpm.cjs> --version`，Node 最低 18.12。 | 不执行系统 `.cmd` launcher 的通用 shell；无 corepack 或全局 `npm install -g pnpm`。精确 `packageManager` pin、pnpm 自身 engines 和框架 engines 一并检查。 |
| npm | 没有独立 npm provider 或 npm 管理界面；Node 包含 npm-cli.js entrypoint。 | 正式依赖变更路径选择 pnpm，不支持把 npm lock/workflow 当已兼容；不能因 Node 包有 npm 就宣称 npm 版本管理已实现。 |
| redis-windows | PATH 的 redis-server 是未验证候选；托管执行 `--version`，私有回环认证/PING/写值/持久化/重开验证。 | 真实 MSYS2 便携 ZIP；private health 只验证受审同版 RDB，未证明跨版本和生产 AOF。管理实例数据库见 [09](09-数据库与高级运维.md)。 |
| Valkey | PATH 搜索 `valkey-server`；外部 provider 能解析 `--version`。 | **没有 Valkey manifest、下载 URL、托管解压/功能健康路径**；`managed_health` 没有 Valkey 分支。Linux/macOS 优先 Valkey 是设计方向，不是已完成安装器。 |
| Edge | Windows ProgramFiles 与 ProgramFiles(x86) 下固定路径；显式 browser register 使用私有 headless 页面读取 Edge 版本和截图。 | 复用需本机授权；没有 Edge 下载清单、安装或更新器。不等同 WebView2。 |
| Google Chrome | 同样查 Windows 两个固定程序路径；browser health 可识别 Google Chrome brand。 | 没有单独 Chrome 资产清单；用户目录、macOS app、Linux PATH 浏览器没有完整自动发现链。 |
| Chrome for Testing | 唯一托管 browser 清单。启动 headless shell、保留沙箱默认值，使用独立 profile、中文 glyph 和 PNG。 | `provider.rs:335::browser_health` 校验四个独特中文字形和非空截图；不验证全部 Emoji、业务 Puppeteer 或 OS 沙箱强度。 |
| Chromium | health 版本解析认可 Chromium brand / UA。 | 无托管 Chromium 清单，认可 brand 不等于自动安装或全平台支持。 |
| 字体 | Windows 查 `msyh.ttc` / `seguiemj.ttf`，仅文件检测。 | `health_external(Fonts)` 明确 `FONT_HEALTH_UNSUPPORTED`；无字体下载/注册/私有 Fontconfig。中文 health 借系统字体；没有真实 Emoji 保障。 |
| FFmpeg 与其他辅助 | FFmpeg PATH 候选，外部 health 用 `-version`。 | 无托管 FFmpeg manifest；provider enum 和绑定选项只是边界扩展点。编译工具、Python、node-gyp 工具链不由月见自动安装。 |

健康命令有输出上限 1 MiB、30 秒超时、取消和子进程组清理，执行时清空环境，HOME/TMP/Git/npm 配置指向 scratch；`provider_windows.rs` 和 `provider_unix.rs` 控制探针进程树。browser 不传 `--no-sandbox`。健康检查也会执行第三方二进制，因此 system/custom 的本机显式授权不能略过。

## 六个平台支持矩阵

「真实」只指在留存 Windows x64 原生证据中走过对应 provider，不是干净机或完整 Yunzai 安装通过。

| 运行环境 | Windows x64 | Windows ARM64 | macOS Intel | macOS ARM64 | Linux x64 | Linux ARM64 |
| --- | --- | --- | --- | --- | --- | --- |
| 托管 Node / Git | 有可信包和原生安装/health 证据 | 无匹配资产；不隐式用 x64 仿真 | 无资产 | 无资产 | 无资产 | 无资产 |
| pnpm Node+JS | 有，依赖所选健康 Node | `any` 清单可表达；缺原生 Node 和实测 | 同左，需显式外部 Node，未实测 | 同左 | 同左 | 同左 |
| npm 独立管理 | 不支持；随 Node 含 CLI | 不支持 | 不支持 | 不支持 | 不支持 | 不支持 |
| 私有 redis-windows | 有包与同版 RDB/运维子集证据 | 无 ARM64 资产；不能标已支持 | 不适用 | 不适用 | 不适用 | 不适用 |
| 私有 Valkey | 非默认，未交付 | 未交付 | 未交付 | 未交付 | 未交付 | 未交付 |
| 托管 CfT | 有 headless shell 与中文截图 | 无资产 | 无资产 | 无资产 | 无资产 | 无资产 |
| 外部 Node/Git/Valkey/浏览器 | 有本机授权机制；部分原生实跑 | 接口存在，原生未验 | Unix 入口存在，未验 | 未验 | 未验 | 未验 |
| 字体托管 / FFmpeg托管 | 不支持；部分检测 | 不支持 | 不支持 | 不支持 | 不支持 | 不支持 |

**Linux 特别说明。** `platform.rs::native_platform` 以 `uname` 读内核/架构，GNU target 调用 `gnu_get_libc_version`，musl target 记 ABI 为 musl，macOS 记 darwin。没有 `/etc/os-release` 分发行版规则、GLIBC 符号兼容测试、浏览器 ELF 动态库解决器或 Valkey 安装器；只是探测部分 WebKitGTK 文件，不能据此断言 Desktop 可运行。Linux 官方 Node/CfT 的 glibc 动态库、浏览器 NSS/字体/沙箱需求必须未来在原生目标验证；不能以 musl manager 编译证明 glibc 运行库能用。当前不主动调用系统包管理器，因此缺少这些库时也不会自动补齐。Linux Headless 管理界面可以不运行 Node；完整机器人依然需要自己的 Node、Git、包管理器、数据库和浏览器支持。

## 证据与验收边界

测试定义：`crates/runtime/src/native_tests.rs:10::real_external_windows_browser_headless_health`、`:35::real_managed_windows_browser_install_and_recheck`、`:99::real_windows_archives_install_health_offline_and_rollback` 是显式 ignored 的原生授权测试；`crates/core/tests/{runtime_contract,runtime_native,runtime_recovery}.rs` 覆盖任务、授权、恢复与绑定。常规测试「ignored」不计通过，历史另跑日志为 `docs/evidence/phase-02/runtime-native-all-providers.log`、`runtime-browser-focused-final.log`、`core-external-runtime-native.log`、`native-api-puppeteer-recheck.log`，由 `docs/acceptance/phase-02.md` 索引。该 evidence 是原开发机独立目录，**本次未重跑**。

自定义 runtimeRoot 被 `CUSTOM_RUNTIME_ROOT_BLOCKED` 门禁阻止；`layout.rs` 能显示路径偏好不等于安装引擎已接受该路径。独立根的 ACL、迁移/跨卷和竞争仍需验证。新 Windows 环境缺失的是无系统环境污染的安装和失败恢复证明；其他平台还缺真实资产与部分实现，不能只归因为「没有测试机」。

---

# 04 · Yunzai 安装与已有项目导入

**给项目所有者。** 当前「安装」是一个有审核、有真实 Git 和依赖执行的**项目准备流程**，不是一键登录并运行机器人。Windows x64 可以显式准备两套框架的冻结依赖、Miao 的单项 SQLite 原生补件和 Bridge。审计期间工作区接入了可选的受审默认启动配置：安装仍返回 `complete:false`，未选时为 `requires_review`，选定并绑定私有数据库、浏览器后为 `configured_for_manual_start`；启动是后续独立动作，当前证据见 [05](05-Yunzai托管与生命周期.md)。导入只登记原路径和做只读检查，不复制项目、不安装依赖、不接管原进程。

## 按钮到后端的真实调用链

| 入口 | SDK / transport | 服务与执行 |
| --- | --- | --- |
| `apps/frontend/src/views/InstanceCreateView.vue::submitPlan` | `TsukimiClient.planInstance`；`POST /api/v1/instances/plan` | `core/instances.rs::mutate_instance` 创建 `instance.plan` 任务 → `execute_instance → plan_project`。 |
| 同页 `confirmCheckout` | `installInstance`；`POST /api/v1/instances/install`，planId + confirmed | `instance.install → install_project → execute_clone / execute_pinned_dependencies / install_miao_sqlite → register_inspected`。 |
| `InstanceImportView.vue::{runInspect,runImport}` | `inspectInstance / importInstance`；`POST /instances/{inspect,import}` | `inspect_or_import → ProjectRoot::open → inspect_project`；import 再写登记。 |
| Web 同页 `submitMetadataRegister` | `registerInstance`；`POST /instances` | 只是普通元数据登记，不执行上述本机项目准备，不表示框架经识别或健康。 |

生成方法定位：`packages/sdk/src/generated.ts:196`。所有读取实际项目、执行 Git/Node 的 `mutate_instance` 先 `authorize_local`，要求受鉴权的当前用户 IPC，Web admin/远端不是 local。Desktop 用 Tauri 命令转 IPC。独立 Server 可以通过其本机 IPC执行这些操作，但其 Web 页面不因此获得安装权限；没有完整安装命令的 CLI。`TasksView.vue` 与 `workspace.ts::followTask` 显示持久任务和阶段，不伪造完成进度。

## 固定框架、仓库、分支与提交

`crates/framework/src/types.rs:125::framework_info` 是选择依据，不是在线框架清单。

| 项目 | Miao-Yunzai / `miao` | TRSS-Yunzai / `trss` |
| --- | --- | --- |
| 源仓库 | `https://github.com/yoimiya-kokomi/Miao-Yunzai.git` | `https://github.com/TimeRainStarSky/Yunzai.git` |
| 描述性分支 | `master` | `main` |
| 真正检出的提交 | `de0971381cc168038e740559be28cf354acf6985` | `d94cb7f884b13206649b48701b1a9a5d47a2e2f4` |
| packageVersion / 许可标签 | `3.1.3` / GPL-3.0 | `3.1.3` / GPL-3.0 |
| 受审工具 | Node `24.14.1`，pnpm `10.32.1` | 相同 |
| 必需伴随插件 | `plugins/miao-plugin`：`https://github.com/yoimiya-kokomi/miao-plugin.git`，提交 `7eb13927ec6cc9b3d55516a61adfcd5de353656f` | 无 `required_plugins` |
| 冻结依赖锁 | `manifests/frameworks/candidates/miao-pnpm10-lock.yaml` | `manifests/frameworks/candidates/trss-pnpm10-lock.yaml` |
| 可选原生補件 | 固定 `sqlite3@6.0.1` 的 Windows x64 N-API v6 预编译件 | 没有对应通用补件 |

分支字段供说明，不是安装时拉当前分支。实际执行 `init + fetch exact commit + checkout --detach`，没有「默认追最新」行为、任意仓库、任意 tag 或用户选择 commit 的入口。源码提交 SHA-1、lock SHA-256、Bridge SHA-256 各自承担不同校验，不能互相代替。

## 逐阶段实际行为

1. **填写计划。** 用户输入名称、框架、绝对目标路径，选择健康的**托管** Git/Node/pnpm ID。前端并未自动以路径偏好生成并创建项目父目录。`InstancePlanInput::validate` 限定已支持 provider、合法 ID 和显式确认。缺环境就报错，不能由安装任务自动补齐 Node/Git/pnpm/Redis；需要先去运行环境页面安装和绑定。
2. **计划校验。** `instances.rs:825::install_context` 只接受 `managed_runtime`，解引用并复验安装树。`framework/install.rs:17::create_install_plan` 要求父目录已存在、目标连空目录也不存在，读取父目录身份/空间；执行真实工具版本检查。源码准备允许 Node 24.x、pnpm 10.32.1 或开发工具 11.25.0；**冻结依赖**要求精确 24.14.1 / 10.32.1 且原生 Windows x64。源空间底线 128 MiB；冻结阶段底线 2 GiB，不是最终全容量保证。
3. **保存计划。** `plan_project` 在 SQLite `instance_plans` 保存参数、审核结果和有效期，30 分钟（`instances.rs:25::INSTALL_PLAN_TTL_MS`）。`prepareDependencies`、`prepareNativeAddons`、`installBridge` 是显式选项；历史 `bridgeRequested` 不等于已经安装 Bridge。当前创建页另有默认关闭的 `managedLaunch`，启用后要求已装私有数据库和托管浏览器、准备冻结依赖，Miao 还要求原生补件；`InstancePlanInput::validate` 与 `review_managed_launch` 复核，而不是以 UI 勾选替代真实验证。
4. **确认执行。** `install_project` 重新核对 plan 有效期、父目录身份、工具版本、框架提交、lock 摘要、native/Bridge 审核内容。已完成且关联 instanceId 的 plan 重放返回 `alreadyApplied`，不会再覆盖。目标或版本变化报 `PLAN_CHANGED`。
5. **Git 检出。** `execute_clone` 创建新的目标和空 Git 元数据，写创建/框架/源码 checkpoint，再 fetch 固定提交。Miao 再建伴随插件子仓库。`FETCH_HEAD^{commit}` 和最终 HEAD 都必须等于 pin；不执行用户 Git hooks、submodule、credential helper、自动维护或 clone 后安装脚本。180 秒 Git 超时，输出上限 256 KiB，错误只返回安全分类和字节数。
6. **package / lock。** 当前固定上游缺少 pnpm lock / packageManager pin，月见使用审核过的自有锁，而非把上游声明当成已经可冻结。`pinned_lock` 校验内置锁摘要，创建 `pnpm-lock.yaml`；不覆盖用户现有锁。`execute_pinned_dependencies → execute_frozen_dependencies` 执行 pnpm 冻结安装，生命周期脚本始终禁用。独立 `execute_dependencies` 是生成候选锁的审核探针，不能当正式动态解依赖入口。
7. **原生依赖。** Miao 可选 `native_addon.rs:81::install_miao_sqlite` 在下载归档和解出单文件后分别验大小/哈希，核对冻结包的 name/version/repository；独立 Node 内存查询验证，再放到对应 package 的 `build/Release/node_sqlite3.node`。没有通用 node-gyp、Python、MSVC、gcc 或 Rust addon 工具链安装；其他需要构建/下载脚本的模块保持未完成。
8. **Redis/Valkey、浏览器与初始配置。** pnpm 设置 `PUPPETEER_SKIP_DOWNLOAD=true`，不自动取 Chromium。未选择 `managedLaunch` 的计划仍提示数据库/启动待处理；选择时 `review_managed_launch` 审阅 Redis/浏览器 ID 和版本，登记时写 `database.mode=managed` 及绑定。不是安装这些环境，也不把运行时 Redis 密码或浏览器路径写进上游 YAML；由启动时的受审 preload 接入。不会生成真实账号或自动安装 ICQQ/QQBot 等适配器。
9. **Bridge 可选注册。** 已有 listener、冻结依赖且用户勾选时，`review_install_bridge → register_inspected → configure_bridge(action=install)`登记受审 bundle/preload 和私有凭据。该步骤不会启动框架或验证会话，结果 `connected:false` 是正常的尚未连接，不是安装后健康。
10. **登记与结果。** 最终再次 `inspect_project`，识别框架类型，注册 canonical identity，绑定三个所选 runtime 及可选的私有 Redis、浏览器，写任务结果。`startStatus` 区分两种准备方式，`complete` 仍恒为 false。不会自动 start，不测试机器人账号在线，不把单项 SQLite 内存查询当全框架健康。

### 实际外部命令与环境

下表参数是**代码固定**的模板；`<...>` 仅代表运行时真实路径或上述 pin，不是仓库中的虚构地址。

| 用途 | 实际命令形态 |
| --- | --- |
| 初始化 | `<git> init --quiet --template=` |
| 固定 fetch | `<git> -c http.sslVerify=true -c fetch.fsckObjects=true fetch --quiet --no-tags --depth=1 --no-recurse-submodules <固定 HTTPS 仓库> <固定提交>` |
| fetch 复核 | `<git> rev-parse --verify FETCH_HEAD^{commit}` |
| checkout | `<git> checkout --quiet --detach <固定提交>` |
| 版本 | `<git> --version`；`<node> --version`；`<node> <pnpm.cjs> --version` |
| 正式冻结依赖准备 | `<node> <pnpm.cjs> install --frozen-lockfile --ignore-scripts --ignore-pnpmfile --store-dir <项目 .git 下私有 store>` |
| 独立候选锁试验 | `<node> <pnpm.cjs> install --lockfile-only --no-frozen-lockfile --ignore-scripts --ignore-pnpmfile --store-dir <私有 store>`；不是默认安装按钮路径。 |
| 单项 SQLite health | `<node> probe.cjs`，固定受审测试脚本，15 秒限时、独立 scratch、内存数据库。 |

`framework/git.rs::GitExecutable::run` 还固定 `credential.helper=`、`core.fsmonitor=false`、禁 hooks、NTFS/HFS 保护、`http.followRedirects=false`、`protocol.allow=never` / HTTPS allow、禁 submodule 和自动 gc；环境 `GIT_CONFIG_NOSYSTEM=1`、GLOBAL/SYSTEM 配置为 null device、`GIT_TERMINAL_PROMPT=0`、`GCM_INTERACTIVE=Never`。`tool_command` 清空环境，保留少量 OS/TEMP，禁止继承代理/用户 Git配置。`install.rs::dependency_command` 把 HOME/APPDATA/XDG/PNPM_HOME 指向项目 `.git` 中私有 home，固定 `npm_config_registry=https://registry.npmjs.org/`、`npm_config_strict_ssl=true`、fetch_retries=2、禁止包管理器自动切版本、`PUPPETEER_SKIP_DOWNLOAD=true`。**这条 Git/pnpm 路径不接管理器代理或镜像设置**，与通用资产下载器是两条实现，详见 [10](10-网络代理与镜像源.md)。

名称/目标路径、runtime ID、可选依赖/native/Bridge/启动准备由用户配置；仓库、提交、锁、npm registry 和脚本禁用不是用户随意改写的参数。没有 `npm install`、PM2 install、系统 Git clone launcher 或任意 shell 命令 API。

## 两框架安装时序图

```mermaid
sequenceDiagram
  actor U as 用户（本机）
  participant V as 创建页面 / SDK
  participant E as Engine 任务
  participant F as Miao provider
  participant N as Git / Node / pnpm
  U->>V: 选 miao、目标、三个托管环境和可选项
  V->>E: planInstance（确认）
  E->>F: 校验目标/版本/锁/native/Bridge
  F->>N: 真实 --version
  E-->>V: planId + 审核 + 30分钟期限
  U->>V: 确认 checkout
  V->>E: installInstance(planId)
  E->>F: 复核计划
  opt 显式 SQLite 原生补件
    E->>E: 下载并校验 TryGhost 固定归档
  end
  F->>N: init/fetch/detach Miao 固定提交
  F->>N: init/fetch/detach miao-plugin 固定提交
  opt 冻结依赖
    F->>N: pnpm frozen install，禁脚本/下载浏览器
  end
  opt 单项原生补件
    F->>N: 内存 SQLite ABI probe；保存单文件
  end
  E->>E: 只读 inspect + 登记 + bindings
  opt 显式 Bridge
    E->>E: 私有 preload bundle / token 配置
  end
  opt 显式受审默认启动准备
    E->>E: 写私有 Redis 和浏览器绑定，配置为手动启动
  end
  E-->>V: 任务成功但 complete=false；本任务不启动
```

```mermaid
sequenceDiagram
  actor U as 用户（本机）
  participant V as 创建页面 / SDK
  participant E as Engine 任务
  participant F as TRSS provider
  participant N as Git / Node / pnpm
  U->>V: 选 trss、目标、三个托管环境
  V->>E: planInstance
  E->>F: 版本、目标、固定锁和可选 Bridge 审核
  E-->>V: planId + 阶段与启动准备说明
  V->>E: 确认 installInstance
  E->>F: 重新校验审核内容
  F->>N: init/fetch/detach TRSS 固定提交
  opt 显式冻结依赖
    F->>N: pnpm frozen install；scripts disabled
  end
  E->>F: inspect_project，不执行 app.js
  E->>E: 注册 stopped 实例与 runtime bindings
  opt 显式 Bridge
    E->>E: 注册 preload，connected=false
  end
  opt 显式受审默认启动准备
    E->>E: 写私有 Redis 和浏览器绑定，配置为手动启动
  end
  E-->>V: complete=false，不执行 app.js start
```

## 失败、取消和已有目录

`execute_clone` 在失败后明确追加「new target retained for inspection；do not overwrite on retry」；冻结依赖失败也保留新源码及可能的 node_modules 部分结果。**取消不会自动递归删除新项目目录**，避免删掉并发写入或用户文件；不是安装完自动 rollback 到完全不存在。重试仍遇到 `TARGET_EXISTS`，需要人工审核后选新目标或另行处置自己的失败目录。本次审计不执行任何清理。清理 runtime staging 的行为不能套到 framework checkout。数据库登记通常在各阶段完成后才写；取消提交前会阻止注册，文件则可已存在。任务和 checkpoint 帮助调查，不是万能断点续装器。

原目录连空目录也拒绝覆盖；导入是处理已有项目的单独动作。安装不改写受审 app.js 或其他上游源码，但会新增受审 lock、`.git` checkpoint/private home/store 和可选原生 `.node`；Bridge 安装也有受控管理文件。启动适配通过内存模块替换配置、部分启动和重启行为，是实质性的运行时兼容补丁，维护成本独立于磁盘 Git dirty 状态，见 [05](05-Yunzai托管与生命周期.md) 和 [08](08-Bridge与机器人账号.md)。

## 跨平台与四个关键问题

| 问题 / 平台 | 审计结论 |
| --- | --- |
| 全无 Node/Git/pnpm/Redis 的 Windows x64 | 可以先分别下载并私有安装所需环境，再准备项目、显式启动；**不是单次点击自动补依赖，也没有同一干净机完整通过的证据**。WebView2/VC Runtime 也是桌面另需检查的依赖。 |
| Windows ARM64 | 默认资产 x64 会被原生目标检查拒绝，冻结依赖 gate 也拒绝；不可把 x64仿真当正式 ARM64 支持。 |
| macOS Intel / ARM64 | ProjectRoot/Unix工具执行有代码，但核心计划只接受托管 Git/Node，而这些无对应 catalog；冻结/native阶段明确拒绝。没有真实可用的完整流程。 |
| 无桌面的 Linux | Server 管理 UI 不要求 Node/GUI，但完整安装按钮受本机 IPC与缺 Unix runtime资产限制；不能自动取得 Valkey/浏览器动态库。当前不能宣称无桌面即全链可用。 |
| 不用系统包管理器 | 已交付的 Windows 私有归档/源码准备确实不用；Unix缺库和原生模块无通用解法，不能据此承诺全平台无需 apt/brew/编译环境。 |
| 原生模块缺编译环境 | 禁脚本并明确不提供通用构建；只对 Miao sqlite3 固定预编译件做单项处理，其余需独立受审支持，不静默安装编译器或降低安全设置。 |
| 新框架扩展 | 当前 `FrameworkProvider` 是闭合 `Trss/Miao`，需实现信息/识别/启动/loader/配置/DB/Bridge契约、加入清单和测试，更新 Schema/SDK/能力；并非填 URL 就自动兼容。 |

## 已有 Yunzai 导入：识别不是接管

`framework/inspect.rs:8::inspect_project` 用 `package.json.name` 等于 `trss-yunzai` 或 `miao-yunzai` 且有 app.js识别；列锁文件、plugins 普通目录/JS、config/config 与 default_config 文件、数据目录、固定 SQLite路径、Redis YAML文件名、puppeteer范围、Bridge文件。未知类型不给正式 import。它不会加载 YAML 中的凭据、执行插件或配置模块，也不自动解析现有 Node可执行路径。

| 所有者关心的问题 | 实际答案 |
| --- | --- |
| 自动 Git 操作？ | 有**只读 status**，不是 fetch/reset/checkout。`git.rs::inspect_git` 建独立 shadow Git元数据，禁止 include/filter/hooks/shared alternates，借原 objects算 status；不修改原 .git/index。需选托管 Git，前端候选未限制 ownership而后端限制，选外部 Git 会失败。 |
| 自动依赖、Bridge、配置？ | 不安装依赖、不安装 Bridge、不改账号/用户配置、不启动项目。只保存管理 SQLite 的 inspection和登记。 |
| 发现现有 Redis/Node？ | Redis只报告配置文件存在、`connectionState:not_probed`；浏览器 `not_probed`。全局环境候选需单独显式登记和绑定，不能当自动识别原实例环境。 |
| 识别现有插件？ | 列项目 plugins文件/目录；不证明加载成功，不自动形成市场来源/版本审核。 |
| 正在运行的外部 Yunzai？ | inspection中 `external_processes={state:not_probed,attachSupported:false}`。没有通用外部进程扫描/监控或 stdio接入。owner历史 PID只用于保守恢复判断，不是外部发现。 |
| CMD/PowerShell/PM2/systemd 进程接管？ | 不支持；不能附着到这些进程的终端、Job、PTY 或 systemd 生命周期。需要外部正常停止后由 owner 重启；既有目录若不满足固定 profile，只能按受审自定义入口另行配置，不能把导入本身当成默认启动授权。 |
| 导入前日志？ | 不拿到外部进程原 stdout/终端；可以在受限文件浏览器中读取允许的普通文件，但那不是历史实时终端接管。 |
| 移动/复制/原目录修改？ | 登记 canonical原路径，不移动、不复制。后续用户明确配置/文件/插件动作才可能写项目。身份变更或链接不受信时拒绝。 |
| 移除登记？ | `instances.rs:1143::forget_instance` 要实例非活动且无未结租约，标 forgotten、清实例绑定；`filesRemoved:false`。项目、数据库数据、备份留存；不是删除机器人。 |

## 测试与仍需的验证

`crates/framework/tests/native.rs::{reads_real_git_without_running_filter_or_includes,source_checkout,candidate_lock_trial,frozen_dependency_trial}` 都带 explicit ignored/原生依赖；`crates/core/tests/instance_contract.rs` 的 local权限、文件事务、取消、遗留租约、终端不重复断言是真实实现的契约测试，不是上游全功能验收。`tests/phase03/e2e.py` 的生产 IPC source-only路径和 `docs/INTEGRATION_TEST_REPORT.md` 索引的 `framework-prepare-fixed-d.log` 记录两固定源码、冻结依赖、Miao SQLite与Bridge准备通过，同时明确 `complete:false`，不启动。

下一项必要验证不是再证明 Git能下载：必须在专用新环境贯通**私有数据库与上游配置、浏览器和Puppeteer、正式默认入口、重启所有权、Bridge健康及授权账号**，并分别保留成功、失败和取消的目录/数据证据。当前已有自定义测试入口的 lifecycle通过，不能替代这条完整安装链。

---

# 05 · Yunzai 托管与进程生命周期

**给项目所有者。** 月见托管的是自己启动的机器人进程树，不是系统里所有叫 Node 的进程。关窗口或单独退出 GUI，后台 owner 仍可维持机器人、私有 Redis、日志和计划任务；显式退出 owner 会停止自有实例。没有跨系统重启自动拉起，也不会接管别人用 CMD、PowerShell、PM2 或 systemd 启动的机器人。当前源码另有 Windows x64 固定提交默认启动分支；知道框架已初始化或正在提示登录，不等于机器人已经上线。

## 运行模式和绑定

| 设置 / 模式 | 实际执行 |
| --- | --- |
| 托管环境 | `core/lifecycle.rs::reserve_start → bound → managed_runtime`：Node 必须是健康的托管版本，实例绑定覆盖全局绑定；启用私有数据库须再解析 `redis_windows`（Unix 分支名 `valkey`，但实际数据库 owner 限 Windows）。浏览器同理，按需解析。建立 session 和 runtime lease 后才执行，取消绑定不会解除活跃 lease。 |
| `runtimeMode=system` / `custom` | `core/model.rs::Settings`、向导和设置页可存偏好，并不使 `reserve_start` 改用 PATH 里的 Node 或随意选外部 exe。系统候选登记与实际启动绑定是两道门。不能把「自定义运行模式」等同于「自定义项目 JS 入口」。 |
| 自定义 JS 入口 | `core/instance_types.rs::InstanceConfiguration::validate` 与 `lifecycle.rs::spawn_reserved` 支持经过本机授权的项目相对入口、cwd、参数和受限变量（工作目录可为项目内子目录，默认 `.`）。用绝对托管 Node 直接执行，不经过 shell；它不是一个框架支持证明，但依然提供真实 Job/PTY、日志和私有数据库。 |
| 安装策略 `portable` / `hybrid` / `system` | 属于环境与计划层偏好；影响候选/准备的条件，不替换进程 owner、不会开系统级安装，也不是三套独立 supervisor。与安装版或带 marker 的 ZIP 数据布局是不同概念。[03](03-运行环境管理.md) 说明资产、登记和策略限制。 |

构造 `LaunchSpec` 时默认清空继承；基础继承仅 `SYSTEMROOT/WINDIR/TMP/TEMP/TMPDIR`，可选 locale、时区和终端类型小名单，叠加经过验证的用户变量。子进程 `PATH` 是所选 Node 的父目录，不写系统 PATH。浏览器路径以 `PUPPETEER_EXECUTABLE_PATH` 提供；自定义入口需自己使用。数据库 `managed` 模式先起独立进程；回环端口与 PID/创建身份、未授权 PING 受拒、认证 PING 成功后才拉起机器人，传 `TSUKIMI_DATABASE_HOST/PORT/PASSWORD`；`external` 仅检查指定回环端口的无凭证 PING，不拥有该服务，不会停止它；`disabled` 不启动也不探测。[09](09-数据库与高级运维.md) 说明数据持久与查询范围。

## 固定框架默认启动：与历史文档的差异

当前 `service/src/lib.rs::Service::dispatch` 只在本机 IPC + Windows x64 发布 `instance.frameworkStart`。`framework/src/types.rs::execution_profile → managed_launch.rs::verify_managed_launch` 校验实际 HEAD、`manifests/frameworks/launch-pins.json` 中受审文件、冻结锁、目录与 Miao 指定原生补件；不接受其他 commit、改过的受审文件或任意第三方框架。`spawn_reserved` 还要求 Node `24.14.1`、托管浏览器、私有数据库、项目根 cwd、没有自定义参数。没有准备好的导入实例并不会自动满足这些条件。

启动前 `runtime/src/launch_storage.rs::ManagedLaunchStorage::prepare` 在 owner 下分出实例私有 home/cache 和会话 temp/browser，写入受审 `bootstrap.mjs`。`spawn_reserved` 用 Node `--import` 加载它，向其提供经验证的 source pin、数据库与回环端口、会话信息；不改写上游入口文件。`framework/src/managed_bootstrap.mjs` 在模块加载时重新校验受审脚本字节，再以内存钩子覆盖 Redis（禁止上游自拉起）、浏览器（固定路径和独立 profile，过滤已知不安全启动选项、不重用外部连接）、部分上游定时选项、日志脱敏及框架启停逻辑。TRSS HTTP 端口由 owner 临时预留再交给框架、配置绑定回环；它不是月见服务 API。不是把上游代码无条件原样执行，也不是用 Node 环境隔离替代 OS 安全沙盒。

| 问题 | TRSS-Yunzai / `trss` | Miao-Yunzai / `miao` |
| --- | --- | --- |
| 启动实际形态 | `<托管 Node> --import <受审 bootstrap URL> [可选 Bridge preload] app.js start`。固定 profile 去掉上层 `app_type`、`NODE_OPTIONS`、`NODE_PATH` 等；正常转入固定上游 external 路径，不启动 CMD launcher。 | `<托管 Node> --import <受审 bootstrap URL> [可选 Bridge preload] app.js`。初始化先接私有 Redis，再处理账号；`checkRun` 内存适配禁止启动/探测 PM2。私有 `PM2_HOME` 并不意味着启动 PM2。 |
| 初始化条件 | 上游 `run` 返回、框架状态就绪、Redis ready，且 HTTP listener 已起来，发 `initialized`。 | `awaiting_account` 作为可交互初始化边界；若正常完成且 Redis ready，按上游状态写 `initialized` 或 `initialized_without_account`。未登录时不会谎报在线。 |
| 框架内重启和停机 | 包装 `exitEvent`，识别上游的 `restart` / `exit`，保留上游正常清理；签发当前 session 的意图，由 Daemon 决定重拉，不使用 CMD 脱管接力。 | 包装受审 `Restart.prototype.restart/stop` 以保留上游主人权限检查，回复、发退出事件、短延迟退出，生成受审意图替代 PM2/外部重启。不能推及所有插件自有重启机制；勿把实现等同于实际 Miao 命令验证。 |
| 退出码 | 与退出原因分开记录；0 不是重启证据，也不是账号健康。 | 适配器正常请求重启/停机分别由显式意图分类；硬退出、未发收据或不同 PM2 模式不猜测。 |
| 非 Windows 原地 `exec` | 默认 profile 由编译目标直接拒绝；同 PID 原地替换不会触发「退出后重启」，没有已验专用识别。 | 同左；Unix PTY 代码不能证明 Unix Miao/PM2 适配。 |

收据路径 `core/managed_launch.rs::verify_notice` 校验 instance/session、时间、动作和 HMAC；退出意图限时 10 秒。`spawn_reserved` 每 50 ms 检查进程与初始化收据，最长 120 秒、可取消。接受 `awaiting_account`、`initialized_without_account` 或 `initialized` 才提交 running；失败或提前退出走回收及 `instance.startFailed`。`read_process` 只从活跃会话投影可选 `frameworkPhase`；Bridge 是另一个独立可选的采样层，也不能以此视为账号在线。旧验收与 `docs/API.md` 中「默认入口未开放」记录的是此前基线；新代码至少完成受审分支及测试定义，原生执行证据、Schema 和构建闭环见 [14](14-功能完成度与风险审计.md)。

## 进程所有权、退出、恢复

```mermaid
stateDiagram-v2
  [*] --> stopped
  stopped --> starting: 已授权的启动任务与租约
  failed --> starting: 新的授权启动
  starting --> running: spawn + 初始化门禁 + 提交
  starting --> failed: 启动失败且确认清理
  starting --> unknown: 启动失败且清理未确认
  running --> stopping: 用户、计划或 owner 停止
  stopping --> stopped: 确认回收与数据库结算
  stopping --> unknown: 无法确认进程树退出
  running --> stopped: 可信 shutdown 意图与确认退出
  running --> failed: 无重启策略或超过预算
  running --> backoff: 可恢复异常或可信 restart 意图
  backoff --> starting: 到期且代际仍匹配
  backoff --> stopped: 取消运行意图
  running --> unknown: owner 中断, 不能接管
  unknown --> starting: 仅通过前次身份及回收门禁
```

`crates/supervisor/src/windows.rs::ManagedProcess::spawn` 使用进程创建属性把 Node 放进 Job（`KILL_ON_JOB_CLOSE`）；配置 ConPTY 提供终端，Redis 则是独立 Job 与 pipe。停机先发送终端中断，超时以 Job 强制回收；显式等待并校验树结束。Unix `supervisor/src/unix.rs` 使用 PTY、`setsid`/控制终端及进程组，发 `SIGINT`/`SIGKILL`，改窗大小用 PTY ioctl；Linux `/proc` 的 boot id + start time、macOS `proc_pidinfo` 与 Windows 创建时间辅助防 PID 复用。Unix 进程组不是 Job 等价物，不覆盖所有可能主动逃离组的后代，也没有通用 owner 崩溃自动清理证明。

`core/lifecycle.rs::{stop_owned,end_owned,finish_session}` 收尾先停机器人，再对自有 Redis 发送 `SHUTDOWN SAVE`，校验进程退出；强制停虽可收回进程却不保证最后一次保存，返回 `DATABASE_SHUTDOWN_UNCONFIRMED` 或保留未知状态。不能确认子树清理则 retain handle/lease，不能立即复用绑定。`recover_instances` 不重放旧运行期任务，写 `owner_interrupted` 和新的代际，清掉旧退避。`verify_previous_owner` 在 Windows 对前次 Node 和 Redis 的创建身份进行保守复核，存活或不可判定就拒绝；Unix 不自动认领旧会话。这些都是安全降级，不是 PID 扫描式外部接管。`desired_state`、`observed_state`、session、进程身份与代际由管理 SQLite 记录，而 live handle 只在 owner 内存。

```mermaid
sequenceDiagram
  participant Y as 当前受管 Node
  participant S as 本会话收据
  participant E as owner 生命周期监视器
  participant D as SQLite / 任务系统
  Y->>S: 经框架适配记录 restart intent
  Y-->>E: 实际结束, 独立记录退出码
  E->>E: 清理旧 Job/PTY, 私有 Redis 保存, 排空日志
  E->>S: 验当前会话、有效期和 HMAC
  E->>D: 提交退出原因和退避时间
  D-->>E: 时间到且仍希望运行、没有互斥任务
  E->>D: 创建 frameworkRestart, 校验 generation, 新版租约
  E->>Y: 新 Node 会话, 不复用旧 PID 或终端
```

监视轮询约 150 ms。`finish_session → restart_delay` 默认异常自动恢复关闭；若开启，以默认 60 秒窗口、最多 3 次、2 秒指数等待、30 秒上限控制。可信框架 restart 即使异常恢复开关关闭也可按同预算触发，shutdown 意图则不自动重启。清理失败、手动停止、owner 正在停止都禁止这种重拉。`instance.frameworkRestart` 与 `instance.autoStart` 是不同任务，用户/计划重启另有独立分类；`resource_history.rs::run_json` 以事件及真实退出码区分，不用「启动次数－停止次数」猜测崩溃。长期稀疏失败仍可能在各窗口内反复重试，预算并非永久熔断。

## GUI 退出与终端恢复

```mermaid
flowchart LR
  A[GUI 关闭或单独退出] -. 不发送停机 .-> O[同一个 owner]
  O --> J[Node Job 或 Unix 进程组]
  O --> R[独立私有 Redis]
  O --> S[(SQLite 会话、日志和事件)]
  J --> S
  B[GUI 重新打开] --> O
  B -->|按日志游标续读| S
```

`core/instance_logs.rs::{consume_logs,store_logs,read_instance_logs}` 以有界 UTF-8 decoder 消费 stdout/stderr 合并终端流（保留 ANSI，处理跨块字符和已知凭据的跨块出现）；以 `instance_logs` 持久化 seq/session，默认 8 MiB / 10,000 行阈值，淘汰记 gap，异常尾部丢失单独记录。`InstanceTerminalView.vue::startLogLoop` + xterm.js Fit/Search 按游标取日志，切换 session/断连可续读；输入走绑定 instance/session、幂等收据和有限队列，按确认后的字节收据显示，不重放结果不确定的输入。Resize 改 PTY 而不是向进程执行文本命令。Web 事件 WebSocket 是事件/唤醒通道，本机输入走受鉴权请求，不是裸远程 shell；见 [11](11-前后端通信与安全.md)。

## 证据与维护风险

- 历史实跑：`tests/phase03/e2e.py`、`crates/supervisor/tests/native.rs`、`apps/desktop/tests/phase03-results.md` 索引里的 Windows 双实例、中文 ConPTY、GUI 退/重连及 Redis RDB；多条用的是自定义 fixture 或原生子入口，不证明框架自身启动。
- 独立上游试验：`docs/evidence/phase-03/framework-validation.md` 的 TRSS `app.js start` external、回环、上游重启意图，及 Miao `skip_login`/必需插件，与当时未完成的 PM2/npm 接力探针分别计证。据此可解释为何选 external 和替换 Miao 控制逻辑，不能充当新版生产启动测试。
- 当前测试定义：`tests/phase10/framework_defaults.py::{create,start,exercise_trss}` 用本机 owner、受审缓存及 `--frameworks` 选择单/双框架固定安装，检查初始化/登录提示、归属正确的 Node/Redis、TRSS 受控重启、无凭据写回、正常停机及 RDB；不包含真实账号或 Miao 上游重启指令与 Unix。新增会话收据单测与该 E2E 是不同层。
- 最新开发方留存（2026-12-08 21:10）：`continued-trss-defaults.log` 的单框架路径依次出现初始化、Bridge 就绪（24 个插件、0 个账号）、external 重启后新会话、正常停机 RDB 和私有测试树清理。该日志没有记录总进程退出码，且不是本审计重跑；只能支持 TRSS 单框架的这一子集，不证明双框架并存、Miao、GUI 或干净机。
- 最新 Miao 留存：`continued-miao-defaults.log` 的安装/启动链因文件共享冲突与清理重试未完成，`continued-miao-defaults-retry.log` 以 `TOOL_TIMEOUT` 结束。应把 Miao 默认启动判为未取得本轮通过证据，而不是判为已实现、已验收或所有环境必然失败。
- 高优先级复验：用一致的快照构建正式 UI 与 owner，分别做两框架安装→默认启动→退出/重启→第二次启动、项目散列与监听端口对照、无脱管子进程、owner 崩溃后安全回收。内存钩子依赖上游源码形态；每次换 pin 要重审行为和测试，不能只重算摘要。会话 home/temp/browser 文件的长期保留和清理见 [13](13-数据存储与目录结构.md)。

---

# 06 · 插件市场与插件管理

**给项目所有者。** 目前的「市场」是月见工程内维护的 **4 项受审初始目录**，只有 2 项开放市场源码检出。它不是完整社区市场，不会自动从锅巴、Yunzai 社区或 GitHub 搜索插件。插件安装是真实 Git源码准备，但不自动安装插件依赖、不执行插件脚本，也不证明机器人已加载它。

## 列表究竟从哪里来

`PluginMarketView.vue::loadCatalog → workspace.ts::loadPluginCatalog → TsukimiClient.pluginCatalog → GET /api/v1/plugins/catalog → core/project_operations.rs:69::read_plugin_catalog → framework/plugins.rs:179::catalog`。`catalog` 用 `include_str!` 嵌入 `manifests/plugins/catalog.json`，响应明确 `source:bundled_reviewed,customSourcesSupported:false,thirdPartyIndexesSupported:false`。刷新按钮重新读取同一份内置内容，不拉上游新版本。

| 数据源问题 | 实际结论 |
| --- | --- |
| Guoba 插件索引？ | 不使用。Guoba-Plugin 是目录中的一个插件，不是列表提供者。 |
| Yunzai 社区插件索引 / 网站 API？ | 不使用，没有社区索引适配器。 |
| GitHub API 搜索 / stars / release查询？ | 生产市场不使用；源仓库用 HTTPS Git固定提交。独立审查脚本的 GitHub查询不属于市场 API。 |
| 月见自己的目录？ | 是本地 JSON、编译期嵌入；维护责任属于月见项目维护者，版本/许可/框架标签也由其审核。上游仓库作者负责插件本身，不自动负责该目录元数据。 |
| 远程刷新 / 自动同步？ | 没有。新版本需修改受审目录并重新构建，不能从刷新按钮取得。 |
| 搜索、分类、兼容性？ | Vue `PluginMarketView.vue::filtered` 按本地 name/id/category子串、框架标签过滤。category与frameworks来自 JSON人工标签，不是 npm或上游兼容性自动推断。 |
| 自定义插件源 / 任意 Git URL？ | 不支持。`PluginRequest` 只接受 catalog pluginId、支持动作、准确 commit或snapshotId，没有任意 repo 字段。 |
| 数量限制？ | 实际 4 项；不是 4 个测试假对象，但也是初始受审范围，不代表社区覆盖。单树另有 4096条、128 MiB、单文件与响应上限。 |

## 全部目录及原始来源

| ID / 分类 | 源地址 / 框架标签 | 目录、版本和检出状态 |
| --- | --- | --- |
| `guoba-plugin` / configuration | `https://github.com/guoba-yunzai/guoba-plugin.git`；miao | `plugins/Guoba-Plugin`；1.4.2，`eab9cb27c0a4af105307568a84fee33ba6413b95`；可检出。GPL-3.0-or-later，redistribution=false。 |
| `planet-plugin` / game-reference | `https://github.com/wq154/planet-plugin.git`；miao / trss | `plugins/planet-plugin`；两个1.0.0提交：`1889eaf3c96cb886fb91c064a2d663e6ac528135`、`cbc89caf859843489a5fe988c1fdec60cd809890`；可检出，用于受审更新/回滚。MIT，redistribution=false。 |
| `miao-plugin` / framework-companion | `https://github.com/yoimiya-kokomi/miao-plugin.git`；miao / trss | 2.3.3，`7eb13927ec6cc9b3d55516a61adfcd5de353656f`；市场不可检出：完整素材树超受审市场限额，Miao另走框架必需伴随插件路径。不是完全不支持Miao伴随插件。 |
| `trss-qqbot` / adapter | `https://github.com/TimeRainStarSky/Yunzai-QQBot-Plugin.git`；trss | `plugins/Yunzai-QQBot-Plugin`，`8aafca2d1db32d97271503b0c1d3265d99312f2e`，version=null；未确认根许可或 package许可，checkoutAvailable=false。 |

目录审核日期均为2026-12-08，记录commit/tree/licenseBlob、package版本、dependencies及script名称。planet的 `sync/sync:dry/sync:force` 被放入名为 `lifecycleScripts` 的字段，源码实际比较全部 package scripts键；字段名称不表示月见会执行这些同步命令。Guoba含 express/jsonwebtoken/multer等依赖，**源码 checkout本身不安装它们**。完整清单见 `manifests/plugins/catalog.json`，许可边界见 [15](15-第三方依赖与外部资源来源.md)。

## 用户点击安装之后

市场 `goInstall` 只是带 `catalogPlugin` 查询跳到 `/instances/<id>/plugins`。该页 `InstancePluginsView.vue::{runScan,planChange,confirmApplyPlan}` 调 SDK 的 `scanPlugins / planPluginChange / applyPluginChange`（`packages/sdk/src/generated.ts:252`）；后端对应 `POST /instances/<id>/plugins/{scan,plan,apply}`。

```mermaid
sequenceDiagram
  actor U as 用户
  participant M as 市场 / 实例插件页
  participant E as Engine
  participant P as Plugins provider
  participant G as 托管 Git
  U->>M: 选内置插件及实例
  M->>E: plugin plan(pluginId, action, exactCommit)
  E->>E: local鉴权、停止状态、runtime租约
  E->>P: 核对固定框架loader、目标冲突、原目录指纹
  E-->>M: planId + 审核，30分钟期限
  U->>M: 确认 apply
  M->>E: apply(planId, confirmed)
  E->>P: 复核计划及当前目录
  P->>G: init / fetch 固定commit / tree、license、ls-tree复核
  P->>P: 独立staged检出；package与index.js校验
  opt 更新或回滚
    P->>P: 原目录移到retained
  end
  P->>P: 原子移动到启用或停用位置，记录receipt
  E->>E: 持久结果与事件
  E-->>M: source checkout成功；scriptsExecuted=false
  Note over M,P: 不自动安装依赖、不热加载、不证明运行健康
```

执行定位：`core/project_operations.rs::{queue_project_operation,execute_project_operation,publish_project_plan,checkpoint_project_change}`、`framework/plugins.rs:317::plan`、`:383::apply`、`:546::prepare_source`。修改操作仅Windows实现开放，并要求本机local与实例停止/无未结租约/无其他资源任务；Linux/macOS扫描可表达，正式变更被 `PROJECT_PLATFORM_UNVERIFIED` 阻止。Windows ARM64缺匹配runtime，不能按Windows条件语句推成已验ARM。

### 每一步的实际边界

| 环节 | 实际执行 / 限制 |
| --- | --- |
| 仓库、分支、版本 | catalog限定repo和准确commit，不执行 `git pull` 或追branch最新版；只接受列出的版本。两阶段plan重新检查runtime绑定、源pin和目录身份。 |
| 命名冲突 | 名称固定为 `entry.directory`；活动和disabled同时存在、普通目录未经月见所有权登记或目标被占用就拒绝，不覆盖用户插件。 |
| Git检出 | 用与框架相同受限 `GitExecutable` init/fetch/detach；核对tree、LICENSE blob、`ls-tree -r -l -z`，拒链接/submodule/特殊路径、大小写碰撞和越界树。最低空间384 MiB。 |
| package / 依赖 | 核对package.version、dependencies、scripts键与目录一致；确认有index.js。**不执行任何依赖安装或插件入口**。用户另走受限 dependency plan/apply，存在锁要求，见 [07](07-依赖与配置管理.md)。 |
| 数据与配置 | 新源码在独立staged，旧checkout整体保留；未对任意插件data位置做全局迁移，不删除项目外部data、SQLite/Redis或其他配置。 |
| Guoba识别 | discover只识别并哈希普通 `guoba.support.js`；没有默默import。执行回调需单独摘要grant和连接中的Bridge。 |
| 启用/停用 | 在 `plugins/<directory>` 与 `.<工程前缀>plugins/disabled/<id>` 间移动；停用位置不在标准loader扫描树。仅停止状态修改，无在线热卸载。 |
| 运行时成功 | `execute_project_operation(pluginScan)` 只在Bridge fresh时把匹配的loader观察附到 `runtimeState`；没有fresh则未知。loader发现磁盘、读取index.js、Bot实际业务可用是三种不同证据。Bridge现有观察通常 loaded/unknown，并无覆盖所有异常的failed判定。 |
| 更新 | 只能切换到另一受审commit；同commit拒绝。当前Guoba没有下一受审版本，planet才有两版本。dirty状态拒绝更新/回滚，不 stash/reset用户修改。 |
| 回滚 | 选择保留snapshot；原当前目录再进入retained，恢复旧目录。不是自动修复不兼容依赖、外部DB或任意插件副作用。 |
| 卸载 | 从loader路径移到 `operations/<operationId>/retained`，结果 `dataRetained:true`；不永久删除。允许保留dirty数据，但提示审核后再运行。 |
| 取消/失败 | fetch前后协作取消；partial staged保留在loader之外，不能直接覆盖重试。目录提交开始后用新的非取消token完成补偿，防止中途丢原目录；移动失败尝试恢复原位置，失败则明确checkpoint留存。 |
| 幂等 | operation目录plan.json和receipt.json匹配才重用；数据库checkpoint与任务结果另外写入。文件提交与DB不是天然同事务，需依靠receipt和恢复路径核对。 |

```text
<实例项目>/
├─ plugins/<catalog.directory>/          启用源码（框架以后运行它）
└─ .<工程前缀>plugins/
   ├─ marker                           store格式/所有权
   ├─ disabled/<pluginId>/              停用源码，原数据仍在
   └─ operations/<operationId>/
      ├─ plan.json / prepared.json / receipt.json
      ├─ staged/                       下载中或已审新源码
      └─ retained/                     旧版 / 卸载目录及其本地数据
```

源码常量实际路径由 `plugins.rs:21::STORE`、`SOURCE_RECORD`、`active_path / disabled_path / retained_path` 定义。显示目录树用概念前缀避免把脱敏工程标识误写成另一个产品名。

## 安全、网络与长期维护

审查是来源固定和文件边界审查，不是给第三方插件颁发安全证书。插件未来被Yunzai加载后仍拥有当前用户权限，可读写用户文件、联网和启动进程；没有插件级沙盒。目录所有 `redistributionAllowed:false`，从上游按需获取不等于可以把包/素材放入月见发行包或自行镜像。源码固定会降低漂移，却让维护者承担追漏洞、上游变更、许可和新提交审核成本。

Git下载这条路径禁代理/全局配置、固定HTTPS、不跟redirect。Settings的GitHub mirror或管理器代理对它不生效；不能承诺「开镜像后市场下载也走镜像」。当前没有远程索引供应链，但仍有Git资产、插件脚本、传递依赖及加载时副作用的风险。

## 测试覆盖与不能外推的结论

`crates/framework/tests/plugins_native.rs:204::real_catalog_plugin_lifecycle_and_loader_exclusion` 为显式ignored原生综合测试；历史 `docs/evidence/phase-05/plugins-native-fourth.log` 验planet两提交的安装/升级/回滚/停启/保留卸载、dirty冲突与两实际loader发现。其断言区分**loader列举**与**执行真实插件业务入口**；不能描述为完整机器人插件功能验证。`tests/phase05/project-results.mjs` 校验生产响应Schema，`apps/frontend/tests/{stores,components}.test.ts` 和历史浏览器联调验证四项市场与降级页面，不保证Guoba服务能运行。

当前Guoba市场兼容标签仅miao，即使其support module在TRSS独立宿主测过，也不等于TRSS完整插件被目录批准安装。miao-plugin伴随源码可由Miao框架安装路径取得，不表示它的完整素材树通过市场审核；trss-qqbot仍不开放。市场扩充、第三方源、用户Git URL、版本发现、自动依赖/健康/热加载都需进一步实现和逐项授权审查。

---

# 07 · 依赖与配置管理

**给项目所有者。** 月见不会把任意 `npm install` 当管理 API。当前通用依赖功能是严格受限的 pnpm **首次冻结安装**，已有 node_modules 不自动覆盖/修复/升级。配置有两条不同路线：停机后编辑原文本，或运行时通过经授权的 Guoba支持模块调用真实回调。前者有字节级CAS、备份和补偿；后者没有对任意插件副作用的通用回滚。

## npm / pnpm：两条安装实现必须区分

| 路径 | 实际范围 | 不应据此宣称的功能 |
| --- | --- | --- |
| 新框架冻结准备 | `framework/install.rs::{execute_pinned_dependencies,execute_frozen_dependencies}`，固定两框架commit及自有审核锁、Windows x64、直接官方npm registry、禁脚本。 | 完整框架可运行、所有原生模块已装、自动修复现有项目、用户自定义版本。 |
| 实例依赖页 | `InstanceDependenciesView.vue::{runPlan,confirmApply}` → SDK `planDependencies / applyDependencies` → `POST /instances/<id>/dependencies/{plan,apply}` → `core/project_operations.rs → framework/dependencies.rs::{inspect,apply_frozen}`。 | 任意npm/Yarn/Bun、普通 pnpm所有配置、增删包/更新版本、执行构建脚本。 |

通用依赖使用 `DependencyMode::{Offline,OfficialRegistry}`，界面默认 offline。`DependencyScope::{Root,Workspace,Plugin}` 决定操作根：独立插件只能是 `plugins/<普通单层目录>`，如果它已是workspace member就用workspace计划；拒嵌套workspace。Node必须是确切的24.x版本，pnpm固定10.32.1，根packageManager必须精确 `pnpm@10.32.1`。系统/custom可登记不等于此路径能使用它，project_operation仍解引用托管binding。

### 真正的锁文件和Workspace支持

`dependencies.rs:290::collect` 读取package.json、pnpm-workspace.yaml及pnpm-lock.yaml，SHA-256 revision包含目录身份、选定工具及源文件摘要；`validate_lock` 只接受明确子集的v9.0锁与可验证registry SHA-512，所有importer和package依赖图必须匹配。Workspace只允许literal路径或单层 `directory/*`，最多32个member，路径/大小写无冲突；输出要求一个hoisted树，禁止本地package链接和member各自node_modules。

拒绝 `.npmrc`、`.pnpmfile.*` 等配置/钩子，package的pnpm/overrides/resolutions/workspaces/peer配置和binary等复杂元数据需要另行支持；无法支持的lock不是「忽略后尽量装」，而是明确错误。运行环境的semver解析器支持有限npm range子集，拒 `latest`、tag、非精确packageManager、无法解释的range。它不是通用npm生态解析器。

```mermaid
flowchart TD
  Page[依赖页：根 / Workspace / 独立插件] --> Plan[本机local计划；停止且资源空闲]
  Plan --> Collect[检查package/lock/工具；生成revision]
  Collect --> Confirm[用户审阅planId并确认]
  Confirm --> Recheck[重新收集；拒变化或已有node_modules]
  Recheck --> Cache{可信私有归档缓存命中?}
  Cache -->|offline且缺失| Fail[明确失败，不联网回退]
  Cache -->|officialRegistry| Fetch[直接registry.npmjs.org HTTPS]
  Cache -->|命中| Verify[SHA512、安全tar、package元数据检查]
  Fetch --> Verify
  Verify --> Stage[独立staged manifest/锁、local tarball引用]
  Stage --> Pnpm[pnpm frozen offline hoisted copy；禁脚本]
  Pnpm --> Hash[输出树身份、摘要、receipt；复验源revision]
  Hash --> Publish[同卷原子移动到目标空缺node_modules]
  Publish --> Result[scriptsExecuted=false；不证明运行健康]
```

### 实际命令、缓存、失败

`dependencies.rs:1434::run_frozen` 执行：

```text
<选定node> <选定pnpm.cjs> install --frozen-lockfile --offline
  --ignore-scripts --ignore-pnpmfile --node-linker=hoisted
  --package-import-method=copy --link-workspace-packages=false
  --verify-store-integrity=true --engine-strict=true
  --reporter=append-only --store-dir <本次私有store>
```

非workspace再加 `--ignore-workspace`。虽然mode可选官方registry，**pnpm本身仍offline**：Rust `prepare_archives` 先固定官方HTTPS下载、检查SRI/安全tar，再让stage只引用本地tarball。reqwest `no_proxy / https_only / redirect none`，8秒connect、30秒单请求、180秒归档准备总限，pnpm120秒。无用户凭据、镜像或系统代理继承。

`apply_frozen` 以进程内APPLY_LOCK、实例任务锁、runtime lease互斥；要求独立 manager state和目标**同卷**，缓存位于 `<数据根>/cache/project-dependencies/`，临时stage在该目录，receipt记录 `revision/modulesIdentity/treeSha256`。下载单包上限8MiB、单包展开32MiB、总安装192MiB、缓存256MiB、最多256包、最多50000输出项。package内 `.node`/binding.gyp、bin/binary/bundledDependencies等触发 `DEPENDENCY_NATIVE_UNVERIFIED` 或 unsupported，不静默编译。tar安全审查禁止链接/设备/穿越和异常元数据。最终只允许目标没有node_modules时移动，存在可信同revision receipt且树未变可复用，不修复脏树。

**缺失依赖检测**是收集锁/缓存/目录后产生可复现错误，不是运行日志智能安装。没有通用 `pnpm add/update/remove`、依赖版本更新、锁漂移修复、native环境补齐或用户执行安装脚本的能力。不会把已有Framework完整锁中复杂pnpm扩展当成通用依赖页已支持；新框架的专门固定锁准备与此受限子集是不同实现。源指纹变化、已有树、cache缺/坏、网络、engine、限额、取消、同卷要求各有错误，不返回原始带密钥命令日志。

历史验证：`crates/framework/src/dependencies/tests.rs`、`tests/phase05/dependencies.mjs` 和 `docs/evidence/phase-05/dependency-native-final.log` 使用真实Node/pnpm与 `is-number@7.0.0` 验根/workspace/独立插件、锁不变、禁脚本、取消/复用/坏缓存。它是小包首次安装证据，不是全部Yunzai依赖或大型workspace兼容证据。

## Guoba兼容层到底做了什么

实现位于 `packages/manager-bridge/src/guoba.ts`，不是移植整个锅巴Web。`framework/plugins.rs::guoba_support` 只发现普通 `guoba.support.js` 并记录SHA-256；`core/bridge_guoba.rs:83::configure_guoba_grant` 要求实例停止、真实文件摘要、明确enabled/confirmed，敏感写另需allowSecrets和confirmedSensitive，每实例最多16项。Grant存在SQLite，下一运行session经Bridge启动参数注入。

运行中 `InstanceConfigView.vue` 的Guoba页调用 SDK `guobaForm/readGuobaConfig/resolveGuobaField/validateGuobaConfig/saveGuobaConfig`，服务路由 `/instances/<id>/config/guoba/{schema,read,resolve,validate,save}`，经 `core/bridge_guoba.rs::{request_guoba,queue_guoba_save,save_guoba}` → `Bridge::guoba` → Node `GuobaRuntime::run`。Bridge必须fresh且有 `guoba.config`；grant授权不能代替连接和正确session。

```mermaid
sequenceDiagram
  actor U as 用户
  participant V as 动态表单
  participant E as Rust owner
  participant B as Bridge/GuobaRuntime
  participant P as 插件guoba.support.js
  U->>E: 停机时确认精确SHA grant，敏感权限另批
  Note over E,B: 启动新session；Bridge握手协商guoba.config
  V->>E: schema / read(pluginId)
  E->>B: 固定Guoba方法、session、sourceSHA
  B->>B: 路径/身份/摘要核查，受审字节import
  B->>P: supportGuoba()；configInfo.schemas
  B->>P: getConfigData.call(configInfo)
  B-->>V: 中立JSON字段、脱敏值、HMAC revision
  V->>E: resolve / validate（无JS源码）
  B->>P: 有界动态回调及限定context
  U->>V: 确认保存变更
  V->>E: save(changes,revision,confirmed)
  B->>P: 再次读CAS；setConfigData(changes,{Result})
  alt 确切成功receipt
    E-->>V: saved，restart=unknown
  else 写入后超时 / 断线 / receipt未确认
    E-->>V: GUOBA_SAVE_UNCERTAIN；不自动重放
  end
```

### 真实回调与上下文

- `guobaVerified` 复验框架cwd、plugins目录、普通单链接文件、canonical路径、文件identity和mtime/ctime/摘要；`guobaImport` 通过Node `registerHooks`载入已读字节，核查命名导出 `supportGuoba`。只支持该文件名/接口，不支持随意RPC或eval。
- `guobaForm` 执行 `await supportGuoba()`，取pluginInfo/configInfo，schemas可以是数组或受限异步函数；调用 `getConfigData` 的this为configInfo，`setConfigData`的this也相同，只传changes和冻结的 `{Result}`。实际锅巴Result兼容类只实现code/isOk/ok/error这部分约定。
- 动态options/visible/required/validator在Node执行。context是冻结JSON的 `{field,values,model,formModel,Result}`；rule validator取得受限field/input/context。不是完整浏览器表单、Vue实例、任意API对象或锅巴服务依赖注入。
- Schema传给前端时是封闭JSON，不序列化函数；前端 `components/config/GuobaDynamicForm.vue` 用原生控件和固定组件渲染，动态项再请求后端resolve，未知能力只读/说明。字段最多128、源码256KiB、响应58KiB、操作软时限3.5秒；busy防并发，字段/深度/JSON字节均有限。
- 读接口只返回声明字段，敏感字段和嵌套敏感树mask；HMAC revision覆盖source SHA、epoch、form和原值，以便不返回秘密仍能CAS。保存前再次读取比较，敏感变更另验grant，不把掩码字符串当新密码。

### 支持组件与真实兼容范围

| 上游控件 | 中立表单实现 |
| --- | --- |
| Input / InputTextArea / Textarea | 单行/多行文本 |
| InputNumber / InputPassword | 数字/密码控件，敏感值独立处理 |
| Switch / Checkbox | Boolean开关 |
| Select、multiple / CheckboxGroup | 单选、多选；受限静态或动态选项 |
| RadioGroup / RadioButtonGroup | 单选组 |
| Array / Object | JSON文本草稿及类型验证，不是任意嵌套自定义组件系统 |
| ColorPicker / Slider / DatePicker | 颜色、范围、限定日期格式 |
| Divider / SOFT_GROUP_BEGIN | 分组/说明 |

不支持任意custom component、render/slot、客户端onChange/API选择器、函数componentProps、动态client rules、未知rule/依赖、带敏感选项的选择器及其他日期valueFormat。遇到这些字段会设置unsupportedReason/readOnly，而非假装所有锅巴Schema兼容。异步超时不是JS安全中断：同步死循环会阻塞Node，setter也可能在超时后继续写入。

**是否需要安装锅巴？** 不要求真实Guoba-Plugin作为兼容引擎已安装，只要被授权插件自身存在真实support模块及依赖、框架host可用就能调用；若某插件支持文件import了锅巴或其他服务，这些真实依赖仍须存在，月见不模拟它们。Guoba原版本身也是测试对象，但不是必需的统一后台服务。

`manifests/plugins/guoba-compat.json` 的实际上游只有三种：

| 测试源 | 固定版本/提交 | 覆盖与未覆盖 |
| --- | --- | --- |
| guoba-yunzai/guoba-plugin | 1.4.2，`eab9cb27c0a4af105307568a84fee33ba6413b95` | 11字段/分组，真实get/set和YAML读回；生产owner模块宿主也测过。 |
| TimeRainStarSky/Yunzai-Guoba-Plugin | 1.3.1，`22f78a71b1d7ed2542be76aa464d3b42fc0f8bed` | 6字段/分组，真实get/set；不等于市场中有该fork或其完整Web服务。 |
| yoimiya-kokomi/miao-plugin | 2.3.3 pin，`7eb13927ec6cc9b3d55516a61adfcd5de353656f` | 35字段/分组，真实Schema和rankNumber写回；不等于所有miao插件已兼容。 |

`tests/phase05/guoba-upstream.mjs`、`guoba-bridge.test.mjs`、`guoba_owner.py`、`core/tests/bridge_transport.rs` 提供定义；`docs/evidence/phase-05/guoba-upstream-final.log`、`guoba-native-final.log` 与Phase10的 `guoba-owner.log` 是历史实跑入口。动态fixture证明协议/错误/上下文，不代表社区实际兼容率。

## Yunzai本体配置：有限只读profile

`core/config_files.rs:332::config_profile → profile` 核对固定 `lib/config/config.js` SHA，静态解析default_config和user config，不执行JS配置。COMMON_FIELDS只有8项：log_level、puppeteer_timeout、puppeteer_ws、masterQQ、disablePrivate、default.singleCD、Redis端口和凭据；Miao加qq platform/pwd（共10项），TRSS加plugin_load_timeout（共9项）。敏感值不返回。分别尊重Miao用户专属字段和TRSS嵌套default覆盖，缺失/不合法保留unknown/missing。

profile返回 `editMode:text`，不是完整Yunzai可视化配置编辑器，也没有把这些UI字段直接写回任意YAML的setter；保存走下述原文本路径。activation明确需要restart的字段标记restart_required，其余是unknown，不承诺热生效。新托管bootstrap如覆盖运行时配置，磁盘profile与运行时有效值还必须区别，见 [05](05-Yunzai托管与生命周期.md)。

## 离线YAML / JSON / TOML文本编辑

入口 `InstanceConfigView.vue::{readOfflineFile,previewOfflineEdit,confirmOfflineWrite,confirmOfflineRestore}`；SDK `readConfigDocument/previewConfigDocument/writeConfigDocument/restoreConfigDocument`；路由 `/instances/<id>/config/files/{read,preview,history,write,restore}`。即使read也需 `confirmedSensitive:true` 和local权限，因为整个文档可能含密钥。

`core/config_files.rs::{config_path,read_config_file,queue_config_change,execute_config_change}` 只接受**已有** `config/config/**` 或 `plugins/<id>/config/**` 下 yaml/yml/json/toml，拒隐藏/保留目录及JS；default_config不允许写。文档最大**8192字节**（`runtime/config_archive.rs::MAX_CONFIG_BYTES`），只UTF-8和可选BOM。YAML只单文档、深度32/事件4096，拒tags/anchors/alias等危险或复杂结构。JSON/TOML使用静态parser，没有eval或自动加载配置模块。

保存不是parse→重新序列化，而是验证用户给出的文本再写同一字节，因此未主动改变的注释、格式、未知字段、BOM/CRLF可保留；用户自己删掉的注释不会自动恢复。BOM/换行变化需allowFormatChange。超过8KiB、非UTF-8、JavaScript配置和复杂YAML不是已支持。

```mermaid
flowchart LR
  Read[授权读原字节和SHA256] --> Edit[用户文本编辑与diff预览]
  Edit --> CAS[expectedSHA与当前一致；语法/格式校验]
  CAS --> Backup[私有backup存旧字节；先登记applied=false]
  Backup --> Atomic[原生目录/句柄守卫；CAS原子替换]
  Atomic --> Audit[DB结果、审计、applied=true]
  Audit --> Commit[提交补偿守卫]
  Audit -.事务失败.-> Compensation[仅当前仍是本次新SHA时尝试恢复旧字节]
```

`ProjectRoot::atomic_write` 配合 `instances.rs::FileCompensation`，保护文件身份、摘要和原子rename，审计失败可补偿且不会覆盖再次被用户修改的文件。备份在 `<数据根>/backups/config-files/<instanceId>/<backupId>.txt`，SQLite只记索引/摘要，不把候选正文或Guoba敏感changes持久放任务spec；候选在内存config_queue，owner中断后要求重新审阅，不能自动重放。

每实例历史上限128，满时拒新保存，**不会自动删旧备份**；目前没有保留策略/清理闭环。停止/无lease/无冲突任务是文本写前提；读取profile不一定要求停机。保存后不自动重启，不提供所有字段热生效保证。Guoba保存由插件决定文件/其他副作用，revision降低并发覆盖，却不是上述字节备份原子写：结果 `restart:unknown`；`GUOBA_SAVE_UNCERTAIN` 时必须重新读值和检查文件，SDK/UI不自动retry。

## 风险与证据

`core/tests/instance_contract.rs:78::offline_config_exact_bytes_backups_rollback_and_conflict` 和`:302::offline_config_json_toml_encoding_and_read_only_defaults` 覆盖真实临时文件、CAS、BOM/CRLF、非法格式和补偿；`tests/phase05/guoba-bridge.test.mjs` 覆盖软超时、不确定写、授权/掩码；旧上游冷配置目录触发Node原生退出的记录保留在 `docs/evidence/phase-05/guoba-native-config-bootstrap-probes.log`，测试预建私有config目录成功不能当全新上游冷启动通过。

主要债务：依赖页严格子集与框架专门安装重复；8KiB/128备份上限阻碍大型配置和长期运维；Guoba grant只固定support入口，不自动审查所有import依赖；第三方回调拥有当前用户权限和非事务副作用；完整本体可视化、依赖升级/修复及普遍Guoba兼容尚需开发。本次不更改任何这些实现。

---

# 08 · Bridge、机器人账号与适配器

**给项目所有者。** Bridge是加载到Yunzai的Node进程内的可选观察模块，不是机器人账号协议客户端，也不是第二个后台服务。它能取得框架ready、插件loader、Redis连接和Node内存等运行时数据；账号功能目前只做到有限**观察**，没有月见内的登录、二维码、验证码、下线或重连操作。基础进程管理不依赖Bridge。

## 源码、构建、安装方式

`packages/manager-bridge/src/{index,guoba}.ts` → TypeScript dist → `packages/manager-bridge/build.mjs` 将Guoba helper内联到 `artifact/index.js`，只保留Node内置模块依赖；`--check`逐字节核对artifact与当前TS构建。`core/bridge_manager.rs` 用 `include_bytes!`嵌入artifact和 `framework-pins.json`，部署版本为0.1.0，bundle摘要来自实际字节计算，不依赖远端更新地址。

**正式安装默认是preload，不复制一个插件目录。** `configure_bridge(action=install)` 将source/pins记SQLite `bridge_artifacts`，`runtime/bridge_artifact.rs::BridgeArtifact::prepare` 在 `<数据根>/bridge/artifacts/<sha256>.mjs` 保存并重新核对字节，保持文件/目录句柄。启动时 `core/bridge_manager.rs:87::prepare_bridge` 在Node参数最前面插 `--import <固定data-URL包装>`，由包装捕获可选import失败，避免Bridge故障自动阻止已经独立授权的基础启动。

另一种**测试过的上游loader方式**是在 `plugins/<工程前缀>manager-bridge/index.js`放artifact，由两实际loader加载默认class。该方式由 `core/tests/bridge_upstream.rs` 独立测试；不能把它当正式安装器当前的落盘目录。`inspect_project`另查历史路径 `plugins/<工程前缀>bridge/index.js`，其 `file_present_unverified`不能检测正式preload安装状态，也不证明已连接；正式状态应看 `GET /instances/<id>/bridge`。这是文件探测命名与部署路径不一致的限制。

安装/enable/rollback/monitoring必须停机、无未结runtime lease，匹配revision并确认；disable/revoke可及时禁用会话，uninstall仅清该实例关联和启用位，保留共享artifact和历史，不全局删其他实例的文件。当前只有一个内置版本，previousSha字段/rollback机制存在，不等于已有在线Bridge更新源。

### 参数、身份与初始化

`prepare_bridge` 只接受Node24.14.1，核对固定framework commit及app.js/bot.js/loader.js、Miao config实现的文件摘要（`verify_bridge_project`、`packages/manager-bridge/framework-pins.json`）。用户修改这些关键文件会降级，而不是忽略pin。给每次owner启动的实例session分配随机token、instanceId、sessionId和连接generation，环境只注入该进程：

| 参数 | 用途 |
| --- | --- |
| `TSUKIMI_BRIDGE_URL` | `ws://127.0.0.1:<随机端口>/bridge`，不是公网或Server的通用WS地址。 |
| `TSUKIMI_BRIDGE_TOKEN` | session随机共享秘密，32字节，以hex传入；报告不包含实际值。 |
| `TSUKIMI_BRIDGE_INSTANCE_ID / SESSION_ID` | 绑定管理实例与此次进程会话，不能靠PID猜身份。 |
| `TSUKIMI_BRIDGE_FRAMEWORK / FRAMEWORK_ROOT` | trss/miao与已核对绝对项目路径。 |
| `TSUKIMI_BRIDGE_ADVANCED_MONITORING` | 启用Node CPU/heap/event-loop采样；偏好改动按新启动生效。 |
| `TSUKIMI_BRIDGE_GUOBA_GRANTS` | 精确support文件摘要和敏感写授权，不是任意RPC配置。 |

Node `index.ts::options`读取token/grants后立即删除这两个环境键，token Buffer在stop时fill(0)。这只能减少传播，不是OS密钥库或恶意插件隔离；同进程代码仍属于同一信任域。`activate`等global Bot和plugin基类出现，再import真实loader及Miao config；默认class init可提前触发启动，没有要求用户手写Bridge YAML。

## Node与Rust通信契约

`core/bridge.rs:330::Bridge::start` 监听IPv4回环随机端口，只有 `/bridge`升级。`upgrade`要求精确单Host、无query、无Origin/Cookie/Authorization/Forwarded等浏览器或代理头，因此浏览器不是直接Bridge客户端。消息为严格serde JSON文本，最大64KiB，禁止binary/未知字段/未知方法；入站最多30帧/秒，写1秒限时；活动reservation最多24、保留128、内存notice每实例256条。

```mermaid
sequenceDiagram
  participant E as Rust owner / Bridge
  participant N as Node Bridge
  E->>E: reserve(instanceId,sessionId)，随机token和代际
  E->>N: 进程参数和私有环境
  N->>E: 回环WebSocket（无Origin）
  E->>N: challenge（每连接随机）
  N->>E: hello v1、runtimeId、caps、clientNonce、HMAC proof
  E->>E: 精确身份、代际、秘密、caps和单连接核验
  E->>N: welcome v1、capabilities、服务器HMAC proof
  N->>N: timingSafeEqual互认证；开始观察
  E->>N: snapshot.get(requestId)
  N->>E: response(seq,snapshot)
  loop 每2秒Node快照 / 每5秒RustPing
    N->>E: snapshot(seq递增)
    E->>N: WebSocket Ping
  end
  alt seq缺口 / snapshot过期
    E->>E: fresh=false，stale
    E->>N: 请求权威完整快照重新同步
  else 断线
    N->>E: 退避重连并重新握手；同runtimeId保序
  end
```

`authenticate`核验v1 HMAC-SHA256，其签名输入包含challenge、instance/session/runtime、排序caps和client nonce；server proof用独立域前缀，防旧welcome重放，Guoba协商强制nonce。内置Node始终发nonce。允许caps只有 `runtime.snapshot/accounts.observe/runtime.lifecycle/accounts.challenge/guoba.config`；这不是可调用任意Node函数的RPC系统。

Rust要求3秒鉴权、5秒snapshot响应，snapshot10秒变旧、15秒无消息断开；Node连接/握手5秒窗口，重连 `min(30秒,500ms×2^attempt)+0..249ms抖动`。Node每2秒发送snapshot，Rust每5秒Ping；Pong只证明transport活，不把旧snapshot变fresh。seq最多JS安全整数，回退拒绝；同runtime重連延续seq，新runtimeId清旧快照/观察时刻并记runtime_replaced。普通增量缺口请求完整snapshot，不能把漏掉的事件当未发生。

```mermaid
stateDiagram-v2
  [*] --> connecting: reserve
  connecting --> ready: v1双向认证及完整snapshot
  connecting --> incompatible: 已认证但协议版本不符
  ready --> stale: 断线 / 过期 / 序号缺口
  stale --> connecting: 退避重連与新挑战
  connecting --> ready: 权威snapshot
  ready --> revoked: stop / disable / owner关闭
  stale --> revoked: revoke
  revoked --> connecting: 新session独立reserve
```

注意 `BridgeState::Ready` 表示快照可用，snapshot.ready可仍为false或null；不能用transport ready推断机器人在线。

## 数据是如何观察出来的

| 数据 | Node真实观察点 | Rust / UI处理与限制 |
| --- | --- | --- |
| 框架ready | TRSS `Bot.stat.online===2`；Miao `skip_login`之外的isOnline，skip_login=true返回null。 | 无账号TRSS也可能ready，属于框架初始化，不是QQ在线证明。 |
| 插件加载 | loader.priority中的合法key、pluginCountMap；最多128条。 | priority观察为loaded；仅countMap出现为unknown。wire有failed枚举，但当前Node并不完整生成插件失败原因。 |
| Redis连接 | global redis.isReady / isOpen。 | Bridge连接观察不代替Rust受控Redis的认证PING/持久化或上游实际DB健康。 |
| Node内存/CPU | `process.memoryUsage()`、`process.cpuUsage()`、`process.uptime()`、`monitorEventLoopDelay`。 | advancedMonitoring关闭时metrics=null；heap不是OS RSS，event loop均值20ms分辨率采样，非完整profiler。 |
| 账号 | TRSS Bot.bots按受审adapter/client公开结构；Miao仅skip_login=false真实uin/isOnline。 | 最大64账号，合法ID/昵称/HTTPS头像过滤，不读凭据、不拼假QQ头像或在线时长。 |
| 正常重启/停机意图 | 仅TRSS协商runtime.lifecycle后订阅Bot的exit事件，将restart/exit映射固定event。 | `lifecycle.rs::finish_session`仅采纳同session/runtime、近期10秒内意图；不是无条件按exit0重启。新启动bootstrap的另一意图通道见 [05](05-Yunzai托管与生命周期.md)。 |

`bridge_manager.rs::poll_bridge`周期把notice及账号变化保存 `bridge_history`，每实例最多1000条，再更新对应最新process session的bridge_connectivity；同session不匹配不能污染新会话。完整Node快照主要在内存，资源采样另进 `resource_samples`；不会把所有高频帧无限写库。

## ICQQ、OneBot及其他适配器支持

`manifests/adapters/phase04.json` 是生产读取的受审清单（`read_bridge`），不是插件市场源。当前只有下表四条，来源及commit写在清单中；不包括未来所有QQ/微信/Telegram/Discord适配器。

| Adapter | 来源/安装类型 | 配置 | 账号发现与在线观察 | 登录/扫码/验证/下线/重连 |
| --- | --- | --- | --- | --- |
| TRSS `qq:onebot_v11` | 框架内 `plugins/adapter/OneBotv11.js` | external，真正OneBot端拥有登录配置 | websocket readyState=1且login_info.user_id与key匹配；否则connecting/unknown | 全部unsupported；不管理外部OneBot进程。 |
| TRSS `qq:icqq` | `https://github.com/TimeRainStarSky/Yunzai-ICQQ-Plugin`，`27e1e430beb8157b81db007347ed278e4d63e920`；可选上游插件 | unsupported，签名/凭据配置不暴露 | sdk.isOnline存在时观察；没有client bootstrap | 全部unsupported；无受许可的自动安装。 |
| TRSS `qq:qqbot` | `https://github.com/TimeRainStarSky/Yunzai-QQBot-Plugin`，`8aafca2d1db32d97271503b0c1d3265d99312f2e` | unsupported | 公开id/name与sdk.ws状态可观察；webhook健康不统一 | 全部unsupported；市场因许可门禁不可安装。 |
| Miao `qq:icqq` | 内置lib/bot.js，另依赖真实npm ICQQ | 只读skip_login Schema | skip_login=false才观察真实uin和isOnline；placeholder不是账号 | 全部unsupported；没有读写登录配置API。 |

`InstanceAccountsView.vue` 从 `instanceBridge`快照展示账号、来源/新鲜度、可切换ID掩码；`InstanceAdaptersView.vue`显示adapter清单与unsupported原因，没有假登录/扫码按钮。核心虽有 `grant_login_challenge/ChallengeRecipient` 与QR/slider/device的封闭metadata类型，内置Node**不协商accounts.challenge、不发实际扫码信息**，没有前端登录动作。测试helper或Schema不能算真实账号功能。

**账号在线时长。** Node现有account函数始终 `onlineSince:null`；Rust记录accountsObservedSince是开始观察到该账号的时间，不一定从首次在线开始，不能算真实登录时间。断开时status/history是过期观察值，必须显示fresh=false；历史页记录变化而非完整精准上线/下线账本。没有授权真实账号回归，因此账号实际在线生命周期、验证码/二维码、ICQQ签名服务兼容都未验收。

## 断开、降级、更新和安全边界

Bridge断开不自动停基础Node，也不补造账号/heap值；配置回调不可用时Guoba报offline/uncertain，停机文本编辑仍可用。可选import或pin失败记 `lastErrorCode` 并独立启动基础已授权进程；这与默认框架启动/DB接入门禁不同，不能绕过那些门禁。owner关闭撤销reservation、清token与待请求，旧凭据不能给新session继续用。

取消或网络故障后的Guoba保存结果不确定，不自动重播。Bridge只执行固定snapshot/Guoba方法；第三方支持回调仍能以Node当前用户权限做副作用，**不是沙盒**。内存token清零不证明没有副本/OS进程读权限；当前用户插件可影响同进程Bridge和观测可信度。配置与secret分离保存降低泄露，却不抵抗恶意同用户代码。

## 证据与实际验证范围

`core/tests/bridge_transport.rs` 验真实WebSocket鉴权、协议/序号/撤销/旧welcome/坏帧、stale和授权challenge边界；部分peer是明确fixture。`tests/phase04/bridge-fixture.test.mjs` 验Node协议。`core/tests/bridge_upstream.rs::actual_upstream_bridge` 为显式ignored原生测试：真实两固定框架、私有Redis、preload和loader两方式、真实RSS/heap、重連保runtimeId、TRSS stdin重启/停机意图。独立harness自己reserve新session/spawn replacement，**不是默认Engine安装/启动全链**，也不是账号登录。

历史记录 `docs/evidence/phase-05/phase04-upstream-nonce-recheck.log` 与 `docs/INTEGRATION_TEST_REPORT.md` 的 `bridge-upstream.log` 支持上述子集。Miao readiness=null、accounts为空、没有账号登录均明确留存；不能把测试里的fake账号对象/挑战metadata当正式登录实现。所有其他平台、真实账号、恶意插件负载、长期连接/高实例量仍需专门原生验证。

---

# 09 · 数据库与高级运维

**给项目所有者。** 私有 Redis 可随实例启停，能看键值和谨慎修改小字符串；允许读取和备份指定的 SQLite 文件，但不是任意数据库管理工具，更不是整台机器人备份。LevelDB 只能观察目录和锁。监控来自真正的进程、Redis 和 Bridge，数据缺失不会被当成零。定时任务在 owner 中执行，关 GUI 不影响，但关 owner 或系统断电没有后台服务补跑。更新页只给离线验签指引，通知抽屉不是持久告警系统。

下文路由以 `/api/v1/instances/{id}` 为前缀，除已说明外使用本机受鉴权 IPC。前端视图位于 `apps/frontend/src/views/`，生成请求位于 `packages/sdk/src/generated.ts`。`core/instances.rs::{read_instance,mutate_instance}` 和 `service/src/lib.rs::Service::dispatch` 是实际授权与转发边界，按钮出现不表示远端角色可执行。

## Redis、SQLite、LevelDB 实际覆盖

| 功能 / 前端与接口 | 源码与实际操作 | 边界与失败处理 |
| --- | --- | --- |
| 私有库启停；实例设置、概览；`configuration`、`start/stop` | `core/instance_database.rs::OwnedDatabase::{start,authenticated_connection,stop}`，`runtime/database_storage.rs::DatabaseStorage::prepare`。Windows `redis-server redis.conf` 独立 Job，绑定 IPv4 回环、独立端口和密码；先拒绝未认证 PING，再认证并验证 `PONG`，核对连接归属 PID 与创建身份。持久位置 `databases/<id>/data/dump.rdb`。 | 启动 10 秒预算，错误尝试清理；显式/正常收尾发 `SHUTDOWN SAVE`，若只确认进程退出则不保证最后一次保存。`save ""`、`appendonly no`：生产并未开启自动 RDB 或 AOF，异常机器停机可丢停机保存之后的写入。释放占位端口再启动存在竞态，但连接归属检查避免对外部监听发送口令。 |
| 外部 Redis / Valkey | `check_external` 的回环 TCP + 无凭证 PING，仅作启动前可达性检查；`lifecycle.rs::instance_redis_action` 对外部、disabled、非 Windows 和无 owned session 返回 unavailable 或拒绝。 | 外部服务无托管 INFO/SCAN、ACL/TLS、远程连接和停机控制；Valkey 是 provider 概念和独立归档审核，并无可用的产品托管路径。 |
| Redis 检视；`instance/InstanceDatabaseView.vue`，`GET /database/redis/status`、`POST /database/redis/{scan,read}` | `core/redis_admin.rs::run` 取 INFO 有界子集（版本、内存、连接、持久、逻辑库），SCAN、TYPE、TTL。显示 String、List、Set、Hash、Sorted Set 的有界值页，以十六进制保存二进制边界；不把随机字节误当文本。游标绑定活跃库/session、查询范围和键类型。 | 默认 8、最多 16 项/页，键 1 KiB、值 4 KiB 的读边界，有界 RESP 和 3 秒操作。SCAN 不是快照，变动数据可能重复、位移或变空。其他类型即便识别也不提供通用值浏览；不存在任意 Redis 命令。 |
| Redis 修改/删除；同页 `write-preview/write` | `core/redis_write.rs::{preview,apply,watched_view,execute}` 只针对已存在小 String。预览绑定当前值、TTL 类型、库/session、变更和到期；确认后重读，使用 WATCH/MULTI/EXEC、更新保留 TTL；幂等收据在管理 SQLite，不写 Redis 值到审计投影。 | 计划有效 60 秒，冲突不覆盖；Redis 命令和 SQLite 无跨库事务，执行后收据提交异常要核对状态，不自动重放破坏性请求。无新增键、TTL 任意编辑、批删、整库导出或任意值类型写入。 |
| 实例 SQLite 浏览；`/database/sqlite/{scan,schema,query,export}` | `core/sqlite_data.rs::{read_instance_sqlite,SqliteSource::open,connect,page,export}`，仅 Windows，逐动作确认敏感数据；路径限定该项目 `data/db` 下受限文件，检查 DB header、WAL/SHM 及链接/归属，排除管理库路径。显示普通表/索引和有限分页，JSON/CSV 导出当前页面。 | SQLite 只读、`trusted_schema=OFF`、禁加载扩展、限制 attach 和查询预算；不是 SQL 控制台或 SQL 导入。上限 64 MiB 文件、256 KiB 响应、约 3 秒查询；忙、格式异常、路径不符、复杂结构拒绝/截断。结果可能含账号配置等敏感值，只在授权时交付，不保证对导出自动脱敏。 |
| LevelDB；同页 `POST /database/leveldb/inspect` | `core/leveldb.rs::inspect_leveldb` 只检查 `data/` 下以 `-leveldb` 结尾的目录，读取有界 `CURRENT` 中的 MANIFEST 指针形态，尝试观察 `LOCK`；Windows 共享冲突 / Unix 文件锁。 | `busy / notObserved / unknown`；无锁冲突不是「获得长期独占」或可安全写。不开 LevelDB 引擎、不读取键、不做快照；不能视为跨平台数据库支持。 |

**两种 SQLite 不应混淆。** 管理器自己的 SQLite（`core/lib.rs::Engine::open`，`state/manager.sqlite`）承载设置、任务、事件与凭证摘要，在 schema 升级前可做一致备份；实例 SQLite 工具只看受审相对项目目录，绝不把管理库当机器人数据库编辑。操作系统文件权限仍决定能否访问；没有提权。

## 监控、事件和历史

| 用户看到的内容 | 真实来源与存储 | 失败与限制 |
| --- | --- | --- |
| 概览 CPU、RSS、进程数、运行时间；`GET /metrics` | `core/lifecycle.rs::read_instance_metrics → ManagedProcess::stats`。Windows Job 累计 CPU、成员 RSS 和根会话运行时间；Unix 按可枚举进程能力，macOS 非全树等情况以 `limitations` 标注。活跃进程返回实时时戳；最多投影 256 个身份。 | 不是整机 CPU 仪表，不含 Redis 进程的 CPU/RSS 作为 Node 值。锁忙、身份不匹配或缺采样不伪造。累计 CPU 与历史差分的核数含义不同。 |
| Node 堆、插件加载、账号在线与在线时长 | `core/bridge.rs` 会话投影；Node `process.memoryUsage()`、框架 adapter/loader 和观察到的上线时间，见 [08](08-Bridge与机器人账号.md)。 | 过期/断开后把采样当失效，不以 OS 有 Node 进程推断账号在线。已知时间只表示观察，不是平台账单或完整跨会话上线时长。 |
| 历史统计；`instance/InstanceHistoryView.vue`、`GET /resource-history` | `core/resource_history.rs::{start_resource_history,capture_resource_sample,persist_sample}` 每 5 秒检查，有活动 owner/session 时每 30 秒槽位最多一条；每次最多取四个实例，结合 OS、Bridge、Redis INFO（400 ms 预算）、项目卷可用空间。写 `resource_samples`、`resource_rollups`，原始 24 小时，小时聚合 30 天。 | 某个来源缺失时保留缺失值；忙或多实例可能漏槽，重开 GUI 还能读历史，停 owner 后无法补采；没有完整量测或长期报警 SLA。 |
| 正常重启、异常退出、崩溃恢复、运行历史；`GET /run-history` | `run_json` 从持久事件和任务分类：手动/计划停止与重启启动、框架意图、异常非零码与数据库退出、真正发生的 `instance.autoStart` 恢复。概览从取得的历史条目统计并展示近况。 | `framework_restart_intent` 不等于已经重启成功；零码无意图和不明信号不臆测。页面统计不宜当作无限期总计，无法追溯外部启动历史。 |

## 备份、恢复、迁移与计划

```mermaid
flowchart TD
  U[手动确认或本机已授权的计划] --> T[SQLite 快照任务]
  T --> C[校验实例身份、相对路径、侧车及容量]
  C --> B[sqlite3_backup 分批复制已提交视图]
  B --> H[quick_check、摘要、清单、快照收据]
  H --> R[恢复预览：同实例停机且目标不存在]
  R --> P[确认预览并复核指纹与路径]
  P --> F[不覆盖地发布新文件并写审计]
  C -->|失败| X[拒绝或清理自有 staging]
  P -->|冲突或结果不明| X
```

- **数据库备份与恢复。** `BackupsView.vue → /backups/sqlite/{list,create,preview,restore}`。`core/maintenance_backup.rs::{queue_sqlite_backup,capture,copy_sqlite,prepare_restore}`，用 SQLite backup API 读取在线 WAL 的一致已提交快照（有界批复制、取消、12 秒 deadline、空间预算），用 `quick_check`、SHA-256 和清单/收据共同验证。源表数据并不会自动删掉敏感字段。恢复只允许同一登记实例、停机和空的新目标文件/侧车路径；预览绑定 revision，恢复前复验源与目标，不替换既有数据库。落盘和 SQL 提交不一致时补偿并区分结果不确定，不能重试覆盖。归档见 [13](13-数据存储与目录结构.md)。Windows 产品入口；没有 Redis 一键备份/恢复，RDB 留存不能充当已实现的通用备份操作。
- **整实例备份与迁移。** `BackupsView.vue` 能力降级与 `Service::dispatch` 的 `backups.instance/encryption/migration`：没有全目录归档、跨实例迁移、自动清理、凭据排除全策略或加密。ZIP 便携迁根和单 SQLite 恢复是不同问题；即使 SQLite 通过也不能承诺换机器完整恢复。
- **定时重启与备份。** `SchedulesView.vue → /schedules`、`PUT /schedules/{sid}`、`GET /schedules/{sid}/runs`；`core/schedules.rs::{start_schedules,poll_schedules_at,queue_scheduled_action,ensure_dispatch}` owner 每秒检查，区间或每日固定 UTC 偏移。合并错过次数，`skip` 超 90 秒不补，`run_once` 超 24 小时不补，重启只针对仍归属的活跃 session，已忙/代际变化或 revision 不符跳过或拒绝；同一次计划的持久收据限制重复运行。SQLite 计划复用快照任务并需显式敏感确认，Windows 功能门控继承数据库能力。记录 `schedules` 与 `schedule_runs`，运行历史限 30 天。无 IANA 时区/DST、定时检查更新、任意命令、owner 停止后继续调度的服务。

## 诊断及其余高级功能

| 功能 | 实际入口与处理 | 风险与证据 |
| --- | --- | --- |
| 一键诊断 / 报告 | `DiagnosticsView.vue → GET /diagnostics`、`GET /diagnostics/export`；`core/diagnostics.rs::instance_diagnostics` 组合只读主机/ABI、项目身份、package 元数据、运行时健康记录、端口、Bridge 新鲜度、日志留存。导出生成脱敏结构化检查结果，由浏览器提供，不是抓取整树日志。 | 区分 verified/recorded/unknown；不执行原生模块、不测试所有端口/代理或镜像，不采集 OS 全局信息。半离线报告不证明网络可用。 |
| 故障修复 | 同页 `POST /diagnostics/repair`；`repair_diagnostic` 只支持 Windows 停机、固定私有端口有冲突时改自动分配（0）。五分钟 HMAC 计划、revision、确认、冲突证据与写入事务，记真实审计。 | 不停止外部 listener，不安装缺失软件，不改项目或系统；计划过期、占用或保存失败拒绝/回滚。 |
| 多主机、多用户、审计 | `RemoteHostsView.vue`、`UsersAuditView.vue`；`/remote/{host,snapshot,events}`、本机 IPC `/remote/{accounts,audit}`。`service/remote.rs::{local,change,snapshot,events}` 与 `apps/desktop/src/remote.rs`；三角色、实例/模块 grants、版本撤销。管理库有本机 `audit_log` 与远端访问审计，后者限定保留量；不把活动抽屉当安全审计。 | 远端只读、凭据不持久化于桌面连接器；浏览器/桌面 transport 能力不同。不提供跨主机写入、完整部署或防篡改审计服务。证据为隔离双 HTTPS owner，见 [11](11-前后端通信与安全.md)。 |
| 软件自动更新 / 回滚 | `UpdatesView.vue` 使用健康信息显示版本并给本地 CLI 校验指引；`apps/cli/src/update.rs` 真正验本地 manifest、签名、候选版本和制品哈希。 | `updates.apply` unsupported。无在线检查源、更新缓存、下载、替换、迁移协同、静默安装或失败恢复；版本 floor 不等于安装回滚。历史真实 PE 验签不证明能应用更新。[12](12-跨平台构建与发行.md) |
| 通知中心 | `AppShell.vue → NotificationsDrawer.vue → stores/toast.ts::recordActivity`；`stores/workspace.ts` 用到达的事件生成可读通知，最多 100 条，只在本次前端内存中标已读/清空。 | 不是系统通知、告警发送或持久已读；刷新/重开后不保证保留列表。后台产生的持久事件与 UI 订阅的回放窗口是两回事。 |

## 测试依据

`docs/acceptance/phase-06.md` 与 `docs/INTEGRATION_TEST_REPORT.md` 的相关 E2E：`tests/phase06/owner_operations.py` 检查真实私有 Redis 回读、写冲突、诊断修复与 LevelDB 持锁观察，`sqlite_owner.py` 和 `crates/core/tests/sqlite_maintenance.rs` 检查 WAL 快照、过期冲突和非覆盖恢复，`monitor_scheduler.py` 无 GUI 验证定时、忙状态及过期采样。`redis_aof_replay.py` 是独立同版 AOF 探针，不是当前产品模式。前端分支与能力覆盖可看 `apps/frontend/tests/`，不等于全部数据库按钮用发行 GUI 复验。Unix 文件锁、失电一致性、大实例采样、磁盘满/备份清理策略及两框架新增默认入口的定时行为均应分别验证。

---

# 10 · 网络代理、镜像与下载

**给项目所有者。** 月见的运行环境下载器会用真实网络、报真实字节进度且校验文件，但设置里的代理不会自动覆盖 Git、冻结安装、机器人或浏览器的网络。默认也没有一个内置的「国内镜像站列表」。下载一个文件前先信任固定清单，镜像只能提供同一个文件；它不能用另一份二进制或替你升级版本。

## 从设置页到传输

`apps/frontend/src/views/SettingsView.vue → TsukimiClient.{networkSettings,updateNetworkSettings,probeNetwork} → /api/v1/network/{settings,probe}`，下载任务入口为 `EnvironmentView.vue`、任务列表 `TasksView.vue`。`crates/core/src/runtimes.rs::{execute_runtime,artifact_downloader,download_archive,download_instance_addon}` 读取 `manager` 设置，把 `Manifest`/已审 addon 转成 `ArtifactRequest`，调用 `crates/network/src/lib.rs::Downloader`；进度回传任务阶段和事件，资源安装还会独立验归档。`runtime`（机器人运行网络）设置可持久化展示，但在 `lifecycle.rs::spawn_reserved` 未消费为通用代理注入。仓库也未把 manager 设置写入系统代理。

| 选项 | 实际路由（`network/src/proxy.rs::NetworkSettings::routes`） |
| --- | --- |
| `auto` 默认 | 先 reqwest 的 system 方式（无适用代理时本身就可能直连），再 HTTP `127.0.0.1:7890`，再 `socks5h` 同端口。仅连接失败或超时递进；没有独立 PAC 检测、没有第四次强制直连、不会把证书错误或认证失败当成换代理理由。 |
| `system` | 保留 reqwest 的系统代理探测与其环境/平台行为；未实现仓库自有 WinHTTP/注册表/PAC/WPAD 浏览器配置解释器，担保范围不能超出 reqwest 的实际构建能力与环境。 |
| `manual` | 单一显式 HTTP/HTTPS/SOCKS5/SOCKS5h proxy，关闭默认代理；校验无 URL userinfo、查询、片段和路径。HTTP proxy 到 HTTPS 目标用 CONNECT，SOCKS5h 由代理解析目标；应用的下载目标仍必须 HTTPS。 |
| `direct` | `ClientBuilder::no_proxy()`，只直连。 |
| 按来源配置 | `source_proxies`、`source_policies` 优先于全局值，属于下载器类型及 API 的能力；设置页主要提供全局模式与来源覆盖。`ProxyCredentials` 库层可分离 ID 和内存凭据，产品 `artifact_downloader` 传空集合，未交付凭据保存/注入。 |

**7890 探测不是端口扫描。** `Downloader::probe` 发 HEAD 到 `runtimes.rs::probe_target` 限定的真实 HTTPS 目标，以 TLS、HTTP 成功码与耗时判定；单独打开一个本地端口不算成功。Node、npm、Git/GitHub、浏览器、Redis、Valkey、addon 有固定目标；addon 检查的是 Node 官方发布入口，不证明 TryGhost 该附件可用；Bridge、Manager 无获准远端源，返回 `SOURCE_NOT_CONFIGURED`。这是「该路由到该目标」的结果，而不是整机连通、真实包 GET、npm/Git 命令或所有镜像都可用的保证。

## 下载源与重试决策

```mermaid
flowchart TD
  C[受审清单: HTTPS 源、大小、SHA-256] --> S[选择来源顺序与代理路由]
  S --> B{已验证缓存可用?}
  B -->|是| I[重哈希后交给安装器]
  B -->|否| P[按 URL 和强 ETag 尝试续传或从头]
  P --> T{传输结束}
  T -->|完整| H[复算大小及摘要, 原子发布]
  H --> I
  T -->|可重试且还有预算| W[等待并按策略转下一个来源或路由]
  W --> P
  T -->|取消或终止错误| E[返回有类型错误, 保留合规 partial 或清理]
```

- `Downloader::sources` 合并 manifest 官方/镜像和同分类用户覆盖（每组最多 8 个差异项），覆盖不能自称官方。`officialFirst` 和 `auto` 都是官方→镜像；`mirrorFirst` 镜像→官方；`custom` 只用 custom、无官方兜底；空集报错。覆盖是完整的文件 URL，不是给 npm 或 Git 全局配置任意前缀。内置受审 runtime 条目只列一个来源各，没有默认社区镜像；设置页示例不是实际 URL。
- `Downloader::download` 共三次传输预算，换不同源与换代理都用这三次，不是每个镜像各三次。按排序后索引轮转；连接/超时推进代理，reset 可换来源但并不推进代理。失败等待约 2 秒、5 秒，各加 0–250 ms 随机；尊重不短于此的 `Retry-After`（超过一小时不重试）。reqwest 禁隐式重试，但单次请求可能有 HTTPS redirect，所以三次是应用层尝试而非所有 HTTP 响应数。连接上限 10 秒、读空闲 30 秒、单请求总时限一小时。生产只允许 HTTPS，重定向有界（5）且不能降为 HTTP 或夹带 userinfo，证书必须验证。
- `network/src/error.rs::{request_error,status_error}` 将连接/超时/reset、429、5xx 列为可重试；证书、401/407、403、404、校验不符、非法续传、空间/权限、路径、协议不符和取消不盲重试。信息不回显完整 URL/用户名/密码；证书分类部分依赖底层错误文字，诊断不保证精确到根因。用户可从任务新建 retry attempt；没有 pause 按钮语义。

## 断点、缓存、安全校验与进度

`Downloader::{transfer,resume_record}` 只在持久记录同一来源、摘要/大小、存在有效 partial 且强 ETag 时发 `Range + If-Range`，只接受对齐的 `206 Content-Range` 和同 ETag；`200` 表示从头覆盖 partial，不能拼到末尾。未签名的 HTTP ETag 仅用来防混接，不是信任根。拒绝非 identity 编码及与声明大小不符的内容；按剩余字节查空间，流式写、限长、同步文件，再算大小和 SHA-256，在同缓存目录发布 blob。缓存再次使用依旧重验，不把「文件存在」当可信。

`network/src/cache.rs::CacheRoot` 对 `<sha256>.lock/.part/.resume/.blob` 加独占锁、拒绝越界/链接，尽量以文件句柄完成发布。取消、连接中断等只留下可以续传的字节；无强 ETag 或校验、长度、范围不符时清理相应 partial。合规未完成文件与缓存可能留到下次运行，未见统一下载缓存生命周期/配额 UI。下载缓存 `cache/downloads` 和 runtime 离线已校验归档 `cache/runtimes` 分离；同一文件可占两份空间。`runtimes.rs::artifact_progress` 映射的字节统计来源是实际接收量；`progress_value` 基于本次新传字节/已用时间估速，ETA 用剩余大小/速度且无可靠速度则空；缓存命中、等待、验签、解压和健康不是接收字节。清单 Ed25519、下载 SHA-256、运行树摘要和 addon 的独立检查是不同层；不声称所有上游包都有产品侧上游签名验证。

## 实际来源总表

| 路径 | 默认来源（以及只作探测/审核的区分） | 代理与镜像设置是否生效 |
| --- | --- | --- |
| Node、MinGit、pnpm、Redis、CfT 资产 | `manifests/runtimes/reviewed-manifests.json` 的 `nodejs.org/dist`、`github.com/git-for-windows/git/releases/download`、`registry.npmjs.org/pnpm/-`、`github.com/redis-windows/redis-windows/releases/download`、`storage.googleapis.com/chrome-for-testing-public`。精确 URL、版本和许可见 [15](15-第三方依赖与外部资源来源.md)。 | 是，对同哈希同大小内容。发布 index 或 CfT known-good JSON 是核查/探测依据，不是产品动态选版。 |
| Miao Windows SQLite 补件 | `github.com/TryGhost/node-sqlite3/releases/download/v6.0.1/` 固定 tar.gz（`framework/src/native_addon.rs`），本机 ABI 探测。 | 是，`SourceCategory::Addon`，不是通用 native addon 下载器。 |
| 框架、伴随插件、市场 Git | `framework/src/types.rs::framework_info`、`manifests/plugins/catalog.json` 固定的 GitHub HTTPS 仓库与提交（[04](04-Yunzai安装与导入.md)、[06](06-插件市场与插件管理.md)）。 | **否**。`framework/git.rs::GitExecutable::run` 清理配置与继承环境、限制来源，不为 Git 改写成镜像，也无 GitHub API 搜索。 |
| 冻结 pnpm、受限依赖事务 | `https://registry.npmjs.org/`；冻结路径 `framework/install.rs::dependency_command`，独立依赖事务 `framework/dependencies.rs::REGISTRY`、官方 HTTPS 下载 + SHA-512、离线 store 执行。npm 不是独立安装承载。 | **否**。清理项目/系统代理继承、禁私有 registry、禁脚本；pnpm 这一路的重试不是 Rust 档案三次循环。 |
| Valkey 与第三方系统浏览器 | `https://valkey.io/download/` 为 probe，官方 GitHub Valkey 归档是审阅/白名单；系统 Edge/Chrome/Chromium 由本地发现。 | 无 Valkey 托管下载、无为用户自动下载 Edge/稳定 Chrome 或配置 OS 包管理器。 |
| Bridge、管理器更新、远端 HTTPS | Bridge 来自随构建嵌入的 bundle；管理器只有本地 CLI 验签；桌面远端连接是用户登记的精确 HTTPS 主机，与包下载器不同（`desktop/src/remote.rs`）。 | 没有默认更新 URL、远端索引或代理认证写入机器人环境。 |

## 证据和复验

`crates/network/src/tests.rs` 包括真实回环 HTTP CONNECT/SOCKS5 到 TLS 目标、坏证书、重试总额、强 ETag/Range、200 重置、取消恢复、缓存竞争/链接防护及超大 `Retry-After`。它们是真协议的受控测试，不是公网镜像 SLA。`docs/acceptance/phase-02.md` 有固定官方 Node 下载、7890 自动路径及原生归档安装记录；正式 GUI 实际失败分类、代理凭据、系统代理优先级的跨平台差异和完整长下载重连仍需验证。不能因源可达或元数据新就相信未经签名的清单。

---

# 11 · 前后端通信与安全边界

**给项目所有者。** 桌面能操作本机项目，是因为它以你的系统身份连接私有 owner；网页即使叫 admin，也不能继承这份执行权限。远端 HTTPS 是受授权的查看入口，不是远程控制台。托管环境把运行时、进程和部分目录分开，**并不**把第三方插件装进安全沙盒。只运行你信任的框架、插件和配置模块；它们可使用当前系统账户原有的权限。

## 路径、协议与授权对象

```mermaid
flowchart LR
  subgraph D[桌面可信边界]
    V[打包的 Vue main 窗口] -->|Tauri invoke| T[API 转发和少量 OS UI]
    V -->|专用 remote host 命令| R[桌面 Rust HTTPS 客户端]
    T -->|私有 IPC| O[本机数据根 owner]
  end
  W[浏览器] -->|同源 REST / WS + 登录| H[Server Web 边界]
  R -->|HTTPS + host identity + 会话| H
  H --> S[Server 进程内的共享 Engine]
  O --> E[本机 Engine]
  B[受管 Node 内 Bridge] -->|回环 WS + 会话 HMAC| E
  B -. Server 为 owner 时 .-> S
```

图中桌面 owner 与 Server Engine 是可能的部署位置，不表示同一个数据根同时有两个 Engine。路径相同的 Server 可直接作为桌面的本机 owner。

| 通道 | 路径和验证 | 不具备的权限 |
| --- | --- | --- |
| Tauri IPC | `apps/frontend/src/transport/{factory,tauri}.ts → DesktopTransport → apps/desktop/src/main.rs::api_request → tsukimi_local::request`。`apps/desktop/capabilities/main.json` 限 `main`，只允许 API 转发、remote host、desktop request 三个命令，Rust 再检查 label；选择器/托盘等 OS 动作由 `shell.rs` 严格匹配。CSP 仅放行本地资产和 IPC 连接。 | 不直接把任意 shell、任意外部文件读写或任意 URL 的由前端驱动的原生执行暴露给网页。可信 main 前端本身有本机能力，故仍要把 XSS 当安全边界。 |
| Daemon / Server 本机 IPC | `crates/local/src/lib.rs::{LocalOwner::acquire,handle_client,read_frame,request_checked}`：每数据根独占 lock、原子发现文件含版本/owner 代际/PID/endpoint/随机凭据；每连接一次受限长度前缀 JSON，1 MiB、版本 1、恒时凭据比较，非法/重复边界拒绝，I/O 超时 10 秒。Windows Named Pipe 使用当前用户 DACL、拒绝远端、检查对端 SID/PID；Unix `ipc.sock` 模式 0600、同 UID peer 检查，Linux还核对服务 PID；macOS 不应写成同等 PID 检查。 | 没有桌面 HTTP fallback；Socket 可达不等于已授权。跨用户不能靠登录网页取得 `actor=local`；同一 OS 用户的其他受信应用仍可成为本机客户端。 |
| 回环 HTTP/REST | `service/src/lib.rs::{Options::parse,dispatch,server}`、`web.rs::http`。默认 `127.0.0.1:17321`，非回环要求显式 HTTPS。静态 Vue 无需认证，`/api/v1` 需要会话（仅 setup/login 例外）；允许的 Web 写也用 JSON、CSRF、幂等和角色门禁。 | UI 与 REST 通用不表示 Web 可启动流程、跑本机 Git、终端输入、读取敏感库等；本机授权仍在 Engine。 |
| WebSocket 事件 / SDK | 回环 `/api/v1/events/ws`，HTTPS `/api/v1/remote/events/ws`，`web.rs::{ws_entry,stream,event_page}`。握手校验 Origin/cookie/游标，HTTPS 绑定 hostId；32 个并发流、有限输入帧，定期/逐条检查会话和授权，只推送事件等受限投影。缓存溢出、游标无效、重放窗过大时明确 `resync`，不静默跳过。`packages/sdk/src/{stream,watch-events}.ts` 校验消息/事件，断开后用轮询及快照回补。 | 事件 WS 不是终端 stdin、任意远程 RPC 或硬实时日志管道。活跃实例终端日志另按序号读取；输入/resize 走本机、按 session 绑定的独立操作。 |
| 远端浏览器和桌面 | HTTPS Server 的 `/remote/host` 协商 host、版本与能力；远端 snapshot/events 绑定 hostId 和有界游标，可见记录按实例/模块授予。Web 支持授权的相对目录列表；`apps/desktop/src/remote.rs` 只连接启动时声明的精确 HTTPS origin，可选已审本机 CA/预期 host identity，禁止重定向/代理，内存保留每主机 cookie/CSRF，轮询 snapshot/events。接口 `packages/sdk/src/desktop-remote.ts` 不是任意 URL HTTP 代理。 | 远端 admin 也不能调用本机、终端或插件写操作；桌面没有通用远端文件读取，连接和凭据不持久化，没有多主机统一事务。 |
| Bridge | `core/bridge.rs` 另启回环 WS，`packages/manager-bridge/src/index.ts` 与其做实例/session 随机凭据、nonce challenge 及双向 HMAC 握手、协议/能力协商、心跳、snapshot/resync，仅列举 RPC。 | 不能凭 Bridge 操作管理 REST，也不能把签发的进程内报告当成 OS 外证明，详见 [08](08-Bridge与机器人账号.md)。 |

## Web 防跨站、首次凭据与角色

1. `web.rs::origin_policy` 使用指定的精确 `Host`/authority；拒 absolute-form 和 Forwarded/X-Forwarded 头，不接受代理自报目标。非 GET/HEAD 和 WebSocket 必须有准确同源 Origin；其余请求若带 Origin 也要匹配。没有广泛 CORS 放行。Origin 不是客户端身份认证，仍需登录与权限。默认回环使用 HTTP 是受限本机选择，不是以明文认证对外服务。
2. `auth.rs::Auth::open/setup` 在无 `admin.phc` 时写私有一次性 `bootstrap.secret`，OS 随机；内存保留摘要与 900 秒期限。首次有效确认后用 Argon2id 写 PHC、清 bootstrap。`attempt` 全局每分钟 20 次、最多两个哈希槽，降低暴力尝试成本但会影响其他合法新登录；不是 per-user/源地址节流。
3. `Auth::issue/authorize` 会话、CSRF、有效期在 owner 内存，最多 128 个、1 小时，重启全部失效。cookie `HttpOnly; SameSite=Strict`；HTTP 回环限制在 `/api/v1`，HTTPS 用 host 相关 `__Host-` 名、`Secure; Path=/`。写入校验独立 CSRF；前端刷新用带协议头的同源 `GET /auth/session` 重新取 CSRF，不把密码、会话或 CSRF 存 localStorage。`web.rs::boundary` 对 API 默认 `no-store`、`nosniff`、`no-referrer`，正式 Vue 的 CSP 限定同源脚本/连接、动态样式 nonce、阻断 frame 和表单提交；`tauri.conf.json` 有独立桌面 CSP。
4. `service/src/remote.rs::{Role,supports,current,change}` 当前三角色 `admin/operator/viewer`；远端登录账号持久保存角色、启用、实例/模块 grants 和修订号，viewer 不允许文件模块。密码轮换/降权改 revision，旧会话和 WS 在后续校验时关闭。远端账号管理、独立远端审计仅当前系统用户 IPC。普通回环 Web admin 是另一个角色路径，不是完整的多租户 RBAC。HTTPS 用户在同一 Server 仍只有被审阅的读投影，因为 `web.rs::http` 在 HTTPS 模式直接走 `Remote` 分支。
5. `service/src/tls.rs::{Endpoint::parse,configuration,Listener::accept}` 从同一私有根读取有界 `tls-chain.pem`、`tls-key.pem`（rustls）；没有自动发证、证书轮换服务或反向代理信任假设。连接器校验证书及规范 authority；添加经审核的私有 CA 不等于关闭验证。证书分发、OS 账户隔离、部署网络与规范域名仍由部署者负责；HTTPS 支持不是公网加固承诺。

## 文件、命令、供应链与脱敏

| 目标 | 实际防护与可定位实现 | 不能承诺的事情 |
| --- | --- | --- |
| 本机文件、项目根 | `framework/src/project.rs::ProjectRoot`、`project_windows.rs`、`project_unix.rs` 用根身份、普通相对路径、持有目录/文件句柄、拒绝符号链接、硬链接和 Windows 重解析点；`instances.rs::open_registered` 复核 canonical identity；写入管理员确认、停机、CAS 与受限路径。远端 `remote_project_directory` 只投影可见相对目录及有限属性。 | 路径防护不等于已经对所有第三方库做句柄寻址；SQLite、框架模块等在引擎内部仍依赖文件路径，不能对同用户主动并发替换承诺绝对无竞态。日志打开/布局偏好不应给任意文件授权。 |
| 命令执行 | `lifecycle.rs::spawn_reserved` 固定/授权 JS 入口、绝对可执行文件、非 shell、限环境；`framework/git.rs::GitExecutable::run` 固定子命令、关闭 hooks/include/重定向与远程凭据继承；冻结安装禁脚本。终端能把输入给**自己已经启动**的程序，本身仍是高权限动作。 | 第三方 Node 模块和 `supportGuoba` 是真实代码，不受 JSON Schema 沙盒；插件能读写同账户可及文件、开网络/进程，可能接触同进程 Redis 或 Bridge 信息。GUI 的「禁脚本」仅管依赖安装时，不管运行期。 |
| 下载与安全解压 | `runtime/catalog.rs` 验 runtime 开发清单签名、过期/水位、目标及来源；`network::Downloader` 校验 HTTPS、大小和 SHA-256；`runtime/archive.rs` 限 ZIP/TGZ 条目、展开大小、空间，拒路径穿越、链接、重解析等特殊条目，先 staging 和健康再发布。Git 固定 commit；受审 lock/补件及管理器签名各是不同信任域。 | 开发密钥/已知摘要不等于生产发布信任；未对所有上游签名、每个传递原生依赖、镜像链、重定向域及许可完成发布级审查。 |
| 凭证与日志 | `local::{windows,unix}::SecureRoot` 管私有认证文件；Web 管理员和远端用户保存密码摘要，浏览器会话和 Bridge 会话不持久化；Redis 源凭据按实例私有文件，启动补件尽量不写回启动期凭据到项目。`instance_logs.rs::Decoder`、`managed_bootstrap.mjs::redact` 与诊断的可公开字段投影各自脱敏；请求错误返回安全分类。 | 未接 OS vault；TLS 私钥、Redis 文件及备份仍须当敏感数据管理。上述脱敏不能发现任意机器人自行输出的未知密钥、分段编码等；项目自写日志、配置/数据库导出、备份不应直接外传。 |

## 分级风险（防御性源码结论）

| 等级 | 发现及出处 | 影响 / 验证或缓解方向 |
| --- | --- | --- |
| 高 | 运行插件等价于授权该代码在管理者 OS 账户执行。`managed_bootstrap.mjs` 暴露在同一 Node 进程的 hook，与它签发的会话收据不能隔离同进程插件；`core/bridge.rs` 的签名也是进程来源而非插件可信证明。 | 只能执行已审来源；如需运行不受信插件，另设隔离账号/强权限约束。不要将进程树托管、目录分离或 HMAC 误宣传成恶意代码隔离。 |
| 高（发行门禁） | `manifests/runtimes/trust.json` 仅开发审阅身份，CLI 由操作者另给公钥；`scripts/release_inventory.py` 明示 SBOM 不完整。 | 正式发行需独立信任根、签名与撤销策略、逐制品许可/漏洞评审。静态核查不能宣布「没有依赖漏洞」。 |
| 高（未验边界） | `local/{windows,unix}.rs`、`framework/project_*.rs`、`runtime/storage_*.rs` 有实际防护，但第二用户、全新 Windows ACL、Unix/ARM 原生及跨卷状态未完整验证。 | 发布前验证真实跨身份访问拒绝、拒链接/替换、快捷方式/升级后端点不串根；不以旧机器单用户的正向冒烟替代。 |
| 中 | `Auth::attempt` 全局小预算、WS 有有界容量；`DatabaseStorage` 与 TRSS 预留端口都要交接。Redis 有连接 PID核验，TRSS 的初始化收据不等于所有上游路由的独立安全审计。 | 只在授权网络部署；评估并发恶化、代理环境、loopback 监听权归属、TRSS 新 hook 的 HTTP 鉴权效果。 |
| 中 | `manager.sqlite`、项目 SQLite 快照、配置快照与 Redis/私钥文件可持久化敏感信息；`instance_logs` 只知道部分会话凭据，远端/本机审计并非不可篡改。 | 限制物理和同账号访问，分享前另做脱敏；备份保护、最少保留和轮换需发布方案。 |
| 中 | 多来源 HTTPS 下载器和用户配置代理对受权本机而言可访问额外网络目标；按哈希阻止篡改内容，但不保证每次连接都在固定上游域。 | 对受监管网络审查重定向/代理策略、记录归因，不把哈希完整性当出站访问控制。 |

历史依据：`docs/acceptance/{phase-01,phase-07,phase-08}.md` 的 host/origin/CSRF/版本、`tests/phase07/remote_owner.py` 和 `apps/desktop/src/remote/tests.rs` 的双主机身份/撤销/重连，`tests/phase10/browser.mjs` 的真实同源浏览器；文件与缓存防护见 `crates/{local,framework,network,runtime}` 原生测试和 [14](14-功能完成度与风险审计.md)。没有本轮渗透测试、外部系统访问或漏洞复现；这些是源码边界和定向复验建议，不是签署过的安全认证。

---

# 12 · 跨平台构建、打包与软件更新

**给项目所有者。** 现有证据能支持团队内部在已知环境继续试用 Windows x64 便携包；它不是对公众的测试版发布许可。Windows 安装器曾真实生成且核对内容，**没有实际执行安装/升级/卸载**。Linux 单二进制架构成立，但尚无仓库所记录的原生版本可承诺。项目的自动更新尚未实现，只有独立的本地签名校验。

## 从源代码到制品

```mermaid
flowchart TB
  L[Cargo.lock + pnpm-lock + 冻结接口] --> F[pnpm build: 契约和 TS 检查, Bridge 摘要, Vue Vite]
  F --> W[apps/frontend/dist]
  F --> C[受审 Bridge bundle 已存在并校验]
  W --> D[独立 Tauri workspace 内嵌到 Desktop]
  W --> S[service headless build.rs 内嵌到 Server]
  C --> E[主 Rust workspace 共享 Engine]
  E --> A[Daemon + 本机 IPC]
  E --> S
  D --> Z[Windows ZIP 或 NSIS 测试包]
  A --> Z
  S --> P[Linux GNU 原生测试归档配方]
```

| 组件 | 构建真实路径 |
| --- | --- |
| Rust 主 workspace | `Cargo.toml`，Rust stable `1.100.0`（`rust-toolchain.toml`）、edition 2024、版本 `0.1.0`；Daemon/Server/CLI 加七个库，桌面与 Phase 00 Rust 探针不在主 workspace。`apps/daemon/src/main.rs → service::daemon`，Daemon 默认不带 Web；`apps/server/src/main.rs → service::server`，Server 默认 `headless`；统一 SQLite/SQLx、Tokio，feature `dev-probes` 仅授权开发。生产用锁定 release 构建，不开启测试探针。 |
| TS / Vue Vite | `.node-version` 的开发 Node `24.6.0` 与 `package.json` 的 pnpm `11.25.0` 不是受管机器人 Node/pnpm 版本。根 `pnpm build` 先 `contracts:check`、`tsc -b`、Bridge `build.mjs --check`，再 `@tsukimi/frontend` Vite，产物 `apps/frontend/dist`。外部契约变化需同步 OpenAPI/Schema/SDK/Mock，经审查显式 freeze，普通 generate 不写冻结。 |
| Bridge | `packages/manager-bridge/src` 经 TS 编译、`build.mjs` 形成单 ESM bundle `artifact/index.js`，构建检查防止与源码漂移；`core/bridge_manager.rs::BRIDGE_SOURCE` 以字节内嵌，不要求宿主启动管理器时有 Node。实例执行需要其绑定的 Node。固定框架 `managed_bootstrap.mjs` 是另一份由 Rust include 的 preload，不是 Vite chunk。 |
| Desktop | `apps/desktop/Cargo.toml` 自有 workspace/lock，Tauri `2.13.0`，`wry`、tray，默认 `custom-protocol`。`tauri.conf.json` 的 `beforeBuildCommand` 和 `frontendDist` 指向正式 Vue，基础 `bundle.active=false`，所以 Cargo 编译不等于打安装器。`apps/desktop/ui` 是保留的早期开发页面，不在正式 frontendDist。图标自 repo 品牌素材，不下载外部字体/图片。 |
| Server 静态前端 | `crates/service/build.rs::main` 只在 `headless` 时枚举正规产物、检查标准 index 和 hash 命名的 JS，生成 `frontend_assets.rs` 内嵌表；缺 dist 会失败。`service/src/web_assets.rs::serve` 从只读内嵌字节返回 MIME、GET/HEAD、SPA 导航 fallback、hash assets 长缓存与 index no-store/CSP。不是运行 Vite，也不是 `phase01.html`。静态文件检查不是品牌或许可审核。 |

### Linux Server 真的是一个二进制吗？

**管理器程序是**：在目标机取得匹配架构、由正式 Vue 构建出的 `tsukimi-server`，即可尝试普通用户前台启动、创建私有数据根、监听并让外部/本机浏览器 render；不需要 Node、GTK、WebKitGTK、桌面服务器或另带一份 `dist`，也不需另外运行 Daemon。**不是无系统依赖**：ELF 目标要有相符的 GNU loader、glibc 与其余直接运行库、可用文件系统/网络；证书和浏览器由部署者提供，实际管理机器人还需外置 Node/Git/数据库/浏览器等运行资产。`scripts/package_headless.py::inspect` 要求本机同架构、读取实际 ELF machine、interpreter、DT_NEEDED、最高 `GLIBC_*`，拒桌面或 Node 库；它只接受 x86_64/aarch64 GNU，故不证明 musl 或所有旧发行版。`distribution/headless/` 的用户级 systemd unit 是样例，不会自动安装、启用或提权。历史 Windows PE 真证了无 Node PATH、内嵌 Vue 与 IPC 退出，但仍有系统 DLL/VC Runtime，且不是 Linux ELF。

## 打包与测试证据矩阵

| 目标 | 实际配置或脚本 | 现有结果与发行边界 |
| --- | --- | --- |
| Windows x64 便携 | `apps/desktop/scripts/package_windows.py::{package,checked_payloads}`：校验 x64 PE 与子系统，创建未签名 test ZIP。两个 EXE、空 `tsukimi.portable`、双语说明、字节和 SHA-256 清单，按固定顺序/时间戳写，不覆盖已存在 ZIP。无运行时、WebView2、项目或凭据。 | 原开发机解包后 WebView2+真 Daemon、关窗/只退 GUI/重连、停止 owner、同卷中文目录迁移及 SQLite quick_check 已有证据；不证明跨卷、干净机、全 GUI 或签名。输入 PE 不保证不同主机位级可复现。 |
| Windows x64 安装 | `apps/desktop/tauri.nsis.conf.json` 显式开启 NSIS、当前用户、禁止降级、中/英文、随桌面放 Daemon sidecar、`webviewInstallMode=skip`；`stage_windows_nsis.py::{stage,bundle}` 校验四个固定打包工具，staging，运行 `bundle --no-sign --no-binary-patching --ci`。 | 已生成并提取核验两 PE 字节，**不等于**真实安装、默认/自定义路径、WebView2/VC Runtime、升级、卸载/重装数据保留或卸载时 owner 仍运行的处理。overlay 不替用户安装 WebView2。 |
| Windows ARM64 | Windows 条件代码不等于 Windows ARM64 受审方案；两个脚本的 pack/target 锁 x64。 | 无原生包/实测，runtime 及默认框架受 x64 门禁；x64 仿真不是 ARM64 兼容证明。 |
| macOS Intel/ARM64 Desktop | Tauri 源码/图标、Unix IPC/PTY 有实现，DMG/App 目标没有本仓库正式 bundle 流水线，Unix native shell 能力有所降级。 | 无已验 App/DMG、原生 WKWebView、托盘、多实例/IPC 再连、签名、公证或 Gatekeeper 证明。 |
| Linux x64/ARM64 Desktop | Tauri WebView 需要目标系统图形依赖；没有项目 AppImage/DEB/RPM 发行配方。 | 不宣称安装包、WebKitGTK ABI 或发行版兼容。主 workspace 的 headless/deps 检查不能用来认证桌面。 |
| Linux GNU x64/ARM64 Server | `scripts/package_headless.py::pack` 是原生测试归档，单 ELF + README/验签说明 + 用户级 unit，生成 tar.gz、摘要和 ELF 审计报告。 | 有 CI 配方，未见对应原生证据；待分别记录 `readelf`、`ldd`、实际运行、SIGTERM/正常停、glibc 下限和 TLS。无直接证明 Alpine/musl。 |
| musl Server / Windows Headless | musl 需目标 C 工具链（含 ring/SQLite 等 native 构建），与 GNU 不同；Windows Headless 是同一 Server 的独立 PE 试验。 | 集成报告中完整 musl 交叉构建失败（缺目标 C 编译器）；Phase 00 独立 musl ELF 是探针而非产品。Windows PE 实跑不构成 Linux 交叉或原生通过。 |

## 五个 GitHub Actions 工作流

| 文件 | 触发与检查 | 交付性质 |
| --- | --- | --- |
| `.github/workflows/phase-01.yml` | push/PR/手动；Windows、Ubuntu 24.04、macOS 15，前端、主 Rust fmt/Clippy/tests、Headless 依赖审计与 dev-probes E2E，桌面 Cargo 检查。 | 基线验证，不是每平台正式 GUI/安装器运行。 |
| `.github/workflows/phase-02.yml` | 手动 Windows latest；已审环境资产下载、真实 ignored 归档安装和 IPC E2E。 | 运行环境验证与证据，不是分发归档的法律授权。 |
| `.github/workflows/phase-07.yml` | 手动 Windows 2025；固定版本、契约、测试、Headless/浏览器、远端隔离、CLI 验签、优化版 ZIP，允许通过输入构建 NSIS 并核对载荷。 | 未签名 CI 测试制品，无上传外部 Release/签名/执行安装器步骤。 |
| `.github/workflows/phase-07-headless.yml` | 手动 Ubuntu 24.04 x64/ARM64 原生矩阵；依赖/运行冒烟、签名输入测试、各自 Linux GNU 归档。 | 进 CI artifacts 而非公开 Release；配置存在不等于已触发并通过。 |
| `.github/workflows/phase-08-contracts.yml` | push/PR/手动；Ubuntu，冻结 check、前端 lint/typecheck/test、开发 Mock 验证和前证据检查。 | 契约防漂移，不是生产 Mock 或 Phase 10 的全框架启动新流水线。 |

工作流大多用版本标签（部分精确到 patch）而非 immutable action SHA；第三方 Actions、runner 版本、CI 产物保留和权限仍需发行时审核。`docs/INTEGRATION_TEST_REPORT.md` 及 `docs/PLATFORM_COMPATIBILITY.md` 没把本地 YAML 检查或配置即存在算远端运行；本审计不触发 CI、不生成新包。

## 更新签名与许可

`apps/frontend/src/views/UpdatesView.vue` 显示版本与不支持说明。`apps/cli/src/{update,verify_files}.rs` 的 `tsukimi verify-manager-update` 仅离线检查指定私有目录的 manifest/签名和制品：独立提供 Ed25519 公钥，校验准确签名字节、组件、stable/beta、target、有效期、候选版本高于内置/安装/调用者给定 floor、长度和 SHA-256，拒绝被链接替换的文件。成功仍返回 `installed:false`。没有在线水位、信任根下发、更新缓存、替换/回滚、账号同步、Tauri updater 或自动下载安装。`apps/cli/tests/manager_update.rs` 与 Phase 10 真 PE 历史验签覆盖篡改、过期、错误范围、回滚拒绝，不是安装后回滚证据。

`scripts/release_inventory.py` 收集 Cargo/pnpm 许可元数据，不是实际制品完整 SBOM。Windows NSIS/ZIP 当前无生产代码签名；Linux test tar 的 SHA-256 不是发布身份；macOS 未公证。仓库没有已批准的项目发布许可/生产密钥，运行环境归档均禁止随包再发行。参见 `docs/LICENSES/NOTICE.md`、`docs/THIRD_PARTY_LICENSES.md` 和 [15](15-第三方依赖与外部资源来源.md)；内部续测与对公众开放测试版必须分开批准。

---

# 13 · 数据存储、目录与保留生命周期

**给项目所有者。** 卸掉程序不应等于删机器人的数据。安装模式下程序目录与数据根分离；便携 ZIP 数据在 `data`，移动前停掉 GUI、Daemon 和机器人；额外导入的原项目仍留在原处。页面中的「偏好路径」也不等于「已经把数据搬过去」。不要直接复制运行中的 SQLite 单文件、手工混入 Redis 数据或把整个数据目录当可分享诊断包。

## 各平台的程序根与数据根

| 平台 | 程序安装/摆放 | 默认数据根与可变方式 |
| --- | --- | --- |
| Windows 安装模式 | 当前用户 NSIS、同级 sidecar，安装路径由安装器/操作者选择，不是 Rust 固定写进 Program Files；尚未在干净 VM 核实实际默认路径与行为。 | `local/src/windows.rs::default_root`：`%LOCALAPPDATA%\Tsukimi`；显式 `--data-dir` 优先，未设置不会选安装目录。 |
| Windows ZIP 便携 | 解包到用户可写本地目录，两个 EXE 与 `tsukimi.portable` 同级，标记是普通文件。 | `local/src/lib.rs::resolve_with_executable`：显式 `--data-dir` > 同级 marker 下 `data/` > 系统默认。marker 是路径选择，不代表启动时转换旧数据、加密或更换权限。 |
| macOS Desktop | 没有已验 App/DMG 发行；程序位置由操作者选择；不能承诺所有 macOS 包内 sidecar 位置。 | `local/src/unix.rs::default_root`：`$HOME/Library/Application Support/Tsukimi`；同样支持显式根和源码级 marker 逻辑，非 macOS 便携验收。 |
| Linux Desktop / Server | 无已验证桌面安装目录；Server 单 ELF 摆放路径由操作者选择，`distribution/headless/` 的示例 unit 不是默认安装位置。 | 同一 `default_root`：`$XDG_DATA_HOME/tsukimi`，无该变量则 `$HOME/.local/share/tsukimi`。unit 示例/命令可显式指定独立 state 根；IPC socket 地址过长会拒绝。 |

`core/layout.rs::Engine::layout` 提供 `activeDataRoot` 与 `preferredDataRoot`、`projectRoot/runtimeRoot` 偏好投影；`--data-dir` 才能改变正在运行 owner 的根，修改设置不做热迁移。`runtime/src/manager.rs::RuntimeManager::open` 仍以实际 owner 根下 `runtimes` 管安装，不把任意系统/偏好文件夹当托管存储；创建项目以用户审阅的绝对路径登记，不保证进默认 `instances`。个别目录是布局投影，首次打开不一定创建。便携移动后 root 相对资产可重新定位；项目登记保存绝对路径和目录身份，不要把单卷管理库 quick_check 当作跨卷或任意外部项目自动重绑定。

## 源码对应的目录树

```text
<实际 owner 数据根>/
├─ owner.lock, discovery.json, owner.shutdown.result.json
├─ ipc.sock                         # Unix 本机 IPC; Windows 使用私有 Named Pipe
├─ bootstrap.secret, admin.phc      # Web 首次引导 / 管理员密码摘要，按状态出现
├─ tls-chain.pem, tls-key.pem        # 仅部署者为 HTTPS 提供，不由包内置
├─ desktop-webview/, desktop-close.json
├─ state/manager.sqlite[、-wal、-shm 或 -journal]
├─ runtimes/
│  ├─ .staging/, .locks/
│  └─ <provider>/<version>/<os>-<arch>-<abi>/<generation>/
├─ cache/
│  ├─ downloads/<digest>.{blob,part,resume,lock}
│  ├─ runtimes/<digest>.archive
│  ├─ runtime-health/, runtime-health-evidence/
│  └─ project-dependencies/
├─ inbox/, exports/                 # 运行时离线归档进出
├─ instances/                       # 默认建议项目根，不是所有实例的真实位置
├─ databases/<instance>/{credential,redis.conf,data/dump.rdb}
├─ launches/<instance>/
│  ├─ home/cache/
│  └─ <session>/{bootstrap.mjs,status.json,intent.json,temp/,browser/}
├─ bridge/artifacts/<digest>.mjs
├─ logs/                            # 布局 / 原生打开入口，不是终端日志主存储
└─ backups/
   ├─ manager-<timestamp>-<id>.sqlite
   ├─ config-files/<instance>/<id>.txt
   └─ instance-sqlite/<instance>/<id>/{snapshot.sqlite,manifest.json}

<审阅后登记的 Yunzai 项目绝对路径>/
├─ app.js、package.json、pnpm-lock.yaml、node_modules/
├─ .git/                            # 固定检出元数据、准备收据、私有依赖环境
├─ config/{config,default_config}/  # 上游配置及月见已授权的离线改动
├─ plugins/                         # 上游、用户或市场已启用插件
├─ .tsukimi-plugins/                # 管理的操作、停用和保留式回滚树
└─ data/                            # 上游/插件业务数据，按框架而异
```

| 数据类别 | 写入、保留与清理的真实语义 |
| --- | --- |
| Owner / GUI 元数据 | `LocalOwner::acquire/Drop` 管代际发现，正常退出清 discovery/Unix socket，留宿主 lock 文件与可能的结算收据（lock 文件存在不表示在运行）。`apps/desktop/src/main.rs` 用 `desktop-webview` 保存 WebView 配置，`windows_shell.rs::{load_close_behavior,save_close_behavior}` 持久关闭偏好。浏览器/桌面 UI 展示偏好与服务登录状态不同。 |
| 管理 SQLite | `core/lib.rs::Engine::open` 用 WAL、FULL sync、foreign_keys、最多 4 连接和写序列。`core/migrations/0001_initial.sql` 到 `0009_remote_access.sql` 有设置、实例、任务、事件、幂等、审计、环境、日志、配置、Bridge、统计和远端用户。`migrate` 核对迁移日志与摘要，升级前 `consistent_backup` 输出 `backups/manager-...sqlite`，旧 binary 不能默认读取更高 schema。静默复制不一致的旧 DB 不是安全回退。 |
| Runtime 和 cache | `runtime/manager.rs::{install,cache_path,export_cached}` 以 generation 多版本共存，持有 lease/引用的版本不能卸载；只删经过所有权/身份复核的托管版本，外部登记移除不删除原软件。下载 partial、已校验 blob、离线包、只读证据和依赖 store 的留存目的不同；原子 staging/失败回收不等于全局 cache GC。未见统一 LRU、周期删除所有 cache 或无条件随卸载清理。 |
| 项目和插件 | `framework/install.rs::execute_clone` 只新建不存在路径，失败/取消保留部分检出供审查。`core/instances.rs::forget_instance` 只取消登记/绑定，保留项目数据、库、备份；活跃/租约不允许 forget。`framework/plugins.rs` 的停用、更新回滚与卸载保留目录/历史，不移除共享项目 `data`，保留空间需用户规划。 |
| Redis | `runtime/database_storage.rs::DatabaseStorage::prepare` 持久管理凭据/数据；每次根据选择写 redis.conf，凭据存私有目录且配置本身同样敏感。RDB 经确认停止保存，未经确认退出不会删除旧 RDB，也不保证本次写被保留。外部 Redis 的文件不在此目录。 |
| 日志、诊断与历史 | `instance_logs.rs` 将终端序列保存在管理 SQLite；`logs/` 是布局/打开动作，不能声称终端日志按天写到这里。框架或插件可按上游逻辑另写项目日志。`resource_history.rs` 24 小时原始/30 天小时；`schedules.rs` 30 天运行；`bridge_manager.rs` 每实例最新 1,000 项 Bridge 历史；日志按配置留存、裁切报告 gap。诊断导出在客户端交付，后台无通用原始日志回收。 |
| Bridge、默认启动临时数据 | `bridge_manager.rs::{configure_bridge,prepare_bridge}` 在 SQLite登记 bundle/启用/历史，`runtime/bridge_artifact.rs::prepare` 按摘要落下 `.mjs`；session 凭据启动时动态给 Node，无独立的长期项目 token 配置文件。`runtime/launch_storage.rs::ManagedLaunchStorage` 按会话保留 bootstrap 和签名状态/intent，实例 home/cache 共享，会话 temp/browser 独立；审计未见按会话清理/配额。cancellation 不保证此树被清掉；磁盘增长、私有浏览器 profile 和同一用户读入需要规划。 |
| 业务快照、凭据与更新 | `ConfigArchive` 的原字节和 `SqliteArchive` 的快照/清单只是私有文件，未加密；可能含凭据/账号信息。Web 管理员摘要在 `admin.phc`，HTTPS 远端账号摘要在管理库；IPC 发现文件带短生命周期凭据，TLS 私钥、Bootstrap 和私有 Redis 口令均单独看护。`apps/cli/src/update.rs` 只读入候选本地目录，**没有程序更新缓存**或后台替换。 |

### 升级、卸载与迁移前的判据

已启动数据根唯一性、SQLite schema 备份和同卷便携测试可核对，但卸载器与跨卷没有实跑证据。对发行候选，需要先在隔离目标验证停止 owner → 数据/项目/备份可读性收据 → 升级或卸载 → 重装/显式根附着 → 再次读回；不可借这些条件测试用户真实数据。安装与数据根分离减少默认卸载误删风险，不是已验证的保留保证。不存在「清理全部数据」或「迁移所有实例目录」的已实现产品动作。受理备份上限、日志淘汰、缓存保留和会话文件生命周期应分别对用户解释，不能用备份页兜底弥补缺失的卸载复测。

---

# 14 · 功能实现状态与风险审计

**总体结论。** 月见不是只有接口和前端的空壳：已有真实的单 owner、私有 IPC、任务、Windows 运行环境、受审 Git/pnpm、托管进程树、日志、有限插件事务、Bridge、配置和数据库运维。但是阶段编号到 10 不等于产品全部验收；许多原始需求是复合需求，只有子集经过实跑。尤其不能把本机 fixture、独立上游探针、安装器解包、交叉编译或少数预置市场条目包装成完整终端产品。没有依据计算完成率。

## 状态和证据口径

本文逐项使用：**完整实现且经过实际测试**（只对说明过边界的子功能）、**已实现但尚未真实测试**、**部分实现**、**仅接口或占位**、**不支持**、**外部条件阻塞**。既有路径受平台/角色限制时标限制，不把授权拒绝当功能缺陷。历史有测试定义但没实跑不能变成通过。本次只读审计唯一实际产品侧检查为现有工具执行的 v1 契约 `--check`；没有本次启动机器人或跑安装器。其它运行结果来自留存证据，审计时的并行新改动单列，不归为审计的开发成果。

测试缩写（均仓库相对路径）：

- **E1**：`crates/core/tests/engine.rs`、`crates/local/src/tests.rs`、`tests/phase01/e2e.py` 及 Phase 01 验收；单 owner/事务/鉴权/任务事件。
- **E2**：`crates/runtime/src/native_tests.rs`、`crates/core/tests/runtime_native.rs`、`crates/network/src/tests.rs`、`tests/phase02/e2e.py` 和 Phase 02/10 留存；Windows 资产与 HTTP/TLS/SOCKS。
- **E3**：`tests/phase03/e2e.py`、`crates/supervisor/tests/native.rs`、`crates/core/tests/instance_contract.rs`；fixture 进程、中文终端、私有库/租约和 import。独立 framework probe 另外标记。
- **E4**：`crates/core/tests/{bridge_transport,bridge_upstream}.rs`、`tests/phase04/bridge-fixture.test.mjs`；两固定上游/无账号 Bridge 与受控 broker。
- **E5**：`tests/phase05/{guoba_owner,profile_owner,project_api}.py`、`plugins-loader.mjs`、`guoba-upstream.mjs`、`crates/framework/tests/plugins_native.rs`；有限插件/配置/依赖。
- **E6**：`tests/phase06/{sqlite_owner,owner_operations,monitor_scheduler}.py`、`crates/core/tests/sqlite_maintenance.rs` 和该阶段验收；数据库、统计、调度、诊断。
- **E7**：`tests/phase07/{remote_owner,desktop_remote_native,headless_smoke}.py`、`apps/cli/tests/manager_update.rs`；双 HTTPS、权限/撤销、真 PE 验签。
- **E10**：`tests/phase10/browser.mjs`、`apps/desktop/tests/portable-smoke.py` 及 `docs/INTEGRATION_TEST_REPORT.md` 中 `target/phase10-evidence/` 明列的历史命令；正式 UI 与本机 ZIP 的有限用户旅程。
- **EN**：新增 `tests/phase10/framework_defaults.py` 与 `core/managed_launch.rs`、`runtime/launch_storage.rs` 测试；最终是否通过不能从 `verified:true` 判断，见本章「并行改动」和 [16](16-审计方法与源码证据索引.md)。

## 原始 35 项需求追踪矩阵

前端路径统一基于 `apps/frontend/src/views/`；后端简写按 [16](16-审计方法与源码证据索引.md) 的完整定位表。Windows 有证据多为 x64 当前账户；未验其他平台不以条件编译存在代替原生结果。

| 原始需求 | 当前实现状态 | 前端入口 | 后端实现 | 平台支持 | 测试证据 | 限制 | 风险 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TS-001 可跳过向导、语言/主题/路径及安装策略，可回改 | 部分实现，设置/跳过有实跑 | `WelcomeWizardView.vue`、`SettingsView.vue` | `Settings::patched`、`Engine::layout` | Win/Web 子集；其它 GUI 未验 | E1/E10、Vue stores tests | 路径偏好不热迁移，三策略不补齐缺失的系统安装 | 用户容易把设置当已完成搬迁 |
| TS-002 OS/架构/ABI/libc/权限/空间/WebView/字体/原生扩展检测 | 部分实现 | `EnvironmentView.vue` | `runtime/platform.rs::inspect_host_read_only`、provider | Win x64 原生；Unix 部分探测源码 | E2；Phase 00 单项 probe | 系统库/libc/font/addon 全量诊断无证据 | 错误兼容预期 |
| TS-003 托管/系统/自定义、多版本、引用、修复与离线包 | 部分实现；部分模式仅偏好字段 | `EnvironmentView.vue`、实例设置 | `RuntimeManager`、`runtimes.rs`、leases | Win x64 托管/外部登记；其它阻塞 | E2 | 无系统安装、自定义托管根完整实现；外部 Node 不走托管启动绑定 | 模式含义模糊、路径共享 |
| TS-004 Node/MinGit/pnpm/数据库/浏览器/字体/FFmpeg | 部分实现，有五归档实跑 | 环境页 | `runtime/catalog.rs`、`provider.rs`、`RuntimeManager::install` | 五包 Win x64 / pnpm any | E2、Puppeteer独立中文截图 | 无托管 Valkey/字体/FFmpeg、Unix Git 和多架构包 | 依赖 OS 字体与 DLL；归档不能再发行 |
| TS-005 自动/系统/手动/直连、按来源代理/镜像 | 部分实现 | `SettingsView.vue` | `network/proxy.rs::routes`、`Downloader` | Win/TLS 测试；其它系统代理未验 | E2 | 无内置镜像列表、凭据产品化；Git/pnpm/运行期不接此设置 | 以为「设置一次全通」 |
| TS-006 长任务、真实进度/后台/取消/续传/重试/历史 | 部分实现，主要子功能实跑 | `TasksView.vue` | `tasks.rs`、`Downloader`、资源锁/收据 | 核心跨平台源码；Win 实跑 | E1/E2/E3 | pause 不支持；取消后某些提交继续/项目留存；不保证自动恢复所有步骤 | 副作用与收据不同时提交 |
| TS-007 两框架/配套插件安装、选版和自定义启动 | 部分实现；TRSS 单框架留存走通，Miao 未完成 | `InstanceCreateView.vue` | `instances::{plan_project,install_project}`、framework install/managed launch | 精确两 pin、Win x64；Unix无资产 | E3/E10、EN（TRSS 单框架） | 不追最新、不任意 repo/tag；环境先安装；不自动登录/启动；Miao/双框架未验 | 上游内存补件与合约持续变更 |
| TS-008 无损导入、去重、外部识别/移除登记 | 部分实现；外部识别/接管不支持 | `InstanceImportView.vue`、实例页 | `inspect_project`、`register_inspected`、`forget_instance` | Win x64 有真源码 | E3 | 外部 processes 标 not_probed；原 stdout无从恢复 | 识别目录 ≠ 拥有进程 |
| TS-009 多实例、独立环境/数据库/进程树/权限 | 部分实现，双实例子集实跑 | 实例列表/设置 | `lifecycle::reserve_start`、runtime leases、OwnedDatabase | Win x64；Unix Job等价未验 | E3/E4 | 默认框架新增路径与原测试入口不同；无 OS sandbox | 共享当前账户权限 |
| TS-010 单 owner、启停/重启/退避/恢复/后台与重连 | 部分实现 | `instance/InstanceOverviewView.vue`、托盘 | `LocalOwner`、`lifecycle::{finish_session,recover_instances}` | Win x64；Unix源码未完整实跑 | E1/E3/E10；EN | 无系统重启自启/外部接管；清理未知时阻塞；TRSS 新版 external 重启有留存，Miao 未验 | owner 事故与旧会话不可冒认 |
| TS-011 UTF-8/ANSI/终端输入/resize/历史重连 | 部分实现，有 ConPTY 实测 | `InstanceTerminalView.vue` | `instance_logs.rs`、supervisor、terminal receipts | Win x64 原生；Web输入降级 | E3、Vue terminal-ws tests | 全发行 GUI 交互未覆盖；有gap/队列限制 | 结果不明输入不可重放 |
| TS-012 Git 版本/dirty保护、更新/回滚/快照 | 部分实现 | `InstanceVersionsView.vue`、插件页 | `inspect_git`、`plugins::plan/apply` | 停机固定插件 Win x64 | E3/E5 | 框架 update、任意版本转换不支持 | 插件目录回滚不还原外部业务副作用 |
| TS-013 文件浏览/编辑、根边界/CAS/审计 | 部分实现，受限写有实跑 | `InstanceFilesView.vue` | `ProjectRoot`、`instances` 文件请求 | Win原生安全子集；Unix源码 | E3/E5 | 限路径/大小/停机；远端只目录列表 | 文件与管理库无法天然同事务 |
| TS-014 可选 Bridge 握手/心跳/重连/能力/会话 | 部分实现，有限固定上游实跑 | `InstanceAccountsView.vue`/设置 | `bridge.rs`、`bridge_manager.rs`、Node bundle | Win x64、固定框架 | E4/E10 | install 未连接不是健康；基础启停不依赖 Bridge | 失效采样/第三方同进程权限 |
| TS-015 账号/适配器、在线时间/登录挑战/退出 | 部分实现；产品登录不支持 | `InstanceAccountsView.vue`、`InstanceAdaptersView.vue` | Bridge adapter registry、受控登录 broker | 固定无账号观察；真实登录未验 | E4 | ICQQ/OneBot/QQBot 的观察能力不同，UI不能执行真实扫码 | 不能靠测试挑战推断真实认证 |
| TS-016 市场、可信/自定义索引、搜索和插件管理 | 部分实现 | `PluginMarketView.vue`、`InstancePluginsView.vue` | `framework/plugins.rs`、catalog | 停机 Win x64、受审范围 | E5/E10 | 4项本地目录仅2项可检出；无远端索引/任意源/热卸载 | 长期索引维护与软件来源局限 |
| TS-017 root/workspace/插件依赖、锁/原生/脚本授权 | 部分实现 | `InstanceDependenciesView.vue` | `dependencies.rs`、install frozen/native addon | Win x64子集 | E5/E10 | 官方/离线、冻结、禁脚本；无重锁/通用 native build/私有源 | 禁脚本导致部分模块未初始化 |
| TS-018 本体配置及 Guoba 动态表单/结果 | 部分实现，已审 subset实跑 | `InstanceConfigView.vue`、`GuobaDynamicForm.vue` | `bridge_guoba.rs`、Node guoba、profile | 固定框架与3上游样本 | E5 | 受审 Schema组件有限，回调不确定需读回，不是所有插件兼容 | 配置模块可执行代码 |
| TS-019 YAML/JSON/TOML无损编辑/原子写/备份 | 部分实现，受限文本模式实跑 | 配置页离线编辑 | `config_files.rs`、`ConfigArchive`、CAS | Win x64子集 | E5 | 8 KiB、不是通用格式化 AST 编辑；动态修改仍需重启/上游判断 | 异常提交与备份敏感数据 |
| TS-020 Redis/Valkey状态、读写/TTL/RDB/AOF | 部分实现 | `InstanceDatabaseView.vue` | `OwnedDatabase`、redis admin/write | Win私有Redis 8.12.1 | E2/E6 | 有界读取/已有String改删；RDB停机保存；生产AOF/Valkey/外部TLS未做 | 断电写丢失、跨库提交不确定 |
| TS-021 SQLite/WAL/LevelDB安全访问 | 部分实现 | 同页 | `sqlite_data.rs`、`leveldb.rs` | Windows SQLite，其他拒；锁源码Unix | E6 | 无 SQLite 任意写、无 LevelDB 查询/快照 | 锁探测不代表持续独占 |
| TS-022 进程/账号/插件统计/运行历史 | 部分实现 | 概览/历史 | `read_instance_metrics`、`resource_history.rs`、Bridge | Win实测；Unix局部不全 | E3/E4/E6 | 短保留/缺采样/账号未真实登录；不是无限期总计 | 误解释缺失或缓存ready |
| TS-023 备份/恢复/迁移/预览/排除凭据/回滚 | 部分实现 | `BackupsView.vue` | `maintenance_backup.rs`、`SqliteArchive` | Win单SQLite | E6 | 不是全实例/加密/跨机器迁移，敏感源字节不自动排除 | 备份并不构成整机恢复策略 |
| TS-024 端口/诊断/修复/脱敏导出 | 部分实现 | `DiagnosticsView.vue` | `instance_diagnostics`、`repair_diagnostic` | Win修复；多平台只读源码 | E6 | 一种自动端口修复，网络/native深诊断unknown | 对未知信息过度确信 |
| TS-025 计划任务、时区/DST、错过/互斥 | 部分实现 | `SchedulesView.vue` | `schedules.rs`、持久 dispatch | owner定时；Win备份 | E6 | 固定偏移、无IANA/DST/更新检查；关闭owner不执行 | 停机窗口与外部依赖 |
| TS-026 多主机、远端路径/认证/恢复 | 部分实现 | `RemoteHostsView.vue` | service Remote、DesktopRemoteTransport | 双真HTTPS Win | E7 | 只读、桌面轮询不含文件页、启动声明/凭据不持久 | 主机代际/证书配置与授权范围 |
| TS-027 多用户RBAC/实例模块/轮换/审计 | 部分实现 | `UsersAuditView.vue` | `remote.rs`、`Auth::authorize/current` | HTTPS三角色+本机管理 | E7 | 无远端写/OS vault/防篡改日志；公网未加固验证 | 共用 OS用户与审计权限 |
| TS-028 单API、SDK、capability/幂等/游标/契约 | 部分实现，有广泛历史回归 | 所有 transport/能力 gate | `Service::dispatch`、SDK、OpenAPI/freeze | 同源/本机/远端子集 | E1–E10；本轮check单列 | 并行新增字段曾短暂漂移，21:06 与 21:44 复查均已解除；不是所有响应都实测 | 更新必须同步多层边界 |
| TS-029 桌面托盘/通知/自启/路径选择 | 部分实现 | `AppShell.vue`、设置/托盘 | desktop main/shell/windows_shell | Windows x64；Unix原生动作降级 | E10；桌面单测 | 通知/自启未做；选择器/三种关窗偏好未全实操 | 程序关闭与后台owner有歧义 |
| TS-030 自动更新/签名/防回退/迁移/回滚 | 部分实现；在线应用不支持 | `UpdatesView.vue` | CLI `update.rs`/verify_files | 真实PE本地验签；跨平台源码 | E7/E10 | 校验不下载/替换/回滚，无生产公钥或更新服务 | 手动floor/信任输入依赖操作者 |
| TS-031 Win安装/ZIP/迁移/卸载保留 | 部分实现+干净机外部条件阻塞 | 打包制品 | package_windows、NSIS overlay | Win x64ZIP子集；ARM不支持包 | E10 | NSIS生成/载荷通过但未执行；跨卷/升级/卸载未验 | 不能以程序/数据分离替代安装验收 |
| TS-032 macOS/Linux桌面及Linux Headless | 外部条件阻塞，部署/打包部分源码 | 共享Vue | Tauri/headless build、package_headless | 原生Mac/Linux/ARM无结果 | 配方+WindowsHeadless E7/E10 | GNU CI未触发，完整musl交叉失败，桌面无发行流水线 | ABI/共享库/签名未闭环 |
| TS-033 双语/键盘/移动/降级/真实联调 | 部分实现，有设计与少数实机流程 | 正式Vue/i18n/组件 | SDK与能力矩阵 | WinWebView2/Edge；其它浏览器未验 | E10、Vue 24 tests历史 | 不是所有页/移动设备/WKWebView/WebKitGTK验证 | 各transport路径与视觉性能差异 |
| TS-034 目录分离/凭据/升级兼容/路径下载安全 | 部分实现，安全子集实跑 | 环境/设置/诊断 | SecureRoot/ProjectRoot/迁移/download | Win原生；Unix源码未全验 | E1/E2/E3/E7 | 长期秘密未vault化；备份可能含敏感值；跨身份/跨卷缺证 | 权限与数据保留重要发布门槛 |
| TS-035 测试/SBOM/NOTICE/校验签名/离线/发布授权 | 部分实现+发行授权阻塞 | About/许可文档 | 锁/CI/manifest/CLI/release inventory | 本地检查与Win证据 | E1–E10和留存命令 | SBOM不完整、CI远端未触发、发布身份/漏洞/再发行未闭环 | 不能把开发归档分发给公众 |

## 并行改动与文档一致性

审计时工作区在变：出现 `framework/managed_launch.rs`、`managed_bootstrap.mjs`、`runtime/launch_storage.rs`、`core/managed_launch.rs`、`manifests/frameworks/launch-pins.json` 和 ADR 0015，默认启动从全面门禁改为 Win x64 的固定 profile。后端、新创建页和概览、OpenAPI/生成物也陆续更新。此审计没有改这些文件，没有承接新开发或为其签署验收。

| 比较对象 | 所见差异 / 正确解读 |
| --- | --- |
| `docs/acceptance/phase-10.md`、PRD、GUI能力、开发状态与源码 | 旧文档称默认启动及私有数据库/浏览器配置未贯通；当前源码存在真实、受限默认启动和 `managedLaunch` 计划，安装仍不自动启动且 `complete:false`。应更新开发方记录，但未经新版 E2E 不能反向把原阶段改成已验收。 |
| `framework::ExecutionProfile.verified` | 代码值 true 是实现者的批准标志，非报告测试证据；版本/平台/摘要验证能明确拒绝其他输入，不能保证运行时健康和重启行为。 |
| `continued-framework-defaults-first.log` | 新生产默认 TRSS 路径曾失败，`FRAMEWORK_INITIALIZATION_FAILED`，ReferenceError 缺 `Bot`，后续代码/二进制已变化。此为真实观察过的问题，不是一个永久「当前必失败」断言。 |
| `continued-framework-defaults-second.log` | 断言把认证 Redis 成功状态 `online` 错预期为 `ready`；记录了真实请求，但这个失败本身是试验断言与现有契约不符，不应定性为 Redis 实现失效。后续试验定义已修正。 |
| `continued-trss-defaults.log` | 2026-12-08 21:10 的单框架留存日志走完 TRSS 初始化、Bridge 就绪、external 重启、新会话、停机 RDB 与清理；没有记录总退出码。可支持 TRSS 单框架子集，不能外推 Miao、双框架、GUI 或干净机。 |
| `continued-miao-defaults*.log` | 首轮在文件共享/清理环节失败，重试以 `TOOL_TIMEOUT` 结束；Miao 默认启动尚无本轮通过证据。不得把它写成全部 Miao 路径已失败或已验收。 |
| `node scripts/contracts.mjs --check`（本审计） | 首次观察 `schemas/instance-process.schema.json` 与 v1 freeze 不符；非schema无效或网络故障。本审计不generate/freeze/修复。开发方更新后 21:06:30 复核退出0，审计截点 21:44:37 再次退出0，均为34契约、226 DTO、113操作无漂移；不把已解除的临时漂移继续定性为当前发行缺陷。 |
| `apps/desktop/ui`、`service/phase01.html`、`docs/ARCHITECTURE.md` | 源文件保留的是早期开发页，正式配置/headless build用 `apps/frontend/dist`。架构文档前文已描述正式Vue，末段仍称Tauri/Server用开发页，属文档内矛盾；以当前配置/生成/制品为准，不以旧段或源文件存在臆测。 |
| 临时测试目录、poC与上游 probe | `tests/phase00`、`dev-probes`、fixture、模拟挑战、AOF/原生模块试验有验证价值，但从定义和生产路由区分；不是正式登录、更新或全部原生模块安装功能。 |

最终源码/契约截点与并行新日志在 [16](16-审计方法与源码证据索引.md) 统一，避免因读到中间日志先报成功或因后续修正抹掉失败。原始日志可能含本机路径，不复制到报告；仅摘取安全状态、测试函数与仓库相对文件名。

## 未完成标记与 ignored 审计

本轮扫描 Rust、TS、Vue、MJS、Python、清单、CI 的 `TODO/FIXME/todo!/unimplemented!/stub/placeholder/planned/unsupported/mock/ignore/skip`，按可达上下文核查。未见用可达 `todo!` 或空 handler 把生产成功响应伪造为已实现；大量 `unsupported` 是故意提供安全降级，UI placeholder 是输入提示而不是后端固定值。`packages/mock` 与 fixture 明确用于开发/测试；正式 frontend factory 无自动 mock 回退。开发测试 SHA任务有 feature/显式开关，不代表后台下载假进度。

源中有 **20 个显式 Rust ignored 定义：主 workspace 19、桌面 1**，不是20条失败，也不是20条通过：

| 文件 / 数量 | 分类与必要前提 |
| --- | --- |
| `crates/framework/tests/native.rs` / 5 | Git只读、真实checkout、候选锁、冻结依赖、运行后源码不变；需审批工具/联网/隔离样本。候选锁解析不是生产随意更新功能。 |
| `crates/framework/tests/plugins_native.rs` / 1 | 固定插件真Git/loader/停机事务，需两个固定框架与工具。 |
| `crates/framework/src/dependencies/tests.rs` / 2 | 官方 registry真实包、冻结离线测试，不等于所有项目依赖；精确包和工具前提。 |
| `crates/framework/src/native_lifecycle.rs` / 2 | 原生两框架独立试验；一条明确为已知失败的 Miao npm/PM2 handoff探针，不能隐藏它或当新适配已验。 |
| `crates/framework/src/native_runtime.rs` / 1 | 准备真实受审运行环境供原生探针。 |
| `crates/runtime/src/native_tests.rs` / 3 | 外部浏览器、受管浏览器、五归档安装离线/回滚；部分留存已另行实跑，不可把默认ignored算通过。 |
| `crates/core/tests/runtime_native.rs` / 1 | 明确 Node 绝对路径的外部环境验权。 |
| `crates/core/tests/bridge_upstream.rs` / 1 | 两固定上游+私有库/Bridge、无真实账号。 |
| `crates/core/src/redis_admin.rs` / 1 | 私有Redis有界值/RDB原生测试。 |
| `crates/supervisor/tests/native.rs` / 1；`core/src/lifecycle.rs` / 1 | 内部真实子进程入口，由父测试明确调用；不可重复计作独立通过项目。 |
| `apps/desktop/src/remote/tests.rs` / 1 | 双HTTPS生产owner与私有CA，历史单独实跑，不是WebView页面交互验收。 |

原生测试所需环境未满足的还会有平台条件编译/显式前置检查；CI配置存在不代替触发结果。某些「0 passed」是 filter 子测试无匹配或 doc test，没有业务验证价值。根 `pnpm test` 也不会自动执行每个 `.py`、所有 native ignored、新版框架 E2E 或人工 GUI旅程。

## 发行、缺环境与技术债

| 优先级 | 不能跳过的事项 | 为什么 / 所需证据 |
| --- | --- | --- |
| P0 当前一致性与核心路径 | 固定快照、新版默认框架初始化/重启/停止/再启与清理 | 契约临时 drift 已解除；TRSS 单框架留存走通，Miao 仍 `TOOL_TIMEOUT`。一致性检查需保持，新版健康不能借旧测试入口或二进制认证；原开发机可重跑但非干净机。 |
| P0 发布信任、许可与授权 | 项目发布身份、逐产物NOTICE/SBOM、已授权漏洞库、生产签名与包级供应链审查 | 运行资产全部 `redistributionAllowed=false`，开发key和本地哈希不等于公众发布权，未查出漏洞不等于没有漏洞。 |
| P0 安装/升级/卸载安全 | 干净Win x64普通账户、WebView2/VC Runtime条件、安装目录、升级schema、卸载留存、重装读回 | NSIS生成和PE提取不能证明安装器交互、权限与生产数据保留，必须新VM/实体普通账户。不能用用户正式Yunzai做测试。 |
| P1 功能真实缺口 | 运行模式全路径、Unix/ARM资产、账号登录、通用依赖native、市场来源、框架选版、全实例备份/迁移、更新应用/回滚 | 不全由缺新Windows机器导致，其中很多没有实现；换台电脑不能补功能。 |
| P1 平台验证 | LinuxGNU/ARM、musl、Mac双架构、WebView、Valkey、PTY/组回收、签名/公证 | 多项尚无原生产物或资产，必须独立原生runner。交叉编译只能证明源码/工具链部分可用。 |
| P1 数据与权限韧性 | 断电/owner崩溃、第二用户ACL、跨卷、未知清理、缓存/快照保留 | 已有fixture故障、SQL补偿和Job回收只覆盖子集；跨层事务并非同一原子提交。 |
| P2 体验/维护 | 全页面与真实终端GUI，系统通知/自启、长期告警、性能和容量，精简路由与重复网络层 | 源码单writer/定时循环、事件回读、多层协议同步、版本固定与内存patch维护成本；没有大型多实例吞吐或OS负载数据。 |

**Windows x64 测试版条件**：已有专用内部未签名ZIP试验路径，不具备独立公开测试版就绪结论；至少需固定提交/源码快照、所有新门禁通过、明示限制、签名/来源及许可批准、明确系统前提和安装/数据保留方案。Windows ARM64 没有包或运行资产证据；macOS/Linux原生同样不能宣布支持。缺新Windows环境阻塞的是干净安装/升级/卸载、首次前置依赖和第二身份/跨卷；不应把真实未实现的功能统称「只是没测试」。

---

# 15 · 第三方依赖、固定资源与维护责任

**给项目所有者。** 月见不自带整个 Yunzai 社区的软件，也不拥有第三方插件或浏览器的发行许可。软件构建使用自己的锁文件；机器人环境和框架走另一组受审版本。下载的是上游真实对象，清单多数静态内置，必须由月见维护者复审后随版本更新。许可标签只是入口，不能代替每个组件和 DLL 的再发行判断。

## 管理器构建依赖

| 生态 / 依据 | 实际选型、版本边界与来源 | 维护/许可证据边界 |
| --- | --- | --- |
| Rust 主 workspace | `Cargo.toml` + `Cargo.lock`；Rust `1.100.0`、Tokio/Axum/SQLx 0.8.6/Serde/reqwest+rustls、tracing、Ed25519/HMAC/SHA 与平台系统API。正常解析源为 crates.io registry，锁载精确版本及checksum；不把manifest宽范围当实际版本。 | Rust stable pin 与迁移/ABI需要月见维护。SQLx/SQLite native、ring/crypto构建、tokio/rustls版本和对应crate许可证按锁/目标审查。并未完成全量安全漏洞查询。 |
| 独立 Desktop | `apps/desktop/Cargo.toml`、独立 `Cargo.lock`，Tauri `=2.13.0`、tauri-build `=2.8.0`、reqwest `=0.12.28` 等显式固定；WebView运行库由目标OS提供。 | 桌面不在根workspace测试总数里；依赖可能重复版本，需分别编译/审计。WebView2、WKWebView、WebKitGTK不是 Rust crate lock 能覆盖的系统物料。 |
| 前端/SDK/类型 | `package.json`、`pnpm-lock.yaml`、各 package.json 与 `pnpm-workspace.yaml`；Vue 3/TS/Vite、Pinia、Vue Router、xterm（Fit/Search）、测试与Schema工具。开发 Node `24.6.0`、pnpm `11.25.0`。 | `scripts/release_inventory.py::{cargo_packages,frontend_packages,inventory}` 取许可元数据、scope 标记，产出的 447组件历史清单明确 `incomplete`，build/dev图及前端依赖图不是最终嵌入字节清单。不能直接当最终NOTICE或未受影响漏洞结论。 |
| Bridge/Guoba | `packages/manager-bridge` 自有运行时实现，bundle在Rust内嵌；依赖协议/框架loader、已审上下文。没有把Guoba原源码当内置执行器。 | 框架/插件保持上游源对象；使用其support回调为真实运行，标签兼容不等于再发行许可。 |

本章不会把上游版本网页当最新推荐版本。精确传递依赖应读两份Cargo.lock、pnpm-lock和目标制品SBOM；现有 `docs/THIRD_PARTY_LICENSES.md`、`docs/LICENSES/NOTICE.md` 是评审清单，不是签发许可。未遍历安装机的全局模块或访问用户真实插件。

## 当前五个受审运行环境对象

生产 `crates/runtime/src/catalog.rs` 读取签名封装 `manifests/runtimes/catalog.json` 与内置 `trust.json`；下面信息来自可读副本 `reviewed-manifests.json`，不是拿可读JSON替代验签。`reviewedAt` 对应 2026-12-08。前四个二进制对象为 Windows x64（Node、MinGit、Redis、CfT），pnpm为 `any/any/node` JS包，全部 `publisherSignature:null`、`mirrors:[]`、`redistributionAllowed:false`，不得随测试包分发。

| 固定资源 | 真正下载地址 | 字节 / SHA-256 | 上游身份与校验来源 |
| --- | --- | --- | --- |
| Node `24.14.1` ZIP | `https://nodejs.org/dist/v24.14.1/node-v24.14.1-win-x64.zip` | 36,358,527 / `6e50ce5498c0cebc20fd39ab3ff5df836ed2f8a31aa093cecad8497cff126d70` | tag `v24.14.1`；官方 `SHASUMS256.txt`。未做产品側OpenPGP身份独立闭环。MIT及随包第三方许可，文件 `LICENSE`。 |
| MinGit `2.56.1.windows.2` | `https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip` | 52,686,313 / `e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28` | `730154c22e58a84361cf27e1c3a7fdfaee756f69`；GitHub release资产摘要。Git GPL-2.0-only，程序/运行库另审。 |
| pnpm `10.32.1` | `https://registry.npmjs.org/pnpm/-/pnpm-10.32.1.tgz` | 4,534,444 / `9b943b94bc8f55efb993aad8e44b538e6b091e60a9e4a944dcde869855f233e3` | `eaae772717d3d36903960af125a2a2ff9d34fe09`；registry SHA-512 SRI后本地测SHA-256，SRI精确值在清单。MIT与bundled组件。需要已选Node，不是pnpm exe。 |
| redis-windows `8.12.1` MSYS2无服务包 | `https://github.com/redis-windows/redis-windows/releases/download/8.12.1/Redis-8.12.1-Windows-x64-msys2.zip` | 16,071,001 / `4483fe095a9c72f1f2cded83e219a35e24d54edd2b5e36b25474823b5ba92723` | 包装revision `f6a763819d0fac4ea8dafcb6aee4f12eff0781a6`；release SHA-256。Redis内核与MSYS2/OpenSSL/GCC DLL分别审，不以包装仓库许可覆盖。 |
| CfT headless shell `158.0.8127.107` | `https://storage.googleapis.com/chrome-for-testing-public/158.0.8127.107/win64/chrome-headless-shell-win64.zip` | 129,064,493 / `8d16d67cab7cd6a45a90af8cb56446c02afad7e5d6f2e3741f026054607b7de8` | Chromium revision `1727472`、Google清单/对象响应依据，本地受审SHA-256不是上游公布的SHA或签名。`ABOUT/LICENSE.headless_shell`与浏览器/三方组件另审。 |

**Windows Redis 结论**：代码真正使用 `redis-windows/redis-windows`，不是Memurai、微软旧归档、Docker或WSL；这与 Yunzai-Bot.com 指向的社区构建方向吻合。`runtime/provider.rs`、`DatabaseStorage`/`OwnedDatabase` 只使用受审 server和随包DLL，不执行服务变体/第三方安装向导，实际无管理员权限RDB证据在 `docs/evidence/phase-00/runtime-windows.md` 与后续原生测试。没有证明全新无.NET主机或ARM/DLL/服务/AOF组合；当前安装器不随包提供这些文件。

资源核查与清单续期由月见维护者负责。`tests/phase02/runtime_catalog_review.py` 是显式重新审核/签开发清单，不是下载成功后自动给陌生包签名或自动升级；生产公钥、撤销/轮换与逐归档再发行尚未闭环。

### Unix和其它候选不是已支持资产

`runtime/catalog.rs` 为 Valkey留来源白名单（GitHub官方），但当前可安装清单无Valkey。Phase 00独立审核 Valkey `9.2.1`、BSD-3-Clause，Ubuntu jammy/noble x86-64/arm64对象在 `https://valkey.io/download/releases/v9-2-1/`，官网/源码 `https://valkey.io/download/`、`https://github.com/valkey-io/valkey/releases/tag/9.2.1`；官方归档校验与ELF检查通过，jammy x64涉及loader、glibc、libm、OpenSSL 3和server的libsystemd。不是原生运行、musl/macOS构建或月见安装器。代码未创建/发布自行维护的Tsukimi-Runtimes仓库，没有可分发的Unix Git/Valkey产物。

Edge、稳定Chrome、Chromium、字体和FFmpeg仅存在系统候选或单项health；没有其便携下载资源。CfT JSON `googlechromelabs.github.io/chrome-for-testing/known-good-versions-with-downloads.json` 和 `last-known-good-versions-with-downloads.json` 是清单核查/网络探测入口，不是动态自动选择版本；UI输入镜像示例不是实际下载源。完整来源路由与固定network probe见 [10](10-网络代理与镜像源.md)。

## 框架、必需插件和原生补件

| 对象 / 地址 | 固定commit/tag与校验 | 许可/维护责任 |
| --- | --- | --- |
| TRSS-Yunzai / `https://github.com/TimeRainStarSky/Yunzai.git` | main / 3.1.3 / `d94cb7f884b13206649b48701b1a9a5d47a2e2f4`；Git实际FETCH_HEAD与HEAD，默认启动关键文件另验SHA-256 pins。 | 上游GPL v3文本；月见负责adapter、冻结lock和preload的逐版本实测，所有伴随资源/模块单独审。 |
| Miao-Yunzai / `https://github.com/yoimiya-kokomi/Miao-Yunzai.git` | master / 3.1.3 / `de0971381cc168038e740559be28cf354acf6985`。 | 同上，不复制进月见发行物；安装按用户许可从上游检出。 |
| 必需miao-plugin / `https://github.com/yoimiya-kokomi/miao-plugin.git` | `7eb13927ec6cc9b3d55516a61adfcd5de353656f`，package 2.3.3；上游日志的2.5.20不作为版本身份。 | MIT文本，素材/依赖/数据另审；框架必需路径和市场禁检出的体积限制不同。 |
| 两份月见审核冻结lock | `manifests/frameworks/candidates/trss-pnpm10-lock.yaml`：`1681495e8dbd6680163bc960c537cd4a27c80ccf69680f9e390ff87e53c767f3`；Miao同目录lock：`b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76`。 | 原上游缺pin/lock，因此月见维护者为当前profile解析/审查；禁脚本，官方registry，实际Node24.14.1/pnpm10.32.1。不是许可授权或所有未来升级支持。 |
| Miao sqlite3 `6.0.1` 单项补件 | `https://github.com/TryGhost/node-sqlite3/releases/download/v6.0.1/sqlite3-v6.0.1-napi-v6-win32-x64.tar.gz`；1,049,180字节，归档SHA-256 `e0bbbb6e43b45378e6d6e2c5cc096e61e4c8932dbc2d2c9c08b8e3aaa80c9adf`；`.node` 1,980,416字节，`5e1d1275e126c3fc584bcf5752fbf747bff89454bfcf8bc76c982b24e7815057`。 | `framework/src/native_addon.rs::SQLITE` 标BSD-3-Clause，包元数据/独立ABI探针再验证。无node-gyp或系统工具链安装，不代表通用原生模块。 |

## 插件市场与配置兼容的全部来源

市场只有 `manifests/plugins/catalog.json` 的四项，固定版本/许可blob/框架标签都由月见维护；没有Guoba索引或社区动态同步；上游作者负责插件代码而非月见清单更新。

| ID / 来源 | pin/版本 | 可检出 / 再发行 |
| --- | --- | --- |
| `guoba-plugin`：`https://github.com/guoba-yunzai/guoba-plugin.git` | `eab9cb27c0a4af105307568a84fee33ba6413b95` / 1.4.2 / GPL-3.0-or-later | 已审miao范围可检出；不可随包再发行。 |
| `planet-plugin`：`https://github.com/wq154/planet-plugin.git` | `1889eaf3c96cb886fb91c064a2d663e6ac528135` 或 `cbc89caf859843489a5fe988c1fdec60cd809890` / 两个1.0.0 / MIT | miao/trss可检出，有限更新回滚真实测试；再发行未准。 |
| `miao-plugin`：上述伴随仓库 | 上述commit / 2.3.3 / MIT | 市场因tree体积禁检出；框架必需安装另路；不打包。 |
| `trss-qqbot`：`https://github.com/TimeRainStarSky/Yunzai-QQBot-Plugin.git` | `8aafca2d1db32d97271503b0c1d3265d99312f2e` / version null | 根/package许可未核实，禁止市场检出和再发行。 |
| 配置测试补充：`https://github.com/TimeRainStarSky/Yunzai-Guoba-Plugin` | `22f78a71b1d7ed2542be76aa464d3b42fc0f8bed` / 1.3.1 / GPL-3.0-or-later | `guoba-compat.json` 审核样本，不是第五项可安装市场数据；同类与miao-plugin已审Schema子集见 [07](07-依赖与配置管理.md)。 |

适配器 `manifests/adapters/phase04.json` 有四条框架范围记录：TRSS内置 `plugins/adapter/OneBotv11.js`（根pin/GPL）、`https://github.com/TimeRainStarSky/Yunzai-ICQQ-Plugin` / `27e1e430beb8157b81db007347ed278e4d63e920`、上述QQBot固定plugin、Miao本体 `lib/bot.js`（Miao pin/GPL）。后两外置TRSS plugin缺根许可审查，ICQQ/npm客户端另有许可；这是Bridge识别/观测元数据，不是已安装全部适配器或真实登录支持。源码与账号能力见 [08](08-Bridge与机器人账号.md)。

## 打包工具和CI第三方

`apps/desktop/scripts/stage_windows_nsis.py::TOOL_PINS` 保存逐包SHA-256，真实使用固定 `@tauri-apps/cli` 2.13.0、Windows x64 native bundler、NSIS 3.13、`nsis-tauri-utils` 0.6.1。`.github/workflows/phase-07.yml` 的地址：

- `https://registry.npmjs.org/@tauri-apps/cli/-/cli-2.13.0.tgz`
- `https://registry.npmjs.org/@tauri-apps/cli-win32-x64-msvc/-/cli-win32-x64-msvc-2.13.0.tgz`
- `https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip`
- `https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.6.1/nsis_tauri_utils.zip`

打包工具与其许可证和安装包是否含工具各自审核；有摘要不等于得再发行许可。CI用GitHub Actions checkout/setup-node/setup-python、pnpm/action-setup、upload-artifact，按workflow版本标签固定，不是不可变完整SHA。Phase 01 Linux构建环境配方用 `sudo apt-get` 装WebKitGTK开发库等，**仅构建runner依赖**，不是产品执行系统包管理器或本审计安装任何软件。Windows程序、Mac/WebKit运行库、Linux发行版系统动态库都是独立支持前提，详见 [12](12-跨平台构建与发行.md)。

最终发布前对每个实际target/feature/bundle生成制品级来源、每份归档许可/NOTICE和漏洞审查证据，再由已授权发布者批准。当前代码没有自动下载/公开再发行所有资源，也没有正式签名服务；无依据推断后续源地址或哈希。

---

# 16 · 审计方法与源码证据索引

## 方法、截点与非行为保证

2026-12-08，针对该工作区的源码级审计。`git status --short --branch` 为 `No commits yet on master`，原始业务与文件全部未跟踪，没有可用HEAD/提交差异可证明审计归因。沿本机GUI/SDK→Service→Engine→provider/supervisor/SQLite、浏览器同源与远端、Node Bridge/Guoba各链读取，核对实际manifest、冻结接口、锁、构建脚本和测试定义；不把已有设计文档作为功能证明。

工作区同时有开发方改动，因而要区分历史基线、新源码、新试验与本次检查。本次新增和调整的内容只位于 `docs/internal/technical-audit/` 与根简报，不修改业务、现有架构、冻结接口、测试或历史报告，不调用正式发布、不安装/提权/改PATH、不启动用户项目或执行破坏性测试。读目录权限受工具沙盒限制时，使用明确的仅工作区只读访问授权；不通过其它工具绕过限制。报告只记录仓库相对路径、函数/结构体、公开上游对象和安全摘要，不复制真实用户名、账号、Token、口令、TLS/签名私钥或原始本机日志。

**阅读口径**：文中 `core/foo.rs` 等模块简写分别为 `crates/core/src/foo.rs`、`crates/framework/src/foo.rs`、`crates/runtime/src/foo.rs`、`crates/network/src/foo.rs`、`crates/service/src/foo.rs`、`crates/local/src/foo.rs` 或 `crates/supervisor/src/foo.rs`。重要位置以函数/结构体为主，行号对截点版本有效，不因并行改动强行固定旧行号。所有者阅读各章；开发者用下表的完整源码路径定位。

## 模块覆盖定位表

| 源码范围 | 已核对的实现与入口 | 对应章节 |
| --- | --- | --- |
| `Cargo.toml`、`Cargo.lock`、`apps/desktop/Cargo.toml`、独立锁、`package.json`、`pnpm-lock.yaml` | 所有workspace成员、features、版本与生成/构建脚本；桌面排除主workspace | 01/12/15 |
| `apps/{daemon,server,cli}/src/main.rs`、`apps/desktop/src/{main,shell,windows_shell,remote}.rs` | Desktop窗口/托盘/原生动作、API转发、owner停止收据、CLI健康/验签及远端隔离 | 01/02/11/12/13 |
| `crates/local/src/{lib,windows,unix}.rs` | `resolve_root`、`ensure_daemon`、`LocalOwner`、发现/锁/IPC帧、平台ACL/UID/PID、起Daemon | 01/02/11/13 |
| `crates/service/src/{lib,web,auth,tls,remote,web_assets}.rs`、`build.rs` | `Service::dispatch`、`Auth`、精确origin/CSRF、TLS、Remote/RBAC/host、事件WS与正式Vue内嵌 | 01/02/09/11/12 |
| `crates/core/src/{lib,reads,writes,model,layout,tasks}.rs`、`migrations/` | `Engine`、迁移/备份、设置、任务与事件幂等、资源互斥、恢复、退出 | 01/02/10/13/14 |
| `crates/core/src/{runtimes,instances,instance_types}.rs` | runtime清单/API/绑定/任务进度，inspect/import/plan/install/forget、实例配置 | 03/04/10 |
| `crates/core/src/{lifecycle,instance_logs,managed_launch}.rs` | `reserve_start`、`spawn_reserved`、`finish_session`、`recover_instances`、`read_process`、UTF-8日志/CAS/租约、收据认证 | 05/09/11/13 |
| `crates/supervisor/src/{lib,windows,unix}.rs` | `LaunchSpec`/`ManagedProcess`、Job/ConPTY、PTY/进程组、身份、资源与清理 | 05/09 |
| `crates/framework/src/{types,inspect,install,git,managed_launch,managed_bootstrap}.rs`（bootstrap为 `.mjs`） | registry/固定来源、`inspect_project`、`create_install_plan`、checkout/frozen、版本/profile与受审内存适配 | 04/05/15 |
| `crates/framework/src/{project,project_windows,project_unix,plugins,dependencies,native_addon}.rs`、`sqlite_probe.cjs` | `ProjectRoot`、目录身份/事务、市场plan/apply、SHA-512冻结依赖、单项sqlite补件 | 04/06/07/11 |
| `crates/framework/src/{native_runtime,native_lifecycle}.rs`、`tests/` | 被标ignored的原生上游/PM2/handoff/候选锁，不能当产品模拟实现 | 04/05/14 |
| `crates/runtime/src/{catalog,requirements,platform,provider,provider_windows,provider_unix,manager,archive,types}.rs` | 签名/版本/OS目标、host/外部候选、provider health、runtime代际、安全解压、离线 | 03/10/12/15 |
| `crates/runtime/src/{storage,storage_windows,storage_unix,database_storage,launch_storage,bridge_artifact,config_archive,instance_sqlite_archive}.rs` | 私有文件边界、Redis、启动会话树、Bridge内嵌副本、配置及SQLite快照存储 | 03/05/07/08/09/13 |
| `crates/network/src/{lib,model,proxy,cache,error}.rs`、`tests.rs`、`examples/` | `Downloader`、policy/routes、完整性/续传、缓存、分类及真实协议测试；examples不是生产更新器 | 10/11 |
| `crates/core/src/{bridge,bridge_manager,bridge_guoba,config_files,project_operations}.rs` | `Bridge`、会话/账号/挑战边界、可选安装/版本/历史、Guoba grant及save确定性、profile/文本 | 06/07/08/11 |
| `crates/core/src/{instance_database,redis_admin,redis_write,sqlite_data,leveldb,maintenance_backup}.rs` | 受管Redis/受限值/CAS、SQLite/WAL/快照、LevelDB锁观察；无通用数据库shell | 09/11/13 |
| `crates/core/src/{resource_history,schedules,diagnostics}.rs` | OS/Bridge样本、聚合/缺失、定时dispatch/错过/时区、诊断与单项修复 | 09/13 |
| `apps/frontend/src/{App.vue,main.ts,router,stores,transport}`、全部 `views/`、`components/`、`i18n/`、样式与 `tests/` | 所有页面入口与真实生成方法/能力gate、登录/重连/任务/通知、xterm与动态表单；UI不可用项不是实现 | 各功能章/11/14 |
| `packages/{sdk,types,manager-bridge,mock}` | SDK transport/stream/watch、生成DTO、Node Bridge/Guoba bundle、显式开发Mock；检查生产入口不回退mock | 01/06/07/08/11/14 |
| `schemas/`、`scripts/{contracts,contract-schema,dev-mock,dev-owner,release_inventory,package_headless}.mjs`（部分为 `.py`） | 全34 contract targets与冻结记录、SDK/types/Mock、生产和开发边界、构建/许可清单 | 01/11/12/14/15 |
| `manifests/{runtimes,frameworks,plugins,adapters}`、五workflow、desktop打包/overlay、`distribution/` | 全部来源/pin/授权、候选lock/launch pins、打包工具/静态载荷/CI/部署样例 | 03/04/06/08/12/15 |
| `tests/phase00` 至 `tests/phase10`、crate单元/集成及desktop/frontend测试 | 测试定义、平台过滤、fixture/native前提、raw结果范围、skip/ignored 分类 | 各章/14 |

目录清单统计的一次截点：排除node_modules、target、dist、生成WebView文件、日志/图片/二进制及候选大lock，只统计版本化结构下的源码/配置/文档入口；`crates 122`、`apps 120`、`packages 27`、`schemas 35`（含freeze）、`manifests 10`、`scripts 7`、`tests 103`、`.github 5`、`distribution 3`，合计432个文件索引。候选lock、主/桌面锁、manifest与已有证据另行阅读，不在此统计内。这个数不是全部功能、总代码行或完成率，也不证明每行不存在缺陷。

## 验证结果记录

| 范围 | 证据级别与结果 |
| --- | --- |
| 本轮源码/配置/调用链/标记扫描 | 已执行只读核查；已沿前述模块区分真实、拒绝、开发与测试入口，没有改业务文件。重要路径核对函数与结构体，不把API名称推断成实现。 |
| 本轮 `node scripts/contracts.mjs --check` | 实际执行，首次退出1：`instance-process.schema.json` 与已批准freeze漂移；未自动generate/freeze。开发方更新后 21:06:30 第二次退出0，审计截点 21:44:37 再次退出0：均为34契约、226 DTO、113操作无漂移。保留第一次观察，不报告为仍在发生的错误。 |
| 历史fmt/Clippy/cargo/pnpm检查 | `docs/INTEGRATION_TEST_REPORT.md` 记录Rust142/19 ignored、桌面3/1 native另跑、Node86、Vue24及相关命令；不是本审计重跑、不是本截点新代码的通过数。 |
| 新增默认启动试验 | 仅核对工作区中 `target/phase10-evidence/continued-*` 安全摘要、对应定义和源码；曾观察初始化ReferenceError与断言契约差异，后续修订不删除失败证据。最新留存中，`continued-trss-defaults.log`（21:10）走完 TRSS 单框架初始化、Bridge、external 重启、停机 RDB 和清理，但未记录总退出码；`continued-miao-defaults-retry.log`（21:17）以 `TOOL_TIMEOUT` 结束。前者只支持 TRSS 子集，后者不能判 Miao 通过；不累计首/二/三次为通过总数。 |
| 开发方工作区测试留存 | `continued-workspace-tests.log` 有多组 `test result: ok`、0 failed 和若干 ignored；`continued-js-tests-reviewed.log` 记录 5 个文件、24 项测试通过。它们是开发方留存而非本审计重跑，也不是新源码全链、GUI、安装器或跨平台验收；ignored 定义仍按本章单独分类。 |
| 本轮产品构建、主套件、native ignored、GUI、安装器、跨平台、账号或发布 | 未执行；本次只读范围且源码并行变化，不为产物赋予无证据的新状态。已给各章对应可重复命令/前提/成功判据；复验要用隔离数据与相匹配的源码/二进制。 |
| 文稿齐全、合并/链接/敏感字段 | 交付前核对报告集合、章节合并一致、Mermaid围栏与路径、公开引用与敏感模式；只校验/生成审计文稿，不更改业务。 |

## 复验所需命令与判据（未擅自执行）

在一致源码快照、现有已审核工具/缓存和独立普通用户数据根下，由开发/验收方运行：

```text
pnpm contracts:check
cargo +stable fmt --all -- --check
cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo +stable test --locked --offline --workspace --all-features
cargo +stable fmt --manifest-path apps/desktop/Cargo.toml --all -- --check
cargo +stable clippy --locked --offline --manifest-path apps/desktop/Cargo.toml --all-targets --all-features -- -D warnings
cargo +stable test --locked --offline --manifest-path apps/desktop/Cargo.toml --all-features
pnpm lint
pnpm typecheck
pnpm test
pnpm build
```

新框架链复验用 `python -B -X utf8 tests/phase10/framework_defaults.py --help` 先核对所需参数与专用路径，再按现存定义传明确owner/缓存/父目录（不要未经确认在用户项目运行）；成功必须来自真实固定框架入口、初始化/登录提示、正确Node/Redis归属、上游重启意图、新会话、停止RDB与源码不变，不能只看任务202或测试脚本无异常。真实GUI发行包、Windows干净安装/升级/卸载、原生Linux/Mac/ARM、授权登录和生产签名各有独立前提，不能由这些命令批量宣告通过。
