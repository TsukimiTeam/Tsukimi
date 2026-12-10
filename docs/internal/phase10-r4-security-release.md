# Phase 10-R4：依赖安全、许可、测试完整性与发行工程

## 开工登记

只执行 R4。工作区是无 HEAD 的 `master`；已有源码、历史证据和用户改动保留。不提交、推送、签名发布、注册服务或更改系统依赖；主动验收只使用审阅过的固定输入、新建测试根与回环连接。

| 顺序 | 计划 | 前置与风险 |
| --- | --- | --- |
| 1 | 核对公开公告、目标依赖树和运行时 | 依赖既有缓存与批准的公开只读查询。不上传内部锁图；区分锁文件、构建工具、生产代码和实际运行路径。 |
| 2 | 最小修复与安全回归 | 验签与 SQLite 改动须复过签名、WAL、迁库和回滚。只执行明确条件成立的原生用例，不跑脱管行为或用户项目。 |
| 3 | 制品级 SBOM、NOTICE、Windows 依赖 | 依赖原文、嵌入前端、PE 导入表、已审核 NSIS 工具及离线构建。授权未成立的素材不得捆绑，候选未签名。 |
| 4 | 安装和便携候选与 VM 验收工具 | 当前主机不运行安装器、不改启动项；解包、便携运行、干净机安装和跨平台分别标记。 |
| 5 | 更新验收门禁及未完成分类 | 工程缺陷、可复现实测与真正外部依赖分列；不把告警忽略或交叉编译当作发行通过。 |

## 结论与证据入口

**部分交付，仍不发行。** Windows x64 最新四个 PE、便携 ZIP、逐组件/制品 SBOM 和带原文哈希的 NOTICE 已生成并完成静态核对。最新 NSIS staging 已生成，`makensis` 启动返回 Windows 623，普通用户复跑的权限审查服务未完成，**没有新的安装器 EXE**。旧安装器不是本轮候选。Linux x64 musl 首次生成静态 ELF，仅是交叉构建和格式核对。所有本轮日志及生成物在 `target/phase10-evidence/r4/`，未提交、签名或发布。Windows 宿主 `10.0.26300.0`、x64、已有 WebView2 `158.0.4370.61`，不是干净机。

## RustSec 与 npm 逐项处置

RustSec 为 2026-12-09 的公开提交 `94bf588e60c2b4779286058de56a44d65725d6ec`，本机 `cargo-audit 0.22.0 --no-fetch --db <快照> --file <Cargo.lock> --json` 分扫主/桌面锁，保留完整报告。npm 用公开 OSV ZIP，SHA-256 `3c51d938550b6ebc8c0f64614d5ec9140a648660969038d08d51775d4a8c8cd3`、233,502 条有效公告，本地比对，不向 registry 上传任何锁图。版本及范围相关结论仅针对两份快照。

| 公告 | 依赖关系与制品 | 可达性、修复窗口及实际处置 |
| --- | --- | --- |
| `RUSTSEC-2026-0459` / `CVE-2026-119375` / `GHSA-72w2-rjgg-q729` | 原 `libsqlite3-sys 0.30.1`，core 直接 FFI、SQLx 传递，内嵌 SQLite 3.46.0，进入 Daemon 与 Server | 本地用户打开不完全受信项目库和 WAL 是真实功能，受影响的读路径可达，优先处理。升级到 SQLx `0.9.1` + `libsqlite3-sys 0.39.1`，3.54.1 足够（修复线 0.39.0/SQLite 3.54.0）。启动时检查实际链接版本才开库；动态 SQL 只有经普通表/列元数据核对且双引号转义的标识符，以及受控整数 PRAGMA，数据继续绑定。验证普通 WAL、管理库升级及补偿，不使用攻击样本。用户项目中的第三方 SQLite 补件**不由此升级**。 |
| `RUSTSEC-2026-0620` | `curve25519-dalek 4.1.3`，`ed25519-dalek 2.2.0` 的传递依赖；主、桌面锁及签名验证路径都有 | 验签可达，但该版本的受影响 AVX-512 后端需要 nightly 构建和特定 CPU；R4 发行构建固定 Rust stable 1.100.0，并显式强制 scalar/`serial`。公告仍保留，升级线是 5.1.0，需要先对齐 Ed25519 大版本并复验已有签名、时间范围、水位；本轮不谎报升级或适用于任意用户构建。 |
| `RUSTSEC-2023-0071` | 原 `rsa 0.9.10`，SQLx MySQL 可选传递锁项；不在本产品选定 SQLite 的常规依赖闭包 | 不存在把此 crate 的私钥解密交给远程用户的生产路径；升级 SQLx 后依赖从锁移除，原修复线 `0.10.0`。这不是删除审计条目或关闭扫描。 |
| `RUSTSEC-2026-0543` | 桌面锁 `chrono 0.4.45`，`serde_with` 的可选传递项；Windows x64 `cargo tree` 的 normal 及 normal/build 均无路径 | 维护性公告，不是 Windows x64 已证可利用漏洞，无 patched `chrono` 版本；其它目标审阅实际图，若启用则评估 `jiff`/`time` 上游迁移。 |
| `GHSA-c6wh-w8c3-cv3g` / `CVE-2026-144291` | 原 `glob 13.0.7` 经 `@vue/test-utils → js-beautify`，仅开发测试，不在 Vite 发射模块中 | 文件 ignore 语义缺陷；生产无路径，此处不会把外部用户 glob 交给测试工具。只对该父包覆写 `14.0.6`；跨大版本风险用完整 Vue 测试覆盖，锁中不再命中。 |
| `GHSA-qxr8-q827-836c` / `CVE-2026-137196` | 同一 `glob 13.0.7` 测试链 | ignore 扩展开销问题；运行范围同上，准确修复线 `14.0.6`，同一局部覆写处置。 |
| `GHSA-c859-jr93-m5j4` / `CVE-2026-140006` | 原 `minimatch 10.2.6`，`glob` 与 `editorconfig` 经测试美化链引入 | 模式转义可使路径匹配不当；没有生产上的用户路径路由可达。新版 glob 自带修复支线，`editorconfig@3.0.2` 单独定向覆盖到原锁已有的 `11.0.10`（修复线 `11.0.8`）。 |
| `GHSA-g3hv-75wg-m249` / `CVE-2026-118764` | 同一 `minimatch 10.2.6`，不进入正式 Vue | 模式资源开销；该公告修复线 `11.0.1`，实际用 `11.0.10`，检查开发测试兼容。 |
| `GHSA-mp7h-j8pr-w35w` / `CVE-2026-144409` | `vue-i18n 11.4.26`，前端直接且实际进入候选；官方最新 `11.4.27` 同样实扫命中，公告未列 patched | 触发条件是动态 `merge*` 的 locale，而产品仅注册两份编译时资源、外部状态不合并词典。ESLint 禁止三种动态 merge 属性调用，降低新增可达性的风险；恢复到原版本并精确固定，不盲升到仍命中的发布版。保持发布门禁，等待真正修复或替换并复验。 |

主、桌面 Cargo 锁最终各保留一个 Dalek 命中，桌面另有 chrono 维护性告警；没有隐藏扫描结果。主 pnpm 从 5 降到 1，独立 Registry 的 5 个锁版本本快照 0 匹配；`npm-*-final.json` 保留原始列表。两个**按需安装**的冻结框架锁另扫：Miao 336 版本/56 条，TRSS 257/3；不是桌面包的模块。Miao 以 `axios 0.27.2`（24 条）、`tar 7.5.24`（22 条）为主，并有旧 `form-data`、`html-minifier` 等；TRSS 命中旧 `html-minifier`（2）和 `uuid`（1）。编号、范围、CVSS 向量和已知修复版在 `npm-miao-reviewed.json`、`npm-trss-reviewed.json`。按需运行的框架会加载这些依赖中的一部分，不能据“不在 ZIP”判定无影响；本轮未逐调用验证它们，也未擅改上游固定锁。生产自动安装前须审查并重冻依赖、验证原生插件兼容；同时需核查 Miao Node SQLite 补件（R1 实查 3.52.0 低于本公告修复线），独立于这次 core 更新。

## 运行环境、签名与安全回归

`runtime_supply_chain.py --cache <R1 审核缓存> --output <新文件>` 实比可读 manifest 与签名 payload，并核对五归档的大小/SHA-256/适用 SRI、453 个原生成员及许可材料指纹。Node/MinGit/pnpm/CfT/redis-windows 都是外部按需获取，不在便携载荷。归属证据是固定公开发布和实际归档；没有把开发 catalog 的签名当作厂商独立签名、生产钥或再发行权限。尤其 Redis ZIP 有 11 个原生组件、无单独许可文件，MSYS2/GCC/OpenSSL 子件版本与源项仍须逐件对应；Node 发布者 OpenPGP 尚未独立闭环。`runtime-supply.json` 是材料/字节指纹清单，不是外部运行库的完整 CVE/许可证结论。

| 边界 | 本轮证据与保留限制 |
| --- | --- |
| 下载及更新签名 | 原生网络/provider、已编入 Ed25519 catalog 的时效/水位与错误签名负例、独立 CLI 的已验签摘要/版本负例实际随 Rust 套件通过。R3 桌面链仍用固定 HTTPS 源、Ed25519＋逐 PE SHA-256、测试/生产分支及代际锁；R4 标准候选不含测试入口，**未**把 R3 的 WebView2 更新或独立 Server 激活当作 R4 制品实跑。R4 独立 Server explicit activation 到隔离探活超时，保留失败，不自动回退活动业务库。 |
| Tauri 与 Daemon IPC | 主窗口权限枚举、禁止通用 shell/文件接口及固定 origin 源码核对；桌面 Rust 4 条通过。本机用户 ACL/Unix 路径通用测试、窗口/IPC 合约通过。候选 ZIP 解包和清单字节已核验；最新 WebView2 复跑因临时目录判据、后续执行审查未完成而未验。未测试第二个 Windows SID。 |
| Web API 与 Bridge | Rust 服务/Bridge 套件实跑浏览边界、会话过期/撤销、发帧限制、隔离授权及重连；Node 执行 24 个确定性路由/权限/来源合约。没有把合约测试当成完整浏览器原生复验。 |
| 路径、链接、归档、参数 | 实跑 Windows 文件身份/链接拒绝、深中文路径、解压数量/大小/别名、ZIP/TAR/XZ 和固定参数解析；实际 Git 只读探针通过。Linux `renameat2` 原子不覆盖语义保留，不用可能覆盖目标的 `rename` 降级。 |
| 凭据及脱敏日志 | 实测 split UTF-8/token、Redis/Bridge 请求投影与网络配置 Debug 脱敏；源码检查下载错误和 UI/事件不回显凭据。扫描报告只存类别、字节数与摘要，不输出匹配明文。任意上游插件/stdout 或用户数据库不保证完全可脱敏。 |

## 默认忽略项完整清册

历史 20 个只是较早阶段口径；R1 的镜像探针与 R2 的 JS 文件回滚后，R3 基线已是 **22 主 workspace + 1 桌面**。逐名与 R3 默认日志做集合比较，R4 无新增忽略，无删除/降断言。下表条件不满足时不使用用户项目或绕过受限执行。离线明确选择集合见 [`r4-local-ignored.ps1`](../../tests/phase10/r4-local-ignored.ps1)；仅 `1 passed` 算成功。

| 用例 | 目的 / 忽略原因和运行条件 | 本轮结果 / 发行影响 |
| --- | --- | --- |
| `applies_signed_server_and_preserves_active_on_failed_probe` | 独立签名 Server 激活/恢复；需要确切 `.1.1` 测试 PE、私有 IPC | 尝试，探活 timeout；独立 Server 新制品回归未过，不计桌面更新 |
| `real_windows_redis_admin_scan_types_ttl_and_rdb_restart` | 真 Redis 类型、TTL、重启；已验 8.12.1、普通用户和回环 | 修正缓存名后复跑，provider `-1073741502` 初始化失败；默认解析测试已过 |
| `cleanup_child_entry` | 受控子入口，必须由父测试启动，不能单独当成功用例 | 父级生命周期通过；无独立发行门禁 |
| `actual_upstream_bridge` | 两真实无账号固定源码、Node 和 Redis；非默认 CI 输入 | 未复跑，需新审核的两框架试验树；生产 Bridge 全链路门禁 |
| `real_external_node_registration_permissions_and_non_destructive_removal` | 外部 Node 的授权、身份、保留式移除；显式已审 Node | **通过**；外部 provider 子集 |
| `real_windows_frozen_workspace_and_plugin` | 冻结依赖三作用域、禁止 scripts；隔离 Node/pnpm 和小包归档 | 尝试，pnpm `-4048`，非通过；安装门禁 |
| `real_windows_official_registry_populates_private_cache` | 真 npm 取固定包并核对 SRI；批准外网、同样工具 | 未复跑；正式依赖取得门禁，离线缓存不代替网络 |
| `mirror_without_pin_falls_back_without_changing_origin` | 缺 pin 镜像回退；已审 MinGit 和两固定公开 HTTPS 来源 | 未复跑网络用例；冷安装与来源门禁 |
| `actual_framework_start_missing_account_restart_and_stop` | 旧真实双框架入口和停机；需固定隔离项目与依赖、无账号运行 | 未用旧树复跑；R1 是独立历史证据，不能代本轮 |
| `actual_miao_local_command_handoff` | 上游本地重启分派；已知进入非托管 npm fallback | 未执行，不在开发宿主触发已知脱管。目前是**工程缺陷**，不是只差测试账号 |
| `prepare_reviewed_trial_runtimes` | 仅准备原生受验工具；固定归档、保留私有试验根 | 修正缓存名后复跑，原子文件改名 Windows 32；纯前置，不能代替运行时启动 |
| `candidate_lock_trial` | 真依赖候选解析；公开 HTTPS、无 scripts、固定源码 | 未复跑外网解析，不更新生产锁；R4 已另扫生产样本锁 |
| `frozen_dependency_trial` | 全量框架冻结安装；需新完成的专用候选、固定 Node/pnpm/cache | 未复跑；运行时冷安装/依赖重建门禁 |
| `post_lifecycle_source_integrity` | 真上游提交和跟踪字节完整性；需要当前已执行完成的两套试验副本 | 未复跑；不得改已有项目替代，关系源码保留 |
| `reads_real_git_without_running_filter_or_includes` | 只读 Git，不运行 filter/include，显式 MinGit | **通过**；Git/命令边界回归 |
| `source_checkout` | 两固定 commit + Miao 伴随插件；需获准网络、各固定工具 | 未复跑；R1 成功历史独立，R4 本机可见性未证 |
| `market_javascript_replaces_and_rolls_back_exact_file_bytes` | 原生字节更新回滚；提供受审保留 TRSS 根，新试验写入、不运行测试 JS | 未复跑；市场发布门禁 |
| `real_catalog_plugin_lifecycle_and_loader_exclusion` | 固定插件版本、真实 Node/Git/loader；配对隔离框架和 HTTPS | 未复跑；市场真实执行边界，R2 历史证据保留 |
| `real_external_windows_browser_headless_health` | 系统 Edge 外部 browser 固定健康、中文截图 | 尝试，provider 30 秒 timeout；不计浏览器通过 |
| `real_managed_windows_browser_install_and_recheck` | 固定 CfT 原生字节、渲染及健康再检查 | 修正缓存名后复跑，provider `-2147483645`；运行环境门禁 |
| `real_windows_archives_install_health_offline_and_rollback` | 真实五工具、离线安装、回滚/引用保护；固定缓存 | 修正缓存名后复跑仍失败；`ignored-archives/real_windows_archives_install_health_offline_and_rollback.log` |
| `child_entry` | Supervisor ConPTY/Job 内部子入口，仅父级传固定参数 | 父测试 8 通过；不单独计入 ignored 通过 |
| 桌面 `native_remote_production_owners` | 两个真实 HTTPS owner、独立 CA、受限远端连接；需专用端口和 `desktop_remote_native.py` | 本轮未运行该原生子试验；不承诺当前双主机/WebView2 远端集成 |

9 个不同用例被显式尝试，2 通过、7 未通过。4 个缓存相关用例先错误用了生产 hash 文件名；脚本现先核对 SHA，再在自己的临时根派生旧探针需要的上游文件名并复跑，保留两轮日志。复验仍不能证明这些失败全由沙箱导致；在获准的普通用户上下文复跑前保持未通过。

## Windows 候选、许可与 SBOM

先固定 pnpm 安装（`--frozen-lockfile --ignore-scripts --ignore-pnpmfile`，同 store）与正式 Vue。仓库旧生成目录有残留历史 chunk，新库存**拦下**整批首次编入的资源；将旧 `dist` 整体保留于 `prior-generated-dist` 而不删除，重新构建后对照 Vite 模块/文件 SHA-256 收据。Windows 复现入口为 `scripts/build_windows_release.ps1 -Offline -TargetDirectory <新目标目录> -FrontendIndex <当前 Vite 收据>`；实际建了路径重映射的 stable、serial、静态 CRT 标志的四个 PE。PE 表区分普通/延迟导入，候选不直接依赖 `VCRUNTIME*`、`MSVCP*`；Desktop 仍导入 Windows 自带 UCRT API sets，动态启动需 WebView2。宿主两者已有，不能借此宣称干净机无系统依赖。另见 [VM 指南](phase10-r4-windows-vm.md)。

| `target/phase10-evidence/r4/candidate/` 中未签名产物 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `tsukimi-0.1.0-windows-x64-portable-test.zip` | 14,100,495 | `561b78d0763c3b8535f5daa622a96a4728635a47dc7b28ddde4e4bcd558f90c5` |
| `tsukimi-desktop.exe` | 13,793,280 | `43b1204990fc3de79e7f9b214b29829321f066086e721d94a5c020e10555fa88` |
| `tsukimi-daemon.exe` | 25,357,312 | `7caef667a702e8deda8e1e24833bbafd7ffd6a8aaf5bbbe22a71286f41ad8968` |
| `tsukimi-server.exe` | 29,778,432 | `07cb04fb75e4ca7a6cd836b6f5bd3bce545cf0215e24791712fb6feefb498dbd` |
| `tsukimi.exe` | 1,362,944 | `a3db14ef0e0f408598e3726c66d734d411db99c85ab05da6e98fff5bf76be5c1` |
| NSIS | 未生成 | `nsis-build.log`：固定工具验哈希和 overlay/staging 完成，调用 `makensis` 加载失败 623；未借用旧制品填表 |

`candidate-scan.json`：69 个载荷（PE、ZIP 与全部成员、Vue 字节及 SBOM）已扫，已知本机路径、结构化凭证、PEM 或测试编译标记 0 命中，不是任意泄漏/签名安全认证。`SBOM.windows-x64.cdx.json`：CycloneDX 1.6，**502 个组件、503 个依赖记录**，本机验证引用闭合；对应实际 Windows PE、便携 ZIP、发射模块/资源与导入库，外部 runtime 明确排除。完整范围不含未编出的 NSIS、未验证平台或下载后的任意第三方内容。SBOM SHA-256 `c4b104b6c436a04feff4075d7dc9d2422b72f4202b8b3ec83a348c85f4953da5`。

实际归因输出 `license/NOTICE.txt`、`license/THIRD-PARTY-LICENSES.txt`（268 份去重、带 SHA 的原始许可材料）及 `license/license-manifest.json`；前两份实际放进 ZIP，详见 [许可与 NOTICE](../LICENSES/NOTICE.md)。`crc-catalog`、`selectors`、三份 `webview2-com*`、`yaml-rust2` 没有从当前 registry 包取得完整原文；SQLite public-domain 溯源和 MSVC 条款另审。这些是许可／来源工作，不因生成 NOTICE 或材料索引就计作已批准再发行。

## Linux musl 与可重复验收

旧缺失 `x86_64-linux-musl-gcc` 为工具链问题，但不是全部。工作区内验证官方 Zig 0.15.2 ZIP，使用受限的目标参数适配器编译 `ring` 和 SQLite。暴露并修复两个独立工程缺陷：Unix Git 的非 `Send` `siginfo_t` 不再跨 `.await`；原子 `RENAME_NOREPLACE` 直接使用 Linux `SYS_renameat2`，不再链接旧 musl 不提供的 libc wrapper。Zig 前端链接还有宿主访问/暂存错误，改用 Rust 随工具链的 `rust-lld` 链接。`scripts/build_musl_cross.ps1 -Zig <已验 Zig 0.15.2> -Offline -UseRustLld` 实际退出 0：x86_64 ELF，31,631,984 B，SHA-256 `8d9d155e8450187b56f8f0e74463f7ecfa3d1ea525cf335db4cb9e5d13b658ff`，无 `PT_INTERP` 或 `DT_NEEDED`，依赖树无桌面/Node 链。不代表 Linux 原生启动、信号和 systemd 守护、AArch64 或桌面通过。

常规检查：Windows stable `cargo fmt`、workspace 与独立 desktop `clippy --all-targets --all-features -D warnings`、`cargo test --locked --offline --workspace --all-features` 166/0/22、独立 desktop 4/0/1；Node 开发工具 lint、`tsc -b`、`vue-tsc --noEmit`、正式 Vite 与冻结契约检查通过；24 个 Node 合约、26 个 Vitest。pnpm `run` 的依赖预检因 pnpmfile 列表状态差异要求重装，不授权强删既有 modules；先保持已验证冻结依赖，再直接执行相应 ESLint/TS/Vite/Vitest 和选择的 Node 合约命令。未声称完整 `pnpm test` 套件或最新 GUI 原生通过。打包器与 VM 脚本已做语法／只读预检；无实际 NSIS 安装、升级、卸载。

## 剩余工作分类

| 类别 | 发行前必须完成 |
| --- | --- |
| 工程缺口，不是只差环境 | Vue I18n 公告无已核验发行修复；可达性守卫不能当版本修复。按需冻结框架锁、Node SQLite 补件、各外部原生库的安全/许可逐件补审；Miao 脱管 fallback；补 6 份原许可与静态 CRT 授权、项目分发条款。还需复跑解决 pnpm 命令预检的安装状态差异，并验证生产信任根/撤销，而不是注入测试钥。 |
| 本轮工具执行阻塞 | 最新 NSIS 要在能加载已核验 `makensis` 的获准构建上下文重新生成，并重新解包、核对 NOTICE/PE、生成带安装器的 SBOM、扫描、记录摘要；新 ZIP 的真实 WebView2 冒烟与失败/未运行的原生用例须重跑。目前权限审查未完成，不能将这些记为通过。 |
| 真正需要外部条件 | 干净 VM、不同 Windows SID、实际路径选择及重装保留、Linux/macOS/ARM 原生运行和产物依赖；仅授权试验账号可验扫码/上游账号链路；系统 WebView/VC 组件安装、正式 Authenticode/公证和生产钥均须单独授权。没有任何平台得到 Release Ready。 |
