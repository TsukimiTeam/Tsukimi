# Phase 10 续作与剩余任务报告

2026-12-08 至 2026-12-09。Windows x64 开发机、隔离回环和测试数据；不是干净 VM。没有 Release Ready 平台。以下日志路径均相对于本地 `target/phase10-evidence/`，除非另有说明。没有提交、推送、发布、注册系统服务、写当前用户启动项或使用真实机器人账号。

本文保留 R1 前的分类和失败。后续 [R1 专项](phase10-r1-miao-installation.md)已验证正式 GUI 在线冷装、Git 失败重试、Redis 与 Chromium 故障恢复及 Miao 管理器重启。

## 剩余事项 A–F 分类

| 类别 | 事项 | 实现/证据缺口与本次处理 |
| --- | --- | --- |
| A 未实现 | 跨主机迁移与备份加密、桌面/在线更新与业务库迁移后自动回滚、远端插件索引/自定义源 | 代码与验收均缺，不能归咎于 VM；独立 Windows Server 的本地签名激活是已实现子集 |
| A 未实现 | 托管字体、系统安装、自定义运行时根迁移、任务暂停、框架版本更新、生产 AOF/Valkey、LevelDB 安全数据访问、IANA/DST、持久远程凭证 | 原始需求保留，逐项源码审查后补全具备条件的功能，未完成继续单列 |
| B 部分链路 | Miao 从空目录实时联网安装、两框架账号/适配器登录、通用原生依赖、插件市场、恢复后运行环境重建 | 两真实默认入口已实跑；Miao 伴随 Git 实时获取失败与固定源码导入通过分开记录 |
| B 部分链路 | 代理对子进程统一注入、多主机写管理、整实例定时备份、安装版/便携更新 | 核查真实权限和数据边界，不以已有 DTO 或只读投影当完整管理 |
| C 本机已验证或可验证 | 默认框架、私有 Redis、TRSS 真渲染/重启/熔断、GUI 重连、真实插件和 Guoba、快照完整恢复；文件/目录选择器仍可在本机人工复验 | 双框架运行见 `resume-release-dual-gui.log`；新快照见 `resume-release-snapshot.log` |
| C 本机已验证或可验证 | 三种持久关窗行为、当前用户自启路径校验、依赖审计、制品扫描、逐项 ignored；Miao 在线冷安装可继续调查网络 | 持久设置用原生读取、关窗动作实跑；未用测试替代自启实际系统写入 |
| D 干净 Windows | NSIS 安装/升级/卸载/重装保留、干净无 Node/Git/pnpm/Redis 首用、普通用户跨卷布局 | 当前开发机受控 PATH 测试不能代替干净机最终验收 |
| E 其他 OS/架构 | Windows ARM64、Linux Desktop/Server x64/ARM64、macOS Intel/ARM64、Unix PTY/权限/Valkey/浏览器动态库 | 当前可修构建配置；原生运行需对应 runner，不能用交叉构建冒充 |
| F 外部条件 | 真实机器人账号扫码/验证码、正式 Authenticode、macOS 签名/公证、生产签名信任、第二用户及系统变更授权 | 不绕过认证，不生成虚假在线或签名；独立记录必要授权 |

## 1. 本次实际完成的功能

新增停止态项目及私有 RDB 快照和新实例恢复（ADR 0016）、创建页受审运行时补齐、固定 Git HTTPS 区分伴随仓库错误/有界重试、Windows 原生通知、独立 Server 本地签名激活（ADR 0017）。保持 Quiet Lunar Precision 与双语，不需前端重做。主工作区新模块 `crates/core/src/instance_backup.rs`、`crates/runtime/src/instance_archive.rs`、`apps/cli/src/server_update.rs`、`crates/local/src/server_installation.rs`；桌面新增 `apps/desktop/src/windows_notifications.rs` 并接入失败事件。OpenAPI 231 DTO/116 操作、34 份冻结契约，SDK/types/开发 Mock 同步；启动阶段由 ADR 0015 定义，Bridge wire 未变。

## 2. Miao 真实默认入口

用新 D 盘中文空格路径，导入固定真实备份源码（`de0971381cc168038e740559be28cf354acf6985`）和真实 miao-plugin，重新冻结安装依赖，复验官方 SQLite N-API 补件。真实 `node app.js` 先到 `awaiting_account`，终端出现实际 QQ 提示，Bridge `connecting`，没有账号。正常停止保存 RDB。以上游的 `skip_login` 配置另启新会话，达到 `initialized_without_account`，实际插件和 Guoba 读改恢复通过，真实在线账号 0；不登录或绕过认证。最新在线冷装复跑失败在 `plugins/miao-plugin` 第二次 Git fetch（退出码 128，短诊断不泄露原文），不是默认入口不工作，参见 `resume-miao-cold-current.log`。已拆检查用与生产受审 execution profile，启动仍必验 pin。Miao 主人指令实际重启未证。

## 3. TRSS 真实默认入口

新目录从固定提交 `d94cb7f884b13206649b48701b1a9a5d47a2e2f4` 联网创建，冻结依赖、登记 Bridge，以真实 `node app.js start` 初始化。24 个插件、Bridge ready、账号为 0。实际 stdin `#重启` 退出码 0，等待新 session/Node，日志延续；独立测试插件在同一框架进程触发非零退出 17，证明一次异常恢复、第二次熔断，不把正常重启记作异常。显式重启后与 Miao 共存；两次从正式 WebView2 退出 GUI 并重开，owner generation、Node 和 Redis 身份均不变。期末两实例正常停止，RDB 保存、私有树清理，退出 0。

## 4. 私有 Redis 与浏览器

真实私有 `redis-windows` 8.12.1 MSYS2（DLL 随归档），两实例端口不同，认证连接与进程 PE 路径相符、临时 Redis 凭据未进入受检终端或配置。实际浏览器均为受管 `chrome-headless-shell.exe` 158.0.8127.107。真实 TRSS upstream Puppeteer PNG 6,999 字节，SHA-256 `e5b8164efd356391cc599fa292b3f8d35d5f8ec4cda8968cc5d78b89c43ed920`；Miao 原版 renderer 通过受审适配生成 6,440 字节 PNG，SHA-256 `54bbb2791f5afca5c3cf0ca0ce9173a0d90b64f4691949142d9c616dfe52dd8a`。私有 RDB 恢复后 Redis 用新凭据实际读回；生产 Valkey、AOF、外部 TLS 管理未交付。

## 5. Bridge 实际运行

TRSS 与 Miao 都在真实默认入口内运行已登记 Bridge；检验相应真实 session、新鲜度、插件与无账号语义。Miao 预登录 `connecting` 不是就绪；显式无账号模式稳定连接。真实扫码、挑战转发和租户账号授权未验/未贯通；没有杜撰账号上线时间。

## 6. 插件与 Guoba

`resume-ignored-plugin-lifecycle.log`：从真实受审 `planet-plugin` 仓库检出两个固定版本，两个实际上游 loader 下验证启停排除、两次更新回滚、dirty/未知目录拒绝及保留式卸载，不用源码检出冒充插件业务可运行。Miao 真实进程中调用真实 miao-plugin Guoba 35 字段，并用 `getConfigData` / `setConfigData` 读改和恢复 `rankNumber`；不是模拟 schema。市场仍是 4 个编译期条目（2 个允许检出），没有远端或自定义目录、自动安装所有插件依赖或版本发现。见[源码市场审计](technical-audit/06-插件市场与插件管理.md)。

## 7. 托管隔离

真实 owner 的 PATH 仅 `System32`，另故意给父进程设置无效 `NODE_OPTIONS`、伪 `NODE_PATH`、`PM2_HOME` 与 `app_type=internal`。用实际运行时 PE 完整路径和并行 Node/Redis/browser 身份核对，非版本字样；绑定 Node 24.14.1、MinGit 2.56.1.windows.2、pnpm 10.32.1，冻结且禁安装脚本，固定补件为真实原生模块。D 盘新项目由 C 盘专用固定试验种子迁入，不是现有管理数据跨卷热迁移。不改全局 PATH 和缓存；未覆盖通用用户环境模式、所有配置覆盖组合或干净宿主。

## 8. ignored 测试

主 workspace 最终 **146 passed、0 failed、20 ignored**（原 19 项加本轮真实签名更新专项）；桌面 4 passed、1 ignored。以下 **Y/N** 分别表示是否必需联网、是否还需另一 OS、是否需要真实框架；原生 Windows 为现有环境，不需要另一 OS。`发行相关` 表示所覆盖的能力是门禁，而不是必须重复跑历史探针才可发行。没有删除 ignore 或降低断言。

| 定义（文件及名称） | 目的/为何忽略 | 网络/另一 OS/真框架 | 当前开发机结果、实现缺陷与发行关系 |
| --- | --- | --- | --- |
| `crates/core/src/redis_admin.rs` · `real_windows_redis_admin_scan_types_ttl_and_rdb_restart` | 真实 Redis 归档、认证、类型/TTL、RDB | N/N/N | 显式 **1/1**，`continued-ignored-real_windows_redis_admin_scan_types_ttl_and_rdb_restart.log`；发行相关 |
| `crates/core/src/lifecycle.rs` · `cleanup_child_entry` | 父测试的指定模式真实子进程 | N/N/N | 已随父用例执行，不独立启动/计数；父回收用例通过 |
| `crates/core/tests/bridge_upstream.rs` · `actual_upstream_bridge` | 固定框架、受管 Node/Redis、实际 Bridge | N/N/Y | 接管期独立 **1/1** (`bridge-upstream.log`)；本轮真实生产默认入口和新 session 另验；发行相关 |
| `crates/core/tests/runtime_native.rs` · `real_external_node_registration_permissions_and_non_destructive_removal` | 绝对工具路径、授权及卸载不触及用户文件 | N/N/N | 显式 **1/1** (`continued-ignored-real_external_node_registration_permissions_and_non_destructive_removal.log`)，发行相关 |
| `crates/framework/src/dependencies/tests.rs` · `real_windows_frozen_workspace_and_plugin` | 固定 Node/pnpm、官方小包缓存，测三个 offline scope | N/N/N | **1/1** (`resume-ignored-frozen-workspace.log`)；实际隔离安装，仍不是通用原生依赖支持 |
| `crates/framework/src/dependencies/tests.rs` · `real_windows_official_registry_populates_private_cache` | 实取官方 npm 固定包；锁、SRI 和隔离缓存 | Y/N/N | **1/1** (`resume-ignored-registry.log`)；发行相关 |
| `crates/framework/src/native_lifecycle.rs` · `actual_framework_start_missing_account_restart_and_stop` | 独立旧原生生命周期探针、真实双框架 | N/N/Y | 当前可用专用试验。未独立复跑此旧入口；新生产 owner 在真实入口上复测强于此路径，旧探针不计通过 |
| `crates/framework/src/native_lifecycle.rs` · `actual_miao_local_command_handoff` | 上游原始启动方式及 PM2/npm 后备机制 | 条件/N/Y | 已知旧路径触发 npm fallback；不在已登录宿主复现脱管分支。新默认适配禁 PM2；真实 Miao 主人重启仍是发行门禁 |
| `crates/framework/src/native_runtime.rs` · `prepare_reviewed_trial_runtimes` | 留存受审 Node/pnpm/Redis 路径切片 | N/N/N | **1/1** (`continued-ignored-prepare-trial.log`)；测试准备，不等于安装产物验收 |
| `crates/framework/tests/native.rs` · `candidate_lock_trial` | 官方包在线解算候选锁，明确禁脚本 | Y/N/Y | 本机具备工具但 Miao 伴随直连传输未完成，未复跑整组。不是发行期生产冻结锁本身 |
| `crates/framework/tests/native.rs` · `frozen_dependency_trial` | 已审候选试验中新装冻结依赖 | 条件/N/Y | 需要新的候选锁和无旧依赖的试验；未重跑旧定义。新受控预备/产品冻结管线有实证；发行相关 |
| `crates/framework/tests/native.rs` · `post_lifecycle_source_integrity` | 两固定 commit、冻结锁、无跟踪文件更改 | N/N/Y | **1/1** (`resume-ignored-source-integrity.log`)；发行相关 |
| `crates/framework/tests/native.rs` · `reads_real_git_without_running_filter_or_includes` | Git 只读读取，不能运行 filter/includes | N/N/N | **1/1** (`continued-ignored-native-git-bin.log`)；拒绝硬链接 `cmd/git.exe` 属预期保护 |
| `crates/framework/tests/native.rs` · `source_checkout` | 校验两固定来源与 Miao 伴随源码 | Y/N/Y | 复跑首先暴露仅检出时误要 lock，已修；随后 TRSS 通过但 Miao `GIT_TRANSFER_FAILED`。新 `HTTP/1.1`/有界重试不等于 Miao 冷安装通过；发行阻塞 |
| `crates/framework/tests/plugins_native.rs` · `real_catalog_plugin_lifecycle_and_loader_exclusion` | 固定目录的 Git 更新/启停/回滚和实际 loader | Y/N/Y | **1/1** (`resume-ignored-plugin-lifecycle.log`)；不代表任意来源或全部插件功能通过 |
| `crates/runtime/src/native_tests.rs` · `real_external_windows_browser_headless_health` | 明确选择系统浏览器、真实中文截图 | N/N/N | 显式 **1/1** (`continued-ignored-real_external_windows_browser_headless_health.log`)；兼容回退子集 |
| `crates/runtime/src/native_tests.rs` · `real_managed_windows_browser_install_and_recheck` | 校验 CfT、安装、中文渲染与复查 | N/N/N | 显式 **1/1** (`continued-ignored-real_managed_windows_browser_install_and_recheck.log`)；发行相关 |
| `crates/runtime/src/native_tests.rs` · `real_windows_archives_install_health_offline_and_rollback` | 五真实归档、离线与篡改/清理/引用保护 | N/N/N | ZIP 9.0.5 后 **1/1** (`resume-final-runtime-archives-executed.log`)；发行相关 |
| `crates/supervisor/tests/native.rs` · `child_entry` | 使用确切模式的真实 Job/ConPTY 子程序 | N/N/N | 由父测试执行，不另计通过；父进程树/输出/清理通过 |
| `apps/desktop/src/remote/tests.rs` · `native_remote_production_owners` | 受私有 CA 与双 HTTPS owner 两套实际会话 | N/N/N | 桌面额外忽略；此前独立 **1/1**，不是本轮重跑或远程 WebView 界面验收 |
| `apps/cli/tests/manager_update.rs` · `applies_signed_server_and_preserves_active_on_failed_probe` | 单独实际 Server `0.1.1` PE、临时 Ed25519 密钥、健康启动/故障回退 | N/N/N | 本轮新增，显式 **1/1** (`resume-native-update-apply.log`)，不计入 146 默认通过；独立 Server 更新发行相关 |

## 9. 桌面原生

最终便携 ZIP 内 WebView2：默认关窗到托盘、单实例激活、仅退 GUI、重开。隔离设置文件验证 `keepDaemon`、`stopOwner` 的实际关窗、默认 No 与 Yes 正常停机。Windows Shell 接受固定测试通知；未声称通知在系统安静策略下实际展示，未逐项测试后台事件触发。设置页点击和原生文件/目录完整交互仍待复验。受限自启路径单测通过；未写 HKCU，便携与自定义根拒登记，安装版未执行。

## 10. 备份、恢复、迁移与更新回滚

`resume-release-snapshot.log` 用优化版 Server 的生产 IPC 创建 12 项、11,390 字节停止态归档；SQLite 两条已提交数据、CRLF YAML、插件字节和私有 RDB 实际恢复读回，凭据重新生成；拒活动实例、WAL、硬链接、归档篡改及 Web admin。只恢复为新的停止实例，不覆盖源；需要重建依赖，未实现跨主机及加密。更新用临时 Ed25519 密钥签名真正编译的 Server `0.1.1`，从私有干净根探活并激活；签名版号与二进制健康不匹配的候选撤回，前选仍真实启动、另一业务数据根未动。桌面/在线更新和迁移数据后的自动回退仍是 A 类。

## 11. 安全、许可与供应链

公共 RustSec/OSV 本机离线审查，不发送锁图。升级 `serde_json` 1.0.157、ZIP 9.0.5 后主 Rust 锁剩 3、桌面锁 0 个漏洞命中（另有维护性告警）。`happy-dom` 21.0.4 补丁后 npm 锁 253 版本、233,356 公告、5 命中；`glob`/`minimatch` 为测试链，`vue-i18n` 告警涉及项目未调用的 locale 合并方法。最后 445 组件 CycloneDX 与 NOTICE 草案不是分发授权。后台 PE 的 `lzma-sys` 路径通过纯 Rust XZ＋重映射消除；最终 10 个归档/PE 载荷 0 已知路径或 PEM 标记。范围见[安全审计](../SECURITY_AUDIT.md)及[发行就绪](../RELEASE_READINESS.md)。

## 12. Linux musl

历史失败为 `ring` 找不到 `x86_64-linux-musl-gcc`，Rust 标准库已安装但不能为 C/native SQLite 生成正确目标 ABI。新增手动原生 Linux x64/ARM64 GNU→musl 编译、ELF 无解释器/共享库断言和运行冒烟；另有其他桌面原生构建矩阵。当前不装 WSL/虚拟机/系统编译器，没生成新 ELF，也没有其他 OS 的原生成功证据；见[平台矩阵](../PLATFORM_COMPATIBILITY.md)。

## 13. 尚未实现

桌面/在线更新及生产数据迁移后回滚、跨主机导入/备份加密、快照后自动依赖重建、远端/自定义市场、账号挑战与适配器写、托管字体/Unix Valkey/AOF、LevelDB 数据面、IANA/DST、系统安装、自定义运行时根迁移、任务暂停、框架更新、持久远程凭证及子进程网络策略全面覆盖仍未交付。详见[覆盖矩阵](../REQUIREMENTS_COVERAGE.md)；这些不能归为只差测试设备。

## 14. 已实现但缺测试环境

NSIS 自选目录、快捷方式和卸载留存做了载荷核对，仍需干净机完整安装/升级/卸载；现有选择器、托盘和自启需补限定实际交互。Windows ARM64、Linux/macOS 原生构建/桌面包、运行库、WebView、权限与 systemd 仍需真 runner/设备，CI 定义不是运行结果。

## 15. 用户需提供的外部条件

干净 Windows x64 普通用户 VM、其他平台原生 runner、测试账号授权和正式发行身份分别提供；禁止提供生产账号或私钥到仓库。当前用户自启的实际启停需要指定动作授权。

## 16. 全新 Windows VM 最终验收

- NSIS 自定义安装目录、快捷方式、卸载程序及首次正式界面/向导。
- 没有全局 Node/Git/pnpm/Redis 的受管安装、中文空格路径、非系统盘和普通用户。
- 两真实框架安装/导入、私有数据库/浏览器/Bridge、启动、日志、终端和重启。
- 关闭 GUI 保持后台、重开接管、托盘和三种关闭行为、自启启停及通知。
- 插件/依赖、离线/Guoba 配置、Redis 数据、整实例备份/恢复/迁移。
- 安装版及便携更新成功/失败回滚、升级/卸载/重装保留数据和备份。
- Authenticode、发行漏洞/许可门禁、跨用户 IPC 与路径隔离。
