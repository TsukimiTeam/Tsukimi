# Tsukimi（月见）产品需求与追踪表

2026-12-14 Windows 虚拟机增量覆盖 TS-001、TS-004、TS-006、TS-016。改写开始向导的运行工具偏好，复测下载缓存交接、四项运行环境健康检查及任务错误提示。[验收记录](acceptance/phase-10.md#windows-运行环境安装与故障提示2026-12-14)

2026-12-13 Windows 启动修复覆盖 TS-002、TS-010、TS-033。分开默认安装路径与私有数据根。窗口初始化失败时显示可复制的错误阶段和系统错误码。 [复现和验证](internal/windows-desktop-startup.md)

2026-12-13 Windows 便携版增量覆盖 TS-003、007、008、009、014、016、017。新建实例按框架自动选择环境，下载和安装分开确认。导入项目复用已核验的工具，Bridge 增加一个已核验的 TRSS 源码组合。原能力和阶段状态保持不变，详见[验证记录](internal/portable-instance-repair.md)。

2026-12-10 Windows 首发增量：TS-001/006/007/028/030/033/035 的导航、任务、安装审阅、可选框架要求元数据、动效、自动发布及签名更新脚本已实现；相关整项仍为 partial。当前 39 契约、280 DTO、139 操作，前端 52 测试；没有把账号/隔离等缺口或未做的原生验收改成 completed。[完整增量及剩余需求](internal/windows-first-release.md) · [ADR 0026](decisions/0026-windows-release-and-navigation.md)。

TS-001 本机修复（2026-12-10）：首次引导正文增加滚动，固定操作栏；引导/设置通过本机只读 `storagePaths` 展示真实数据根与默认目录，并说明偏好不迁移。源码、35 项前端测试和 Windows 构建通过，当前 WebView 实机受执行环境阻塞，整项仍为 partial。见[证据](internal/onboarding-scroll-paths.md)。

## R5 最新状态（2026-12-10）

发行验收需求仍为partial：实际完成VMware只读发现、无密码工具与宿主回归，新ZIP/NSIS/SBOM已生成；干净标准用户、双框架在线冷装、插件、更新/卸载尚未取得客体证据。字体/systemInstall/登录适配/安全执行后端等工程缺口继续保留。产品契约未变。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

Tsukimi 帮助普通 Windows 用户在一个管理器中安装或导入 Miao-Yunzai、TRSS-Yunzai，并在关闭窗口后继续管理多个独立实例。用户无需逐个点击依赖安装向导或手工设置全局 PATH。已有项目默认只登记、保留目录与数据。新框架、自定义仓库和经授权的启动方式可通过适配器扩展。

## 交付形态

| 形态 | 交付要求 | 当前范围 |
| --- | --- | --- |
| Windows 桌面 | Windows x64 优先，可选安装目录的安装版和可迁移的 ZIP 便携版；ARM64 为后续目标 | Windows x64 原生 Tauri/IPC、未签名 ZIP 与同卷迁移已验；NSIS 安装/卸载、跨卷、签名和正式 UI 未验 |
| macOS 桌面 | Intel 与 Apple Silicon；原生窗口、用户目录、签名与公证 | 原生测试后逐架构声明 |
| Linux 桌面 | x64/ARM64；区分发行版、libc、桌面运行库、WebView | 原生测试后逐组合声明 |
| Linux Headless Web Server | x64/ARM64；嵌入静态前端，运行管理器无需 Node、GTK 或 WebKitGTK，支持移动浏览器 | 01 已实现共用引擎与开发页，Windows 原生构建/依赖审计通过；Linux 原生待验 |

用户可见名称为 Tsukimi（月见）。后端、桌面壳、Bridge、契约、SDK、测试及发行基础设施归后端负责人。正式 Vue 界面归前端 Agent。排除 Docker、容器管理与容器运行模式。Windows 可直接运行，WSL 不作为依赖。

## 默认行为

- 首次向导可跳过，无环境也能进入主页。推荐混合兼容安装，支持严格便携和系统环境，每个实例可继承或覆盖全局绑定。创建和导入时显式选择普通运行或安全隔离，后者依据平台执行能力开放。安装系统组件需主动授权。
- 环境按框架版本和真实依赖解析。Windows 使用社区推荐的 `redis-windows/redis-windows`，Linux/macOS 优先 Valkey。回退到已验证的系统、自定义或外部服务时提示所有权、支持能力与数据兼容性。
- 推荐自动代理检测，包含对 `127.0.0.1:7890` 到实际目标的检查。下载默认官方优先，镜像服从相同的完整性要求。可恢复网络错误每个 attempt 共三次尝试。真实总量未知时显示不确定进度。
- 默认关闭窗口至托盘。另提供退出 GUI 保持后台、经确认停止托管实例并退出。Web 关闭标签不影响服务。删除注册、卸载管理器与删除用户数据分别授权。
- 托管运行时按实例设置环境，其代码仍能以用户权限运行。插件加载、安装脚本、终端输入和敏感数据写入均有独立授权。不可用功能展示原因和降级路径。

## 需求追踪

表中为产品交付状态。`planned` 表示已承诺、待实现；`partial` 表示子功能已落地、整项未完整验收。Phase 00 探针单列在[可行性报告](FEASIBILITY.md)。本轮核对全部 35 项的实现、权限和证据，见 [Phase 08 审计索引](evidence/phase-08/requirements.md) 及 [阶段验收](acceptance/phase-08.md)。正式接口以 [冻结 v1](../schemas/v1.freeze.json) 和 [OpenAPI](../schemas/openapi.json) 为准。阶段列给出主实现及联调阶段。[原始验收细则](planning/prompts/README.md)。

| 需求 ID | 用户能力与约束 | 阶段 | API / capability 方向 | 验收方法 | 状态 |
| --- | --- | --- | --- | --- | --- |
| TS-001 | 可跳过向导、语言/主题/路径及安装策略，可回改 | 01/09/10 | `settings`, `onboarding`, `desktop_request` | 正式嵌入 UI；Edge F5 保留语言、主题、强调色并恢复写权限；Windows 原生路径入口已接入，选择与自定义托管根尚未全验 | partial (10) |
| TS-002 | 检测 OS、架构、ABI、libc、内核、权限、空间、WebView、字体、原生扩展 | 02/07 | `GET /runtimes/platform`, `runtime.detect` | Windows 真实 OS/架构/空间/权限/WebView2/候选检测及中文路径实跑；Unix libc/系统库及完整 addon 诊断未验 | partial (02) |
| TS-003 | 托管、系统、自定义环境；多版本、引用保护、修复与离线包 | 02 | `/runtimes/*`, `/runtime-bindings`, `/instances/{id}/bindings` | 五归档实际安装/离线往返、新旧 generation、绑定继承、引用拒绝与卸载故障恢复；自定义根/系统安装未实现 | partial (02) |
| TS-004 | Node、MinGit、pnpm、数据库、浏览器/字体；可选 FFmpeg | 02 | `runtime.install/register`, `RuntimeManifest.provider` | Windows 五组件、local 外部 Node 登记/卸载实际运行；外部 Git/Node 原地导入和显式入口启动已实测；托管 Node+CfT+Puppeteer 26 真中文截图，Edge 独立另验；字体托管、Valkey/Unix Git、其他架构未验 | partial (02) |
| TS-005 | 自动/系统/手动/直连及按来源代理、官方/镜像回退 | 02/10-R1 | `/network/settings`, `/network/probe`, `sourceOverrides` | 本机可配置 GitHub 安装反代，默认空；见 [安装反代与插件防护](internal/phase10-install-protection.md)。25 网络测试、HTTP/SOCKS5/auto 7890→官方目标、生产 Node 全归档下载；R1 真实框架 Git 经管理器代理及镜像回退。机器人注入/持久代理凭证未实现 | partial (10-R1) |
| TS-006 | 下载及长任务，真实进度、后台、取消、续传、重试、历史 | 01/02/10-R1 | `/tasks/*`, `task.progress` | 实际字节/阶段、ETag/Range、缓存复验、解压中取消、校验失败、已提交结果恢复。R1 实测 Git 三次网络预算、取消及正式任务页创建新 attempt；pause unsupported | partial (10-R1) |
| TS-007 | 两框架含配套插件的安装、版本选择，支持自定义仓库/启动 | 03/10 | `instance.plan/checkout/prepareDependencies/prepareNativeAddons/prepareBridge/frameworkStart` | 固定 Git checkout 与 Miao 补件可使用本机安装反代。[R1 开发机实证](internal/phase10-r1-miao-installation.md)：Miao 正式 GUI 在线冷装与失败重试、两框架真实默认入口、受管 Chromium/Redis 与 Bridge。干净机、账号和任意来源未验或未交付 | partial (10-R1) |
| TS-008 | 无损导入、路径去重、外部进程只读识别、移除登记 | 03 | `instance.inspect/import`、`POST /instances/{id}/forget` | 实际两源码只读导入、Windows 大小写去重、原 Git config/index 不变、forget 保留项目与数据库；外部 stdio/接管 unsupported | partial (03) |
| TS-009 | 多实例配置、独立运行时/数据库/进程树和权限 | 01/02/03/10-R1 | `instance.configuration/lifecycle/managedDatabase`、bindings/leases | 两真实默认框架进程使用独立会话/Job/私有 Redis 端口和 RDB。清空绑定保留运行期引用，外部占用端口不受影响 | partial (10-R1) |
| TS-010 | 唯一守护、启停/重启、退避、恢复、后台、GUI 重连 | 01/03/07/08/10-R1 | `instance.lifecycle`, `owner.shutdown` | Windows 双框架保持相同进程并由 GUI 重接；TRSS external 重启和异常恢复、Miao 管理器重启已验。Miao 主人指令、PM2 与 Unix 仍待独立验证 | partial (10-R1) |
| TS-011 | UTF-8 日志、ANSI 交互终端、resize、历史和重连 | 03/09 | `instance.logs`、`terminal.input/resize` | 实际 ConPTY 中文输入、ANSI/UTF-8、有限队列、日志持久化/轮转 gap、输入单次持久收据；09 已交付 `@xterm/xterm` + Fit/Search、只读锁定、4096B 分片与收据/缺口提示（单测与 Web 降级已验，桌面 IPC 真机交互待 10 嵌入复验） | partial (09) |
| TS-012 | Git 分支/tag/commit、dirty 保护、更新及回滚、快照 | 03/05/06 | `instance.inspect`、`plugins.lifecycle`；`instance.update` unsupported | 实际只读分支/commit/dirty、固定插件提交更新和快照回滚；任意框架版本切换/备份未实现 | partial (05) |
| TS-013 | 文件浏览/编辑、根目录约束、并发冲突与审计 | 03/06 | `POST /instances/{id}/files/{list,read,write}` | local 确认、目录身份/链接/硬链接/越界拒绝、SHA-256 CAS、运行中拒绝、SQLite 故障真实字节补偿；跨存储进程崩溃原子性未承诺 | partial (03) |
| TS-014 | Bridge 可选安装、握手/心跳/重连、会话与能力协商 | 04/05/10 | `bridge.session/configure/history`、`instance.prepareBridge` | 本轮复验真实两框架 loader/preload、私有 Redis、序号续订与 TRSS 外部重启意图；创建时可明确确认安装，默认不开启、不宣称连接 | partial (10) |
| TS-015 | 账号与适配器、在线状态/过期时间、登录挑战和退出 | 04 | `instanceBridge`、`accounts.login` unsupported | 真实无账号加载；连接/快照 stale、Miao 占位不算在线；登录挑战仅受控 broker 测试，不代表实际平台登录 | partial (04) |
| TS-016 | 插件市场、可信和自定义索引、搜索、安装更新启停卸载及回滚 | 05/08/10-R2 | `plugins.market/sync/sourceManagement/personalTrust/lifecycle/protection`、`/plugins/market` | [Registry v3 多源、逐源信任、选源计划和快照来源](internal/phase10-multisource-isolation.md)，完整在线切源仍待复验。[维护者签名通报、风险弹窗、默认自动隔离与撤回后恢复](internal/phase10-install-protection.md)；GitHub/Gitee 五类 402 身份、正式界面搜索、缓存失败保留；双真实框架 Git+JS 停机生命周期、Bridge 与 Miao Guoba；维护者 Registry 模板/测试签名已验，生产部署与部分信任/平台链路待验 | partial (10-R2) |
| TS-017 | 根/workspace/插件依赖；锁文件、原生模块、生命周期脚本授权 | 02/03/05 | `dependencies.plan/apply` | 官方包 SHA-512、实际 pnpm 冻结执行三种 scope，锁不变、脚本不跑、取消前无发布；无任意重锁/覆盖更新/私有 registry/脚本或两个框架全量安装 | partial (05) |
| TS-018 | 框架本体配置与插件 Guoba 可视化、动态 schema、保存结果 | 04/05/08 | `config.profile`、`config.guoba` | 两框架本体和原版 Guoba 复验；真实回包与 Schema 能力同步；实际回调后回执写库失败返回 `GUOBA_SAVE_UNCERTAIN`，只读回不重放；仍是已审子集 | partial (08) |
| TS-019 | 离线 YAML、注释/换行/未知字段、原子写和备份 | 05 | `config.offline`、`/config/files/*` | YAML/JSON/TOML 文本模式；注释、未知字段、BOM/CRLF 实际保留，SHA-256 冲突、备份恢复和真实 SQLite 故障补偿；现有受限文件 8 KiB，不覆盖默认文件 | partial (05) |
| TS-020 | Redis/Valkey 状态、受限分页读写、TTL、RDB/AOF | 02/03/06 | `/database/redis/*`、`database.redisRead`、`database.redisWrite` | Windows 私有 Redis 8.12.1 实际 INFO/SCAN、五类二进制值、既有小 String 确认修改/删除、TTL/冲突/不重复写，RDB 重启读回；同版 AOF 仅独立探针，生产 AOF、跨版本、Valkey 和外部安全连接未交付 | partial (06) |
| TS-021 | SQLite 只读查询及 WAL 一致备份；LevelDB 锁与安全访问 | 06 | `/database/sqlite/*`、`database.sqlite`、`database.leveldbInspect` | 真实 SQLite 表/索引、定页、CSV/JSON、在线 WAL 备份并独立 SQLite 读回；真实 LevelDB 持锁/释放分别 `busy`/`notObserved`，不打开引擎；LevelDB 查询/快照和 SQLite 写入未做 | partial (06) |
| TS-022 | 运行概况、进程/账号/插件指标、统计、事件和历史快照 | 03/04/05/06 | `monitor.history`、`monitor.runHistory`、`instanceMetrics`、`instanceBridge` | 实际 Job CPU/RSS、Redis 内存、项目卷空间与重开历史，小时聚合和真实 Bridge 握手过期留空；不推断账号在线或框架重启成功 | partial (06) |
| TS-023 | 备份/恢复、迁移、预览、排除凭证与失败回滚 | 06/10-R3 | `/backups/sqlite/*`、`/backups/instance/*`、`backups.migration`、`/migrations/*` | Windows x64 双隔离 owner 读取 SQLite/RDB，目标验包、重新绑定并单独解除启动限制，源保留且拒绝重复启动；真实异机/异平台、加密及自动重建待做或待验 | partial (10-R3) |
| TS-024 | 端口检测与诊断修复、脱敏导出、修复计划需授权 | 02/03/06 | `/diagnostics/*`、`diagnostics.inspect`、`diagnostics.repair` | 实际独立回环端口冲突、脱敏导出、确认且 revision 匹配才改托管端口、审计失败回滚并保留 listener 和项目；原生模块/深层网络诊断不足返回未知 | partial (06) |
| TS-025 | 计划任务、时区/DST、错过策略、并发互斥 | 06 | `/schedules/*`、`schedules.restart`、`schedules.sqliteBackup` | 无 GUI 的真实 owner 定时重启、在线 WAL 快照、忙跳过、revision/错过策略、防重和重开历史；固定 UTC 偏移，不支持 IANA/DST 或计划检查更新 | partial (06) |
| TS-026 | 多主机、远端路径、逐主机认证与连接恢复 | 07 | `remote.instances/events/files`、`DesktopRemoteTransport` | 两个真实 HTTPS owner 同名实例、游标/会话隔离、断线重连；Web 可列远端相对目录，桌面仅轮询，登记/凭据不持久 | partial (07) |
| TS-027 | 多用户 RBAC、实例/模块权限、凭证轮换、审计 | 01/07/08 | `/auth/*`、`/remote/*`、`remote.accounts` | 双实际 HTTPS owner、三角色、实例/模块读授权、CSRF/Host/Origin、轮换撤销；重登降权关闭旧流；不提供远程写、持久凭证或公网部署保证 | partial (08) |
| TS-028 | 单一 API、TS SDK、能力、幂等、游标/快照、契约一致 | 01–10 | `/api/v1`、`capabilities`、`RemoteStreamMessage` | 本轮新增多源风险字段和三个本机运行策略操作。279 DTO、139 操作，39 份冻结契约，新增实例策略 Schema，显式冻结与检查见专项报告。保留 R2/R3 市场与迁移证据，Mock 仅开发 | partial (10) |
| TS-029 | Tauri 桌面托盘、窗口、通知、可选用户级自启与文件选择 | 03/07/10 | Tauri `desktop_request`、`owner.shutdown` | Windows x64 正式 ZIP 托盘、单实例、三关窗与同 owner 重开；限频 Windows 通知与自启已接入，真实 HKCU 写入和选择器完整操作另验 | partial (10) |
| TS-030 | 管理器自动更新、签名、防回滚、迁移与独立更新渠道 | 07/10-R3 | 桌面 `desktop_request`、`owner/shutdown`；独立 Server CLI | Windows x64 正式 Vue 从回环测试源完成安装布局及便携版配对更新；管理库 `12→13`、快照、失败恢复和拒绝旧程序打开新库已验。生产渠道、无人值守更新及干净安装器未验或未交付；Server 独立验收 | partial (10-R3) |
| TS-031 | Windows 安装版与 ZIP、便携迁移、卸载保留实例/库/备份 | 07/10 | `storage.layout`、优化版 Windows x64 测试 ZIP、NSIS overlay | 正式 WebView2 的未签名 ZIP 实跑和同卷中文迁移通过，SQLite 完整；NSIS 生成并核对两份 PE，未执行干净机安装/卸载或跨卷迁移 | partial (10) |
| TS-032 | macOS/Linux 桌面打包和 Linux Headless 独立分发 | 01/07/10-R4 | `distribution.desktop`、`distribution.headless` | Windows PE 检查无 Node PATH 运行依赖；R4 生成 x64 musl 静态 ELF（无解释器或动态依赖），无 Linux 原生运行/GNU/ARM64 与其它桌面结果 | partial (10-R4) |
| TS-033 | 简中/英文、键盘和移动浏览器、按能力降级、真实联调 | 08/09/10 | `capabilities`, SDK transports | 保留 Phase 09 设计，正式嵌入 Edge 和 Windows WebView2 复验列明路径，Edge 桌面/手机设置截图及缓存/CSP；未覆盖全部页面、WKWebView/WebKitGTK 或移动设备 | partial (10) |
| TS-034 | 目录分离、凭证保管、升级兼容、文件/解压/下载安全 | 01–07 | `storage`、`catalog.verify`、migration 9 | 私有 TLS 文件、Argon2id verifier、只存内存的会话、受限路径投影和升级备份；管理库备份可能含 verifier，OS 凭证库和长期密钥保管未完成 | partial (07) |
| TS-035 | 自动化、SBOM/NOTICE、校验/签名、离线与发布授权 | 01/02/07/08/10-R4 | 原生 CI、v1 漂移门禁、签名清单与 `manifests/runtimes` | R4 提供便携及 PE 制品级 [SBOM/NOTICE](THIRD_PARTY_LICENSES.md)、摘要、扫描与 VM 脚本；最新 NSIS 未生成，残余公告、原许可及生产发布未闭环 | partial (10-R4) |
| TS-036 | 实例安全执行、目录权限、网络端点和显式运行模式选择 | 10 | `instance.isolationPolicy`、`instance.secureExecution`、`/isolation/capabilities`、`/instances/{id}/isolation` | 策略持久化、停止态 revision、旧数据普通运行和不可用执行阻断已有回归。三个平台执行器、系统准备及网络/文件边界仍待实现和原生验证 | partial (10)，安全执行 blocked |

产品能力只在对应版本、平台、权限和真实入口通过验收后改为 `completed`。有条件支持需保留 capability 的版本区间、原因、证据和回退。阶段对照、交付门槛及本轮阻塞见[开发状态](DEVELOPMENT_STATUS.md)。

2026-12-10 启动器体验修复：已有环境不应被托管安装门禁挡住。导入页提供检测候选的验证选用与手动路径，保存用户明确确认的 JS 入口和 Node/Git；后端接受健康外部工具，导入不修改项目。见 [实施记录](internal/existing-environment-launcher.md)。

2026-12-10 首次 Web 认证体验：交互式 CLI 启动直接展示一次性代码和访问地址；已有管理员不再展示；自动日志不含代码。对应认证/引导流程沿用原契约，见 [记录](internal/web-setup-console.md)。
