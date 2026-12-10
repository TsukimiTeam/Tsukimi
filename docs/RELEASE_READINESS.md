# Tsukimi（月见）发行就绪性

## Windows 完整首发增量（2026-12-10）

**仍未 Release Ready。** 已实现 Windows CI/候选/签名验收/标签自动发布、Pages 更新脚本、GPL-3.0-only、导航和动效。初版允许无 Authenticode，但不豁免功能、安全、许可和实际安装门禁。当前无 HEAD、远端工作流成功记录、生产信任或完整干净机证据；账号适配、安全执行器、DST、加密备份等仍有工程缺口。[实际结果](internal/windows-first-release.md) · [配置与操作](WINDOWS_RELEASE.md)。下方 R5/R4 为历史制品，不是本轮新 UI 的构建结果。

## R5 最新状态（2026-12-10）

当前仍不发行，且不宣布公开Beta。最新内部未签名ZIP/NSIS及修正后的458组件SBOM位于`target/r5/build-c9a300a8335e41dc88838b7750f6659f`；旧R4和R5中间包仅作历史。工程缺口、上游风险/许可、生产签名、VM客体全链路门禁未闭环。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

## Phase 10 当前判定：不发行

**没有 Release Ready 平台。** [R1](internal/phase10-r1-miao-installation.md) 保留 Windows x64 双框架正式运行的证据。[R3](internal/phase10-r3-migration-update.md) 已在同机双 owner 恢复私有 Redis/SQLite，并以临时签名和回环源实际更新两种桌面布局；独立 Server 激活仍单计。真实异机/跨 OS、生产渠道和签名、真实账号、干净机 NSIS、残余漏洞及运行库许可仍有门禁。[平台矩阵](PLATFORM_COMPATIBILITY.md)

### R4 最新候选与门禁

Windows x64 的最新 **未签名便携候选**在 `target/phase10-evidence/r4/candidate/tsukimi-0.1.0-windows-x64-portable-test.zip`（14,100,495 B，SHA-256 `561b78d0763c3b8535f5daa622a96a4728635a47dc7b28ddde4e4bcd558f90c5`）。七个 ZIP 成员及 69 个敏感标记扫描对象已做静态核对，包括 SBOM 和嵌入资源；新 WebView2 冒烟**未通过环境前置**，不以旧版冒烟替代。静态 CRT 缩减了独立 VC Redist 的直接导入，Desktop 仍需系统 UCRT 和 WebView2。最新 NSIS 已 staging，`makensis` 623 失败且复跑审批未完成，**没有新安装器，没有安装/升级/卸载实证**。旧制品仅作历史。

已修复管理器 SQLite 到 3.54.1、移除可选 RSA 锁命中、定向修复 glob/minimatch 测试链；Dalek 已在候选用安全后端但扫描仍命中，Vue I18n 仍无已验修复。外部框架冻结依赖、SQLite 补件与原生库安全/许可审处仍是工程门禁；六个 crate 缺当前包原始许可材料、静态 CRT 及项目授权待查。已出与便携包及实际 PE 相符的 [SBOM 和 NOTICE](THIRD_PARTY_LICENSES.md)，不是未生成 NSIS 的 SBOM。Linux x64 musl 有静态交叉 ELF，无原生运行实证。详情见 [R4 报告](internal/phase10-r4-security-release.md) 和 [干净 VM 指南](internal/phase10-r4-windows-vm.md)。

### R4 前历史记录

R2 生产接口与测试制品不是下表的历史发行候选。尚未部署正式 Registry、生产信任签名或跨平台复验，不以测试签名替代发行门禁。见 [R2 复验](internal/phase10-r2-test-report.md)。

| 历史未签名测试制品（不代表当前路径仍是此版本） | 字节 | SHA-256 |
| --- | ---: | --- |
| `apps/desktop/target/phase10-nsis-final-x64/cargo/x86_64-pc-windows-msvc/release/bundle/nsis/Tsukimi（月见）_0.1.0_x64-setup.exe` | 8,900,921 | `f8c474bf714ab9e8da0f069d719fd730e972fd9846186d5aaae81995f331fbd2` |
| `target/phase10-evidence/final-remapped-windows-x64/tsukimi-0.1.0-windows-x64-portable-test.zip` | 14,255,793 | `fa2f195c35cd2411c295cc9c184ba043e5ca5a46edacb2acc4342e7c6baeee48` |
| `apps/desktop/target/x86_64-pc-windows-msvc/release/tsukimi-desktop.exe` | 19,718,144 | `1911f1a9ed4d85aa1894fd4d009761d1be6b3a0e4a6e8717c3b9ccbf1d5bd418` |
| `target/x86_64-pc-windows-msvc/release/tsukimi-daemon.exe` | 21,469,184 | `9fb3804aa6cb8d8299afe51aac6e4261b14195852888c85ee43b8d35d04a64f1` |
| `target/x86_64-pc-windows-msvc/release/tsukimi-server.exe` | 31,106,560 | `39599a892ae39f295d9c208fd7a63522b2ce107f780295a051db050b93a47130` |

这些是本地测试制品，不应外传。最终 ZIP、NSIS 及两份解包 PE、Server 共 10 个载荷通过已知本机路径与 PEM 标记扫描，详见 `target/phase10-evidence/final-remapped-windows-x64/scan.json`。Windows PE 不是 Linux ELF；摘要不是发行签名，解包不是安装验收。未签名、上传或发布。[发行指南](RELEASE_GUIDE.md) · [集成报告](INTEGRATION_TEST_REPORT.md) · [安全审计](SECURITY_AUDIT.md)

## Phase 08 交接时的判定（历史）

**已支持的 Windows x64 本机和受限 Web API 可以交接前端；产品尚不可生产发行。** `ready` 只针对列明的交付和环境；`partial` 有实证子集，`blocked` 不提供上线保证。Phase 08 不制作正式 UI、执行远程 CI、安装、签名或发布。[原始验收](acceptance/phase-08.md) · [交接入口](FRONTEND_HANDOFF.md) · [许可门槛](LICENSES/NOTICE.md)。

| 交付面 | 状态 | 证据与不可承诺范围 |
| --- | --- | --- |
| v1 API、类型、Mock、SDK 和交接 | ready（开发交接） | 34 个冻结契约、226 DTO、112 操作，真实响应验证、开发场景、请求中止与事件恢复；无正式 Vue/PWA 或 GUI 全页验收。 |
| Windows 私有 owner、同用户 IPC、运行时、受控进程与 GUI | ready（列明原生子集） | 五归档、专用进程树、导入、终端、GUI 离开/重连；不同普通用户、GUI 极端退出和异常恢复范围见验收，不承诺完整框架。 |
| TRSS/Miao 安装、版本、真实默认启动 | partial | 固定源码/导入、真实 loader/Bridge、外部 TRSS 指令与受管 fixture；TRSS 内部 Windows 或 Unix exec、Miao PM2、完整安装/默认启动和框架更新仍不开放。 |
| 账号、Guoba、插件、锁定依赖 | partial | 观察、受限交互/已审回调、固定插件 Git 与离线冻结；账号平台登录、任意脚本/组件、自定义来源与全量 addon 不开放。历史 npm 在线证据未计作本轮复跑。 |
| Redis、SQLite、备份、调度、诊断 | partial | 私有 Redis RDB 和受限写入、SQLite WAL/非覆盖恢复、固定时间偏移/本机诊断。生产 AOF、跨版本、外部 ACL/TLS、Valkey 原生、全实例/加密备份和通用迁移未完成。 |
| 远程与权限 | partial | 隔离 HTTPS/WSS、双主机、读权限/撤销和真实桌面 Rust 客户端轮询；无持久信任/OS vault、公网运行、远端执行/写入或完整远程 UI。 |
| Windows 便携、安装与更新 | partial | 未签名 ZIP、同卷中文路径迁移、隔离成对桌面更新与激活前回滚已实跑；NSIS 安装/卸载、跨卷、物理断电、生产渠道与 Authenticode 未验。禁止自动降级到不能打开新库的版本。 |
| Linux Headless / Linux、macOS 桌面 / ARM | blocked（原生产物） | Windows PE 证据不能代替 Linux ELF 或 Unix 原生 OS/ABI、WebView、Valkey/AOF；[已有原生复验配方](BUILD.md)，没有本机可用 runner。 |
| 生产供给链、发布/升级 | blocked | 开发 catalog 非生产签名，Node 发布者签名尚未核查完成；缺生产密钥、签名轮换、冷/升级/卸载矩阵、正式 SBOM/NOTICE 和逐物再发行批准。 |

## P0：不得绕过的安全/数据闸门

- 发行前必须审处未关闭的 RustSec/npm 公告。当前目标的已知构建路径/PEM 标记扫描已通过，但不是全量敏感信息认证。跨账号 IPC、各原生平台路径/关闭隔离、生产证书和主机级保护未验。禁止复用试验签名身份或开放任意 shell/文件/PTY。
- 停止态实例快照已验证非覆盖本机恢复；不包括外部数据库、自动依赖重建、跨主机或断电跨介质原子性。发行前须验证长时快照、保留、升级/卸载及恢复后完整启动。
- 正式发布必须有经验证的归档来源、逐件许可、生产身份、审计与签名。开发冻结散列不承担签名或授权职责。

## P1：修复和核心缺口

- 已修复旧会话替换与阻塞哈希并发预算、实例退出故障隔离、Guoba 写回不确定结果，并纠正 Bridge Schema/Mock 和 SDK 中止/续读语义。故障结果与修复后真实复跑见[验收](acceptance/phase-08.md)。
- Miao 主人指令重启、框架更新、账号授权、其他原生平台、系统安装、生产 AOF、完整安装器/更新回滚仍缺实证或实现，按能力保留降级。

## P2：后续体验

完整桌面通知/选择器/窗口状态、日志搜索与下载、字体包、时区/DST、可访问性和移动页、更多许可/索引自动化。Phase 09 入口只交已支持表面，未实测功能以明确禁用或待实现展示；等用户授权再开工。
