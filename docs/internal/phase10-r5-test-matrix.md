# Phase 10-R5 · 测试矩阵

2026-12-10。宿主实际执行与干净客体门禁分开。没有客体回传收据，不将宿主成功填入客体矩阵。

## 宿主实际回归

| 项目 | 状态 | 证据 / 范围 |
| --- | --- | --- |
| Rust fmt / desktop fmt / clippy all-targets all-features | PASS | results.jsonl，均 exit0 |
| Rust workspace all-features | PASS | 186通过、24默认忽略；不重复计数子进程额外的1 passed |
| Desktop Rust | PASS | 4通过、1默认忽略；单独的真实HTTPS owner专项另计 |
| Node / SDK / Bridge / market / contracts | PASS | 92通过、0失败、0跳过；contracts:check通过 |
| Vue Vitest / lint / typecheck / build | PASS | 9文件31通过；依赖布局修复后lint与正式build通过 |
| 独立 Registry | PASS | 5通过；首次cwd错误日志保留 |
| 额外显式原生忽略项 | PARTIAL | 6项通过、1项失败；逐名表见后文 |
| PowerShell5.1客体helper（宿主） | PASS | 实际最终ZIP解包/正式Daemon/认证IPC/写入/正常停机/重开读回；非客体或GUI实证 |
| 正式Server（宿主） | PASS | 空PATH、正式Vue/CSP、匿名401、初始化后200、原生IPC正常退出；无Node前置 |
| Windows发行产物 | PASS | 4PE、ZIP、NSIS、实际解包、458组件SBOM；18载荷扫描0命中 |
| VM工具边界 + SBOM回归 | PASS | 8个VM harness用例、2个Windows清单回归；不算真实VM验收 |
| RustSec / npm / 许可 / 生产签名 | PARTIAL | 公告和许可缺项保留；全部PE/NSIS为NotSigned |

命令与日志在 `target/r5/host-regression/`。主命令为 `cargo +stable test --locked --offline --workspace --all-features --no-fail-fast`、桌面独立manifest、`pnpm contracts:check/lint/typecheck/test/build`；详细时间/退出码在results.jsonl及各重跑日志。默认套件通过不覆盖显式失败、忽略或未测项。

## 干净 Windows 门禁

共 68 个分组门禁，细步骤见[人工清单](phase10-r5-manual-test-checklist.md)。NOT_IMPLEMENTED 表示产品缺口，不归因于VM；NOT_TESTED 表示未执行。

| ID | 检查 | 当前客体状态 |
| --- | --- | --- |
| B-upload-hash | Guest receives scripts/artifacts and verifies all SHA-256 values | NOT_TESTED |
| B-download | Guest evidence transferred back; host verifies file hashes and run identity | NOT_TESTED |
| B-command | VMware Tools guest command / PowerShell / process query | NOT_TESTED |
| C-inventory | Windows build, architecture, account, PATH, tools, runtimes, disks and security state | NOT_TESTED |
| C-standard-user | True standard user, not merely a filtered administrator | NOT_TESTED |
| C-baseline | Owner-confirmed snapshot provenance, absent development dependencies and Tsukimi data | NOT_TESTED |
| C-snapshot-roundtrip | Evidence export, normal shutdown, snapshot restore and baseline recheck | NOT_TESTED |
| D-portable-extract | Exact ZIP members, archive integrity, custom writable directory | NOT_TESTED |
| D-portable-daemon | Real PE, authenticated IPC, SQLite persistence and normal restart | NOT_TESTED |
| D-portable-gui | Interactive embedded Vue / WebView2 / DLL requirements | NOT_TESTED |
| D-onboarding | Language, theme, paths, mode selection, skip and revisit | NOT_TESTED |
| D-native-dialogs | File and directory pickers on logged-in desktop | NOT_TESTED |
| D-paths | System/non-system disks, Unicode, spaces and long paths | NOT_TESTED |
| D-portable-writes | Observe application/user/registry writes and portable ownership | NOT_TESTED |
| D-nsis-install | Standard-user silent install in a custom directory; production daemon | NOT_TESTED |
| D-nsis-gui | Interactive install, UAC, SmartScreen, cancellation, failure and shortcuts | NOT_TESTED |
| D-nsis-default | Default install location and Windows application uninstall registration | NOT_TESTED |
| E-node | Online production install/health of managed Node with no preinstalled developer tools | NOT_TESTED |
| E-git | Online managed Git install/health and source/integrity verification | NOT_TESTED |
| E-pnpm | Online managed pnpm, D-drive version conflict, private store and frozen dependencies | NOT_TESTED |
| E-redis | Online redis-windows install, DLLs, isolated port and persistent data | NOT_TESTED |
| E-browser | Managed browser install and actual Puppeteer screenshot | NOT_TESTED |
| E-fonts | Managed fonts provider | NOT_IMPLEMENTED |
| E-custom-root | Custom managed-runtime root migration | NOT_IMPLEMENTED |
| E-system-install | System-wide runtime installation provider | NOT_IMPLEMENTED |
| E-modes | Portable/hybrid/system policies and per-instance bindings; no global PATH mutation | NOT_TESTED |
| F-miao-cold | Empty target, online fixed Miao/miao-plugin, frozen dependencies, native SQLite and Bridge | NOT_TESTED |
| F-miao-entry | Real app.js, initialization, loaded plugins and missing-account prompt | NOT_TESTED |
| F-miao-restart | Manager restart versus upstream owner-command restart and no detached fallback | NOT_TESTED |
| F-trss-cold | Empty target, online fixed TRSS, frozen dependencies and real external app.js start | NOT_TESTED |
| F-trss-lifecycle | Restart, abnormal exit/recovery/circuit breaker, process tree and Redis ownership | NOT_TESTED |
| F-terminal | ConPTY, UTF-8, ANSI, resize, logs and authorized input | NOT_TESTED |
| F-parallel | Miao + TRSS independently bound runtimes, ports, credentials, data and crash isolation | NOT_TESTED |
| F-reattach | GUI exit/reopen preserves owner/instances; daemon restart semantics and PID identity | NOT_TESTED |
| G-market | Real five-category community sync, search, cache, de-duplication and custom sources | NOT_TESTED |
| G-registry | Separate test-signed Registry, source trust, commit/file hashes, revocations and rollback protection | NOT_TESTED |
| G-plugins | Reviewed Git/JS install, dependencies, update, rollback, enable/disable and data-preserving uninstall | NOT_TESTED |
| G-bridge | Actual in-process loading, authentication, session, heartbeat/reconnect and cross-instance rejection | NOT_TESTED |
| G-guoba | Real supportGuoba/getConfigData/setConfigData, Vue schema and read/write/restore | NOT_TESTED |
| G-accounts | Authorized test account QR/device login, timeout, logout and reconnection | BLOCKED_CREDENTIAL |
| G-login-adapter | Product login challenge/write adapter | NOT_IMPLEMENTED |
| H-network | Direct/system/manual/auto 7890, HTTPS sources/mirrors and maximum three automatic attempts | NOT_TESTED |
| H-proxy-host | Separately authorized NAT-to-host proxy; guest localhost is not host localhost | NOT_TESTED |
| H-download-faults | Timeout, DNS/TLS, interruption, corrupt archive and incorrect hash rejected | NOT_TESTED |
| H-install-faults | Git clone/checkout, pnpm, Redis port, browser, Bridge and plugin failures | NOT_TESTED |
| H-recovery | Cancel, GUI/Node/daemon exit, controlled space/permission/file-lock failures and OS restart | NOT_TESTED |
| H-databases | Redis RDB readback, SQLite queries/WAL and LevelDB lock observation | NOT_TESTED |
| H-production-aof | Production-managed AOF configuration | NOT_IMPLEMENTED |
| H-leveldb-data-plane | LevelDB data query/write plane beyond lock observation | NOT_IMPLEMENTED |
| I-backup | Real stopped instance/config/plugin/SQLite/RDB backup; new-instance restore and byte/data readback | NOT_TESTED |
| I-backup-negative | Corrupt backup, active WAL, path conflict and restore failure preserve source | NOT_TESTED |
| I-migration | Actual host-to-guest migration, target bindings/ports, source fencing and target default framework entry | NOT_TESTED |
| I-upgrade | Two real versions: portable/installed pair update, signatures, busy protection, migration and safe rollback | NOT_TESTED |
| I-server-update | Independent signed Server activation, failed candidate withdrawal and old process restart | NOT_TESTED |
| I-nsis-retention | NSIS uninstall/reinstall retains SQLite settings and named fixture files | NOT_TESTED |
| I-real-instance-retention | Uninstall retains actual framework, Redis, plugin, config, backups and custom runtimes | NOT_TESTED |
| I-uninstall-cleanup | Application files, shortcuts, uninstall entry, related processes and authorized startup entry | NOT_TESTED |
| J-screenshot | Capture actual interactive guest desktop | NOT_TESTED |
| J-shell | Tray, single instance, all three close behaviors, notification delivery and GUI reattachment | NOT_TESTED |
| J-ui | Language/theme, progress/errors, resizing, high DPI and Windows scaling | NOT_TESTED |
| J-security | API/RBAC/viewer/CSRF/WS/IPC/Bridge, cross-instance denial, traversal/junction and command arguments | NOT_TESTED |
| J-isolation | Native secure execution backend for Windows/Linux/macOS; current policy fails closed | NOT_IMPLEMENTED |
| J-supply-chain | Download/update signatures, dependency advisories, log redaction and release payload scans | NOT_TESTED |
| J-autostart | Separately authorized guest-only user startup enable/disable/reboot and uninstall cleanup | BLOCKED_MANUAL |
| K-server-process | Standalone Windows Server PE and normal IPC shutdown/restart/persistence | NOT_TESTED |
| K-server-web | Embedded Vue, loopback, setup/login/logout, authorization, CSRF/WS, TLS and remote connection | NOT_TESTED |
| K-signing | Channel-appropriate production signature and trust materials | BLOCKED_SIGNING |
| K-other-platforms | Native macOS/Linux/Windows ARM64 | BLOCKED_ENVIRONMENT |

## 默认忽略项逐名复核

主工作区24项、Desktop1项。没有删除ignore或降低断言。下列PASS均是本轮显式执行，不回填为干净VM通过；2个内部child入口只由父测试启动。

| 测试名称 | 原忽略条件 | 本轮状态 / 发行影响 |
| --- | --- | --- |
| `applies_signed_server_and_preserves_active_on_failed_probe` | requires an explicitly selected real 0.1.1 Server built in an isolated test version workspace | NOT_TESTED；本轮没有独立0.1.1候选；不能用0.1.0重装替代更新 |
| `instance_database::redis_admin::tests::real_windows_redis_admin_scan_types_ttl_and_rdb_restart` | Requires the reviewed native Redis 8.12.1 archive and an isolated loopback fixture | NOT_TESTED；本工作区未准备完整受审原生归档缓存；环境自动安装仍为门禁 |
| `lifecycle::tests::cleanup_child_entry` | Explicit native cleanup child; only invoked by its owning tests | NOT_APPLICABLE（单独执行）；父用例通过并启动真实子进程，不独立计一个通过 |
| `actual_upstream_bridge` | runs reviewed Windows Node/Redis and two actual pinned Yunzai copies without real accounts | NOT_TESTED；本轮未建立所要求的已完成真实框架trial/运行库输入；旧阶段证据不自动继承 |
| `real_external_node_registration_permissions_and_non_destructive_removal` | Requires explicitly selected TSUKIMI_RUNTIME_NODE and authorized native Node execution | PASS（宿主）；ignored-external-node.log；Node24.6.0、权限拒绝/幂等/非破坏性移除 |
| `dependencies::tests::real_windows_frozen_workspace_and_plugin` | requires an explicitly selected Node 24, pnpm 10.32.1 and the reviewed is-number npm archive | NOT_TESTED；缺明确选择的pnpm10.32.1/固定npm归档前置；在线/离线真实依赖安装待验 |
| `dependencies::tests::real_windows_official_registry_populates_private_cache` | requires explicitly selected tools and direct HTTPS access to the fixed official registry | NOT_TESTED；缺明确选择的pnpm10.32.1/固定npm归档前置；在线/离线真实依赖安装待验 |
| `git::fetch_tests::loopback_install_relay_preserves_git_origin_and_exact_pin` | run tests/phase10/install-relay-git.py for the isolated Git Smart HTTP server | PASS（宿主）；ignored-relay-git.log；实际Smart HTTP GET/POST、origin与pin不变 |
| `git::fetch_tests::mirror_without_pin_falls_back_without_changing_origin` | uses real HTTPS Git and a second public repository lacking the requested commit | FAIL；ignored-git-mirror.log；保留地址DNS导致route失败后回退，未覆盖missing-pin；需合格网络前置复跑 |
| `native_lifecycle::actual_framework_start_missing_account_restart_and_stop` | starts the two reviewed real framework trials without accounts; owned Redis, ports, PTY and Job only | NOT_TESTED；本轮未建立所要求的已完成真实框架trial/运行库输入；旧阶段证据不自动继承 |
| `native_lifecycle::actual_miao_local_command_handoff` | known failed native probe: Miao dispatcher enters npm fallback despite occupied dual loopback restart listeners; see framework-miao-handoff-diagnostic.log | NOT_TESTED（R5）；历史真实失败：npm/PM2 fallback为工程缺陷，仍阻塞该行为 |
| `native_runtime::prepare_reviewed_trial_runtimes` | installs reviewed runtime archives into a retained private Phase 03 trial, never system directories | NOT_TESTED；本工作区未准备完整受审原生归档缓存；环境自动安装仍为门禁 |
| `candidate_lock_trial` | real network dependency resolution, no lifecycle scripts; retains only newly created temporary trial directories | NOT_TESTED；未重新建立可保留的上游依赖解析trial；冻结锁和真实健康仍待验 |
| `frozen_dependency_trial` | installs real dependencies only into a retained owned candidate trial; frozen lock and scripts disabled | NOT_TESTED；本轮未建立所要求的已完成真实框架trial/运行库输入；旧阶段证据不自动继承 |
| `post_lifecycle_source_integrity` | rechecks real immutable source and local changes in the owned completed framework trials | NOT_TESTED；本轮未建立所要求的已完成真实框架trial/运行库输入；旧阶段证据不自动继承 |
| `reads_real_git_without_running_filter_or_includes` | requires an approved real Git executable | PASS（宿主）；ignored-git-inspect-single-link.log；原配置/index不变，filter/include不运行 |
| `source_checkout` | fetches the two immutable upstream repositories and Miao's required plugin through real HTTPS Git | NOT_TESTED；缺该专项明确选择的受审pnpm10.32.1与完整输入；不拿开发pnpm11代替 |
| `market_javascript_replaces_and_rolls_back_exact_file_bytes` | requires an explicit retained private pinned framework directory; only writes to a new trial | NOT_TESTED；本轮未建立所要求的已完成真实框架trial/运行库输入；旧阶段证据不自动继承 |
| `quarantine_preserves_a_clean_manual_git_checkout_and_refuses_local_changes` | requires TSUKIMI_FRAMEWORK_GIT pointing to a bound native Git executable | PASS（宿主）；ignored-git-quarantine-single-link.log；dirty/用户文件拒绝、隔离与恢复 |
| `real_catalog_plugin_lifecycle_and_loader_exclusion` | uses verified isolated framework sources, a real Node/Git runtime, and fixed public HTTPS Git commits | NOT_TESTED；本轮未建立所要求的已完成真实框架trial/运行库输入；旧阶段证据不自动继承 |
| `native_tests::real_external_windows_browser_headless_health` | Requires an explicitly selected installed Windows browser and authorized native child execution | PASS（宿主）；ignored-external-browser.log；Edge158.0.4370.61，中文4独立字形、6278B截图 |
| `native_tests::real_managed_windows_browser_install_and_recheck` | Requires reviewed Phase 00 Windows archives and authorized native child execution | NOT_TESTED；本工作区未准备完整受审原生归档缓存；环境自动安装仍为门禁 |
| `native_tests::real_windows_archives_install_health_offline_and_rollback` | Requires reviewed Phase 00 Windows archives and authorized native child execution | NOT_TESTED；本工作区未准备完整受审原生归档缓存；环境自动安装仍为门禁 |
| `child_entry` | Internal real-child fixture; invoked by this test executable with an explicit mode | NOT_APPLICABLE（单独执行）；父用例通过并启动真实子进程，不独立计一个通过 |
| `remote::tests::native_remote_production_owners` | requires TLS fixtures and two private production owners from tests/phase07/desktop_remote_native.py | PASS（宿主）；desktop-remote-native.log；真实TLS/双owner、viewer、错SAN/redirect/替换身份拒绝、故障重连 |

补充守卫实测：在宿主直接运行本轮Baseline输入中的guest/run.ps1，Windows PowerShell5.1返回WRONG_VM，未建立guest evidence目录或执行产品写入；日志为target/r5/host-regression/wrong-vm-guard.log。这验证拒绝错误机器，不是客体Baseline通过。

