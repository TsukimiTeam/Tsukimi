# Phase 07 Windows 桌面和打包

## 本机窗口生命周期

- 默认关闭窗口到托盘。“退出界面，保持后台”只退出 GUI；再次启动会通过鉴权 IPC 附着同一 daemon。后台任务所有权不移入 Tauri。
- 默认安装目录是 `%LOCALAPPDATA%\Tsukimi`，新的默认数据目录是 `%LOCALAPPDATA%\TsukimiData`。此前已初始化的默认数据目录会继续使用。窗口创建前的启动错误通过系统对话框显示，可用 Ctrl+C 复制对话框内容。
- Windows 同一登录会话、同一用户、同一磁盘数据目录只保留一个 GUI。通过卷序列号与文件 ID 合并大小写路径别名；拒绝重解析目录，持有数据根和 WebView 配置目录句柄。命名互斥体和激活事件的 ACL 只允许当前 SID，已有内核对象检查 owner 和 ACL。第二进程只请求显示原窗口，无命令、路径、账号或 CLI 参数转发。置前受 Windows 前台窗口策略约束。
- “停止实例与后台并退出”先绑定当前本地 owner generation，再显示原生确认，默认“否”。取消不请求停止；确认后仍须有同一 generation 的最终成功收据才退出 GUI。失败或换代不继续追杀进程。确认仅针对这一数据根，不涉及登记的远程主机。
- “打开本机数据目录”从原生菜单打开固定的本机数据根，不接受前端的 shell、参数或路径。不是远端文件选择，也不代表通用文件/目录选择已经实现。未增加 renderer shell/fs 权限。

Phase 10 使用正式 Vue，加入 `desktop_request` 的文件/目录选择、打开登记项目与固定日志目录、持久化关闭方式，未放开通用 Shell。第二个 Windows 身份、跨登录会话、高 DPI、选择与打开目录实机交互及非 Windows 同类功能未验。系统通知、自启及窗口位置持久化未实现。Unix 下不具备原生确认的停止菜单保持禁用。

## 本机测试 ZIP

需要已有 WebView2 Runtime、目标 PE 依赖的系统库和 VC Runtime 的 Windows x64，以及构建时的 Rust stable、Node/pnpm 和 Python 3.11+。以下在仓库根运行。ZIP 使用默认 feature 的桌面和 daemon；`target/` 下的产物是未签名的本机测试包，不提交或分发。包只包含两个 EXE、空 `tsukimi.portable`、中英文说明及 SHA‑256 清单；不含实例数据、环境归档、秘密、自启或安装脚本。

```powershell
pnpm build
cargo +stable build --locked --offline --release -p tsukimi-daemon
cargo +stable build --manifest-path apps/desktop/Cargo.toml --locked --offline --release
$outputDir = New-Item -ItemType Directory -Path (Join-Path (Resolve-Path -LiteralPath 'target').Path ('phase07-portable-' + [Guid]::NewGuid().ToString('N')))
$archive = Join-Path $outputDir.FullName 'tsukimi-0.1.0-windows-x64-portable-test.zip'
$inventory = python -B -X utf8 apps/desktop/scripts/package_windows.py --desktop apps/desktop/target/release/tsukimi-desktop.exe --daemon target/release/tsukimi-daemon.exe --output $archive
if ($LASTEXITCODE -ne 0) { throw 'Portable package failed' }
$checksum = ($inventory | ConvertFrom-Json).archiveSha256
python -B -X utf8 apps/desktop/tests/portable-smoke.py $archive --sha256 $checksum
```

打包脚本拒绝覆盖现有 ZIP。固定条目、顺序与 ZIP 时间戳只减少归档层差异，不保证不同编译机的 PE 或 ZIP 位级可复现。冒烟需能显示真实 WebView 和确认对话框：校验外部摘要及内部清单、解包到自有临时中文目录，验证 marker、关闭隐藏、重复进程激活、取消停止、仅退出 GUI、重开与正常停止；待全部已核对的进程结束再迁移同卷目录，复验实际 SQLite 和本机健康。测试不安装软件，不使用用户既有数据根，不按进程名清理。测试包摘要不是发行签名。

## NSIS 安装器：仅测试包

`tauri.nsis.conf.json` 是显式 Windows 打包 overlay；默认构建仍不启用 bundler。它指定当前用户 NSIS、中英文、否定自动降级、同目录 daemon sidecar 与 `webviewInstallMode: skip`；不能把预置 WebView2 条件误写成安装器自动安装运行库。离线且缺少 WebView2 时，管理员或用户需另行批准安装已验签的 WebView2 离线前置组件；本 overlay 不下载或运行它。

用前节已构建的两个 release PE，并准备 Python 3.13、已安装的匹配 Rust 工具链及本机构建用 Node。四份固定上游归档的地址见 `.github/workflows/phase-07.yml`，SHA-256 由 `apps/desktop/scripts/stage_windows_nsis.py` 校验，先校验再解包或执行。不要将未经 staging 的 overlay 直接交给 bundler 在用户环境下载工具。以下从仓库根执行，`$reviewedArchives` 指包含这四份归档的本机目录：

```powershell
$node = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source
$staging = Join-Path 'apps/desktop/target' ('nsis-' + [Guid]::NewGuid().ToString('N'))
python -B -X utf8 apps/desktop/scripts/stage_windows_nsis.py --downloads $reviewedArchives --desktop apps/desktop/target/release/tsukimi-desktop.exe --daemon target/release/tsukimi-daemon.exe --output $staging --bundle-with-node $node
```

JSON 收据记录安装器路径、大小、SHA-256 和两个输入 PE 的摘要。在获准使用的测试 VM 中检查默认及自选安装路径、双击快捷方式和独立的数据目录。停 daemon 后卸载并核对预置实例、数据库和备份，重装后重新读回。
