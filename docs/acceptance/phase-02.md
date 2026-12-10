# Phase 02 验收：运行环境与网络

2026-12-08，Windows x64，普通当前用户。**Windows 主链路真实验收通过；本阶段完整产品范围仍为 partial。** 已交付的功能、原生测试、故障注入与未完成项分别列出，不将本次交付描述为跨平台或可发行版本。用户明确授权了 02；本轮不进入 03，不提交、推送、发布、注册服务、修改系统 PATH、安装全局软件、启用 Docker/WSL 或删除用户数据。

Git 开工与收尾均为无提交 `master`，所有既有文件未跟踪，保留原有规划、00/01 代码与独立 Phase 00 复核记录。本轮首先复跑 01，再修复影响当前阶段的缺陷。执行器无法访问中文祖先目录时仅申请普通用户命令审批；未放宽生产 ACL/TLS/沙箱。工具实测 Rust 1.100.0、Node 24.6.0、pnpm 11.25.0，见[工具与 Git](../evidence/phase-02/toolchain-git-state.log)。

## 实际交付

| 范围 | 已实现及验证 | 限制 |
| --- | --- | --- |
| 下载与网络 | `crates/network` 使用 reqwest/rustls；auto/system/manual/direct、来源策略/精确源覆盖、三次总预算、Retry-After、ETag/Range、取消、缓存复验、TLS/摘要拒绝、HTTP/SOCKS5 认证和脱敏 | 认证代理的库测试不代表 core 已提供凭证填写；机器人代理注入未实现 |
| 受信运行时 | `crates/runtime` 固定 provider、Ed25519 catalog、有效期/防回滚、真实平台检测、内部 ZIP/TAR.gz/TAR.xz、安全私有提取、同卷 staging/generation、逐文件摘要及健康 | 开发审核签名不是生产身份；只对已实跑 Windows x64 样本作声明 |
| 核心与任务 | migration 4，inventory/global-instance bindings/network settings/trust watermark，实际计划/空间预算、生产安装任务、失败重试、真实阶段进度、恢复/审计、引用保护 | 当前引用是显式绑定，不是机器人运行期租约；暂停未开放 |
| 外部程序授权 | system/custom 的登记和健康执行只允许当前用户 IPC `local`；Web admin 即使通过 retry 也不能执行外部文件；pnpm 不会间接执行未经本地授权的外部 Node | 现有 CLI 仅 health；正式安装 UI 和逐动作授权 UI 未交付 |
| 离线与补偿 | 私有 inbox/exports 摘要 basename，复验原包；修复新 generation 保留旧版；卸载事务故障后健康未知、幂等 retry 收尾；批量已提交 checkpoint 不被终态/重启擦除 | 个人离线备份不授予公开再发行权；批量安装不是跨所有组件的全有全无事务 |
| 契约与基础设施 | 54 DTO/37 操作 OpenAPI，独立 Schema、生成 TS SDK/types/显式开发 Mock、25 JS 契约回归；手动 Windows 真实归档 CI 和既有原生基础矩阵 | CI 只编写，未远程触发；Mock 只表达契约场景，不生成安装成功/进度 |

实现索引：[Runtime 契约](../../crates/runtime/CONTRACT.md)、[Network 契约](../../crates/network/CONTRACT.md)、[Core 契约](../../crates/core/CONTRACT.md)、[API/SDK](../API.md)、[ADR 0005](../decisions/0005-runtime-network.md)、[清单审核](../../manifests/runtimes/README.md)、[需求追踪](../PRD.md)。

## 真实 Windows 组件

归档总量 **238,714,778 字节**，实际展开清单估算 **594,758,187 字节**。完整缓存先验开发 catalog 签名、SHA-256 和 pnpm SHA-512 SRI；之后生产 provider 再读取同一有界快照验证并解压，禁止镜像自报摘要。上游 tag/revision、许可、尺寸、入口与摘要证据均在[审核清单](../../manifests/runtimes/reviewed-manifests.json)。这些是固定验收样本，不是 latest 或自动升级策略。

| 组件 | 本轮真实运行判据 | 证据 |
| --- | --- | --- |
| Node 24.14.1 ZIP x64 | `node.exe --version`、真实进程 ABI/平台/modules/N-API；中文空格目录；损坏归档拒绝后 retry attempt=2 成功 | [五组件原生](../evidence/phase-02/runtime-native-all-providers.log)、[生产 API](../evidence/phase-02/native-api-final.log) |
| MinGit 2.56.1.windows.2 | 实际 git CLI、私有仓库 init、随包 HTTPS helper/CA；不依赖全局 Git | 同上；完整网络 clone 尚未由本健康检查验证 |
| pnpm 10.32.1 Node+JS | 通过选定且 rehash 的托管 Node 执行真实 `pnpm.cjs --version`；不使用全局 npm install | 同上；项目脚本/native addon 安装另需授权，未在本轮冒充完成 |
| redis-windows 8.12.1 MSYS2 | 随 DLL 直接前台，无服务注册；TCP owner 匹配本轮 Windows PID；匿名拒绝、鉴权 PING、中文 SET/GET、协作关闭、第二次从 RDB 读回 | 同上；不把 MSYS2 内部 PID 当 Windows PID，程序和测试数据分目录 |
| Chrome for Testing 158.0.8127.107 headless shell | 真正 headless 进程、页面报告版本、四个不同中文字形及有墨迹像素、实际 PNG；不传 `--no-sandbox` | [原生截图](../evidence/phase-02/runtime-browser.png)、[浏览器独立测试](../evidence/phase-02/runtime-browser-focused-final.log) |
| 已安装 Edge 158.0.4370.61 | 独立当前用户临时目录执行真实版本、中文 glyph 与截图；不是只看注册表/文件存在 | [独立外部浏览器](../evidence/phase-02/runtime-native-browser-cleanup-fixes.log) 中该项通过；该日志同次 managed browser 的旧失败另外保留 |

浏览器主健康 PNG 为 7,545 字节，SHA-256 `4632284667a86b0c86dc6f8d243625facf99fbc5e6cc60e864cb5fa2f2536c92`。截图已人工查看，实际显示“月见环境”；目前使用宿主 Microsoft YaHei，不是 Noto/Emoji/Fontconfig 已管理的证据。没有声称 OS 沙箱强度已独立认证。

## 实际命令与结果

命令从仓库根执行；`+stable` 在本机等于仓库固定 1.100.0，`--offline` 使用锁定缓存。原生资产测试需显式选择经过审核的缓存，常规单元套件不会自动下载/执行外部运行时。

| 命令 | 实际结果 | 原始输出 |
| --- | --- | --- |
| `cargo +stable fmt --all -- --check` | exit 0，无格式差异 | [最终复验](../evidence/phase-02/workspace-fmt-recheck.log) |
| `cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings` | exit 0，0 warning | [最终复验](../evidence/phase-02/workspace-clippy-recheck.log) |
| `cargo +stable test --locked --offline --workspace --all-features` | **71 passed，0 failed，4 显式 native ignored**；core 24、local 7、network 25、runtime 14、service 1；子进程重复输出不重复计数。4 项 native 已分别显式实跑，见下文 | [最终完整测试](../evidence/phase-02/workspace-tests-recheck.log) |
| `cargo +stable build --locked --offline --workspace` | exit 0，默认生产产物 | [build](../evidence/phase-02/workspace-build.log) |
| `cargo ... test -p tsukimi-runtime real_windows_archives_install_health_offline_and_rollback -- --ignored --nocapture` | exit 0，五真实归档安装/独立健康、损坏拒绝、取消保留旧版、离线往返、引用保护、dependency 篡改拒绝和重复卸载；116.37 秒 | [原生完整套件](../evidence/phase-02/runtime-native-all-providers.log) |
| runtime 外部 Edge / managed browser 两个独立 ignored 测试 | 均真实通过；常规 ignored 不当作失败，也不冒充已经运行，以上独立日志另列 | [Edge](../evidence/phase-02/runtime-native-browser-cleanup-fixes.log)、[managed](../evidence/phase-02/runtime-browser-focused-final.log) |
| `cargo ... run -p tsukimi-network --example download-node` | 两次新缓存均真正下载 Node **36,358,527 字节**，attempts=1、fromCache=false；最终 6,455ms；独立摘要匹配，再请求 attempts=0/cache=true；自建树清理 | [生产 HTTPS 下载](../evidence/phase-02/network-real-download.log) |
| `probe-node.exe http7890 / socks7890 / auto` | 官方 Node HTTPS 目标分别 HTTP 200，274/292/254ms；不是只探测 7890 开放 | [HTTP](../evidence/phase-02/network-live-http7890.log)、[SOCKS5](../evidence/phase-02/network-live-socks7890.log)、[auto](../evidence/phase-02/network-live-auto.log) |
| `node tests/phase02/fetch-assets.mjs <已审核缓存>` | 五真实资产全部复验开发签名/时间/sequence、大小与摘要，reused=true；没有重新签名 | [只读复验](../evidence/phase-02/trusted-assets-recheck.log) |
| `python -B -X utf8 tests/phase02/e2e.py --cache <审核缓存> --node D:\node\node.exe --sdk-script tests/phase02/sdk-live.mjs` | **exit 0**，默认生产 Server 五组件真实安装/重查、修复、导出、卸载事务故障 retry、解压中取消、全局/实例引用、重启及 **14 个真实 SDK 响应校验**；测试树清理 retries=0 | [最终原生 API/SDK](../evidence/phase-02/native-api-final.log) |
| 固定 Node/pnpm 的 `generate / contracts:check / lint / typecheck / test / build` | 六项 exit 0；补验后再次检查后五项均 exit 0，54 DTO/37 操作，**25/25 JS 测试**；无安装成功 Mock | [生成](../evidence/phase-02/sdk-runtime-plan-final-2026-12-08.log)、[最终 JS](../evidence/phase-02/sdk-final-recheck.log)、[SDK 说明](../evidence/phase-02/sdk.md) |
| 独立桌面 workspace `fmt/check / clippy --all-targets --all-features -D warnings / test / build` | 均 exit 0；test **0 项**，不代替 GUI 冒烟；默认构建共享 SDK | [fmt](../evidence/phase-02/desktop-fmt.log)、[Clippy](../evidence/phase-02/desktop-clippy.log)、[test](../evidence/phase-02/desktop-tests.log)、[build](../evidence/phase-02/desktop-build.log) |
| `cargo ... build -p tsukimi-server --no-default-features --features headless` 与 `python ... headless_deps.py --toolchain stable --bin ...` | exit 0，实际 PE/normal 依赖闭包 187 crates，forbidden=[]，无 Tauri/GTK/WebKit/Node runtime 依赖 | [build](../evidence/phase-02/headless-build.log)、[机器审计](../evidence/phase-02/headless-dependencies.json) |
| daemon/CLI `clippy --no-default-features --all-targets -D warnings` | exit 0，验证无 Web 组合 | [输出](../evidence/phase-02/local-only-clippy.log) |
| Phase 01 dev-probes build + `tests/phase01/e2e.py --sdk-script tests/phase01/sdk-live.mjs`，随后恢复默认 build | 开工及收尾两轮均 exit 0：真实鉴权/owner/CLI、设置/路径、任务/WS/重启、8 SDK 响应；最终恢复生产 feature | [开工](../evidence/phase-02/phase01-baseline-e2e.log)、[收尾](../evidence/phase-02/phase01-final-regression.log)、[默认恢复](../evidence/phase-02/default-build-restored.log) |
| 辅助脚本收尾 `pnpm lint`、Python AST 与 `tests/phase00/check_evidence.py` | lint exit 0；本轮 4 个 Python 文件语法通过；35 项需求及现存文档本地链接一致，既有 00 证据校验通过。此检查不重新运行上游探针 | [lint](../evidence/phase-02/sdk-helper-lint-final.log)、[语法](../evidence/phase-02/final-python-syntax.log)、[一致性](../evidence/phase-02/final-evidence-consistency-passed.log) |

### 收尾补验

| 实际运行 | 结果与边界 | 证据 |
| --- | --- | --- |
| 同一 Phase 02 E2E 加 `--puppeteer-modules tests/phase02/puppeteer-driver/node_modules` | **exit 0**，完整五组件/API/14 SDK 响应再次通过；实际已安装 Node 24.14.1 执行锁定 Puppeteer Core 26.0.0，启动已安装 CfT 158.0.8127.107。CDP 读回真实版本、Microsoft YaHei 及 4 个字形，命令行无禁用沙箱参数；浏览器关闭、私有树清理 retries=0 | [完整复验](../evidence/phase-02/native-api-puppeteer-recheck.log)、[机器报告](../evidence/phase-02/puppeteer-browser.json)、[实际 PNG](../evidence/phase-02/puppeteer-browser.png) |
| `TSUKIMI_RUNTIME_NODE=D:\node\node.exe`，`cargo ... test -p tsukimi-core --test runtime_native -- --ignored --nocapture` | **1 passed，5.13 秒**。私有 owner 下核心实际执行已选 Node 24.6.0；local 登记、同键重放、健康通过，admin 登记/health/retry 403 且不入队。卸载只删除登记；Node SHA-256、进程 PATH 不变，自建树已清理 | [原生外部程序](../evidence/phase-02/core-external-runtime-native.log)；这是核心授权与执行测试，不能单独替代 transport 认证测试 |

Puppeteer PNG 为 **640×220、7,417 字节**，SHA-256 `ed21fdf71bc2174753490ef77f53ff31f4dbf6fe0655d53cc517735aec9e51e4`，已查看实际中文显示。首次补验中 Puppeteer 本身通过，但最终重启超过原 Phase 01 harness 的 12 秒窗口，整轮因此 **exit 1**；[原失败](../evidence/phase-02/native-api-puppeteer-final.log)保留。源码确认启动时对所有 generation 完整复验文件摘要；Phase 02 使用独立的 60 秒有界等待并记录实测 **20.271 秒**，Phase 01 默认 12 秒不变。未跳过完整性检查、重启断言或清理。此耗时属于已知启动延迟，不能宣称无感恢复；大量版本时仍需性能与可观测性验证。

可复现准备与独立驱动说明见[Phase 02 测试入口](../../tests/phase02/README.md)。本机实测 Puppeteer 不等于已有正式框架适配器或项目生命周期脚本支持；CI 当前只执行原生 provider 与 API/SDK，不运行该可选驱动。手动 CI 在 checkout 后清除 runner 上指定旧截图，且只有准备成功才上传，防止测试未生成新图时误上传仓库旧证据；该工作流未远程运行。

旧失败浏览器实验留下的一处 scratch 已单独完成所有权核验后清理：精确绝对路径、当前用户私有 ACL、354 项所有者/创建时间、无 reparse、探针 HTML 与截图摘要、无存活浏览器引用均留有证据。只删除该自建树，`existsAfter=false`；[清理记录](../evidence/phase-02/browser-scratch-cleanup-corrected-2026-12-08.jsonl)与[清理前清单](../evidence/phase-02/browser-scratch-predelete-2026-12-08.json)保留。此前对相似但不存在路径的检查没有删除任何内容，也未作为清理成功依据。

## 故障、安全与恢复观察

- 网络 25 个测试使用真正回环 TCP/TLS/HTTP CONNECT/SOCKS5 fixtures，故障是测试注入。覆盖初始+2 次同一预算、镜像回退、目标 timeout/reset/429/5xx、Retry-After、验证强 ETag/合法 Range、服务器忽略 Range、TLS 自签证书与降级重定向拒绝、取消、cache/link/junction/替换竞争。fixtures 不代表真实第三方镜像可信，生产 TLS 没有关闭。详见[网络证据](../evidence/phase-02/network.md)。
- 真实 API 先篡改 Node inbox 包，错误必须是 `ARCHIVE_CHECKSUM_MISMATCH`、inventory 为空；恢复真实包后 retry 新 attempt=2。随后五组件全部健康。未确认 install、路径穿越 import、Web 任意 executable register、viewer 读写均拒绝。
- 真实未引用 Node repair 产生不同 generation，旧版保留；export 字节/摘要等于原包。临时 SQLite `runtime.removed` 事件 trigger 真正抛错，任务失败后记录 health=null；移除测试 trigger 后 retry 正确清理缺失 generation/登记。该故障只注入自建临时库。
- CfT repair 在**已观察 extract 阶段**取消，终态必须 cancelled，inventory 没有新 generation，旧浏览器再次真实健康。引用数=2（全局及实例各一行）时 repair/uninstall 都 409；登记项目目录始终为空。关闭 Server 后重新启动，inventory/引用/network 设置保留。
- core 的 4 个恢复测试是明确命名的 **SQLite checkpoint fixtures**，实际运行 worker/重开数据库并验证终态保留结果和释放锁，不把 fixture IDs 描述为真实安装的运行时；[原始结果](../evidence/phase-02/core-runtime-recovery-tests.log)。授权回归验证 Web registration/external health/retry 403、本地缺失 executable 失败并清除旧 health、禁止新绑定；[真实私有 owner 测试](../evidence/phase-02/runtime-authorization-private-owner.log)。
- resolver 7 个单元测试验证 packageManager 精确 pin、框架/pnpm Node engines 交集、npm range/prerelease、错误/过大输入与无文件/锁修改。两个已固定 Yunzai package.json 没有 pnpm pin；lockfileVersion 只是格式，不能据其自动猜测 pnpm。此模块不是项目依赖安装器。

## 发现与修复

1. Windows canonical `\\?\` 根拼接 `a/b` 导致 InvalidFilename/123。runtime/core 改为验证后的逐组件/平台分隔符拼接，Node 子进程使用经验证原生兼容路径；归档快照、pnpm entry 与 browser file URL 均分别复跑。
2. Win32 原子 rename 的 FileRenameInfo 名称需要正确 UTF-16 终止符；补真实替换回归。浏览器会创建内部临时文件，固定 health 工作树按生成资源清理，不把其缓存当用户数据。首次原生失败保留在 `runtime-native-*`、`runtime-browser-focused-*` 日志，最终完整五组件套件通过。
3. 新外部 register 原本可由 Web admin 触发任意绝对文件的固定版本命令，收紧为 IPC local，并在 retry/executor 复验。Node 依赖按显式绑定选择，hash 核对后才执行；health 失败清除陈旧健康，恢复不覆盖这一状态。
4. 安装取消/失败曾丢失前序已提交 ID；逐项 checkpoint 与 inventory 同事务，修复也保存新旧关联，终态/恢复保留已有结果。卸载后数据库失败不再留下看似健康的行，缺失 generation 重试幂等。
5. Git probe 原来用 GitHub 类别导致 `sourceProxies.git` 忽略，目标保留真实 GitHub HTTPS，但类别改为 Git。批量 plan 增加完整 required/available 空间预算，不只逐组件预检。
6. 真实 SDK 首次因 `Capability.reason` 条件 Schema 不符合 Ajv `strictRequired` 失败，修复 Schema 而不是关闭严格校验；[失败日志](../evidence/phase-02/native-api-third.log)保留，最终 14 响应校验通过。Python SQLite fault fixture 使用显式 closing 释放句柄，另加有界清理重试；之前自建遗留测试树按确切绝对路径核对后清理。
7. 全量 Clippy 首次发现单元素循环，改为直接 push；没有 lint allow 或删除测试。首次[Clippy](../evidence/phase-02/workspace-clippy.log)与最终通过记录分别保留。
8. 补充真实 Puppeteer 组合与 external Node 核心授权测试；对带完整 inventory 的重启采用有界专用窗口并记录实际耗时，保留旧失败。CI 截图只接收本次生成结果，准备失败不上传旧截图。
9. 证据检查发现零 stdout 的格式命令未由管道生成日志文件，按真实命令复跑并记录 exit code 后全部引用通过；保留之前的一致性检查失败。测试下载辅助脚本补祖先链接拒绝与文件句柄身份复核，[五份现存缓存只读复验](../evidence/phase-02/trusted-assets-handle-recheck.log)通过；它仍仅适用于私有测试目录，不替代生产原生句柄安全边界。

## 未完成项、风险与可复现门槛

| 状态 / 项目 | 真实原因与影响 | 复现与验收判据 |
| --- | --- | --- |
| partial：三种安装策略、实例选择 | portable/hybrid/system 设置持久化、显式托管安装与 system/custom 登记可用；优先系统自动决策、系统安装授权流程、完整每项版本解析/生命周期策略还未完成。不会拿策略枚举当作系统安装已经实现 | 在可丢弃原生 runner 按三模式准备缺库/已有系统/自定义路径场景；计划显示所有权/来源/占用/授权，拒绝未经确认系统安装；实例 provider 绑定切换后的实际进程使用需 03 验证 |
| blocked：自定义托管 runtimeRoot/迁移 | 当前只默认私有根，尚无独立根 ACL、同卷/跨卷补偿与迁移竞争证据；明确 `CUSTOM_RUNTIME_ROOT_BLOCKED` | 独立中文空格第二盘目录，复验 ACL/reparse/目录替换/故障迁移/引用保护；必须不损坏原数据才开放，不能自动改权限 |
| unsupported：生产代理凭证与机器人注入 | network 有独立秘密容器和真实认证协议测试，但 core 未实现安全填写/存储 API；机器人尚未启动，不会修改全局 Git/npm/系统代理 | 受保护 secret store 填充 credentialId，HTTP/SOCKS5 真认证、密码不出日志/事件/普通配置、来源隔离/撤销；经授权的 Git/pnpm/Puppeteer 子进程注入后再声明产品支持 |
| unsupported：项目依赖/原生 addon/生命周期脚本 | 仅实现只读版本解析与独立 pnpm health，没有下载/执行框架项目脚本或编译；缺完整动作/来源授权及真实缺工具矩阵 | 私有框架目录、固定 pin/lock、授权前后分别验证脚本拒绝/执行；必要脚本不静默跳过，不改 lock。缺 compiler/Python/系统库应提供实际诊断，不自动全局安装 |
| blocked：Node 上游 OpenPGP 与生产签名身份 | 官方 SHASUMS 多次核对；可获取 `.sig` 已下载，但发布密钥信任引导/验签未审完。catalog 是内存开发密钥签名，不是生产身份；CfT 采用明确审核摘要 | `tests/phase02/upstream.py` 正常 TLS 重新核对；独立受审发布密钥验证 SHASUMS 签名，可信 catalog 固定时间/sequence/轮换并负向拒绝篡改/过期/降级；不能把下载签名文件当验签成功 |
| blocked：再发行/NOTICE/SBOM | Redis 本体/MSYS2 DLL、MinGit 依赖、Chrome/Node/pnpm 组件许可未逐件闭环；所有样本 redistributionAllowed=false | 逐版本/文件匹配 SPDX、构建来源/源码义务、NOTICE/SBOM 与授权，审核前仅从上游按需取包，不内嵌/镜像/发布。当前没有创建远程 runtime 仓库 |
| unsupported：字体托管/Emoji/Fontconfig | 中文截图使用当前 Windows 系统字体；没有实现 Noto CJK/Emoji 或私有 Fontconfig，也无 Linux glyph/缺库/沙箱实跑 | 独立原生 Linux glibc/musl 或干净 Windows/macOS 环境，固定受信 Noto 包，CJK/Emoji 平台字体与截图验证；严格模式缺库明确失败，混合补库需授权，不覆盖 glibc、不默认 no-sandbox |
| blocked：Linux/macOS、ARM、Unix Git/Valkey | 无原生 Linux/macOS/ARM runner；Unix Git 自维护 HTTPS helper/CA/template/SSH、Valkey 原生及 libc ABI 没有证据。musl 交叉检查缺目标 C 编译器；Valkey 归档先前已校验，不等于运行 | 原生 `.github/workflows/phase-01.yml` 基础检查；按 `runtime/CONTRACT.md` 安全系统/custom smoke，Linux glibc/musl 与 macOS 双架构逐项实跑并记录 libc/库/可执行权限。CI 尚未触发，不用 Windows 或交叉编译代替原生通过 |
| partial：Redis 包/持久化矩阵 | 仅固定 MSYS2 无服务直接路径、中文空格目录/RDB 两轮；Cygwin/RedisService、跨盘/.NET 干净机、AOF/跨版本兼容未验。不会自动升级到未经验证 Redis | 保留完整真实 DLL/config，同一审定包在第二盘中文目录正常 shutdown/restart，分别验证 RDB/AOF、匿名拒绝/owner PID/.NET 实际载入；兼容测试前拒绝数据库自动升级 |
| unsupported：暂停与批量无引用清理 UI | 可取消/重试/续传、逐项确认卸载；没有暂停协议或批量清理产品入口 | 以真实 Range/缓存状态验证安全暂停及新 attempt；清理展示无引用 exact generations 和许可/影响，确认前不删除任何资源 |
| blocked：第二 Windows 身份与长期边界 | 第二已授权测试账号尚缺；当前 ACL/错误令牌和同身份竞争测试不等于跨身份实跑。目录隔离不是恶意当前用户代码沙箱 | 身份 A 私有 owner，获授权身份 B 连接其根/pipe必须拒绝；不得新建系统账号或放宽 ACL。07 前补凭证轮换/细粒度权限/保留期和原生长期冒烟 |

上游查询实际成功/失败分别保留在[第一次元数据](../evidence/phase-02/upstream-metadata.json)、[再次元数据](../evidence/phase-02/upstream-metadata-recheck.json)。两次合计确认 Node/Git/Redis 摘要、pnpm SRI 与 CfT 官方版本/URL；其中 TLS EOF/API 403/元数据上限失败不被删除或当作已验证。Windows 默认始终为 Yunzai-Bot.com 推荐的 `redis-windows/redis-windows`，Linux/macOS 优先 Valkey，不强制 WSL，不开发 Docker。

## Phase 03 前置条件与停止点

- 用户明确授权 03，先复跑本报告的默认生产 Runtime/API/SDK 及 01 鉴权基线；本轮停在 02，不启动或修改实际 Yunzai 项目。
- 固定两个真实框架 commit、Node/精确 pnpm pin/lock，检查源码的启动/重启/退出模式；缺 pin 时明确获取版本决策，不从锁格式猜测。系统/custom 执行授权、脚本授权和 Node/Puppeteer 兼容证据必须按对象保留。
- 将真实 provider 绑定接入实例运行期租约/引用和持有句柄的进程树，不得删除运行中环境或误停外部 PID；基础管理仍不得依赖 Bridge。
- 使用专用中文空格实例根、私有 Redis data/PM2、固定浏览器与独立端口，验证无损导入、dirty 保护、两实例和 GUI 关闭重连、实际重启指令与手动停止。不要在生产用户项目做破坏性测试。
- 发行、跨平台、签名/许可仍单独阻塞；本次 Windows 实验不授予发布或系统环境修改权限。
