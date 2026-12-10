# Phase 10 集成测试报告

## R5 最新状态（2026-12-10）

R5默认Rust186+Desktop4、Node92、Vue31、Registry5通过，工具8和SBOM2回归通过；正式Server/便携Daemon宿主子集、真实远端TLS等6个显式原生忽略用例通过。另1个镜像missing-pin实测FAIL（保留地址DNS导致分支不同）；其余默认忽略逐名登记。没有客体集成通过记录。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

## Phase 10-R4 专项（2026-12-09）

[完整 R4 台账](internal/phase10-r4-security-release.md) 区分 Windows x64 原生套件、当前便携包静态核对、最新 NSIS 失败、VM 操作脚本和 Linux x64 musl ELF 交叉链接。旧候选及 R3 实验没有替代新候选的原生复验。

## Phase 10-R3 专项（2026-12-09）

见 [离线交接、桌面更新与回滚报告](internal/phase10-r3-migration-update.md)。双本机 Windows x64 owner 验证 SQLite/私有 Redis、启动围栏和重放拒绝；正式 WebView2 在两种隔离布局实测 Desktop/Daemon 签名更新及负例。原离线快照与独立 Server 激活分别回归。无真实异机/跨 OS、生产渠道、干净机 NSIS 或物理断电结论。

## Phase 10-R2 专项（2026-12-09）

见[独立测试报告](internal/phase10-r2-test-report.md)：生产 IPC 双来源 402 条、三次断网回退保留缓存、实际 Miao/TRSS 安装/加载/保护以及正式嵌入 Edge。隔离测试密钥只验证 Registry 工程流程，不等于远端部署或正式验证。Windows x64 开发机覆盖部分验收；不宣布发布就绪。

2026-12-08。Windows x64，已有 WebView2 和 Edge，普通用户令牌（Medium，Administrators 仅 deny）。Node 24.6.0、Rust stable 1.100.0、pnpm 11.25.0。所有执行使用新隔离目录或既有**专用**样本，不碰用户的机器人，不使用真实账号，不启用 Docker/WSL。该机器不是干净系统。

## Phase 10-R1 专项（2026-12-09）

Windows x64 开发机通过。完整命令、PE SHA-256 和失败/复验区分见 [R1 专项记录](internal/phase10-r1-miao-installation.md)。

| 路径 | 实际结果 | `target/phase10-evidence/` |
| --- | --- | --- |
| 正式 WebView2 与生产 IPC | Miao 开始时目标不存在。插件 fetch 按三次预算失败，正式任务页重试产生 attempt 2 并完成双 pin、冻结依赖、SQLite 与 Bridge。真实 QQ 提示、无账号初始化、锅巴读改恢复和截图通过。TRSS 真实默认入口、截图、external 重启、异常恢复与熔断已回归。退出/重开两次保持原 owner 和两个 Node/Redis 身份。 | `r1-gui-2.log` |
| 安装故障与恢复 | 实际锁残留诊断、传输截断、镜像缺 pin 回退、checkout/pnpm 失败、活动取消及占用目录不覆盖。错误/取消未登记实例，试验文件保留，不沿用失败的 Git 暂存目录。 | `r1-transfer-probe.log`、`r1-missing-mirror-independent.log`、`r1-install-faults.log` |
| 启动故障与正常重启 | 实际 Redis 端口冲突返回 `DATABASE_PORT_UNAVAILABLE`，外来监听保留。受管 Chromium 文件临时移开时实际启动拒绝，原位恢复后同一渲染器产出真 PNG，Node/Redis 会话未变。正常重启建立新 Bridge 会话并读回锅巴值，停止写入 RDB。首轮独占句柄注入超时仅保留为失败证据。 | `r1-start-faults-resumed.log`、`r1-start-faults.log` |

## 续作实跑：真实默认入口、快照与发行门槛

**2026-12-09 最终增量**：最终原生默认测试 **146 通过、0 失败、20 忽略**（原 19 项，加需独立真实版本制品的 CLI 激活专项）；桌面 **4 通过、1 忽略**；新正式资源的 Node **87**、Vitest **24** 无失败/跳过。见 `resume-release-final-core-{clippy,tests}.log`、`resume-latest-desktop-{clippy,tests}.log`、`resume-latest-js.log`。下表部分是在上一个优化版复验；最终 PE 实跑记录见 `resume-final-{dual-gui,snapshot,browser,headless,headless-deps,portable-notification,native-signature}.log`，对应试验均退出 0。

- 最终 PE 重跑 `framework_defaults.py --frameworks miao trss --prepared-miao <专用 Miao 样本> --exercise-recovery --desktop <正式 Desktop>`，确认两真实渲染 PNG 的摘要一致、两私有 Redis 端口不同、TRSS 真实重启与异常恢复预算、双框架 WebView2 重开及最终 RDB/清理。再用最终 PE 跑 `instance_snapshot.py` 和选定 PE 的 `native_cli_verifies_only_current_trusted_unmodified_manager_bundle`，均通过。Headless 实测 **199** 个常规运行 crate，无所列 GUI 依赖，仍动态依赖系统和 VC Runtime DLL。

- `framework_defaults.py --frameworks miao --prepared-miao <专用 Miao 样本>`：真实 Miao 渲染器通过受管 Chrome for Testing 生成 6,440 字节 PNG，摘要 `54bbb2791f5afca5c3cf0ca0ce9173a0d90b64f4691949142d9c616dfe52dd8a`，正常停机及 RDB 保存。原版渲染路径避免联接外部或历史的浏览器、误删项目 profile。参见 `resume-miao-renderer.log`。在线新建 `--frameworks miao --sqlite-archive <固定归档>` 新鲜复跑仍在 `plugins/miao-plugin` 的第二次 Git fetch 以 128 失败；任务未完成，私有测试树已清理，`resume-miao-cold-current.log`。
- `cargo +stable test --locked --offline -p tsukimi-cli --test manager_update applies_signed_server_and_preserves_active_on_failed_probe -- --ignored --exact --nocapture`（`TSUKIMI_MANAGER_TEST_CANDIDATE` 指向隔离实际 `0.1.1` 优化版）：**1/1**，签名激活、版本错误候选启动探活失败撤回、实际再启动原选择；私有资料不被破坏。`resume-server-0.1.1-build.log`、`resume-native-update-apply.log`。
- 最终 `portable-smoke.py <测试 ZIP> --sha256 <摘要> --notification`：Windows Shell 真接受 native 测试通知，系统可按通知设置决定是否展示，尚未验隐藏窗口自动事件和视觉送达；三种关窗与数据留存通过。用 `scripts/build_windows_release.ps1 -Offline`、纯 Rust XZ 及 `release_scan.py` 复扫最终 10 载荷 0 标记，NSIS 提取的两个 PE 摘要相同，未执行安装。XZ 3 个归档测试通过（包含旧 ZIP/TAR），`resume-xz-decode.log`。

下列 `resume-*.log` 均位于 `target/phase10-evidence/`。`<受审缓存>` 为 Phase 00 五归档专用缓存；`<专用 Miao 样本>` 为历史固定试验的 `t3f-*/Miao 月见`，先核验冻结锁和固定补件，复制到新路径，不使用生产项目。涉及程序名均使用本次对应的已记录 PE。

| 命令或步骤 | 结果与边界 | 证据 |
| --- | --- | --- |
| `pnpm generate`、`pnpm contracts:freeze`、`pnpm contracts:check`；`pnpm lint`、`pnpm typecheck`、`pnpm build`、设置 `TSUKIMI_PHASE08_SERVER` 后 `pnpm test` | 34 份冻结、231 DTO、116 操作；**87 Node / 24 Vitest 全部通过，无跳过**。新快照路由保持 `local`/幂等，旧契约断言保留。失败留存：首跑遗漏严格路由表；全量并发下 Guoba 测试读到夹具非原子覆盖，夹具改为同目录提交，原断言通过，非修改真实回调语义。 | `resume-final-js.log`、`resume-final-js-fixed.log`、`resume-guoba-atomic-fixture.log`、`resume-final-js-pass.log` |
| `cargo +stable fmt --all -- --check`、`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings`、`cargo +stable test --locked --offline --workspace --all-features` | **145 通过、0 失败、19 显式忽略**；另跑的原生归档、插件、Redis 等与默认分母不混算。桌面独立 manifest `test --locked --offline --all-features` **4 通过、1 忽略**；未做真实 HKCU 写；发布握手仍是已有协议。 | `resume-final-clippy.log`、`resume-final-workspace-tests.log`、`resume-desktop-tests.log`、[逐项 ignored](internal/phase10-remaining-tasks-report.md#8-ignored-测试) |
| `python -B -X utf8 tests/phase10/framework_defaults.py --server <优化版 Server> --cache <受审缓存> --temp-parent <D 盘证据目录> --frameworks miao trss --prepared-miao <专用 Miao 样本> --exercise-recovery --desktop <优化版 Desktop>` | **exit 0**：真实默认入口及端口隔离；Miao 提示/无账号初始化、14 插件及 35 项 Guoba，实际配置修改和恢复；TRSS 真截图、24 插件、`#重启` 退出 0、一次异常 17 恢复及熔断。真实 WebView2 两次退/重开，owner + 两 Node/Redis 身份不变。RDB 保存并清理。无真实账号，Miao 本轮不是网络冷安装。 | `resume-release-dual-gui.log` |
| `cargo +stable test --locked --offline -p tsukimi-framework --test native source_checkout -- --ignored --exact --nocapture`（明确受管 Node/pnpm 及实际 Git） | 首次 `NOT_FOUND` 暴露启动审核不应在只检出阶段触发；修复后 TRSS 固定 checkout 及旧断言通过，Miao 仍 `GIT_TRANSFER_FAILED`。另观察到伴随 Git pack 已接收部分字节，传输慢/中断而非 Node 入口；确认重试/TLS，无 Miao 冷安装新通过。 | `resume-source-checkout-online.log`、`resume-source-checkout-fixed.log`、`resume-miao-online.log` |
| `python -B -X utf8 tests/phase10/instance_snapshot.py --server <优化版 Server> --cache <受审缓存> --temp-parent <D 盘证据目录>` | **exit 0**：12 项/11,390 字节，恢复到新实例；源文件不改，Unicode SQLite 两行、原 YAML 格式、插件字节、真正 Redis 值恢复及新凭据，拒 Web admin、活跃实例/WAL、硬链接及篡改。测试用受审进程 fixture 生成 Redis 值，不作为框架启动证据。首次失败分别为预先发现 WAL、Windows 测试字节换行问题；已修后验证。 | `resume-snapshot-native.log`、`resume-snapshot-native2.log`、`resume-release-snapshot.log` |
| `cargo +stable test --locked --offline -p tsukimi-framework ... -- --ignored --nocapture` | `real_catalog_plugin_lifecycle_and_loader_exclusion` **1/1**（双真实 loader）；`post_lifecycle_source_integrity` **1/1**；`real_windows_official_registry_populates_private_cache` 和 `real_windows_frozen_workspace_and_plugin` 分别 **1/1**。真实固定 npm 小包、三个安装 scope、旧锁和手工修改保留。 | `resume-ignored-{plugin-lifecycle,source-integrity,registry,frozen-workspace}.log` |
| `cargo +stable test --locked -p tsukimi-runtime archive::tests` 与 `real_windows_archives_install_health_offline_and_rollback -- --ignored --nocapture` | 新 ZIP 解析器防穿越/链接/大小 **2/2**；五份原生归档 **1/1**，含 Redis 健康/RDB、真实浏览器、离线回滚；曾误用简单名称 `--exact` 匹配 0 项，未记通过。 | `resume-zip-archive-tests.log`、`resume-final-runtime-archives-executed.log` |
| `pnpm test:browser <优化版 Server> <Edge> target/phase10-evidence/resume-release-browser`；`node tests/phase09/live-backend.mjs target/release` | Edge 158 真嵌入 Vue、同源 F5、写入/拒绝、CSP/WS，审阅设置页桌面和移动两图。真实 REST、Daemon IPC、85 个能力、5 运行时/4 插件，WS 事件、断线续读；非所有页面或 Web 终端通过。 | `resume-release-browser.log`、`resume-release-live.log` |
| `python -B -X utf8 apps/desktop/tests/portable-smoke.py <新 ZIP> --sha256 <已核对摘要>` | 优化版真正 WebView2 托盘和单实例；隔离配置文件中三种偏好实际关窗、默认 No/Yes、同一 generation 停机收据，便携同卷迁移与 SQLite 核验。未实操设置控件/原生选文件和安装版。 | `resume-release-portable-close.log` |
| `tests/phase07/headless_smoke.py --server <优化版 PE>` 和 `tests/phase01/headless_deps.py --toolchain stable --bin <优化版 PE>` | 无 Node PATH 的 Windows Server：匿名 401、认证 200、IPC 停机 0；198 个常规 Rust crate，无所列 GUI 依赖，但依赖 `VCRUNTIME140.dll` 等，不是完全静态，也不是 Linux 原生。 | `resume-release-headless.log`、`resume-release-headless-deps.log` |
| `cargo +stable build --locked --offline --release`（Server/Daemon 与独立 Desktop）、`package_windows.py`、`stage_windows_nsis.py`、7-Zip 载荷核对 | 真 Windows x64 测试 ZIP 与未签名 NSIS；两内嵌 PE 与构建 SHA-256 完全一致，未执行安装。路径重映射构建及扫描单独记录，不替代已实跑制品。 | `resume-release-{owner,desktop}.log`、`resume-nsis-bundle.log`、[制品](RELEASE_READINESS.md) |
| `cargo-audit audit --no-fetch --db <RustSec 快照> --file <锁> --json`、`scripts/offline_npm_audit.py`、`scripts/release_inventory.py`、`scripts/release_scan.py` | Rust 3 个主锁/0 个桌面锁告警；npm 补丁后 5 个命中；446 许可元数据。移除 Desktop 构建路径，后台 PE 仍有本机标记，不放行分发。 | `resume-rustsec-final-workspace.json`、`resume-rustsec-desktop.json`、`resume-npm-osv-final.json`、`resume-remapped-scan.json` |

## 此前接管复验（历史）

下列日志位于 `target/phase10-evidence/`。计数不累加接管前、首轮、忽略的用例或 Rust 子进程自身报告。

| 命令或步骤 | 结果与边界 | 证据 |
| --- | --- | --- |
| `cargo +stable fmt --all -- --check`，`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings`，`cargo +stable test --locked --offline --workspace --all-features` | 格式与 Clippy 通过；**142 通过、0 失败、19 忽略**。 | `runtime-pnpm-fmt.log`、`runtime-pnpm-clippy.log`、`runtime-pnpm-workspace-tests.log` |
| 桌面 manifest 的 `cargo +stable fmt --all -- --check`、`clippy --locked --offline --all-targets --all-features -- -D warnings` 与 `test --locked --offline --all-features`；`tests/phase07/desktop_remote_native.py` | 格式与 Clippy 通过，**3 通过、1 忽略**；忽略的连接器用例另行真双主机 **1/1**。独立 Rust 测试不等于 WebView2 远程页面已验。 | `desktop-nsis-config-{fmt,clippy,tests}.log`、`desktop-remote-current.log` |
| `pnpm contracts:check`、`pnpm lint`、`pnpm typecheck`、`pnpm test`（`TSUKIMI_PHASE08_SERVER` 指向真实优化版） | 34 份冻结、226 DTO、113 操作无漂移；检查、生产构建、**86 个 Node 测试与 24 个 Vitest** 通过。 | `contracts-pnpm-fixed.log`、`lint-pnpm-fixed.log`、`typecheck-pnpm-fixed.log`、`js-pnpm-fixed.log` |
| `cargo +stable test --locked --offline -p tsukimi-runtime real_windows_archives_install_health_offline_and_rollback -- --ignored --nocapture` | **1/1**，父目录声明不同 pnpm 版本的隔离样本下，实际导入五个已审核归档、版本探测、Redis 认证/RDB 重启、浏览器中文渲染、离线往返、失败回滚及引用保护。 | `runtime-pnpm-project-parent.log` |
| `python -B -X utf8 tests/phase03/e2e.py --cache <归档> --projects <固定上游样本> --temp-parent <D 盘专用父目录> --server <优化版 PE> --sdk-script tests/phase03/sdk-live.mjs` | 修复前固定探测在 D 盘超时，修复后通过。实际导入两份源码、不改框架入口；分别用受审测试入口启动两个 Windows ConPTY/Job 与私有 Redis，覆盖中文读写、重启、进程隔离、所有者恢复、受限终端、租约及正常停止。不是两框架默认入口实跑。 | `instance-lifecycle-current-d-final.log`、`instance-lifecycle-fixed-d.log` |
| `python -B -X utf8 tests/phase03/e2e.py --cache <归档> --temp-parent <D 盘专用父目录> --server <优化版 PE> --install-sources --sources-only --prepare-dependencies --prepare-native-addons --install-bridge` | 生产 IPC 实际检出两个固定提交和 Miao 伴随插件并冻结安装，未执行依赖生命周期脚本。Miao 固定补件验证 SHA-256、ABI 和 SQLite `3.52.0` 内存查询；两份 Bridge 配置及包 SHA-256 持久、`connected:false`；`complete:false`，不启动框架。 | `framework-prepare-fixed-d.log` |
| `pnpm test:browser <优化版 PE> <Edge> target/phase10-evidence/browser-pnpm-fixed`；`tests/phase01/headless_deps.py --toolchain stable --bin <优化版 PE>`；`tests/phase07/headless_smoke.py --server <优化版 PE>` | Edge 158 真 Vue 页面、同源 F5/会话恢复、WS、viewer 拒绝与登出通过。PE 199 个运行 crate，仍有系统及 VC Runtime DLL；无 Node PATH 的进程匿名 401、授权 200、通过真实 IPC 停机退出 0。 | `browser-pnpm-fixed.log`、`headless-pnpm-fixed-{pe,smoke}.log` |
| `node tests/phase09/live-backend.mjs`；`cargo +stable test --locked --offline -p tsukimi-cli --test manager_update -- --nocapture`（显式真 PE） | 真实 HTTP/Named Pipe、85 项 capability、WS 事件与游标重连通过；原生 Ed25519 篡改、错范围、过期及回滚拒绝通过，不应用更新。 | `live-current.log`、`manager-signature-current.log` |
| `python -B -X utf8 tests/phase06/{owner_operations,monitor_scheduler}.py`（分别运行，隔离样本、绝对路径和单独收据；监控另传 `--observe-bridge-expiry`），`node tests/phase06/operations-results.mjs <绝对收据路径>` | 端口诊断、确认写 Redis、真实 WAL 快照/恢复、定时重启、Bridge 过期、监控及 LevelDB 持锁观察通过。首次 SDK 收据校验传相对路径被拒，改绝对路径后 **23 条生产收据**通过 OpenAPI 校验。LevelDB 没有生产读写，定时重启使用测试入口。 | `owner-operations-native-phase10.log`、`owner-operations-sdk-phase10.log`、`monitor-scheduler-native-phase10.log` |
| `python -B -X utf8 tests/phase06/redis_aof_replay.py <已审核 8.12.1 归档>` | Redis 8.12.1 独立认证回环；真实 fsync 后模拟受管子进程中断，同版本 AOF 二进制/删除读回，隔离目录清理成功。不是产品启用 AOF、跨版本或 Valkey 证据。 | `redis-aof-native-phase10.log` |
| `cargo +stable build --locked --offline --release`（主 `-p tsukimi-daemon -p tsukimi-server` 与桌面 manifest 各一次），`package_windows.py` 与 `portable-smoke.py <ZIP> --sha256 <已核验摘要>` | 优化版便携 ZIP 从解包真启动 WebView2/Daemon，托盘、单实例、拒绝/确认停止、仅退 GUI 后复用 owner、同卷迁移与 SQLite `quick_check=ok`。未安装组件。 | `runtime-pnpm-release.log`、`desktop-nsis-config-release.log`、`portable-webview2-pnpm-fixed.log` |
| `stage_windows_nsis.py ... --bundle-with-node <已安装 Node>`，`7z e <安装器> <两个 PE>`，`Get-FileHash` | 固定 4 份工具归档，原生 NSIS x64 生成且两个 PE 与源文件逐件摘要一致。工作流 YAML、staging Python AST 和 overlay JSON 已做本地解析；未运行 GitHub Actions 或安装器。 | `nsis-pinned-bundle.json`、`nsis-x64-payload-verified.json` |

## 接管后首轮实跑

下表日志位于 `target/phase10-evidence/`。构建/测试命令从仓库根运行。历史结果不累加进本轮计数。

| 命令或步骤 | 实际结果 | 证据 |
| --- | --- | --- |
| `pnpm generate`，审查接管 ZIP 中的 OpenAPI，`pnpm contracts:freeze`，`pnpm contracts:check` | 新增 `auth/session`，新增可选 `prepareDependencies` 和两处描述，无其他旧接口变化。34 份冻结，226 DTO，113 操作。Bridge artifact 相同。 | `js-final.log`、ADR 0011/0012 |
| `pnpm lint`、`pnpm typecheck`、`pnpm test`（设置 `TSUKIMI_PHASE08_SERVER` 为实际新 Server）、`pnpm build` | Phase 01–08 新鲜执行 **84/84**；Vitest **24/24**；编译、生成物与正式 Vite 构建通过。包括真实重新同步与显式 Mock session 验证。 | `js-final.log` |
| `cargo +stable fmt --all -- --check`、`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings`、`cargo +stable test --locked --offline --workspace --all-features`、`cargo +stable build --locked --offline --workspace` | 通过；主 workspace **140 passed、0 failed、19 ignored**；包含 Windows Job/ConPTY、IPC、归档、真实 TLS HTTP/SOCKS 测试代理、日志、Redis 解析、SQLite WAL 和受控生命周期。忽略项不计作通过；所需显式原生项见下。 | `rust-final.log` |
| `cargo +stable fmt --manifest-path apps/desktop/Cargo.toml --all -- --check`、同 manifest `clippy --locked --offline --all-targets --all-features -- -D warnings`、`test --locked --offline --all-features` | **3 passed、0 failed、1 ignored**；忽略的双 HTTPS owner 测试随后另行执行，通过。 | `desktop-tests.log`、`desktop-remote-native.log` |
| `pnpm test:browser target/debug/tsukimi-server.exe <Edge> target/phase10-evidence` | Edge 158.0.4370.61；正式嵌入资源、SPA 刷新、默认 Fetch、首次设置、F5 后写设置、当前角色、viewer 拒绝、登出、WS 成功、检测到的 CSP 拒绝与页面异常均为 0。审阅 `web-desktop.png` 和 `web-mobile.png`（设置页）。 | `browser-final.log` |
| `node tests/phase09/live-backend.mjs` | 真 REST 与 Named Pipe 两端健康，83 项能力，5 项 runtime 与 4 项插件，实际 WS 与重连续读。 | `live-final.log` |
| `python -B -X utf8 tests/phase03/e2e.py --cache <受审归档> --server <新 Server> --install-sources --sources-only --prepare-dependencies` | 实际导入 Node 24.14.1 / MinGit 2.56.1.windows.2 / pnpm 10.32.1 / Redis 8.12.1。两框架真实 HTTPS checkout、Miao 配套仓库、冻结安装与锁摘要验证均通过。中文与空格路径。结果为 `installed_scripts_disabled`、`complete:false`；未从该任务启动。 | `framework-dependencies-api.log` |
| `cargo +stable test --locked --offline -p tsukimi-core --test bridge_upstream actual_upstream_bridge -- --ignored --exact --nocapture` | **1/1**：真实隔离 TRSS/Miao、私有 Redis、preload/框架 loader、认证重连/序号、RSS/heap，以及真 TRSS 外部重启/停止意图与新归属会话；Miao 未被 TRSS 重启影响。Miao readiness 未确认，未做账号登录，也不等同默认安装/启动链路。 | `bridge-upstream.log` |
| `python -B -X utf8 tests/phase05/guoba_owner.py --upstream <固定样本> --cache <受审归档> --server <新 Server>`；同源 `TSUKIMI_PHASE05_UPSTREAM` 下 `node --test tests/phase05/guoba-upstream.mjs` | 生产 owner 的实际 Guoba 回调读取、写回、文件读回、密钥拒绝和不确定收据路径通过；另 **3/3** 实际上游样本（Guoba、TRSS Guoba、miao-plugin）读写回归。 | `guoba-owner.log`、`guoba-upstream.log` |
| `python -B -X utf8 tests/phase06/sqlite_owner.py --framework-sources <固定样本> --runtime-cache <受审归档> --server <新 Server>` | 真实 WAL、一致快照、审阅过期拒绝、独立库读回、已提交行、Web 拒绝和正常退出；非整实例备份。 | `sqlite-owner.log` |
| `python -B -X utf8 tests/phase07/desktop_remote_native.py --server <新 Server> --test-binary <本机桌面测试产物> --openssl <现有 OpenSSL>` | **1/1**：两个真 HTTPS owner，受审私有 CA、错误主机和重定向拒绝、角色与游标隔离、断线、换代/身份拒绝及登出。这个测试验证 Rust 桌面连接器，不是 WebView2 远程页面验收。 | `desktop-remote-native.log` |
| `cargo +stable build --locked --offline --manifest-path apps/desktop/Cargo.toml --release`；同工具链主 workspace `build --locked --offline --release -p tsukimi-daemon -p tsukimi-server`；`apps/desktop/scripts/package_windows.py` | 优化版真实 PE 和未签名测试 ZIP。运行时/实例数据、WebView2、第三方框架均未随包分发。 | `release-rust.log`、`windows-x64/portable-inventory.json` |
| `python -B -X utf8 apps/desktop/tests/portable-smoke.py <ZIP> --sha256 <已核验摘要>` | 从 ZIP 直接运行正式 WebView2 和真实 Daemon、本机 SDK；便携 marker、托盘隐藏、重复启动激活、默认否确认、只退出 GUI 保持 owner、重开附着同 generation、确认停止、离线不自行重启、中文空格目录同卷迁移及 SQLite `quick_check=ok` 均通过。不是独立安装器或干净机测试。 | `portable-webview2.log` |
| `python -B -X utf8 tests/phase01/headless_deps.py --toolchain stable --bin target/release/tsukimi-server.exe`；`python -B -X utf8 tests/phase07/headless_smoke.py --server target/release/tsukimi-server.exe` | 仅 Windows PE；正常 crate 图 199 项无列明 GUI/Node，实际 PE 仍依赖系统 DLL 与 `VCRUNTIME140.dll`，**非全静态**。无 Node PATH 启动，匿名 401、授权 200、嵌入资源、IPC 正常停机退出 0、清理发现文件。 | `headless-release-pe.log`、`headless-release-smoke.log` |
| `python -B -X utf8 scripts/release_inventory.py --platform x86_64-pc-windows-msvc --output target/phase10-evidence/windows-x64-dependencies.cdx.json` | 成功生成 447 组件的许可元数据/不完整 SBOM，未作漏洞或授权结论。 | `windows-x64-dependencies.cdx.json` |

## 失败、未运行及外部条件

- 初次正式 UI 类型检查发现 3 个 `NoticeTone` 错误，随后发现 Settings 空行与浏览器脚本全局名 Lint；已修复并通过全量检查。初版 Headless 冒烟在 Windows 用强制终止，因此 `childExit:1` 非正常停机证据；更新后的冒烟走真实 IPC 并复验通过。默认命名 Rust 工具链触发了 rustfmt 组件冲突，`headless_deps.py --toolchain stable` 用现成同版本工具链通过；未修理或更改系统工具链配置。
- `cargo +stable build --locked --offline --target-dir target/phase10-musl --target x86_64-unknown-linux-musl --release -j 2 -p tsukimi-server --no-default-features --features headless`：失败，`ring` 缺 `x86_64-linux-musl-gcc`，无本轮 Linux ELF。Linux GNU、ARM、macOS、systemd 未原生执行；CI 未触发。
- 已用固定工具生成 NSIS；没有干净 Windows VM、签名身份或测试账号。未跑安装、升级、卸载留存、跨卷迁移和扫码；完整双框架生产安装→健康→启动仍未贯通。打包过程中损坏的本地命名 Rust 工具链不能读元数据，用同版本已安装 `stable` 复现，未手工修改系统工具链。
- 尚未验证正式 GUI 的文件/目录选择器交互、持久偏好三种模式、xterm 全链路、下载失败重试/流量、所有页面响应式内存与订阅；已有守护协议、终端单测和本机测试不等同此组 GUI E2E，旧开发探针不计作正式产物证据。
- 官方 npm 漏洞查询的权限审查未返回可执行结果；无 Cargo 审计工具。未将全部既有可选原生脚本计为重跑，未把跳过、超时或私有试验账号当作通过。
