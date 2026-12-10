# Phase 08 验收：后端审计与前端交接

2026-12-08，Windows x64，普通用户。**结论：交接完成；Windows 已验证子集可继续前端联调，整产品/发行仍为 partial。** 不制作正式 UI、不进入 Phase 09、不发布。测试只用回环、自建临时根、真实二进制及固定上游，不碰用户项目、平台账号或数据，不修改系统环境、信任库或服务。Git 为无提交的 `master`。

[交接](../FRONTEND_HANDOFF.md) · [构建启动](../BUILD.md) · [发行门槛](../RELEASE_READINESS.md) · [35 项逐需求审计](../evidence/phase-08/requirements.md) · [冻结决定](../decisions/0010-v1-handoff.md)。

## 前置与确认修复

已读取总纲、Phase 08 提示词、长期规范、PRD、架构、开发状态和 00–07 证据；实际核查工作区、生产路由、IPC/HTTP/WSS 权限、固定运行时、归档/路径、生命周期、配置与数据库提交、SDK 和 Mock。前序证据和本轮复验不混计。默认构建与开发探针分别存放，调用用户明确确认的运行功能才可执行项目启动代码，导入不执行项目。未将计划、未观测值、开发探针或空列表当正式功能。

| 优先级 | 实际问题和修复 | 回归 |
| --- | --- | --- |
| P1 Web 会话 | 成功重新登录未撤销被替换的旧会话，导致旧视图可能持有原授权。现在仅替换所带的同 owner 会话；失败保留原会话。Argon2 的 permit 移入阻塞工作，调用提前停止等待也不突破并发预算。 | 修复前为源码确认，不在旧服务重现；会话表单测和 [修复后真实 HTTPS/WSS](../evidence/phase-08/remote-final-owner.log) 验证降权后旧连接关闭、新会话无文件权及其他主机不受影响。 |
| P1 进程收尾 | 个别实例退出落库失败之前使后续实例跳过收尾；隔离每个会话的提交错误，维持失败会话与租约，其他实例仍正常结算。 | 真子进程 SQLite 故障 [修复前失败](../evidence/phase-08/lifecycle-exit-isolation-before.log)、[修复后通过](../evidence/phase-08/lifecycle-exit-isolation-after.log)，并复跑当前默认 Server 双实例。 |
| P1 Guoba 写回 | 实际插件已保存、管理器回执事务失败不应表现为普通存储失败。返回不可重试的原有 `GUOBA_SAVE_UNCERTAIN`，不伪称回滚。 | [原入口失败](../evidence/phase-08/guoba-receipt-before.log)、[实际回调/SQLite 故障修复后](../evidence/phase-08/guoba-receipt-final.log)：落盘可读回、旧任务不再执行。 |
| P1 契约/SDK | 真实 Bridge 投影含 `guoba.config`，旧 Schema 未允许；已校正 OpenAPI 和生成物。Mock 现在支持枚举分页参数。SDK 增加 AbortSignal、中止回执、过滤分页和有界恢复，不改变生成方法或 v1 路径。 | [实际 InstanceBridge](../evidence/phase-08/guoba-bridge-schema.log) 严格验证；[JS 总门禁](../evidence/phase-08/js-test-final.log) 与 [真实 SDK 复验](../evidence/phase-08/sdk.md)。 |
| P2 夹具与兼容 | 便携启动轮询对瞬时 discovery 读错误做有界重试，不更改 DACL/生产代码。首次根 JS 检查因生成器丢了旧 `no drift` 输出而失败，恢复稳定输出，未放宽测试。 | [便携首轮](../evidence/phase-08/lifecycle-phase07-portable.log)、[JS 首轮](../evidence/phase-08/js-test.log) 留存，最终复跑见下。 |

未确认尚未修复的 P0，仅限所测试边界，不等于跨身份、恶意插件、生产部署或数据灾难的安全证明。所有缺口按 [P0/P1/P2](../RELEASE_READINESS.md) 优先级和可复验门槛登记。

## 已运行的工作区门禁

| 门禁 | 实际结果（退出 0） |
| --- | --- |
| 主 Rust workspace | Rust 1.100.0 [fmt](../evidence/phase-08/workspace-fmt.log)、[Clippy all-targets/all-features](../evidence/phase-08/workspace-clippy.log)、[tests all-features](../evidence/phase-08/workspace-tests.log)：**140 通过、0 失败、19 ignored**（不计测试进程内部重复收据）；[默认构建](../evidence/phase-08/workspace-build-final.log) 和 [最终恢复](../evidence/phase-08/workspace-default-restored.log)。ignored 包括原生资源、线上固定来源和只供同测试进程调用的入口；单独执行的结果分别列下。 |
| 独立 Tauri workspace | [fmt](../evidence/phase-08/desktop-fmt.log)、[Clippy all-targets/all-features](../evidence/phase-08/desktop-clippy.log)、[all-features tests](../evidence/phase-08/desktop-tests.log)：**3 通过、0 失败、1 ignored**；[默认 build](../evidence/phase-08/desktop-build.log)。产物的 GUI 运行另测；远端 native ignored 单独实跑 1/1。 |
| JS / 契约 | Node 24.6.0、pnpm 11.25.0：[contracts:check](../evidence/phase-08/js-contracts-check-final.log)、[lint](../evidence/phase-08/js-lint-final.log)、[typecheck](../evidence/phase-08/js-typecheck-final.log)、[test](../evidence/phase-08/js-test-final.log) **83/83、无跳过**，包括设定 `TSUKIMI_PHASE08_SERVER` 的真实 Rust 回环 case；[build](../evidence/phase-08/js-build-final.log)。验证冻结的 34 份契约、226 DTO、112 操作（其中 2 WS）。 |
| 开发入口 | [五个明确的 Mock 场景](../evidence/phase-08/mock-startup.log) 启动成功（只验证 fixture），[开发 Server](../evidence/phase-08/dev-web-api.log) 真 bootstrap/health/logout、[Daemon CLI](../evidence/phase-08/dev-daemon-api.log) 真 IPC health 200；两启动进程均正常关闭，开发启动器按设计不删除新建测试根。 |
| 文档与工作树 | [需求/本地链接/历史证据一致性](../evidence/phase-08/consistency-recheck.log)、[本轮 Python 语法](../evidence/phase-08/python-syntax.log)通过；[最终 Git](../evidence/phase-08/final-git-status.log) 仍无提交，测试构建产物未加入版本控制。首次一致性检查发现无 stdout 的 fmt 未产生日志，实跑并记录退出码后通过。 |

## 已运行的原生检查

| Windows x64 真验证 | 结果及范围 |
| --- | --- |
| 基础 HTTP/IPC/恢复 | [Phase 01 独立探针构建](../evidence/phase-08/phase01-probes-build.log)，[原生回归](../evidence/phase-08/phase01-native.log) exit 0，8 个实际生成 SDK 回包验证，真实取消/重试、异常重启和受限 WS。探针特性未覆盖默认产物。 |
| 环境/Redis/SQLite/配置/依赖 | [数据面复验总表](../evidence/phase-08/data-and-runtime.md)：五归档实际安装及旧代次保留、中文 CfT、私有 Redis 五类型/受限写入/RDB、同版独立 AOF；SQLite Backup API 的 WAL 快照和事务失败补偿；两个框架本体配置、原版 Guoba/动态回调；三种离线冻结依赖与 7 个回包。生产 AOF、跨版本、实际完整框架安装与全量备份不在成功范围内。 |
| 插件生命周期 | [固定来源原生测试](../evidence/phase-08/plugins-network-native.log) 1/1，真实 Git HTTPS 获取 `planet-plugin` 两固定提交；两实际框架 loader 下验安装、更新、回滚、停机启停和保留式卸载，脏目录/同名保护和故障收据核对通过。未执行插件本体脚本，不等同热切换、自定义市场或在线依赖重锁。 |
| 双实例、GUI 和 Bridge | 当前默认 owner 的 [Phase 03](../evidence/phase-08/lifecycle-final-owner.log) 和 [Phase 04](../evidence/phase-08/bridge-final-owner.log) 均 exit 0；真实两固定源码只读导入，受控进程 fixture 实际 Job/Redis、日志/PTY、停机/重启、RDB、引用隔离；Windows WebView 隐藏/退出/重连后继续读取同会话日志。11 原生、10 回环 HTTP 和 5 Bridge 回包验证。测试进程 fixture **不是**真实框架启动。另 [固定两上游](../evidence/phase-08/lifecycle-upstream-native.log) 的真实 loader、断线重连和 TRSS external Windows 指令另验，未登录第三方账号/运行 PM2。 |
| HTTPS、WSS 与 Desktop 远端 | [最终默认 Server](../evidence/phase-08/remote-final-owner.log) 两真实回环 TLS owner exit 0；来源、三角色/逐实例隔离、跨主机游标、重新登录替换和帐号禁用的流撤销、审计与重开。 [17 个脱敏回包](../evidence/phase-08/remote-final-schema.log)严格验证。[桌面 Rust 真实双主机](../evidence/phase-08/desktop-remote-native.log) 1/1，信任、续接与错误身份拒绝，不是远端 WebView UI。 |
| 便携、手动验签与 Headless | [未签名 ZIP](../evidence/phase-08/portable-final-package.json) / [最终烟测](../evidence/phase-08/portable-final-smoke.log) exit 0：实际 GUI 退出与停止收据、同卷中文迁移、数据库九个迁移且 `quick_check=ok`。首轮命令的非标准文件名被打包器拒绝，按文档命名成功。[最终实际 PE 验签](../evidence/phase-08/manager-update-final-pe.log) 1/1，只验证不安装。[Headless 独立 build](../evidence/phase-08/headless-build.log)、[199 个正常依赖的 PE 审计](../evidence/phase-08/headless-deps.json) 无 Tauri/GTK/WebKit/Node；[空 PATH 运行](../evidence/phase-08/headless-smoke.log) 内嵌开发页、匿名 401、鉴权 200，Windows 测试子进程由探针正常清理但不是优雅退出判据。 |

## 重跑命令与已知阻塞

普通用户使用 [固定工具](../BUILD.md) 和新临时根；已有依赖时命令可加 Cargo `--offline`。先执行该页列出的 Rust/pnpm 门禁，用生成 SDK 和最终默认 owner，另建 `dev-probes` 输出目录。Windows PowerShell 示例：

```powershell
$server = (Resolve-Path 'target/debug/tsukimi-server.exe').Path
$env:TSUKIMI_PHASE08_SERVER = $server
pnpm test
cargo +stable build --locked --workspace --features dev-probes --target-dir target/phase08-phase01-probes
python -B -X utf8 tests/phase01/e2e.py --bin-dir target/phase08-phase01-probes/debug --sdk-script tests/phase01/sdk-live.mjs
python -B -X utf8 tests/phase07/remote_owner.py --server $server --openssl $openssl --node $node --runtime-cache $archives --framework-sources $sources --capture $capture
& $node tests/phase06/operations-results.mjs $capture
python -B -X utf8 tests/phase07/desktop_remote_native.py --server $server --test-binary $desktopTests --openssl $openssl
python -B -X utf8 tests/phase00/check_evidence.py
```

`$openssl`、`$node` 是固定工具的绝对路径，`$archives`、`$sources` 为已审原样归档与固定源缓存，`$capture` 为尚不存在的绝对目标；`$desktopTests` 来自独立桌面 `cargo test` 的实际测试可执行路径。原生双实例/Tauri、上游与 Guoba/数据库完整参数分别见 [生命周期证据](../evidence/phase-08/lifecycle.md)、[数据面证据](../evidence/phase-08/data-and-runtime.md)。没有自动安装、对外发布或开启外部 CI。

| 未完成 / 未复验 | 影响、复现条件与判据 |
| --- | --- |
| 原生 Linux/macOS/ARM、第二 Windows 用户 | 本机只有 Windows x64；不以交叉编译、Docker 或 WSL 作验收。目标原生先按 [BUILD](../BUILD.md) 执行工具链和 Headless 依赖/认证冒烟，再按 [原生 CI](../../.github/workflows/phase-01.yml) 及 [Linux 试验包](../../distribution/headless/README.md) 验证 ELF/ABI、Unix IPC/Valkey、设备权限、桌面退出重连。双普通账号和当前用户私有根分别测试，非 owner 必须拒绝。 |
| TRSS internal Windows/Unix exec、Miao PM2、真实平台账号 | 只有 external Windows/实际 loader 的子集。按 [固定版本与独占测试环境](../evidence/phase-08/lifecycle.md) 再验启动/手动停止/框架指令、实际会话与进程归属；在另授权测试身份完成登录 challenge 前不显示账号已在线或开放自动控制。 |
| npm 在线依赖与全量项目 | 本轮依赖只复跑经验证的离线包，插件 Git 单测不代替 npm 官方直连测试。按 [Phase 05 固定环境及命令](../evidence/phase-05/dependencies.md) 使用已审 Node/pnpm、固定包和可达的 npm HTTPS，期望实际校验包源/锁、禁止脚本并读回安装结果；不把线上历史结果计入本轮。 |
| NSIS/cross-volume/签名、生产证书/vault、自动更新、全量备份 | 无已安装 `makensis`/Tauri CLI 和获准安装环境；仅按 [Windows 沙箱验证说明](../../apps/desktop/WINDOWS.md) 在受控原生 runner 验安装目录、升级/卸载保留及跨卷数据。生产信任和端到端应用/回滚另验；SQLite/Data hard-crash 不宣称跨介质原子性。 |
| 发行授权、正式嵌入与 UI | 现有开发 catalog 不是生产签名，正式 SBOM/NOTICE、逐物许可、发布身份未批准；[复核索引](../LICENSES/NOTICE.md)。CI 已编写未远程执行。Vue 3 正式 UI、键盘/移动/简英、资产嵌入和 CSP 留待明确授权。 |

## 冻结与交接停止点

[`v1.freeze.json`](../../schemas/v1.freeze.json)：wire major 1、OpenAPI 0.1.0，OpenAPI LF SHA-256 `3ce4895359b4f61b5a6a2afbe53c5bc1282992abdd5cb9eeda7780f505461958`；无 Git HEAD，`sourceCommit:null`。CI 校验漂移，不自动改摘要或启动发布。前端从 [交接地图](../FRONTEND_HANDOFF.md) 和 [构建联调](../BUILD.md) 选 Mock、真 daemon 和 Tauri；只启用已验能力。等待用户明确授权 Phase 09，不自行进入。
