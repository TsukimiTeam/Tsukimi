# Phase 10 增强版验收（未完成）

## Windows 运行环境安装与故障提示（2026-12-14）

- 在 Windows 11 x64 虚拟机核对 0.0.3 安装器的 SHA-256 与发行包一致。Node.js 归档下载并校验了 36,358,527 字节，随后出现 `RUNTIME_IO`、`NotFound`、Windows 错误码 2。缓存中的归档 SHA-256 正确，实际文件名在 `.blob` 后多了四个 UTF-16 代码单元。
- 下载提交复用现有的 Windows 路径编码，将 UTF-16 终止符纳入重命名缓冲区。文件名长度字段使用路径本身的字节数。回归测试覆盖四种缓冲区对齐情况，验证缓存归档可以按精确文件名打开。[Win32 重命名结构](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_rename_info)
- 在同一虚拟机的独立数据目录，从「新建实例」成功在线下载并安装 Node.js 24.14.1。Git 下载较慢，取消该次剩余下载后，用官方归档复测完整批次。测试版从四份完整的部分下载缓存重新校验并提交，四个缓存文件名正确，Node.js 24.14.1、MinGit 2.56.1.windows.2、pnpm 10.32.1 和 Redis 8.12.1 均通过可用性检查。
- 在虚拟机 WebView2 中查看了中英文向导和任务提示。用缺失的离线归档复现 `RUNTIME_IO`，任务提示「找不到要读取的安装包」。社区索引请求出现连接失败时，界面提示「无法连接到下载源」。维护者索引初次返回 HTTP 404，复测同步成功并读取到两条记录。
- `cargo +stable test --locked -p tsukimi-service -p tsukimi-network -p tsukimi-runtime --all-features` 通过 61 项，3 个需额外原生环境的测试按配置跳过。对应 Clippy 全目标全特性检查、格式检查、`pnpm lint`、`pnpm typecheck` 和 `pnpm test` 通过。前端 65 项，Node 93 项，另有 1 项独立服务用例按配置跳过。验证构建为本地专用，试验包 SHA-256 为 `1143ef14fbb4a237c27ea2013394331b4ebfd2be6f3bfb24a4245b5a395cf393`。

## Windows 安装版默认启动（2026-12-13）

纳入默认安装目录、首次打开、后台复用和启动错误可见性的原生回归。实测平台及结果见[启动故障记录](../internal/windows-desktop-startup.md)。

## Windows 便携版回归（2026-12-13）

在独立数据目录中验证了 TRSS 的 Bridge 预加载、插件扫描、依赖计划、Windows 子进程命令和两种框架的新建确认流程。验证没有接入真实账号，平台发行门禁保持原状。详见[验证记录](../internal/portable-instance-repair.md)。

## Windows 首发基础设施与界面增量（2026-12-10）

部分交付：CI/候选/独立签名验收/标签自动发行、Pages 更新脚本、GPL、导航/任务抽屉/快速开始/计划摘要/切换动画，及跨主机会话清理。前端 52 测试、Phase10 Node 7、Python 打包 2、Service 7、Desktop 6（另 1 ignored）通过。全量 Node/Rust 仍有通信/权限相关失败；本轮没有新的原生 UI、候选、干净机或账号 PASS。[实施记录](../internal/windows-first-release.md) · [发行流程](../WINDOWS_RELEASE.md)。首次无 Authenticode 的方向已获批准，全部功能和实际验收门禁仍保留。

## 2026-12-10 引导滚动与路径告知修复

引导正文可滚动且操作栏保留，目录页及设置页展示当前桌面实际数据根/默认子目录，并明确偏好不迁移数据。已重建并更新本机便携程序，保留旧程序与数据。前端 35 测试、类型/lint、Desktop fmt/Clippy/4 测试、前端清单与 release 构建通过。原生 WebView 执行拒绝访问、正常会话审批超时，不新增 GUI 实跑 PASS。[记录及复验入口](../internal/onboarding-scroll-paths.md)。

## 2026-12-10 本机部署增量

四份 R5 程序和候选清单摘要、正式前端字节清单核对通过；独立便携目录及中文使用入口已生成。本次 IPC/HTTP/运行时下载受到执行环境限制，正常会话审批超时，不追加桌面运行或完整部署 PASS。详见[部署记录](../internal/local-deployment-2026-12-10.md)。原有发行门禁保持不变。

## R5 最新状态（2026-12-10）

R5部分交付：VMware只读发现、无密码工具、安全证据链、实际宿主回归和新候选完成；客体认证与通信/基线未通过，真实干净Windows全链路没有PASS。以R5完整报告/恢复点继续，原R1～R4保留为历史证据；无Release Ready平台。

[完整报告](../internal/phase10-r5-clean-windows-test.md) · [测试矩阵](../internal/phase10-r5-test-matrix.md) · [操作指南](../internal/phase10-r5-automation-guide.md) · [恢复点](../internal/phase10-r5-progress.md)

2026-12-10 多源增量已实现 Registry v3、逐源验证与通报、来源选择及恢复点来源核对。运行模式、网络与目录策略已有接口和界面，三个平台安全执行后端仍未实现。互操作、全量失败及待验收范围见[多源与安全运行专项](../internal/phase10-multisource-isolation.md)。本阶段维持未完成。

本轮安装反代、签名风险通报、自动隔离及仓库拆分的实际验收与环境限制见[专项记录](../internal/phase10-install-protection.md)。

**阶段未完成，没有 Release Ready 平台。** Windows x64 开发机的 [R1 专项](../internal/phase10-r1-miao-installation.md)已通过。正式 WebView2 在线冷装 Miao，故障重试、双框架真实默认入口及后台重接、私有 Redis/Chromium、Bridge 和锅巴均有独立证据。真实账号、干净 Windows 环境及签名发行待验；未签名 NSIS 只核对载荷。历史及其他缺口见[续作报告](../internal/phase10-remaining-tasks-report.md)。

| 范围 | 结果 |
| --- | --- |
| 10A | 接管保护与 35 ID 覆盖矩阵已建立，未提交、推送或发布。 |
| 10B | FBI-001/002/004/005 已测范围通过；003 部分，三种持久关窗和 Windows Shell 测试通知发送已验，选择器、自启真实操作及通知显示未验。 |
| 10C | 部分：R1 在 D 盘新目录通过生产 GUI 冷装及伴随仓库失败重试。两框架实测默认入口、私有 Redis、Chromium 和 Bridge；Miao 实测端口冲突、浏览器失败后恢复与管理器重启。真实账号与干净机门禁仍待验。 |
| 10D | 部分：原停止态项目/SQLite/RDB 恢复及独立 Server 激活/撤回保留。R3 验证同机独立 owner 的离线交接、正式桌面配对签名更新及激活前回滚。未验真实异机/跨 OS、生产更新渠道、账号登录和 Valkey/AOF。 |
| 10E | 部分：真实默认入口进程对正式 WebView2 的退出/重开保持；静态嵌入 Edge 和 Windows 便携流程验证有限窗口，远程全页及所有向导仍未验。 |
| 10F | R4 部分：主 Rust 166 通过/22 忽略，桌面 4/1；24 Node 合约/26 Vitest。公告、忽略项与失效探针详见 R4，不能以新版依赖或零敏感标记代替安全放行。 |
| 10G | R4 部分：已重建最新 Windows x64 PE/便携 ZIP、制品 SBOM/NOTICE 和静态 musl 交叉 ELF；新 NSIS 未生成，干净机及目标原生运行仍是门禁。 |
| 10H | 已保存阶段证据和恢复顺序；不满足最终验收，正式发行未授权也未执行。 |

## 最终报告索引

**R4 部分验收。** SQLite 和 npm 测试链修复的回归，以及新便携候选、69 载荷扫描和 Linux ELF 证据已验证。保留公告和逐项测试失败；最新 NSIS、干净 VM、生产授权与许可未完成。详见 [R4 台账](../internal/phase10-r4-security-release.md) 和 [VM 验收指南](../internal/phase10-r4-windows-vm.md)。

**R2 专项为部分验收。** 已核验双站五类真实索引、402 规范身份、缓存与退避、双真实框架的固定 Git/单 JS 生产 IPC 生命周期、实际 Miao Guoba 和正式嵌入 Edge。独立 Registry 本地构建/测试签名与主程序防回放回归不等价于正式 Registry 部署。缺生产授权材料及部分信任、依赖、平台实证。详见 [R2 阶段矩阵](../internal/phase10-r2-progress.md) 和 [试验报告](../internal/phase10-r2-test-report.md)。

### R3 专项

| 判据 | 结论 |
| --- | --- |
| 停机迁移与重复启动保护 | Windows x64 双隔离 owner 实测 SQLite/Redis 读回、独立运行时/端口选取、错误目标/篡改/重放拒绝、目标 held 和源重启后仍围栏；未宣称异机、异平台或真实账号。 |
| 桌面安装布局、便携版与负例 | 两套真实 WebView2、Desktop/Daemon `0.1.0 → 0.1.1`，试验库 `12 → 13`，保留原 PE。错误签名/摘要、文件占用、签名版号与实际进程不同、GUI 取消及下载中退出、旧库保护已验。未执行 NSIS 安装器。 |
| 回滚与独立回归 | 失败候选在激活前撤回；在私有副本拒绝旧 Daemon 打开 schema 13，不自动逆向迁库。原停止态快照恢复与独立 Server 签名激活均重新验证，Server 测试不计桌面证据。 |
| 不发行 | 无生产更新地址、公钥或私钥注入，无签名发行、发布或推送。未测试物理断电、真实跨机迁移及其他平台。命令、制品摘要和限制见 [R3 报告](../internal/phase10-r3-migration-update.md)。 |

| 事项 | 结果或可核查入口 |
| --- | --- |
| 1–4 阶段、FBI、真实补全与需求覆盖 | [进度](../PHASE10_PROGRESS.md) · [FBI-001～006](../FRONTEND_BACKEND_ISSUES.md#phase-10-处理结果) · [35 项矩阵](../REQUIREMENTS_COVERAGE.md)。D 盘 pnpm、Miao SQLite 与明确确认的 Bridge 安装是真功能；不把 `complete:false` 记作完整安装。 |
| 5 Rust | `crates/service/src/{web,auth,web_assets}.rs`、`crates/core/src/instances.rs`、`crates/framework/src/{install,native_addon}.rs`、`crates/runtime/src/provider.rs`、`apps/desktop/src/{shell,windows_shell}.rs`。 |
| 6–7 契约、Bridge 与正式前端 | [API](../API.md) · ADR [0011](../decisions/0011-phase10-web-session.md)、[0012](../decisions/0012-phase10-framework-dependencies.md)、[0013](../decisions/0013-phase10-miao-sqlite.md)、[0014](../decisions/0014-phase10-install-bridge.md)。SDK 绑定 Fetch，新增同源会话恢复与可选安装字段；Bridge wire 不变。保留 Quiet Lunar Precision，接入原生动作、安装审阅、外观本地偏好。 |
| 8–10 实跑命令及平台 | [集成报告](../INTEGRATION_TEST_REPORT.md) · [平台矩阵](../PLATFORM_COMPATIBILITY.md)。仅 Windows x64 本机有原生证据；Linux musl 交叉失败，Unix 与 ARM64 无可发布实跑。 |
| 11–12 制品、许可和审计 | [各文件大小与 SHA-256](../RELEASE_READINESS.md) · [许可与 SBOM](../THIRD_PARTY_LICENSES.md) · [安全审计](../SECURITY_AUDIT.md)。无签名、正式 NOTICE 或无漏洞结论。 |
| 13–15 未完成、前端返工和就绪判定 | [发行门槛](../RELEASE_READINESS.md) · [恢复顺序](../PHASE10_PROGRESS.md)。不需要重写前端；仍需验证原生选择、任务/终端和后续能力的 UI。所有平台都未达到正式发行条件。 |
| 16 用户需提供的条件 | 授权可丢弃 Windows x64 普通用户 VM 验安装/升级/卸载；账号、正式签名、其他平台 runner 及依赖漏洞源分别授权。不要提供生产密钥或已有机器人的凭证。 |

## 已有环境反馈修复（2026-12-10）

导入页直接验证并选用本机 Git/Node，确认启动入口后保存实例绑定；环境页独立“使用已有环境”。后端支持健康外部 Git 导入与外部 Node 显式入口启动，保留托管默认启动门禁与本机权限。Windows 隔离测试真实验证导入、进程日志、PATH、租约、停止和原项目字节不变；具体结果与未通过项见 [修复记录](../internal/existing-environment-launcher.md)。

## Web 终端首次设置（2026-12-10）

新增交互终端直接显示代码，不再要求用户翻文件；保留后台文件兼容，非终端输出不含代码，认证权限和 15 分钟时限不变。service 7 项测试通过。构建部署及原生限制见 [记录](../internal/web-setup-console.md)。
