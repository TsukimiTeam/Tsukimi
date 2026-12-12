# Tsukimi（月见）架构

2026-12-13 Windows 便携版沿用现有安装计划与本机 IPC。启动环境、导入项目的只读扫描和依赖操作分别选择所需的工具。Bridge 按完整源码摘要组合校验，见 [ADR 0027](decisions/0027-portable-instance-compatibility.md)。

2026-12-10 增量：保持单 owner/SDK 权限边界，新增后台固定安装要求元数据；前端 RouteViewport、任务 store、页面观察作用域和共享 dialog focus；构建候选与独立签名验收/发布分离。详见 [ADR 0026](decisions/0026-windows-release-and-navigation.md)。

Phase 00 冻结进程边界，Phase 01 建立正式 Cargo/pnpm workspace 单机基础，Phase 02 新增 network/runtime，Phase 03 接入 framework/supervisor、数据库、终端和文件事务，Phase 04 加入本地 Bridge，Phase 05 增加停机项目变更、离线配置和受限 Guoba 回调，Phase 06 把数据库数据、快照恢复、监控与诊断纳入同一 owner，Phase 07 增加显式 HTTPS 只读投影、桌面连接及发行校验入口。实际 v1 入口见 [OpenAPI](../schemas/openapi.json) 和[核心契约](../crates/core/CONTRACT.md)。未完成及平台受限能力仍按[需求追踪表](PRD.md)分别验收。

## 进程与依赖方向

```text
Vue 3 / TypeScript / Vite / xterm.js
    ├─ TS SDK → Tauri 2 桌面 transport → 当前用户 IPC ─┐
    └─ TS SDK → 浏览器 REST + WebSocket → Server ─────┤
                                                     ▼
                                    单一管理引擎 / 单一所有者
                                      ├─ SQLite、任务、事件、审计
                                      ├─ 文件、下载、运行环境与数据库 providers
                                      └─ 按实例的 supervisor → Yunzai 进程
                                                                    └─ 可选 Bridge
                                                       本地认证连接 ──→ 所有者
```

桌面只持有窗口、托盘和受限 OS UI 权限。Daemon 拥有本机管理目录及其中实例的业务状态与进程句柄。Headless Server 在独立模式承载同一引擎，兼任该数据根的 Daemon 角色。两种入口争用同一独占锁；同一数据根只允许一个 writer/supervisor。另一个入口只能通过既有所有者或返回明确冲突。Server 嵌入前端构建产物，运行管理器与运行某个 Yunzai 实例的依赖分别检测。

Rust stable、Tokio、Axum、Serde、SQLx + SQLite、reqwest + rustls、tracing 为后端基线。Rust 核心不引用 Tauri、GTK、WebKit。桌面专用依赖仅从桌面入口可达，Headless 目标独立构建并审计动态/传递依赖。前端使用 pnpm Workspace、生成的 TS SDK，桌面与 Web 共用业务对象和权限。锁文件、target/features 和原生测试结果共同定义兼容版本。

项目布局按需要启用 `apps/{desktop,daemon,server,frontend,cli}`、`crates/`、`packages/`、`manifests/`、`schemas/`、`tests/`、`scripts/` 和 CI。Rust 模块围绕 core/protocol、platform/supervisor/terminal、runtime/network/task、instance/framework、plugin/config/database、monitor/bridge/backup/storage/security/api 组织。JS 包职责为 manager-bridge、guoba-compat、sdk、types、开发 mock、ui。manifest 按框架、运行时、适配器、插件分组。按实际复杂度拆 crate。

安装用 GitHub 反代由当前用户 IPC 配置。维护者签名通报经 owner 验签后独立持久化，由同一实例调度器处理安装、启动前复核与停机隔离。双仓协作和恢复语义见 [ADR 0023](decisions/0023-install-relay-and-plugin-advisories.md)。

## 契约与所有权

| 边界 | 契约与失败语义 | 决策 |
| --- | --- | --- |
| Desktop / Web → 引擎 | 同一 v1 命令和权限，桌面本地发现鉴权、Web REST+WS。版本不兼容需显示原因 | [ADR 0001](decisions/0001-transport.md) |
| 引擎 → 实例 | desired、observed、Bridge 三个独立维度；以所有权、会话和意图判定停止/重启 | [ADR 0002](decisions/0002-lifecycle.md) |
| 引擎 → 存储/依赖 | 按所有者划分数据根和运行目录；按平台选择有证据的 provider | [ADR 0003](decisions/0003-storage-and-providers.md) |
| 引擎 ↔ Bridge | 运行在 Yunzai 中的轻量 TS 插件编译为目标 Node 可加载 JS，主动连接本地引擎；协议白名单、版本、实例/会话绑定 | [ADR 0001](decisions/0001-transport.md)、[ADR 0002](decisions/0002-lifecycle.md) |
| 引擎 → 实例数据与运维 | 仅经 local 授权；私有 Redis 会话、项目库路径身份、同一实例任务锁与确认；观测、操作预览和提交收据分开 | [ADR 0008](decisions/0008-data-operations.md) |
| 远端 → 同一 Server owner | 显式受信 HTTPS；只开放实例状态、脱敏事件和受限目录元数据。Host ID、会话、实例、模块同时校验；远端 admin 不是 `local` | [ADR 0009](decisions/0009-remote-and-distribution.md) |
| 发行材料 → 本机校验器 | 独立 Server CLI 验签/激活不下载；桌面有独立 Ed25519 渠道、签名配对及本机协调和启动。测试制品不能当生产签名 | [更新约定](../distribution/manager-updates.md) |

框架适配器解析目标源码/锁文件，描述启动和插件能力；runtime provider 解析/校验归档；database provider 区分托管、共享和外部服务；账号适配器通过 capability registry 声明真实动作。Bridge 处理进程内部指标、插件、账号和 Guoba 运行时回调。停用或丢失 Bridge 时安装、基础文件、启停、日志及 OS 资源检测继续可用，内部读数带 freshness。Guoba 的函数仅在经授权的插件进程中调用，输出中立 schema 和受限动作；浏览器不执行插件 JS。

## API、事件和任务

R2 插件市场独立于框架进程：`market` 专注 GUOBA Markdown、规范身份及签名和信任，其生产任务由 `core::market` 执行，复用 `network` 公共 HTTPS、受限代理与 SQLite 快照。`core::market_install` 复用窗口权限、项目计划及 `framework::plugins` 安全文件和既有停机生命周期；只有用户确认且目标复核后才能应用。Registry 公钥及可信域由 owner 部署，不在 Web 控制面；签名、来源、缓存、实例、Guoba 和个人偏好分别存储。见 [ADR 0020](decisions/0020-phase10-r2-market-contract.md)。

- Phase 10 发行构建以 `apps/frontend/dist` 为唯一正式资源源；Tauri 固定在本机嵌入协议，Axum 以不可变哈希资源及独立 SPA 路由响应。Web 同源恢复不扩大既有角色，桌面 OS 动作不走 Web API；外观偏好保留在当前浏览器/桌面 profile。参见 [ADR 0011](decisions/0011-phase10-web-session.md)。
- 固定框架 checkout、冻结依赖、Miao SQLite 补件和可选 Bridge 登记是同一已确认任务中的独立步骤。`complete:false` 不承诺运行时 Redis/浏览器配置、框架就绪或账号在线；参见 ADR [0012](decisions/0012-phase10-framework-dependencies.md)、[0013](decisions/0013-phase10-miao-sqlite.md)、[0014](decisions/0014-phase10-install-bridge.md)。运行时固定健康命令用隔离工作目录和进程环境；pnpm 版本探测离线且禁自换版本，不接管用户全局设置。

- OpenAPI 定义 `/api/v1` 的请求与响应，JSON Schema 定义事件、Bridge 消息、配置表单。TS SDK 使用同一 DTO、HTTP/WS 和桌面 IPC transport；开发 Mock 与契约同步，仅开发构建能选择。UI 使用协商得到的能力和权限。
- 错误包含 `code`, `message`, `detail`, `retryable`, `suggestedActions`, `requestId`。列表用有界分页与不透明游标。写入按主体、主机、资源与操作绑定幂等键；同键异载拒绝。失败可取消/可重试与写入已提交是不同状态。
- 长任务立即返回 `taskId`，按 attempt/资源锁/事务或补偿记录进度。事件信封包含 `seq`, `timestamp`, `type`, `hostId` 及适用的 `instanceId`/`taskId`。同一主机的业务提交与持久事件共用事务，快照返回对应高水位。订阅按权限过滤；不能把过滤造成的序号跳跃误判成丢包。慢消费者超出缓冲、游标失效或权限变更时显式要求重新同步。
- API/SDK/Schema/Mock/文档/契约测试一起演进。Phase 01 已有健康、能力、设置、实例登记、任务、快照与事件，并有 Web 专用的初始化/登录/注销/WS。开发 Mock 不在 SDK 运行时依赖中；生产客户端不自动回退。Phase 08 已用 [ADR 0010](decisions/0010-v1-handoff.md) 冻结契约和所有权。SDK 在共同快照/游标之上提供有界重连与请求中止，发送后中止不撤销后端授权处理。

## 故障与授权边界

Phase 02 新增 `core → network/runtime`：network 负责 reqwest/rustls、代理、来源与经校验的归档缓存；runtime 负责受信 catalog、平台检测、固定 provider、同卷 staging 与 generation 健康；core 持久化任务、清单、绑定、引用与 sequence 水位。仍由同一个 owner 运行，不增加第二套 Desktop 业务。具体实现与当前限制见 [ADR 0005](decisions/0005-runtime-network.md)。安装策略不授权修改系统环境；系统/自定义登记需要指定对象和固定健康检查，未验证的 provider 必须显式降级。

系统/custom 可执行路径的健康动作要求当前用户 IPC `local`，不能由 Web admin 请求或重试触发；托管路径由已验签 manifest 和 generation 所有权限定。批量安装逐项落库并同步记录已提交结果；中断/失败/取消保留该 checkpoint。卸载先持久化健康未知，再删除自有文件和事务登记；删除后的数据库故障可显式重试收尾，不能继续显示健康。全局/实例 provider 绑定与 Phase 03 的 `runtime_leases` 分别计入引用，清空绑定不能撤销正在运行的进程租约。

Phase 03 的 `core → framework/supervisor` 不依赖 GUI。framework 持有项目文件/目录身份，Git 只读检查不加载项目配置、filter 或 hooks；固定源码计划包含配套插件，完成源码 checkout 不等于完成依赖安装。supervisor 在 Windows 挂起创建进程、先分配 Job 再恢复，使用 ConPTY 和有界输入/输出通道；Unix 实现必须另经原生验证。core 保存 session、意图代次、PID/创建时间、真实资源采样、日志序号与数据库归属，恢复时不按旧 PID 或 node.exe 名称操作。

托管 Redis 使用实例独立私有数据目录、随机凭证及 loopback 端口，启动后核对 TCP owner 与鉴权；停止依次处理实例树和 Redis `SHUTDOWN SAVE`。外部服务仅进行受限健康检查。日志按实例保留，轮转后返回明确 gap；终端输入先提交审计及 `unknown` 幂等收据，再尝试一次排队，最终持久化 `queued/not_sent`，不重放未知输入。IPC 仅在读帧和写响应设置 transport 超时；已鉴权业务处理继续到提交完成，客户端断开不取消文件补偿事务。

实例私有任务、关联事件、文件和终端均执行 local 授权。Web 快照/任务列表隐藏私有任务，通用事件扫描原始序号再过滤，HTTP 与 WS 共用这一投影。空 items 的 cursor 仍推进，不把权限过滤解释成日志丢失。详见 [ADR 0006](decisions/0006-instances-lifecycle.md)。Phase 04 Bridge 观测与进程所有权分开；仅在已验证的实际信号上报告退出意图，不根据一般退出码推断。主机权限、实例授权和当前 Bridge 会话均不能互相替代。

Phase 05 多个客户端仍通过同一 owner：插件/依赖以原生 local 的审阅计划和 `instance:<id>` 调度，选中托管运行时在任务内受租约保护；禁止覆盖 dirty 或已有非本次管理的目录。离线配置用原字节 CAS、私有历史和审计，不把通用文件接口扩展为凭证入口。Guoba 用不同的运行时链路，按实例及摘要授予回调；无 Bridge 不影响离线读取/编辑。详见 [ADR 0007](decisions/0007-project-changes-and-guoba.md)、[Wire schema](../schemas/bridge.schema.json) 和[中立表单](GUOBA_SCHEMA.md)。

Phase 06 的 Redis 数据面只使用已归属的进程和认证回环连接。固定读请求有界；写前检查原字节和 TTL，先持久化脱敏审计与单次收据，再提交受限 Redis 事务。未知结果需实际读回，不能重放。SQLite 数据与管理器状态库分离，读请求只选普通表；在线快照使用 SQLite Backup API。归档由清单、哈希和对应任务收据共同确认，恢复在同实例空路径独占发布，确认失败只补偿自有新字节。LevelDB 不打开引擎；未观察到锁冲突不是一致快照许可。

Migration 8 保存资源采样和调度。owner 周期采集过程与卷指标、经归属确认的 Redis 内存和 fresh Bridge 信号；保留有界历史，未知/过期不填零。调度使用同一 `instance:<id>` 锁，窗口和任务入队同事务，执行前复验 revision 与原会话。离线诊断输出白名单元数据，修复只改已停止实例的托管 Redis 自动端口设置，不能执行命令或停止外部进程。更多取舍与证据见 [Phase 06 验收](acceptance/phase-06.md)。

Migration 9 保存数据根的随机 `hostId`、命名账号的版本与授权、一次性变更键摘要和有界脱敏审计。TLS 和 Web 会话归 `service` 所有，桌面远程连接器不拿本地 IPC 凭证与高权路由。账号更新与该主机的会话检查互斥，REST 和 WSS 重新校验 revision；进程重启使旧会话失效，不更改同一数据根的 `hostId`。客户端按 `(登记来源, hostId, instanceId)` 分区，并将事件位置与其主机及授权上下文一起保存。

Headless 的 HTTP 默认仅在回环，本地原生 IPC 路由保持原权限。启用 HTTPS 时常规管理路由不映射到远端，不能借远端输入发起本机 shell、任意 URL 请求、PTY、插件/脚本或数据库变更。远端浏览只返回经 `core` 路径检查的项目内名称与类型。桌面使用独立的受限轮询连接器；Web 使用受限 REST/WSS，正式 UI 以客户端与服务端能力交集为准。见 [API](API.md#phase-07-远程-https-桌面与发行) 和 [Phase 07 验收](acceptance/phase-07.md)。

当前发行 Tauri 与启用 `headless` 的 Server 均嵌入 `apps/frontend/dist`。Web API、静态资源与 SPA 回退分别匹配；Windows 壳的文件选择、启动项和通知由受限 `desktop_request` 承接。Phase 08 的开发探针仍按原验收范围归档。

Phase 10 新增受审默认启动、停止态实例快照和 Windows Server 本地签名激活。分别以真实框架阶段、归档 SHA-256 及私有探活收据提交；Web 用户不取得这些本机执行权限。见 ADR [0015](decisions/0015-phase10-managed-framework-launch.md)、[0016](decisions/0016-phase10-stopped-instance-snapshots.md)、[0017](decisions/0017-phase10-local-server-activation.md)。

R3 在同一资料库维护源导出围栏与目标一次性登记，离线包只可交接给指定 Windows x64 本机 owner。桌面协调器并不拥有机器人或业务库：它要求 Daemon 空闲停机后持排他所有者锁，将管理库副本交给候选 Daemon 探活，候选 GUI 只证明正式 WebView 能初始化。激活后通过稳定启动器选择配对代际，不允许自动向后打开新库。见 [ADR 0021](decisions/0021-phase10-r3-migration-desktop-update.md)。

开发审核 Ed25519 清单内置有限期公钥，生产签名身份和再发行审查未完成。来源覆盖只改变 HTTPS 传输位置，不改变可信摘要。管理器与机器人网络策略分开持久化；生产凭证填充、项目脚本授权及机器人子进程代理注入尚未开放。运行时不依赖系统 curl/tar/unzip，Windows 同卷提交、中文路径、固定 provider 和截图有原生证据；Linux/macOS 原生及字体/ABI 构建必须单独验收。

校验下载来源和可信摘要/签名再解压；staging 内限制数量、膨胀大小、空间及链接，提交前复验，失败保留旧版。文件授权锚定实例根，打开相对路径时防穿越、reparse point、symlink 和检查后替换。插件和依赖脚本显示来源、权限与计划，按动作确认。交互终端独立授权；本地用户权限的插件可读取同进程可访问的资源。

端口/进程归属按实例、句柄、启动会话和创建时间确认，外部服务只在已知能力范围内观测。超时、取消、并发锁、幂等、日志脱敏、持久化恢复适用于本地和远程。按主机/实例/动作做 RBAC，敏感字段仅授权接收方可读；审计记录主体、时间、对象、动作、结果、请求 ID。具体平台的证据边界见[可行性报告](FEASIBILITY.md)。

## 多源市场与运行权限增量

Registry v3 将同一插件的多个来源登记在签名清单，来源各自绑定验证、撤销与通报目标。目标解析缓存按插件和来源区分，应用计划重新核验来源声明与目标。Git 与单 JS 的来源随保留版本记录，migration 14 保存市场快照来源及实例策略。详见 [ADR 0024](decisions/0024-multisource-and-execution-policy.md)。

当前用户 IPC 提供实例运行策略的独立 revision 和能力读取。旧实例默认普通运行，创建与导入界面显式选择。安全执行模式目前返回不可用并阻断相关执行。Windows、Linux、macOS 的平台执行器和边界验证仍待完成，`instance.secureExecution` 为 unsupported。

## 已有环境导入与启动补充（2026-12-10）

本机显式入口启动与只读导入支持验证后的 system/custom Git、Node（以及启动时可选浏览器）；托管默认启动仍保持固定来源/版本门禁。外部程序在使用前重验并持有只读文件句柄。导入通过既有配置与绑定接口保存用户确认的入口和实例环境，不安装依赖、不改写项目。见 [决定](decisions/existing-environment-launcher.md)。
