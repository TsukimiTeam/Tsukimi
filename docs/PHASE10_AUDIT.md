# Phase 10 接管与质量审计

2026-12-08 · Windows x64 · 普通权限令牌。结论：**阶段未完成，不发行**。此前阶段的报告仅作为测试入口和来源证据，不计作本轮结果。

2026-12-09 的 [R1 专项](internal/phase10-r1-miao-installation.md)已通过 Windows x64 开发机的正式 GUI 联网冷装、三次 Git 预算与失败后重试、Redis 和 Chromium 故障恢复。下方固定源码导入及冷装未完成的描述保留为 R1 前的历史取证。

## 续作已取得的证据

- P0：优化版 owner 的两真实 `app.js` 并存。TRSS 为联网固定检出，Miao 为固定源码新目录导入并冻结安装，与 Miao 直连冷安装未完成区分。预登录、明确无账号初始化与实际账号在线三项分开。TRSS `#重启`、异常 17/预算熔断、新会话与 GUI 重开均有真实证据。见[执行记录](INTEGRATION_TEST_REPORT.md)和 [ADR 0015](decisions/0015-phase10-managed-framework-launch.md)。
- P1 数据和更新：停止态项目＋私有 RDB 快照和自校验新实例恢复，真实 SQLite/Redis 读回，拒活动 WAL、硬链接、篡改或 Web admin。独立 Windows Server 签名、探活、激活及失败候选撤回已实证。复建依赖、跨主机/加密、桌面或在线完整更新仍待开发。见 [ADR 0016](decisions/0016-phase10-stopped-instance-snapshots.md) 和 [ADR 0017](decisions/0017-phase10-local-server-activation.md)。
- P1 供应链：两份 Rust 锁已闭环，ZIP、Happy DOM 按影响面升级并复验。重映射与纯 Rust XZ 修复已知构建路径泄漏，最终载荷扫描通过；仍有 SQLite、Curve25519、锁图 RSA 与五项 npm 公告须审处。
- P1 桌面：最终便携 ZIP 的三种实际关窗行为已在隔离配置下触发，Windows Shell 接受测试通知；文件选择器完整实操、通知实际展示、自启 HKCU 和干净系统安装仍未验。见[发行门槛](RELEASE_READINESS.md)。

以下接管截点描述保留用于追溯，不作为当前未实现清单；最新 A–F 和 19 项忽略明细见[续作报告](internal/phase10-remaining-tasks-report.md)。

- **10A 基线**：`git status --short --branch` 为无 HEAD 的 `master`，全部项目内容未跟踪。接管备份记录于[进度](PHASE10_PROGRESS.md)；未改分支、提交或远端。[35 项矩阵](REQUIREMENTS_COVERAGE.md)关联原需求、实际路径、前端、复验入口和缺口。
- **10B 集成**：Windows 和 Axum 都构建正式 Vue 产物；未替换 Phase 09 的设计系统。会话和冻结变更见 [ADR 0011](decisions/0011-phase10-web-session.md)。遗留 `apps/desktop/ui` 仅为历史源码，不进入正式产物；老实例探针移到只在 `dev-probes` 显式开启时使用的真实 IPC 脚本，不替代正式 WebView2 E2E。
- **10C 核心**：本机新目标可真检出两个框架并准备冻结依赖，默认仍仅检出。显式确认后可准备 Miao 的 `sqlite3@6.0.1`，以真实 Node 进程查询 SQLite，并可独立确认登记 Bridge。应用成功仍是 `complete:false`。浏览器、每实例私有数据库、真实默认启动与账号健康未在该任务串联。见 [ADR 0012](decisions/0012-phase10-framework-dependencies.md)、[ADR 0013](decisions/0013-phase10-miao-sqlite.md) 和 [ADR 0014](decisions/0014-phase10-install-bridge.md)。
- **10D 进阶**：保持 SQLite 快照与 `complete=false` 的边界，不把它当整实例备份；离线 Ed25519 校验不下载、不应用更新。LevelDB 只检测锁，生产 Valkey/AOF、账号挑战全流程和任意插件来源没有发行依据。
- **10E–10H**：见[集成结果](INTEGRATION_TEST_REPORT.md)、[安全审计](SECURITY_AUDIT.md)、[平台结果](PLATFORM_COMPATIBILITY.md)和[发行门槛](RELEASE_READINESS.md)。任何未运行、被忽略或仅交叉构建的检查不计入原生结果。

## 代码质量发现

| 发现 | 处理或仍保留的理由 |
| --- | --- |
| 原生入口误用了前端不存在的 `error` 通知类型 | 使用设计系统已有 `danger`，重新类型检查与 Lint。 |
| 正式资源从旧探针目录生成；真实浏览器的默认 SDK 请求未出网 | 禁止构建回退旧资源；默认 Fetch 在 SDK 绑定，浏览器真实 HTML/F5/写入回归。 |
| Headless Windows 冒烟以前强制终止子进程且未检查退出码 | 增加真实当前用户 IPC 停机、退出码与发现文件清理判据；Unix 保留 SIGTERM 判据。 |
| D 盘数据根位于仓库下时，受管 pnpm 版本探测超时 | 受管 `pnpm@10.32.1` 默认会按父工程声明切换版本。固定健康命令禁用自动换版并启用离线模式；有冲突声明的五归档测试和 D 盘真实 IPC 回归通过，未修改全局配置。 |
| 旧 NSIS overlay 依赖早期 staging 路径和手工工具 | 固定四个工具归档摘要，复用编好的两份 PE。明确不签名、不改二进制；本机编包并核对载荷，不运行安装器。CI 仅手动选择生成测试附件。 |
| `complete:false`、unsupported 与明确忽略的测试 | 这是已观察到的限制，不删代码、页面或测试以改变分母；原生失败/未跑单独登记。 |
| Mock 与 fixture | 仅开发、契约与测试使用；固定数据不是健康、下载或真实运行证据。构建产物无开发 Mock 依赖。 |

## FBI-006 能力分类

| 类别 | 审计结论 |
| --- | --- |
| 已实现并复验的子集 | Windows x64 五种受管归档、固定框架 checkout、冻结依赖、Miao SQLite 补件、显式 Bridge 登记；已审核的 Redis/SQLite 管理、Guoba 样本、关闭 GUI 后 owner 继续运行。均以各自前置条件为限。 |
| 部分实现 | `instance.lifecycle` 可监督已审自定义入口，不提供默认框架启动；`backups.sqlite` 不覆盖整实例；AOF 只在独立同版本进程实跑；`database.leveldbInspect` 只报告锁与清单；更新 CLI 只验签不应用。 |
| 契约或降级入口 | `instance.install` / `instance.frameworkStart` 声明不支持完整链路；`accounts.login` 未向产品桥接完整挑战/回调；`updates.apply`、`backups.instance/encryption/migration` 无可用产品操作。不得把页面或任务结构当作实现。 |
| 未测或未交付 | [能力矩阵](GUI_CAPABILITIES.md)列出平台、角色与 transport 的有意拒绝，以及 `runtime.*`、`tasks.pause`、自定义插件目录、更新/时区调度等实际未交付能力。其余需求和外部限制逐项见[覆盖矩阵](REQUIREMENTS_COVERAGE.md)；不因编译、交叉编译或测试样例而升级支持范围。 |

## 恢复顺序

下一次从 [进度及恢复点](PHASE10_PROGRESS.md) 开始。受审 TRSS 在 Redis 连接失败时存在上游启动数据库的分支；Miao 会构造并记录 Redis URI。不可简单放行 `execution_profile.verified` 或在 YAML 写入管理器凭证来宣称默认启动完成。先验证单所有者配置、启动、重启、停止和持久化，再做整实例可验证恢复及更新替换/回滚。账号扫码、干净安装/卸载、签名与其他平台须另备真实授权或设备。
