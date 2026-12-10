# 能力、角色与 UI 降级

2026-12-10：本机桌面壳增加 `capabilities.storagePaths` 与只读 `desktop_request({operation:"storagePaths"})`，用于引导和设置展示实际数据根及默认运行时/项目目录。它不属于 HTTP 能力，不向 Web/远端暴露路径。旧壳或读取失败明确降级；[决定与兼容边界](decisions/onboarding-storage-paths.md)。

有效能力 = transport 支持 ∩ owner 发出的 `available` ∩ 角色与实例授权 ∩ 具体动作前置。`GET /api/v1/capabilities` 用于 IPC 和回环；HTTPS/桌面远程读 `remoteHost().capabilities`。`planned`、`unsupported`、缺失与暂时无法观测分别显示。服务端仍必查权限，按钮隐藏不是鉴权。

| 能力族 | 本机 IPC `local` | 默认回环 | HTTPS / 桌面远程 |
| --- | --- | --- | --- |
| `service.health`, `instances.read`, `tasks.read`, `events.read/snapshot`, `plugins.catalog` | 允许；可含本机私有范围 | admin/viewer 有受限清单，无私有实例 task/event；viewer 不读设置 | 独立 `remote.instances/events`；状态及脱敏事件，不是本机快照 |
| `settings`, `instances.register`, `tasks.cancel/retry`, `runtime.inventory/detect/install/bindings`, `network.sources/probe` | 允许；按对象和任务检查 | admin；登记仅写元数据，不导入/运行目录 | 无 |
| `network.installRelay`、`plugins.protection` | 配置或清空安装反代；读取持久风险记录、切换自动隔离、确认已读/停机/隔离/恢复。安全移动使用已验证的 Windows 实例能力 | 无 | 无 |
| `plugins.market`、`plugins.sync` | 浏览全部可见来源；手动刷新；目标解析不执行代码 | viewer 仅公共浏览；admin 刷新固定社区源与解析公开目标，不能读私有任务 | 原有只读远端能力不扩大 |
| `plugins.customSources`、`plugins.thirdPartyIndexes`、`plugins.sourceManagement`、`plugins.personalTrust` | 当前用户管理本机来源/个人偏好；Registry 公钥始终仅 owner 部署配置 | 不开放 | 无 |
| `runtime.register` | system/custom 仅明确授权健康动作 | 不执行外部程序，重试同样拒绝 | 无 |
| `instance.inspect/import/plan/checkout/configuration/lifecycle/logs/metrics/files`, `terminal.input/resize`, `owner.shutdown` | 仅此 transport；会话、适配器、平台及确认仍必需 | 不可用 | R `remote.files` 仅可列许可目录元数据，D 连目录也没有 |
| `instance.isolationPolicy` | 读取能力和实例策略，停机且任务空闲后按 revision 确认保存 | 不可用 | 不可用 |
| `instance.secureExecution` | unsupported，平台执行器及原生边界验证尚未完成 | 不可用 | 不可用 |
| `instance.prepareDependencies` | Windows x64；新路径、固定框架、审阅锁和精确受管 Node/pnpm，无脚本 | 不可用 | 无 |
| `instance.prepareNativeAddons` | Windows x64；仅冻结 Miao 及固定 SQLite 补件，核对 ABI 与真实查询 | 不可用 | 无 |
| `instance.prepareBridge` | Windows x64；冻结依赖、有本机监听器、单独确认，默认关闭高级监控；登记不等于建立会话 | 不可用 | 无 |
| `instance.frameworkStart` | Windows x64 本机；固定源/Node/锁、私有 Redis、受管浏览器与实际初始化确认；不授予客户端登录权限 | 不可用 | 无 |
| `backups.instance` | Windows x64 本机：停机状态、敏感确认、普通文件及已保存私有 RDB；新实例恢复前核对清单和文件 | 不可用 | 无 |
| `backups.migration` | Windows x64 MSVC 本机 CLI/SDK：指定目标、离线预检/导入、源停止围栏和目标单独复核 | 不可用 | 无 |
| `bridge.session/configure/history`, `config.profile/offline/guoba`, `plugins.scan` | 按 listener/实例；Guoba 须 fresh、会话 `guoba.config` 和 exact grant；离线独立 | 不可用，仅固定市场目录公共元数据 | 无 |
| `instance.managedDatabase`, `diagnostics.repair`, `plugins.lifecycle`, `dependencies.plan/apply`, `database.sqlite/redisRead/redisWrite`, `backups.sqlite`, `schedules.sqliteBackup` | 生产开关另要求 Windows，且对象/来源、停机或时效条件满足 | 无 | 无 |
| `diagnostics.inspect/export`, `database.leveldbInspect`, `monitor.history/runHistory`, `schedules.restart` | 按平台读回实际字段；LevelDB 只核对锁/清单 | 无 | 无 |
| `remote.accounts` 及审计 | 需要**同一 HTTPS Server 的 IPC**，普通 daemon/Server 不提供 | 无 | R admin 仍无管理器账号权限，所有远端操作维持受限投影 |

`tasks.probe` 只用于显式 `dev-probes` 测试。未交付面包括全自动 `instance.install`、`instance.update/externalAttach/resourceLimits/autoStart`、`accounts.login`、`runtime.systemInstall/customRoot/fonts/unixManaged`、`network.credentials`、`tasks.pause`、`dependencies.scripts/relock/proxy`、生产 Registry 部署、`database.valkey/redisExternal/redisTls/sqliteWrite/leveldb`、`backups.encryption`、`schedules.checkUpdates/ianaTimeZone`。Windows x64 桌面在可信渠道配置后，可通过 `desktop_request` 确认成对签名更新；Web 无对应权限，独立 Windows Server 的 `apply-server-update` 是另一流程。选择器、打开目录、持久关窗、通知和受限用户自启同由 Windows 桌面壳提供。通知只在可用壳进程发送，自启真实 HKCU 操作仍须授权。其它平台未有同等实证。

逐页动作见 [交接](FRONTEND_HANDOFF.md)，风险和原生验证限制见 [发行就绪性](RELEASE_READINESS.md)。

## 已有环境入口（2026-12-10）

`runtime.register` 在“运行环境 → 使用已有环境”和导入页直接可见。导入页支持健康清单、候选路径、手动程序选择；登记任务成功后自动选用。`instance.import` 后用 `instance.configuration` / `runtime.bindings` 保存明确入口和 Node/Git，再进入实例页手动启动。配置失败提供重试与已有实例设置入口。既有本机权限不变。

Web 首次设置表单（2026-12-10）：优先引导用户复制 Server 启动终端代码，解释 15 分钟/一次性及后台私有文件回退；不新增读取代码的 Web API。
