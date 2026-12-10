# Phase 10 增强版进度

## R5 最新状态（2026-12-10）

R5-A只读发现完成部分；B工具实现但真实通信未验，C～J客体验收尚未完成，K宿主回归/候选/报告部分交付。先本地官方认证和Tools，再实际传输/基线；不得仅凭Clean-Windows名称恢复快照。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

2026-12-10 后续增量包含 Registry v3 多源模型、来源选择与逐源通报，运行权限策略和界面已有回归。跨平台安全执行器尚未实现，完整计划未完成。见[专项验收与剩余工作](internal/phase10-multisource-isolation.md)。

2026-12-10 的增量覆盖本机 GitHub 安装反代、独立 Registry v2、签名告警与可恢复隔离。详见[实现与验证](internal/phase10-install-protection.md)。

开工日期为 2026-12-08。`master` 没有 HEAD，接管时 Git 的 1,140 个可见文件均未跟踪。改动前已在 `target/phase10-evidence/takeover-source.zip` 逐文件备份并校验 ZIP，2,310,435 字节，SHA-256 `59ae7bc87c10e62e7028aafd41117274a5ed33f61cf33e2e41f962575e27df6c`。忽略的依赖、构建缓存和用户数据不属于此源码备份。

| 子阶段 | 当前状态 | 工作、依赖和验收依据 |
| --- | --- | --- |
| 10A | 基线完成 | 接管快照、原始范围、35 个 PRD ID、实际源码与复验入口已登记。 |
| 10B | 部分完成 | SDK、嵌入、会话、偏好实跑；Windows Shell 接受测试通知且三种持久关窗实跑。自启真实注册、选择器互动及完整通知送达仍欠实证。 |
| 10C | 部分完成 | R1 通过 Windows x64 开发机专项。正式创建页从空路径在线检出 Miao 与伴随仓库，三次传输失败后界面重试成功。双框架真实启动、私有 Redis、截图和 Bridge 已验，Miao Redis/浏览器故障后恢复与管理器重启通过。真实账号和干净机门禁独立。 |
| 10D | 部分完成 | 原停机项目＋私有 Redis 恢复和独立 Server 签名激活保留。R3 交付 Windows x64 本机 IPC 离线交接及正式桌面签名成对更新；已在同机双 owner、隔离安装及便携目录实跑。真实跨主机/跨 OS、生产渠道、干净机 NSIS、账号交互、Valkey/AOF 仍待验或未交付。 |
| 10E | 部分完成 | 正式 WebView2 两框架同时运行时只退 GUI、重开接回相同 owner/Node/Redis；便携 ZIP、Edge 与现有双 HTTPS 证据覆盖有限场景，未完成全页 GUI 验收。 |
| 10F | 部分完成 | R4 修复管理器 SQLite 与 npm 测试链，保留 Dalek/Vue I18n 公告及外部运行时门禁。默认 Rust 与部分原生专项、当前 69 载荷扫描有证；第二用户及部分原生/负载无结论。 |
| 10G | 部分完成 | R4 新 Windows x64 PE/便携 ZIP、对应 SBOM/NOTICE 与 Linux x64 静态交叉 ELF；最新 NSIS compiler 623 未出包，Linux 原生、NSIS 与干净 VM 仍未验收。 |
| 10H | 未完成 | 现有证据与恢复指令已记录；不满足 Windows 首发及其他平台门槛。 |

本轮证据记录于[集成测试](INTEGRATION_TEST_REPORT.md)，源码覆盖见[需求矩阵](REQUIREMENTS_COVERAGE.md)。使用独立数据根及回环监听，测试不得接管用户项目。阶段历史报告保留原日期、结果和失败条件。

## R4 安全、许可及发行工程（2026-12-09）

[R4 专项报告](internal/phase10-r4-security-release.md) 包含公告处置、22＋1 忽略清册、确切候选和真实未完成项；[干净 VM 指南](internal/phase10-r4-windows-vm.md) 已交付。Windows 新便携包材料静态核验，最新安装器和真实 GUI 验收未完成；Linux 静态交叉链接并非原生验收。没有发布或生产签名。

## R3 离线迁移、桌面更新与数据回滚（2026-12-09）

两个独立 Windows owner 实测私有 Redis、SQLite、插件和配置的离线交接，目标重新绑定运行时及端口，源保持停机围栏、文件和 RDB；这不是跨 OS 实测。正式 WebView2 两种安装布局以回环源和临时签名，从 `0.1.0` 更新 Desktop＋Daemon 至 `0.1.1`，试验库真实从 schema 12 升至 13。失败在激活前恢复旧配对，发布选择后不允许不安全降级。原 Server 活性测试是独立证据。生产地址/签名、实际断电、干净机安装器、其他平台均不计通过。见 [R3 细节](internal/phase10-r3-migration-update.md) 和 [ADR 0021](decisions/0021-phase10-r3-migration-desktop-update.md)。

## R2 插件市场（2026-12-09）

双站社区索引生产 IPC 同步、Windows x64 Git/单 JS 双真实框架管理和正式嵌入 Edge 通过；持久签名、排除与撤销在隔离测试体系验证。实际制品、子阶段和剩余缺陷见 [R2 进度](internal/phase10-r2-progress.md) · [R2 测试](internal/phase10-r2-test-report.md)。正式 Registry 地址、许可、密钥、部署及签名 UI 全链路未完成，仍为 `partial`。

## R1 收口（2026-12-09）

历史故障定位到重复使用 Git 目录后第二次浅获取遇到 `shallow.lock`。改为独立获取目录并保持官方提交与三次预算。Windows x64 专项通过，完整证据见 [R1 报告](internal/phase10-r1-miao-installation.md)；保留真实账号、Miao 主人指令、干净机和发行要求。

## 续作开工：2026-12-08

已重新读取长期规范、总纲、阶段 10 提示词、需求和验收证据，并核查实际启动门禁及源码审计。Git 仍无 HEAD；现有未跟踪源码全部保留。没有干净 Windows VM 只阻塞安装验收，不阻塞功能实现。剩余事项按 A（未实现）、B（业务链路不完整）、C（本机可验）、D（干净 Windows）、E（其他平台）、F（账号/证书/授权）登记在[续作报告](internal/phase10-remaining-tasks-report.md)。

| 顺序 | 当前状态 | 动作与依赖 | 风险和判据 |
| --- | --- | --- | --- |
| 1 | in-progress | 私有 Redis、受管浏览器、真实默认入口和 Bridge；先 TRSS 后 Miao | 不放行未经验证的 profile；不泄漏 Redis 凭证、不允许上游脱管重启或重复数据库 |
| 2 | pending | 整实例备份、非覆盖恢复/迁移、更新替换/回滚 | 使用隔离数据、持久清单、哈希及失败补偿；单库快照不当整实例备份 |
| 3 | pending | 插件来源、账号交互、桌面通知/自启和原生交互 | 保留现有设计；账号外部登录和修改启动项分别授权 |
| 4 | pending | 19 个 ignored 逐项复核、可执行原生回归、安全/许可/SBOM、musl 调查 | 忽略的内部子入口不是独立通过用例；不发送私有依赖清单、不安装系统工具链 |
| 5 | pending | 正式资源构建、影响面回归、逐平台发行证据和文档 | 不发布、不推送；交叉编译与原生运行分别记录，未验平台不标就绪 |

**恢复点**：从 `crates/framework/src/types.rs` 的执行配置和 `crates/core/src/lifecycle.rs` 的 `spawn_reserved` 接续。用新建、无真实账号的数据根，先实现明确授权的固定版本启动配置、私有 Redis 与浏览器绑定；让进程启动和框架健康有独立证据。TRSS 必须验证 Redis 不可用时不会替管理器启动数据库；Miao 必须防止原始 Redis 连接日志泄露凭证并避免 PM2 双重守护。再验证两个真实默认入口的重启、停止与读回，才可调整能力。随后验证整实例恢复和更新替换失败回滚。

### 接续结果与恢复顺序

新优化版的 `resume-release-dual-gui.log` 已独立复验真实 `app.js start` / `app.js`、双实例、非测试入口、外部重启、两次真实 GUI 退出/重开及最终 RDB。Miao 分别观察到 `awaiting_account` 与显式无账号模式的 `initialized_without_account`；14 个插件、35 个真实锅巴字段和回调读改恢复，账号数仍为 0。TRSS 24 个插件，真实受管浏览器出 PNG，触发真实实例非零退出后按预算恢复和熔断。Miao 在线伴随 Git 获取与导入固定源码成功是两个不同结论。

1. 较晚的 R1 已通过 Miao 配套仓库冷装、正式 GUI 重试和启动故障专项。仍需独立验证受权账号交互、Miao 主人指令及干净机条件。
2. 停止态快照、新实例恢复、隔离 Server 激活及 R3 本机离线交接和桌面签名更新已验证；依赖重建自动化、真实跨主机/异平台、加密、生产渠道及干净安装器门禁仍独立。
3. 插件、Guoba 已复验已审来源；自定义/远端目录、账号交互仍缺。Windows 通知发送已接入，Shell 接受不等于系统展示；自启实际写启动项须单独授权。
4. RustSec/OSV 比对和 release 扫描已落地；逐项忽略与残余告警见[续作报告](internal/phase10-remaining-tasks-report.md)和[安全审计](SECURITY_AUDIT.md)。签名、逐件再发行授权、跨用户与压力测试未完成。
5. 测试制品只供隔离复测。没有干净 VM 不妨碍前述工程，也不降低最终用户条件。

依赖为已有受管归档、现成工具链、独立回环及私有目录。不可自动重试覆盖失败项目，不修改全局 PATH/代理或启动项、不关闭 TLS；Linux/macOS/ARM、账号及发行证书分别记录外部条件。

已核对的工具可以重复构建测试安装器。需提供可丢弃的 Windows x64 普通用户 VM 才能验证干净首次安装、升级、卸载和重装读回；实际扫码、正式签名/公证及其他目标原生 runner 分别授权。不把独立上游试验、进程 fixture、安装器解包或跨编译当作端到端通过。
