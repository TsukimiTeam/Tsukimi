# R4：干净 Windows x64 VM 验收

本指南要求获准的可丢弃 VM 和快照。用未提升的专用普通用户，禁止使用现有 Tsukimi、Yunzai、账号或签名私钥。发行候选未签名；仅从独立渠道核对已记录 SHA-256 后运行。脚本不会安装 WebView2/VC Runtime、不改系统 PATH、不注册服务，也不会自行删除数据目录或清理用户。当前开发机只运行只读 Inventory 和另行隔离的 ZIP 冒烟；未运行以下 NSIS 生命周期。

## 前置条件及顺序

1. 建立 Windows x64 独立快照：记录 Windows build、x64 普通用户、是否已有 WebView2（须区分 Edge 浏览器和 Runtime）、VC Runtime、Node/Git/pnpm/Redis、系统盘与第二卷。新用户不得有 `%LOCALAPPDATA%\Tsukimi` 或任何 Tsukimi 安装。Windows PowerShell 与 PowerShell 7 的 .NET API 不同，仓库脚本用 PowerShell 7；业务程序本身不需要它。只给快照内的测试账户分发未签名包和对应摘要。
2. 先运行只读预检。没有 WebView2 时先测软件行为；预期是明确失败或无法启动，不得联网静默安装。NSIS 的 `webviewInstallMode: skip` 必须保留。只有获得 VM 系统修改授权后，才在另一个快照使用独立从微软获取、按 Authenticode 验证的 [Evergreen 离线安装器](https://developer.microsoft.com/microsoft-edge/webview2/)。不得从候选 ZIP 提取系统运行库。PE 静态 CRT 的候选先走无单独 VC Redist 的 VM；若某系统组件提示额外依赖，保留错误码和现场再判断，不自动安装任何库。
3. 使用本轮对应 ZIP/EXE 的预检、便携、安装和卸载测试。`-UpgradeInstaller` 必须是**同产品 ID、版本确实较高**的独立受测制品，且单独核对摘要。没有第二版时，脚本只报告安装/卸载/重装，不能拿同版本覆盖安装算升级。另做一次 GUI 自选路径的非静默 NSIS 操作；脚本测试的是接受 `/D` 的指定路径，不覆盖路径选择交互。不要在真实机器运行 `-Mode Installer`。

```powershell
$args = @{
    Portable = 'C:\vm-inputs\tsukimi-0.1.0-windows-x64-portable-test.zip'
    PortableSha256 = $reviewedPortableSha256
    Installer = 'C:\vm-inputs\Tsukimi_0.1.0_x64-setup.exe'
    InstallerSha256 = $reviewedInstallerSha256
}
& .\tests\phase10\r4-windows-vm.ps1 @args -Mode Inventory
& .\tests\phase10\r4-windows-vm.ps1 @args -Mode Portable -ConfirmDisposableVm
& .\tests\phase10\r4-windows-vm.ps1 @args -Mode Installer -ConfirmDisposableVm `
    -UpgradeInstaller $nextValidatedInstaller -UpgradeSha256 $reviewedNextSha256 -UpgradeVersion $nextVersion
```

用 VM 本地真实入口替换输入文件名；第二卷使用已存在、无重解析点的专用 `-LabParent`。脚本只停止本次启动且 PID 与当前用户 IPC 发现记录一致的 Daemon，要求正常退出和停机收据。便携模式校验 ZIP 各文件并两次读取已提交管理库设置；安装模式验证卸载后三个专用种子文件及重装后管理库设置。种子文件不等同于完整运行中的实例、私有 Redis 或真实账号。保留脚本 JSON 行、缺失的先决条件、退出码与失败截图；不要输出或复制发现凭据。保留隔离树供核对；重复完整测试用恢复快照而非在已有目录覆盖。

## 人工和另行自动化复验

| 场景 | 判据与证据 |
| --- | --- |
| WebView2、首次向导 | 实际出现正式 Vue，未依赖外部 Node/Vite；验证离线首次启动、简中/英文、布局、WebView2 存在/缺失。截图仅含试验账号和 fixture。 |
| 关闭、托盘、所有者 | 安装版与便携版分别验证三种行为、仅退 GUI 保留原 PID/generation、重新附着、无同根重复后台；单独批准 HKCU 写入才复验自启。 |
| 运行时冷装 | 最初无全局工具，索引来自受审开发清单时仅算试验；校验运行时版本、摘要、导入、Node/Git/pnpm PATH 未改变。官方源失败不能变成成功。 |
| 实例数据与升级 | 分别建两个无账号测试实例，实际运行 Node/私有 Redis，提交 SQLite，留备份，经正常停机重跑升级/卸载/重装，启动读回。R3 迁移、配对更新和负例按 [R3 复验](phase10-r3-migration-update.md)，使用隔离 trial 包而非生产渠道。 |
| 二用户、链接和跨卷 | 使用第二个普通身份执行逐用户安装/IPC 拒绝验证；准备第二卷、新中文路径和只含自有样本的目录，先停止旧实例。误操作不应删除或覆盖任何源文件；未执行即留待验。 |
| 账号、签名和权限 | 外部平台测试账号、扫码、VC/WebView2 安装、正式 Authenticode、渠道信任、VM 管理和实机断电分别授权，绝不在本脚本自动进行。 |
