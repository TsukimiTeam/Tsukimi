# Phase 10-R3：实例迁移与桌面更新

## 开工记录

只执行 R3，不变更系统设置、用户实例或正式发行状态。工作区为无 HEAD 的 `master`，已有文件与修改全部保留。先核对 R1/R2、Phase 10 进度、停止态快照和独立 Server 激活；它们分别保留，Server 探活不计作桌面更新。

| 顺序 | 本次工作 | 依赖与主要风险 |
| --- | --- | --- |
| 1 | 离线迁移封包、目标预检和交接防重 | 现有项目句柄与快照扫描；待解决文件与事务提交、目标重放、私有 RDB 兼容和宿主路径。 |
| 2 | 桌面配对签名、隔离探活和激活 | 用户级 Windows x64、WebView2、同用户 IPC；待解决活跃实例、旧/新库、更新中断和文件占用。 |
| 3 | 正式 Vue 反馈、隔离实跑、证据收口 | 已有受管归档、两套私有 owner、临时密钥和回环更新源；外部平台与正式签名另验，不发布。 |

## 迁移：离线交接，不是复制并启动

- 实现：[迁移任务](../../crates/core/src/instance_backup/migration.rs)、[schema 12](../../crates/core/migrations/0012_instance_migration.sql)、[仓储](../../crates/runtime/src/instance_archive.rs)、[CLI](../../apps/cli/src/migration.rs)、[ADR 0021](../decisions/0021-phase10-r3-migration-desktop-update.md)。均仅当前用户认证 IPC；不把主机的控制权交给 Web/HTTPS admin。
- 只接受停机的 Miao/TRSS；用户另行确认其他写入者也已停止。导出普通项目文件、Git、插件与插件数据、配置、用户文件、无活动侧车的 SQLite，以及由已归属 Redis 正常保存的私有 `dump.rdb`。外部数据库另行迁移；Redis 凭据、Bridge 授权/会话、管理器凭据、任务和调度不出包。项目自身的配置、Git 或数据**仍可能含秘密**。`node_modules` 和内置依赖缓存不打入包，依赖目录外的可识别原生载荷拒绝，避免悄悄漏掉必要文件或移植 ABI 产物。限 32,768 项、8 GiB、路径深度和时限；打开文件和目录拒绝重解析点和多重链接。源捕获对照两轮文件 SHA-256；目标核对目标 ID、版本/架构、目录拓扑、文件总量、卷可用空间和逐项 SHA-256。
- 新实例采用目标 owner 的私有实例路径。可移植的相对启动文件/CWD、日志和终端选项随清单保留；不重放源环境、命令参数、自动重启、运行时 ID 或原 Redis 端口。源项目配置字节不做字符串替换：项目和插件中的绝对路径、额外监听端口、外部服务、账号与环境参数必须人工逐项检查。绑定目标本地已核验运行时并重建冻结依赖和原生补件，RDB 只允许由相同版本的已审私有 Redis 打开，端口和凭据重新分配。
- 导出提交同一事务内保存启动围栏、关闭既有计划任务并记审计；目录提前完成但只有已提交围栏的源才能发出票据。票据含独立随机交接码，包内只存其承诺。导入在新 staging 校验、发布，不覆盖已有路径；未提交的失败可修复传输后发新请求，成功脚本不得重复导入。同一源/票据有持久唯一约束，目标登记后先 held，核验后方可允许另行启动。源不能从管理器启动、重启、遗忘再登记或用原备份直接克隆。没有对上游账号服务的全局锁，也不能阻止手工运行、克隆旧管理库或其他管理器启动同一账号；不得在两个位置手工启动。

### 操作顺序

1. 目标运行 `tsukimi migration --data-dir <目标数据根> target` 获取 `hostId` 并准备私有 inbox。源正常停止实例，确认 SQLite 已关闭/检查点落盘、Redis 已保存，没有活动写入。
2. 源运行 `tsukimi migration --data-dir <源数据根> export <instanceId> <目标hostId> --confirm`。用 `tsukimi migration --data-dir <源数据根> task <taskId>` 等待终态，成功后用 `ticket <instanceId> --confirm` 获取敏感 JSON。不要把交接码放 shell 参数、公开日志或与包一起上传。保留本机原项目和数据库。
3. 通过核实身份的独立可信渠道交接票据，用受控加密介质或另行授权的加密传输复制整个 `backups/migrations/out/<migrationId>` 到目标的 `backups/migrations/in/<migrationId>`；目标只读验包，不提供公开上传 URL，也不加密该目录。使用目标私有 inbox 继承权限，勿复制源 ACL。
4. 在 PowerShell 以 `Get-Content -Raw -LiteralPath <私有票据文件> | tsukimi migration --data-dir <目标数据根> preview --confirm` 预检，再用 `import --confirm` 提交并观察任务。取得新的 `instanceId`，核对 SQLite、插件、配置和端口，安装及重新绑定目标运行时。`tsukimi migration --data-dir <目标数据根> activate <instanceId> <sha256> --confirm` 解除 held，不执行程序。随后手动启动并核对进程、Redis 及框架健康，按账号操作规程验证服务。
5. 篡改、占用、取消或复制中断时，不启动未登记的目录，先看任务及已有实例再重做；源已出有效票据后不提供盲目解封。要安全回迁，应先完成目标接管、正常停机，再从现任目标发起新的单向交接；目标丢失则需人工核对，防止原账号双开。

## 桌面更新：成对制品与两类存放策略

- [更新 feed](../../apps/desktop/src/desktop_feed.rs)、[协调器](../../apps/desktop/src/desktop_update.rs)、[私有仓储与 owner 锁](../../crates/local/src/desktop_update.rs)、[Vue 更新页](../../apps/frontend/src/views/UpdatesView.vue)。正式渠道为构建时指定的固定 HTTPS 根与独立 Ed25519 公钥；清单限定 stable、Windows x64 MSVC、安装形态、SemVer、有效期、IPC 协议和 schema，分别签两份 PE 的字节长度和 SHA-256。禁止跳转；下载按签名长度限流，暂存后在固定名称、固定句柄上双重验签/验字节。不下载执行通用安装器。没有生产材料时产品降级，不指向猜测地址。来源契约见[发行约定](../../distribution/manager-updates.md)。
- 安装版保留安装目录的基础 Desktop/Daemon，代际在 `<用户数据>/desktop-updates/installed-<安装目录摘要>`；已有快捷方式及受支持的用户自启指向原启动器。便携版在 portable marker 同根的 `data/desktop-updates/portable` 保存相对选择，更新不覆盖包根 PE 和项目数据。两策略都只切换已签的 Desktop＋Daemon 对，未原生验证 NSIS 的 install/upgrade/uninstall 生命周期。
- 界面检查、确认后下载、真实字节进度、下载期取消、拒绝繁忙、快照、探活、激活和失败状态均来自正式 `desktop_request`。只以自己的配对 Daemon 更新，核对映像、版本和当前代际；不关闭独立 Server。`onlyIfIdle` 拒绝正在运行、未清理或仍有任务的实例，不强行停机器人，亦不重放启动。收到成功停机收据，再取得排他的离线 owner 锁；拒绝侧车或写占用，备份旧管理库，核验 SHA-256 和候选 SQLite `quick_check`。候选 Daemon 只在副本执行迁移、健康/停机请求，不装插件、不运行调度或机器人；候选 Desktop 必须真正初始化 WebView 并由嵌入 Vue 回报。
- 激活前保留原选择；发生读写/探活失败且停机已确认时尝试恢复原 Daemon。`pending` 是写盘状态，进程异常退出后由原启动器读回；部分下载、未验证候选或争用不成为活动代际。激活记录使用同卷原子替换，启动时重新核对签名及两份 PE。激活后禁止自动用旧程序打开新库，即便候选之后启动失败。人工恢复必须先双端停机，校验 `snapshot.json` 对应的 `manager-before.sqlite`，在隔离副本和配套旧版验证，不覆盖活库；先核对快照之后的业务写入及迁移围栏/票据，避免回退登记造成双开。试验不假定断电时存储介质在任何条件下可保证写盘。
- 测试构建使用编译选项 `update-test-channel`、专用私有根标记、固定 IPv4 回环和进程内临时签名身份；标准构建不读取测试环境变量。没有生产私钥、生产签名、GitHub Release、系统服务注册或应用发布。

## 实际验收（2026-12-09）

Windows x64 `10.0.26300.0`，本机 WebView2，Rust stable `1.100.0`、Node `24.6.0`、缓存的 pnpm `11.25.0`。隔离根使用独立进程、NTFS 当前用户权限和回环端口。以下日志均在 `target/phase10-evidence/`，台账不包含签名私钥、迁移票据或用户业务数据。

| 命令 / 入口 | 实际结果与证据 |
| --- | --- |
| `python -B -u -X utf8 tests/phase10/r3_migration.py --server <R3 Server> --cli <R3 CLI> --cache <已审归档根> --temp-parent target/phase10-evidence` | `r3-offline-migration-final.log`，退出 0。两个 owner 各自导入真实 Node 24.14.1/Redis 8.12.1（源另有 MinGit 2.56.1）。拒绝 HTTP admin、活动实例导出、外置原生载荷、错目标/错票据/同长度篡改、未绑定激活、held 启动和重复导入。SQLite `quick_check` 与两条含中文的提交数据、CRLF 配置和插件数据读回；目标真实 Redis 读回源值、重新生成凭据，在源端口被占用时另选端口，使用目标运行时 ID。源停机后及重开后不能启动或克隆，原文件/RDB 保留。真实 Node 生命周期测试入口，无真实账号或上游登录。活动 Node 试验也证实 `onlyIfIdle` 返回 `OWNER_UPDATE_BUSY` 且不换会话。 |
| 同上缓存、`python -B -u -X utf8 tests/phase10/instance_snapshot.py --server <R3 Server> --cache <已审归档根> --temp-parent target/phase10-evidence` | `r3-snapshot-regression-final.log`，退出 0。原停止态项目＋私有 Redis 恢复仍可用；实际 SQLite 两行、Redis 读回、凭据换新，拒活动 WAL、硬链接、归档篡改和 Web admin，原目录不动。 |
| `python -B -u -X utf8 tests/phase10/r3_desktop_update.py --base <测试基座> --candidate <测试候选> --node <本机 Node> --temp-parent target/phase10-evidence` | `r3-desktop-update-final.log`，退出 0。正式 WebView2 更新页触发两种形态更新、旧版退出、新 GUI/Daemon 实际启动、版本和 PID 路径正确；业务库 `12→13`，旧管理库 SHA-256 与 `quick_check` 通过，原基座 PE 哈希不变。在版本不匹配、错误签名、同长度制品篡改和真实 SQLite 写入句柄占用时保留旧配对；GUI 取消及强制中断下载时保留旧 Daemon，重开显示中断。在隔离克隆上实际旧 Daemon 返回 `SCHEMA_TOO_NEW`（退出 1），而非降级活库。 |
| `cargo +stable test --locked --offline -p tsukimi-cli --test manager_update applies_signed_server_and_preserves_active_on_failed_probe -- --ignored --exact`（`TSUKIMI_MANAGER_TEST_CANDIDATE` 指向先前隔离构建的 `0.1.1` Server） | `r3-server-signing-regression.log`，1 通过；独立 Server 正常激活及候选版本不匹配撤回。**不是桌面更新测试。** |
| `cargo +stable fmt --all -- --check`、`cargo +stable fmt --manifest-path apps/desktop/Cargo.toml --all -- --check`；`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings`、独立桌面同目标默认与 `--all-features` | 均通过；见 `r3-workspace-clippy-final.log`、`r3-desktop-clippy-final.log`、`r3-desktop-production-clippy.log`。 |
| `cargo +stable test --locked --offline --workspace --all-features`、独立桌面 `cargo +stable test --locked --offline --manifest-path apps/desktop/Cargo.toml --all-features` | 主 workspace 165 通过、22 默认忽略，桌面 4 通过、1 默认忽略，均无失败。`r3-workspace-test-final.log`、`r3-desktop-unit-final.log`；上方真实签名专项不重复计数。 |
| `pnpm lint`、`pnpm typecheck`、`pnpm build`、`pnpm test`（指定 R3 Server `TSUKIMI_PHASE08_SERVER`）、`pnpm contracts:freeze`、`pnpm contracts:check` | 最终通过；实际 Node 90 条、Vitest 26 条，37 份冻结契约、262 DTO、133 操作。见 `r3-pnpm-*-final.log`。 |

默认沙箱首轮阻断 Windows Named Pipe，Rust 临时路径和 Node 回环还有错误；当前用户上下文复跑，未改变系统安全配置。最初归档根缺 MinGit；换用 R1 留存并由程序重新验证摘要的完整归档。初轮 WebView2 自动化没有成功点击；脚本按 UTF-8 读取、单独传参数后通过。全量初轮的旧 schema/IPC 路由断言由 11 / 旧集合更新至 12 / 当前集合，保留旧数据、快照及未来版本拒绝的测试。

### 测试制品复现与指纹

先 `pnpm build`，再 `cargo +stable build --locked --offline --release -p tsukimi-daemon -p tsukimi-server -p tsukimi-cli`，以及 `cargo +stable build --locked --offline --release --target x86_64-pc-windows-msvc --manifest-path apps/desktop/Cargo.toml --features update-test-channel`。使用 `python -B -u -X utf8 tests/phase10/r3_build_update_variant.py --temp-parent target/phase10-evidence` 在新源码副本编译 `0.1.1` 配对及真实测试迁移 SQL（schema 13，仅测试，不进入生产迁移列表）。最后一次桌面复跑仅变更了 Desktop 与 Vue，`--daemon-pairs` 复用此前实际编译的两份未改 owner。正式构建不使用测试选项。

验收后复建 `--release` 标准 Desktop（不启用测试选项）及 Daemon/Server/CLI，分别见 `r3-desktop-standard-build.log`、`r3-standard-owner-build.log`。直接扫描确认规范输出路径的标准 Desktop PE 不含 `TSUKIMI_R3_TEST_FEED`，隔离试验 PE 含该入口；标准构建未注入生产公钥或地址。

| 本机验证制品 | 字节数 | SHA-256 |
| --- | ---: | --- |
| R3 Windows Server（迁移与快照回归） | 38350336 | `b785c9c3ad3736b031a145791c649b053f4f5d8fb1e9cefb186da8452cec50fb` |
| 测试 Desktop `0.1.0` | 24516608 | `9c3b15e351c86fa8378ae3701d4afc55cdb48e380d2642eddd1552403c5f477f` |
| 测试 Daemon `0.1.0` | 25252864 | `4e4ecf2ae6a7c4b28d959494a5512a07ddc6869f732e4d28c954df915d1f83c3` |
| 测试 Desktop `0.1.1` | 24517120 | `b39f4a04b016ac2ccc4807a21438f802c48c5e503596a872e4fac8873f504ddd` |
| 测试 Daemon `0.1.1` | 25004544 | `2d96effd2ac2f184974a2d3ba68f4ac7502becc9ebdaf4bc491641e3a8ecc261` |

## 尚未验收或未交付

- **迁移范围**：同机双独立 owner 证明协议及文件恢复，不证明跨两台实际物理机、跨 OS/CPU、真实账号互斥或不同版本 Redis/Valkey/AOF 兼容。其他目标当前明确拒绝。目标依赖和原生补件须手工按源锁重建；任意配置语义、库外数据和厂商适配器文件需另外审核。未实际耗尽磁盘；空间门禁有实现，未用生产卷充满验证。未提供内置迁移加密与自动保留清理。
- **桌面范围**：安装布局以隔离目录放置两份真实 PE，没有运行 NSIS、写快捷方式/注册表或验证跨卷迁移。物理断电与文件系统掉电持久性未测，只测试 GUI 进程退出、真实文件占用和原代际恢复。生产 HTTPS 更新源、发布公钥部署、Authenticode、静默/定时更新及其它 OS 仍未交付或待验；未承诺新的发行候选可发布。
