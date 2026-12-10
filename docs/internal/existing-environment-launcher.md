# 已有环境与项目的启动器流程修复

2026-12-10，Phase 10 集成负责人协调前后端：用户已装 Git/Node 与项目依赖时，检测结果必须能直接选择使用，不能被托管安装流程阻塞。

计划：导入页提供已登记环境、检测候选和手动绝对路径；显式验证并登记已有 Git/Node；导入成功后用现有配置/绑定接口保存用户确认的 JavaScript 启动入口及 Node，跳转实例页手动启动。环境页新增“使用已有环境”入口，引导说明检测不等于已选用。后端只读导入接受已验证外部 Git，显式入口启动接受外部 Node/浏览器；保留默认托管启动的版本、来源和私有数据库门禁。

依赖与风险：保持现有 HTTP DTO/契约不变；登记/启动仍需本机授权。外部文件需防重解析点、持有路径句柄、使用前重验健康；启动仍有租约与进程归属。已有项目不复制、不重装依赖、不改写原项目配置，不接管用户自行启动的进程。导入后的配置/绑定失败应保留实例 ID 并允许重试，不能再次导入产生重复。自定义入口明确继承常用环境路径，现有 Redis 由项目配置连接，不强制安装数据库或浏览器。

验证计划：真实本机 Git/Node 在隔离临时项目走登记、检查、导入、绑定、配置、启动、日志、停止；验证远端拒绝、未验证/错误 provider 拒绝、原文件不变及运行中租约。前端覆盖候选登记、自动选择、失败与导入配置重试。运行适用 Rust/frontend/契约检查，构建更新便携部署，保留旧程序与用户 data，记录实测和限制。

## 实现与部署结果

- 实现 ExistingRuntimePicker、导入后绑定/启动配置及失败重试，环境页增加独立“使用已有环境”，向导解释候选需明确选用。保留前次引导滚动及实际绝对路径展示。
- SelectedRuntime 允许外部 Git/Node/可选浏览器，使用前重验健康与版本并持有文件句柄；默认托管启动要求不变。显式环境继承保留 PATH 与常用用户目录，所选 Node 优先。
- 本机 Git for Windows 的 git.exe 是硬链接。修复只读外部程序误拒绝：Windows 文件共享锁阻止任意别名写/删除，父目录与重解析点校验仍保留；私有存储和项目文件继续拒绝硬链接。见 [决定](../decisions/existing-environment-launcher.md)。
- 完整 Windows x64 程序已部署至 `local-deployment/versions/existing-environment-2026-12-10/`。四个 EXE、SBOM、许可与 ZIP 全部核对 SHA-256。外层和部署目录原有“启动月见.cmd”均已指向新程序，并明确传入原 `local-deployment/data`，没有修改或迁移用户数据。
- 旧 Server 两次原位替换均被 Windows 错误 5 拒绝；已采用版本目录，恢复曾成功替换的旧根 Desktop/Daemon，使旧根程序集合保持原版。备份含旧程序、元数据、说明和脚本，位于 `deployment-logs/before-existing-environment-fix/`。旧顶层 EXE 保留，不是本次启动脚本入口。没有杀进程、删除锁或修改系统 PATH。
- 本机使用说明在 `local-deployment/使用说明.txt`。旧后台若仍活着，用户须先从托盘正常停止实例与后台，再使用原启动脚本；无法在此会话核实其存活状态，不宣称已启动新 GUI。

## 已通过的验证

- Windows 原生生产 Engine/API + 本机 `D:\Git\cmd\git.exe` 与 `D:\node\node.exe`：在独立临时项目建真实 Git commit，验证外部登记、Git 检查结果、导入、实例绑定、显式入口、PATH 子进程查找、日志、租约与停止；目录全部文件字节保持不变，managed runtime 数量为零。错误 provider、远端请求、默认托管路径误用、实际版本改变和未验证健康均被拒绝。`cargo +stable test -p tsukimi-core --test existing_environment_native --offline -- --ignored --nocapture` 通过；这是启动器测试项目，不是上游完整机器人登录验收。
- Frontend vue-tsc、ESLint 通过。Vitest 40 项通过（39 项主轮 + 1 项 production-bundle 单独复验）：新增候选登记选用、失败不选用、切换主机丢弃旧结果、导入绑定、配置失败重试不重复导入五项。主轮产物测试因同时清理旧 dist 触发一次构建目录竞争失败，完成构建后该项独立通过；不是产品功能失败。
- Core lib 34 通过 / 2 既有忽略；instance_contract 11 与 runtime_contract 2 通过；supervisor lib 2 通过。相关四个 crate 的 `cargo clippy --all-targets --offline -- -D warnings` 通过，增强后的原生测试单独 Clippy 通过；`cargo fmt --all -- --check` 通过。
- TypeScript 工作区构建、Bridge 产物核验、冻结契约检查通过，仍是 39 contracts / 279 DTOs / 139 operations，无契约变化。
- 干净前端构建及路径重映射 Windows release（Desktop/Daemon/Server/CLI）通过；依赖清单、便携 ZIP、SBOM 已重新生成，13 项发行载荷扫描无本机敏感标记。测试 ZIP 未签名，不宣称正式发行或跨平台通过。

## 未通过及运行环境限制

- 初次 native 测试的系统 TEMP 位于 AppContainer 重解析目录，安全根校验拒绝。后续仅将测试子进程 TEMP/TMP 指向仓库 `target/existing-environment-fix/temp`，未改全局环境，完整启动器测试通过。
- 扩展 core 集成回归中 Bridge transport：1 通过 / 11 失败，均为创建回环套接字时 Windows 10013。Framework lib：8 通过 / 1 失败 / 7 忽略，失败是原有 Guoba 测试创建临时硬链接时 Windows 5。Runtime lib：18 通过 / 2 失败 / 3 忽略，分别是既有回环套接字 10013，以及新增只读硬链接锁测试在创建临时硬链接时 Windows 5。不能将这些记为全部通过；真实已存在的系统 Git 硬链接执行已由 launcher 测试覆盖，新建别名的拒写/拒删断言尚需普通会话复验。
- 新 release WebView 自动测试依旧 setup AccessDenied (5)，测试 owner 的正常退出 IPC 请求 EPERM；没有取得 GUI 滚轮/页面全流程 PASS，也不能宣称试验 owner 已正常退出。保留独立试验根和 cleanup-failure，不使用旧 PID 强杀。部署目录 owner 的只读 CLI 探活同样 AccessDenied。
- 后续在正常 Windows 会话运行 `node tests/phase10/onboarding-desktop.mjs target/existing-environment-fix/images/tsukimi-desktop.exe target/existing-environment-fix/images/tsukimi-daemon.exe target/existing-environment-fix`，并复验上述硬链接与回环套接字测试；预期正常完成 WebView、IPC 清理和所有断言。

证据目录：`target/existing-environment-fix/`，包括 native-launcher.log、core-contract-tests.log、rust-tests.log、runtime-framework-tests.log、runtime-supervisor-tests.log、supervisor-tests.log、clippy.log、frontend-index.json、release-build.log、native-webview.log、inventory/、release-scan.json、SBOM.windows-x64.cdx.json 与 deployment-verification.json。
