# Phase 10-R1：Miao 在线冷装与核心链路

## 开工记录（2026-12-09，Windows x64 开发机）

范围仅 R1。工作区为无 HEAD 的 `master`，现有未跟踪文件、历史证据及制品保留。先在新的 D 盘中文空格目录用上一版正式 owner 复现，再核对固定上下游与传输诊断；只改有证据的安装和失败恢复路径。随后通过正式业务入口重新冷装、运行 Miao，并针对公共路径回归 TRSS，最后按实际收据更新验收结论。

前置：已有用户级 Windows 工具链、受审运行环境归档、正式 WebView2、仅回环监听器、可验证 TLS 的上游 HTTPS。风险：Git 退出码 128 不能定位原因，代理/传输/锁/目录竞争均需区分；缓存运行时不等于缓存项目；失败目标不能在重试中覆盖。`succeeded` 安装任务、默认入口、账号提示、插件加载及 GUI 接管分别取证。不复用已有框架目录、生产账号、签名或部署，不改变系统设置。干净 Windows 最终验收独立于本机试验。

## 为什么第二次 fetch 失败

上一版 `resume-miao-cold-current.log` 只保留了第二次 Git 128、stdout 0、stderr 269 字节，未保留第一次的原文。现场专用残留 `月见 phase10-defaults 19g8zdys/.../plugins/miao-plugin/.git` 下：`FETCH_HEAD` 空、`objects/pack/tmp_pack_DfZHxv` 28,360,703 字节、`shallow.lock` 41 字节且内容正是插件 pin。这是 **fetch 期间**，不是 `checkout --detach`、pnpm、Redis 或启动阶段。用相同 MinGit、同长度的 D 盘中文空格目标和同一固定 HTTPS 源验证：在新库重现该锁后，实际诊断 `Unable to create '…/.git/shallow.lock': File exists`，128、269 字节。旧实现把所有尝试放在同一 Git 目录，既不能从被中断的浅获取中可靠恢复，又把锁冲突归成 `TOOL_FAILED`，提前结束总预算。显式点击重试也会碰到它自己留下的目标。

另在回环 CONNECT 中只截断真实 GitHub TLS 流、不解密：真实 Git 返回 `curl 56 schannel: server closed abruptly (missing close_notify)`、`unexpected disconnect`、`early EOF`、128；旧代码先匹配 `schannel:`，会把传输中断误判成不能重试的证书问题。**本次截流由 Git 自行清锁**，第二个实验的锁按历史现场重建；没有声称这条截流必然留下锁，更没有从历史日志推断首个断点是哪台代理/设备造成。历史 `resume-source-checkout-fixed.log` 另有 `GIT_TRANSFER_FAILED`。本轮原版、相同固定提交、相同环境的首次联网冷装实际 **成功**（`r1-baseline-native.log`）：不是永久断网、pin 不存在、浅克隆无法取得对象、中文路径不兼容或 NTFS 权限普遍不可用。

## 来源、版本与调用链

2026-12-09 读取 [社区安装文档的固定版本](https://github.com/YunzaiDocs/Yunzai-Docs/blob/394cda235088ab23d19ba2af006898010e36645d/src/get-started/install.md)，并以 MinGit `ls-remote --symref … HEAD` 实查。框架是 `https://github.com/yoimiya-kokomi/Miao-Yunzai.git`，`master@de0971381cc168038e740559be28cf354acf6985`（根包 3.1.3、GPL-3.0）；`plugins/miao-plugin` 是文档明确必装的**独立 Git 仓库** `https://github.com/yoimiya-kokomi/miao-plugin.git`，`master@7eb13927ec6cc9b3d55516a61adfcd5de353656f`（包 2.3.3、MIT），非子模块、非安装脚本自动提供。上游文档给出的镜像分别是 Gitee 同作者框架与 `https://gitcode.com/TimeRainStarSky/miao-plugin.git`，两者返回对应 pin。猜测的 Gitee 同名**插件**源不能匿名读取，不在候选列表。回环 HTTP 代理 7890 上 GitHub 双 HEAD 和真实 TLS 均成功，DNS 实际返回两条地址；metadata 可达不等同于大 pack 完整。

正式 `InstanceCreateView.vue` 检测环境、选择固定受管工具，`planInstance` → `installInstance`（生成 SDK）→ `DesktopTransport`/Tauri `api_request` → 当前用户 ACL Named Pipe → 本机 `POST /api/v1/instances/{plan,install}`/202 → `instance.plan/install`、`runtime-store` 资源锁 → `Engine::install_project` → `InstallTarget::checkout` → 受管 MinGit。在新库 `init --quiet --template=`，`fetch --quiet --no-tags --depth=1 --no-recurse-submodules <审阅源> <完整提交>`；`http.sslVerify=true`、`http.followRedirects=false`、`fetch.fsckObjects=true`；核对 `FETCH_HEAD^{commit}` 后才允许 `checkout --quiet --detach <pin>` 并核对 `HEAD`。不执行 `clone --recursive`、不跟随活动分支、不扩大凭证或脚本权限。TRSS 官方 `https://github.com/TimeRainStarSky/Yunzai.git`，`main@d94cb7f884b13206649b48701b1a9a5d47a2e2f4`。

两个上游根未声明 `engines`、`packageManager` 或 pnpm 锁。计划验证 Node **24.14.1**、MinGit **2.56.1.windows.2**、pnpm **10.32.1**；采用审核冻结锁，Miao SHA-256 `b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76`，用官方 npm 和私有 store 实装，禁脚本/`pnpmfile`/自动换版。五份受管工具（另含 redis-windows 8.12.1 和 Chrome for Testing 158.0.8127.107）由生产 API 对审核归档验证后导入。此轮 GUI 冷装的 SQLite **二进制运行时补件**也命中已校验的官方 `TryGhost/node-sqlite3@v6.0.1` 归档（1,049,180 B，SHA-256 `e0bbbb6e43b45378e6d6e2c5cc096e61e4c8932dbc2d2c9c08b8e3aaa80c9adf`），实查 SQLite 3.52.0。框架、插件、`node_modules`、私有 pnpm store 和项目目录无预填；Bridge 使用管理器自身固定构建件。

## 修复与运行收据

- `crates/framework/src/{git,install,project,project_windows,project_unix}.rs` 的调用链使用独立 attempt Git 目录、无覆盖发布和文件身份检查，不删除用户的锁；保留官方 `origin`。`crates/core/src/{instances,runtimes}.rs` 和 `crates/network/src/proxy.rs` 使计划读取 manager 的 Git 来源/代理（不继承全局 Git 配置），仅审核镜像，可恢复错误与换源共用三次，TLS/完整性/权限错误不盲重试。pnpm 和机器人的运行时代理不是这项修复。
- 实例在检出、冻结依赖、补件、检查全部结束后才通过事务登记。普通失败/取消只对本次创建、身份仍匹配且未登记的目录做同卷独占改名 `.ts-failed-*`，不覆盖、不清理现场；目标已存在或不能安全移动时拒绝。owner 崩溃或事务结果不确定时不能由重试自动删除旧目录。桌面未改视觉、能力标志和冻结 API。
- `r1-gui-2.log`：正式 WebView2 控件提交，计划任务 `9630efd81d4fee524d7265de30820cb0` / 计划 `505b0fc4a1bd3a8dbb363d749bcbf350`。任务 `584d8df132238ec77006c7be8dfcf100`：真实 Git 低速超时→镜像临时错误→官方临时错误，恰好三次、`failed`、无实例。正式任务页点击重试 → `934d075eab16f33a3efab99bed0f41d4`，`attempt=2`、`retryOf` 指向初次任务，从空目标成功取得双 pin、冻结依赖、补件、Bridge、实例 `4d1e6fdf524cf9eac0c1a37279288751`。旧失败目录仍在；`complete:false`，没有把安装收据当作启动。
- 同一轮：Miao 原始 `app.js` 到真实 QQ 输入提示、Bridge `connecting`；正常停止后仅启用上游显式无账号设置，不提供账号、不伪造登录。新进程内 Bridge、14 个插件、35 个锅巴字段、`rankNumber` 读改后恢复，实际受管浏览器 PNG 6,440 B（`54bbb2791f5afca5c3cf0ca0ce9173a0d90b64f4691949142d9c616dfe52dd8a`）。TRSS 原始 `app.js start`、24 插件、PNG 6,999 B（`e5b8164efd356391cc599fa292b3f8d35d5f8ec4cda8968cc5d78b89c43ed920`），`#重启` 退出 0 换会话、退出 17 后一次恢复再熔断，手动恢复正常。双实例私有 Redis 的进程、不同端口、认证健康，终端无 Redis 凭证。两次真实 GUI 退出/重开，owner generation、两个 Node/Redis 身份不变；两实例正常停止、实际 RDB 和专用树清理。
- `r1-install-faults.log`：故障仅注入新专用目录。取消活动 Git、检出时同名文件、pnpm 冻结安装时 `node_modules` 不是目录、计划后目标被占用；分别为 `cancelled/failed/failed/failed`，均无登记，外来字节未被覆盖，临时 Git 目录未泄漏。`r1-missing-mirror-independent.log`：独立公开文档仓库没有目标 commit，实际 Git 返回 `GIT_REF_NOT_FOUND`，回官方源成功，`origin` 和 `FETCH_HEAD` 验证不变。首次用 TRSS 仓库作为缺 pin 的对照失败，因为它实际能返回目标对象；保留旧日志，不计通过。

## 复验制品与命令

命令在仓库根执行。`<缓存>` 为已经审核的运行时归档目录；`<SQLite 归档>` 为 `target/phase10-evidence/continued-sqlite3-v6.0.1-napi-v6-win32-x64.tar.gz`。使用 `target/phase10-evidence` 作为 `<测试父目录>`，每次创建独立的 D 盘中文空格路径。此前保存的 R1 `target/release/tsukimi-server.exe` SHA-256 为 `37275ceb9583d388e3c7a5e9304563756e2d7b0921a38023129b1c5f51aa717d`；正式 WebView2 壳的摘要为 `1911f1a9ed4d85aa1894fd4d009761d1be6b3a0e4a6e8717c3b9ccbf1d5bd418`。R1 单独复验使用该 PE，当前工作树中另有未提交的 R2 改动。

| 执行命令或入口 | 实际结果 | 私有证据（`target/phase10-evidence`） |
| --- | --- | --- |
| `git ls-remote --symref <审核仓库> HEAD`（MinGit，经用户代理）和固定资源下载核对 | GitHub Miao 与插件、Gitee 框架镜像、GitCode 插件镜像返回相应 pin；同名 Gitee 插件不可匿名访问 | 见来源与版本 |
| `python -B -u -X utf8 tests/phase10/framework_defaults.py --server <旧 Server> --cache <缓存> --sqlite-archive <SQLite 归档> --temp-parent <测试父目录> --frameworks miao --install-timeout 2850` | 默认沙箱首跑无法打开同用户管道。当前普通用户上下文复跑退出 0，历史故障有网络不稳定前提 | `r1-baseline.log`、`r1-baseline-native.log` |
| `python -B -u -X utf8 tests/phase10/git_interruption.py --git <受管 MinGit> --temp-parent <测试父目录>` | 截断 HTTPS pack 导致 early EOF；另在专用目录重放锁残留得到 Git 128 和 269 诊断字节 | `r1-transfer-probe.log` |
| `cargo +stable build --locked --offline --release -p tsukimi-server` | 原生优化版构建成功 | `r1-owner-build.log` |
| `cargo +stable fmt --all -- --check`、`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings`、`cargo +stable test --locked --offline --workspace --all-features` | R1 工作树格式和 Clippy 通过，146 通过、21 忽略；不重复计入子进程探针 | `r1-clippy.log`、`r1-rust.log` |
| `cargo +stable test --locked --offline -p tsukimi-framework --lib mirror_without_pin_falls_back_without_changing_origin -- --ignored --nocapture`（`TSUKIMI_FRAMEWORK_GIT` 指向 MinGit） | 1 通过，真实缺 pin、官方回退及 `origin` 复验 | `r1-missing-mirror-independent.log` |
| `pnpm lint`、`pnpm typecheck`、`pnpm test`（`TSUKIMI_PHASE08_SERVER` 指向 R1 Server） | R1 构建与冻结检查（作为 test 前置步骤）通过；87 Node 与 24 Vitest 通过、无失败或跳过 | `r1-pnpm-test.log` |
| `python -B -u -X utf8 tests/phase10/framework_defaults.py --server target/release/tsukimi-server.exe --desktop apps/desktop/target/x86_64-pc-windows-msvc/release/tsukimi-desktop.exe --r1-desktop --cache <缓存> --sqlite-archive <SQLite 归档> --temp-parent <测试父目录> --frameworks miao trss --exercise-recovery --install-timeout 700` | 第二次运行退出 0。正式 GUI 故障重试、真实双框架默认入口、锅巴、真截图和 TRSS 恢复、后台接管通过。首轮的管道读取竞态由测试客户端仅在发送前重试解决 | `r1-gui-1.log`、`r1-gui-2.log` |
| `python -B -u -X utf8 tests/phase10/r1_install_faults.py --server target/release/tsukimi-server.exe --cache <缓存> --temp-parent <测试父目录>` | 真实 checkout/pnpm 失败、取消和占用目录四项通过 | `r1-install-faults.log` |
| `python -B -u -X utf8 tests/phase10/framework_defaults.py --server target/release/tsukimi-server.exe --r1-runtime-faults --cache <缓存> --sqlite-archive <SQLite 归档> --temp-parent <测试父目录> --frameworks miao --install-timeout 700` | 首轮真实 Redis 端口冲突通过；用独占文件句柄诱发 Chromium 失败的测试握手超时，首轮未达浏览器负例断言 | `r1-start-faults.log` |
| 同一 `--r1-runtime-faults` 命令，改用本次独立浏览器目录内的同卷改名注入 | 退出 0。Miao 新目录在线安装。占用 Redis 端口时 `DATABASE_PORT_UNAVAILABLE`，外部监听仍能接受连接，未启动 Node/Redis；切回自动端口正常启动。暂时移开实际受管 Chromium 后，真实 `browserInit()` 返回 `false`、记录失败并解除锁；恢复原字节后同一渲染器输出 6,440 B PNG，Node、Redis 与会话身份不变。生产 IPC 正常重启后新 Node 与新 Bridge 会话接管，已恢复锅巴值保持；正常停止保存 RDB，测试树清理 | `r1-start-faults-resumed.log` |
| `node --check tests/phase10/miao_renderer_probe.js`、`node node_modules/eslint/bin/eslint.js tests/phase10/miao_renderer_probe.js --max-warnings=0`、Python `ast.parse` 检查改动的两个测试驱动 | 全部退出 0 | 本轮语法和目标 ESLint |

安装重试取舍见 [ADR 0019](../decisions/0019-phase10-r1-pinned-framework-retry.md)。

## 验收结论（2026-12-09）

**R1 在 Windows x64 开发机的专项验收通过。** 正式 WebView2 发起真实在线冷装，在临时 Git 传输失败及恰好三次自动尝试后进行界面重试成功。缺 pin、检出、pnpm、取消、目录占用、Redis 端口和 Chromium 启动故障分别有独立结果。当前系统已经有 WebView2，测试从缓存验证并导入运行时包；框架、配套源码及 npm 依赖实际联网取得。R1 断点后的修改限于验证脚本与文档，复验使用已保存的 R1 制品。

真实账号/扫码、Miao 主人指令触发、Win ARM64、干净 Windows 安装/卸载和签名发行仍无本轮验收。当前源码的 R2 改动有独立验收；未以 R1 制品替代该工作树的构建或测试。
