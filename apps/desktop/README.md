# Tsukimi 桌面开发壳

Phase 07 的 Windows 单实例、原生停止确认、便携 ZIP 与 NSIS 阻塞见 [Windows 桌面和打包](WINDOWS.md)；受信远程连接和 SDK 的能力见[桌面多主机验收](../../docs/evidence/phase-07/desktop-remote.md)。下文 Phase 03 证据是历史基线，不代表当前远程能力或安装器验收。

这个独立 Cargo workspace 使用 Tauri 2，通过 `custom-protocol` 加载内嵌正式 Vue。本机使用 `api_request` 和 `DesktopTransport`；`remote_host_request` 单独提供已审阅 HTTPS 主机的读取和认证，不接受任意 URL 或方法。Rust 端持有数据根路径、本地秘密和逐远端会话；`desktop_request` 仅处理有类型的本地目录动作与关闭偏好，不提供任意 shell、进程、文件系统或凭证读取权限。capability 只授予本地 `main` 窗口。

关闭主窗口默认隐藏到托盘，daemon 与实例继续运行。托盘/窗口菜单共享以下行为：显示月见、隐藏到托盘、“退出界面，保持后台”、以及“停止实例与后台并退出”。Windows 停止前先绑定同一 owner generation，再要求原生确认；当前 smoke 也核对默认“否”并操作该测试进程的确认对话框。确认后通过当前用户鉴权 IPC 发送停止请求及幂等键。收到 `200 {stopping:true}` 后继续观察 `/owner/state`；发现文件移除后，仍须经 SecureRoot 读取 `owner.shutdown.result.json`，核对原 owner 身份与成功结果才结束 GUI。120 秒仍未确认、失败/缺失/旧收据、授权/协议失败或 owner 状态改变时保持 GUI，标题显示停止未确认；不自动重新发停止请求，不强杀未知 PID，也不停止外部数据库。

## 构建

先预备已批准的 Rust stable 1.100.0、Node/pnpm 和目标平台的 Tauri 前置依赖。脚本不会安装 Windows SDK、WebView2、WebKitGTK、系统库或签名证书。

```powershell
pnpm build
cargo +stable build --locked -p tsukimi-daemon -p tsukimi-cli
cargo +stable build --locked --manifest-path apps/desktop/Cargo.toml
```

`build.rs` 要求正式 `apps/frontend/dist`，不复制旧验证页或覆盖 `brand/` 图标。根 Cargo workspace 排除此目录；Headless 在同一正式 Vue 产物就绪后可独立离线构建。此目录自己的 `Cargo.lock` 固定桌面依赖。Windows/macOS/Linux CI 应分别预备对应原生工具链，再执行相同顺序；构建通过不代替 WebView 的原生 UI/退出/重连测试。

Windows 开发运行时，将根 `target/debug/tsukimi-daemon.exe` 复制到 `apps/desktop/target/debug/`，再运行该目录下的 `tsukimi-desktop.exe --data-dir <新建绝对路径>`。macOS/Linux 对应无 `.exe` 后缀。这是开发产物组合，不是安装或发布。

壳先尝试附着已有认证 endpoint，仅没有可用 endpoint 时从自己的同目录启动 `tsukimi-daemon`。启动参数不携带秘密；新进程使用 null 标准句柄，隐藏或仅退出 GUI 不请求退出 daemon。同一数据根的竞争由锁仲裁。壳不会搜索 PATH 中的 daemon，不建立第二套业务状态。健康检查 CLI 本身只查询，不自动启动 daemon：

```powershell
target/debug/tsukimi.exe health --data-dir <同一绝对路径>
```

便携 marker 为同目录的普通文件 `tsukimi.portable`，默认选择同目录 `data/`。传入 `--data-dir` 覆盖 marker。安装版使用平台用户目录。Unix 为防止重解析逃逸而拒绝符号链接路径，需传入已解析的真实路径；IPC 路径超过平台安全上限时明确返回错误。

## 验证边界

Windows 本地层覆盖当前 SID DACL、跨进程锁、异常 owner 后重建、随机凭证轮换、协议/凭证/帧大小拒绝与便携路径。Linux musl 只作交叉类型检查，Unix 0700/0600、peer UID（Linux 另核对 PID）与真实 UI 运行仍须原生 runner。macOS 的 Tokio peer credential 路径仅核对 UID，不宣称 PID 校验。第二个普通账号拒绝测试仍需事先准备的测试身份。

Windows 原生 WebView 冒烟使用可选 `dev-probes` feature；默认构建不接受 `--test-hidden`。验证脚本把三个实际二进制复制到专用临时中文目录，使用私有 WebView 数据目录和隐藏窗口。窗口标题仅在真实共享 SDK 健康请求完成后改变，脚本据此验证 JS → Tauri → Named Pipe → Daemon，而不是用 CLI 替代 WebView 验收。随后发送真实 WM_CLOSE，确认隐藏而非结束；调用与托盘共享 handler 的原生菜单，仅退出 GUI 后 daemon 仍存活；第二 GUI 附着同一 discovery；最后调用原生“停止实例与后台并退出”，确认 owner/discovery/GUI 正常结束。失败清理才使用已核对映像路径且保留句柄的自有测试 daemon，不按进程名杀 WebView。

```powershell
cargo +stable build --manifest-path apps/desktop/Cargo.toml --locked --offline --features dev-probes
python -B -X utf8 apps/desktop/tests/smoke.py apps/desktop/target/debug/tsukimi-desktop.exe target/debug/tsukimi-daemon.exe target/debug/tsukimi.exe
cargo +stable build --manifest-path apps/desktop/Cargo.toml --locked --offline
```

Phase 03 必须使用含 `/owner/shutdown` 的当前 daemon；不要拿 Phase 01 历史二进制运行新脚本。新托盘依赖 `tray-icon 0.27.0` 已锁定，Linux 的 libappindicator 依赖来自 Tauri 的正式 feature；没有安装系统前置库或宣称 Unix 原生通过。构建/烟测结果记录在 `tests/phase03-*.log`，0 项 Rust 单元测试不能替代真实 WebView 结果。

2026-12-08 原生三种退出行为已实际通过并恢复默认桌面构建，见 [Phase 03 结果](tests/phase03-results.md)。该 smoke 不注册机器人，因此不能据此证明实际框架进程保活。`tests/http-sdk-smoke.py` 是另一个隔离真实 server 的 HTTP/WS 权限验收入口；完整状态和复现命令见仓库 [SDK 证据](../../docs/evidence/phase-03/sdk.md)，其失败不由 GUI 成功覆盖。

运行中实例的 WebView 日志恢复由 `tests/instance-smoke.py` 验收。它只接受根 E2E 自有 `月见 phase03 ` 临时树内的两个 fixture，要求实例为已审阅 `phase03-process-fixture.cjs` entrypoint 且保持同一 session/process 身份。脚本附着既有 owner，不调用 start/stop/shutdown；首窗轮询真实 process/logs，WM_CLOSE 后检查隐藏状态继续产生新日志，退出 GUI 后确认实例与 owner 继续、日志序号前进，再由第二窗读取同一 session 的更晚日志。每窗只结束自己创建的 GUI，不清理父测试树。

```powershell
python -B -X utf8 apps/desktop/tests/instance-smoke.py --desktop <dev-probes-exe> --data-dir <data-root> --test-root <phase03-temp-root> --owner-executable <running-server-exe> --instance-id <trss-id> --instance-id <miao-id>
```

仅 dev-probes 接受 `--test-hidden --test-instance-id <id> --data-dir <root>`；此模式只附着已有 owner，缺失则失败。`tests/instance-probe.js` 针对真实 `process`/`logs` IPC 响应更新 title marker，仅含 session/generation/日志序号，不显示或记录日志内容。默认产物拒绝两个测试开关，不包含探针脚本。

以下为 Phase 01 历史，不能替代 Phase 03 新行为验收。即使窗口隐藏，这仍属于 GUI 执行，须遵守运行环境的审批策略。2026-12-07 初始两次申请因自动审批超时未启动，历史记录保留在 `tests/windows-smoke-blocked.log`。之后获准实跑：首轮两个生命周期循环均成功，但 WebView Crashpad 延迟退出使临时目录清理返回 WinError 145；失败输出保留在 `docs/evidence/phase-01/desktop-native-smoke.log`。

修复只在测试脚本中增加清理前的绝对路径、父目录和目录身份校验，以及最长 15 秒的有限重试；没有全局终止 WebView 进程。修复后的原生冒烟 exit 0：两轮真实 WebView SDK health、正常 GUI 退出、daemon 存活、同一 discovery 和 CLI 200 全部成功，临时目录在两次清理尝试后完整移除。最终原始输出为 `docs/evidence/phase-01/desktop-native-smoke-final.log`。验证后已恢复不含 `dev-probes` 的默认 desktop 构建，原始输出为 `docs/evidence/phase-01/desktop-native-default-restored-build.log`。`tests/windows-clippy.log`、`tests/windows-build.log` 为前序实际构建检查输出。
