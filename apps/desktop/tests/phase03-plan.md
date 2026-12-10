# Phase 03 桌面退出行为计划

2026-12-08。范围限 Tauri 壳：关闭窗口默认隐藏到托盘；明确退出 GUI 保持 daemon；明确停止实例和 daemon 后退出。Daemon 仍是唯一业务/进程 owner，桌面只经 Rust 当前用户鉴权 IPC 调用 `/api/v1/owner/shutdown`，不直接杀机器人或扫描进程名。停止需要 `{confirmed:true}` 与幂等键；等 owner/state/发现文件确认退出，未知错误/超时保持 GUI 与可见诊断，不把断线当停止成功。

依赖为已有 Tauri 2.13.0、Windows WebView2、当前普通用户及父任务提供的真实 owner shutdown API。启用 Tauri `tray-icon`，固定实际解析到的锁文件；不安装全局软件、修改系统 PATH、注册服务或发布。

验证在自有临时中文目录与隐藏 WebView 中执行，使用同一原生菜单 action：实际 SDK health→WM_CLOSE 隐藏且 GUI/daemon 都继续→退出 GUI→第二 GUI 附着同一 owner→菜单停止 owner→发现文件移除且 GUI 正常退出。仅使用 `dev-probes` 测试开关，随后恢复默认 desktop 构建。原生窗口菜单与托盘共享一个 handler，不新增调试 shell/RPC 命令。

Windows 构建/Clippy/fmt/测试与上述 WebView 行为分别记录。跨平台托盘、实际账号、正式框架冷启动与 GUI 下真实机器人保活不由该烟测推断。测试异常时只允许停止已核对映像路径的临时 owner，临时树删除前检查绝对路径及原始身份。

## 补充：运行中实例的日志恢复

为根 Phase 03 E2E 的两个真实 owned process fixture 增加 WebView 验收。仅 dev-probes 接受 `--test-hidden --test-instance-id <32位本地ID> --data-dir <绝对测试root>`；该模式只附着既有认证 owner，不启动新 daemon，不增加 renderer 命令。WebView 使用生成的 TsukimiClient 实际轮询 process/logs，标题只包含非秘密 session/generation/日志序号，不把 CLI health 代替日志。

独立 `instance-smoke.py` 由根 E2E 在两个实例运行期间调用。仅允许系统临时目录下明确的 `月见 phase03 ` 测试树，核对 discovery owner 映像与实例项目范围。检查首个 WebView 新日志→关闭隐藏后 session/新日志继续→仅退出 GUI→无 GUI 时实例产生新序号→第二 WebView 相同 session 读到更晚日志。只结束该 helper 创建的 GUI，绝不停止其借用的 owner/实例，也不删除父测试树。真实组合结果必须由根 E2E 日志提供；编译通过不提前标为实测成功。
