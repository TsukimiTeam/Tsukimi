# Phase 03 桌面原生验收

2026-12-08，Windows x64，当前普通用户、Tauri 2.13.0、WebView2。只验收独立开发壳与真实 owner；正式 Vue UI、发行、跨平台原生运行不在此报告中声称完成。

原生托盘与窗口菜单共享一个 Rust handler。WM_CLOSE 默认隐藏窗口；“退出界面，保持后台”只结束 GUI；“停止实例与后台并退出”发送已确认、幂等、当前用户认证的 owner/shutdown，收到 200 stopping 后等待 owner/state 失联且 discovery 不存在，最长 120 秒。最终安全修复还要求私有 `owner.shutdown.result.json` 与请求前记录的 serverPid/ownerGeneration 一致且状态 succeeded，不能只凭失联或 discovery 删除退出。失败保持 GUI 并显示诊断，不强杀 PID。renderer 仍仅有 api_request，没有 shell 或秘密读取命令。

## 真实结果

| 检查 | 实际证据与结果 |
| --- | --- |
| 桌面 package 格式 | `phase03-desktop-scope-final-checks.log`：`cargo fmt --manifest-path apps/desktop/Cargo.toml --package tsukimi-desktop -- --check` 通过 |
| Clippy | 同日志：`--locked --offline --all-targets --all-features -- -D warnings` 通过 |
| Rust test | 同日志：0 tests，0 failed；不作为 GUI 验收 |
| dev-probes build | 同日志：通过，包含本地 IPC 取消修复后的依赖 |
| 原生 WebView / 三种退出 | `phase03-native-smoke-local-final.log`：exit 0，下列全部真实通过 |
| 默认构建恢复 | `phase03-default-local-final-restored.log`：默认无 feature 构建通过 |

原生冒烟把真实 desktop/daemon/CLI 复制到专用临时中文目录，使用隐藏窗口和私有 WebView 数据。真实 JS→共享 SDK→Tauri→Named Pipe→Daemon health 成功后才检测标题。WM_CLOSE 后 GUI/daemon 都继续、窗口隐藏且没有可见调试窗口；实际原生菜单退出 GUI 后 daemon 存活且 CLI health 200；第二 GUI 附着同一 discovery；最后实际菜单收到 owner 停止确认，discovery 移除、daemon 退出、GUI exit 0。临时树经两次有限清理尝试完整删除，未按进程名终止 WebView。

`phase03-native-smoke-first.log` 为更早一次同样通过的真实运行；最终复验如上。默认桌面拒绝 `--test-hidden` 的真实检查见仓库 `docs/evidence/phase-03/sdk-http-native-first.log`：exit 101、未创建数据根；它发生在脚本尝试打开任何 WebView 之前。

## 真实实例的 GUI 关闭与日志恢复

仓库 `docs/evidence/phase-03/native-api-gui-security-final.log` 包含已完成的综合原生 E2E。`instance-smoke.py` 在已运行的两个自有实例旁启动隐藏 WebView，每次都真实调用生成 `TsukimiClient.instanceProcess/instanceLogs`。它核对同一 owner discovery、session、generation、process 与数据库 process 身份，关窗后 title 含由原生关闭 handler 确认的 Hidden to tray 标记，再要求新日志序号；仅退出 GUI 后继续读取到新序号，重开 GUI 再看到更晚日志。

| 实例来源 | 首窗已显示 | 关闭隐藏后 | GUI 退出期间 | 新 GUI 已显示 |
| --- | ---: | ---: | ---: | ---: |
| TRSS 源码内显式 fixture | 63 | 66 | 69 | 78 |
| Miao 源码内显式 fixture | 88 | 94 | 97 | 108 |

两项实际通过、无可见调试窗口，helper 的自有临时树一次清理成功，父 owner/实例保持运行。fixture 是明确授权的 `phase03-process-fixture.cjs`，不代表正式框架启动、插件运行或账号登录。测试开关仅 dev-probes 可接受；`phase03-instance-probe-checks-final.log` 的 package fmt/Clippy/test（0项）/build 通过，`phase03-instance-probe-script-checks.log` 的 UI ESLint（明确浏览器 globals）和 Python AST 通过。

## generation 收据补验状态

审查发现旧逻辑在 engine shutdown 失败、进程退出删除 discovery 时可能误报成功。已改为 private SecureRoot 原子收据和 generation 绑定请求；旧 discovery 缺 generation 只能进行普通请求，不能确认安全停止；新 owner 即使 PID 相同也无法复用旧收据。公开代码只允许 1–128 位大写字母/数字/下划线，收据不含 token、路径或日志。

`docs/evidence/phase-03/local-owner-receipt-tests.log`（仓库路径）显示本地 fmt/Clippy 和 10 项测试通过，覆盖 generation 轮换、正常/失败/缺失/矛盾/过大收据、旧请求拒绝和真实绑定 IPC。`phase03-owner-receipt-final-clippy.log` 与 `phase03-owner-receipt-final-dev-build.log` 已通过。`smoke.py` 已添加同 generation 最终成功收据断言；必须用根任务接入收据后的 daemon 再跑组合 GUI 冒烟。此处尚未把该新增组合断言标为通过，当前按根任务要求保留 dev-probes 产物，最终默认恢复由后续验收记录确认。

## 已保留的失败与边界

- `phase03-check-first.log`：最初离线缺失 tray-icon；随后获准下载准确 crates.io 依赖并锁定，`phase03-check-tray-dependencies.log` 真实通过。未安装系统库。
- `phase03-checks.log`：Clippy collapsible_if，已正常修正，未添加 allow；之后相关检查通过。
- `phase03-local-final-checks.log`：包含路径依赖的 `cargo fmt --all -- --check` 被并行修改的 `crates/framework/src/native_runtime.rs` 格式差异阻塞。没有修改其他 Agent 的框架文件；限定桌面 package 的格式检查通过，全仓库最终格式以根任务复验为准。
- 最初 `smoke.py` 不登记实例；后补 `instance-smoke.py` 的真实 fixture 日志恢复结果单独列于上表。即使组合通过，也不能代替正式框架或账号运行验收。
- Linux/macOS 托盘、libappindicator/系统 WebView 原生依赖和第二身份授权尚未实测。测试结果不能从 Windows 推断。
- 未修改系统 PATH、注册服务、全局安装、提升权限或发布项目。仅使用自有临时进程与目录。
