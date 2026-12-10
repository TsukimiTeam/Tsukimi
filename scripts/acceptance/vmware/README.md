# VMware 验收工具（内部）

宿主依赖现有 Python 3.13、PowerShell 7、VMware Workstation；客体只需 Windows 自带 PowerShell 5.1。这些工具不进入 Tsukimi 安装包，不能算普通用户的产品前置条件。

当前实现：只读发现、指定 VM 路径/名称/SMBIOS UUID 绑定、有界 vmrun 查询、无密码配置、人工传输包、逐文件 SHA-256、客体基线及便携/Server/NSIS 子集、截图、证据导出/导入、自动报告、安全恢复计划。**尚未验证客体通信；不具备无人值守全套 GUI/框架验收。** `test_host.py` 的本机夹具仅验证脚本安全边界。

## 1. 指定虚拟机与安全认证

复制 `config.example.json` 到被 Git 忽略的 `config.local.json`，填写指定专用 VM 的实际 vmrun/VMX 路径、名称和 SMBIOS UUID。不要加入密码、Token、SSH 私钥或其他字段。`host.py` 只对配置中的同一 VM 发命令，拒绝名称/UUID 不符。SMBIOS UUID 从 VMX 的 `uuid.bios` 按 GUID 小端字段转换，并在客体重新核对。

```powershell
python -B -X utf8 scripts/acceptance/vmware/host.py discover
```

发现不会供给凭据。加密查询失败记 `BLOCKED_CREDENTIAL`，超时只终止查询进程，不重置虚拟机。完整 VMX、其他 VM 路径和加密字段不出报告。VMX 的 EFI 字段不能代替客体 Secure Boot 实测。

需认证时在**独立本地终端**执行 `vm-control.ps1 -Action Tools` / `Snapshots`；不启用转录。只在 VMware 自己的隐藏输入提示中输入加密密码。如果直接报错，没有密码提示，则停止，使用 VMware UI 查询和快照管理。不要传 `-vp`/`-gp`；SecureString 不能保护外部程序命令行。当前没有已验证的安全无人值守认证通道。

允许的控制入口还有 `Network`、`Start`、`Stop`、`Snapshot`、`Screenshot`。Stop 只用 soft，先导出证据；Snapshot 要求停止状态、新快照名和证据导出确认。它们是待实测入口，不因脚本存在就记为 PASS。恢复只提供经证据校验的计划，不自动覆盖虚拟机。

## 2. 准备输入与客体执行

构建命令见 `docs/internal/phase10-r5-automation-guide.md`。每个 suite 使用新 run 和新输入包；从基线恢复后重新收集环境。

```powershell
python -B -X utf8 scripts/acceptance/vmware/host.py prepare --portable <已核验ZIP> --installer <已核验NSIS> --server <正式Server.exe>
```

省略制品参数可生成纯基线采集包。输出 `runId`、`input.zip` 和 SHA-256。只通过 VMware UI/既有专用通道复制这个包，不共享宿主完整盘，不隐式开启共享目录。客体 `Get-FileHash` 与宿主输出独立比对；解压到新的 `C:\Tsukimi-Test\input-<runId>`。在客体已登录桌面中运行：

```powershell
Get-FileHash C:\Tsukimi-Test\input.zip -Algorithm SHA256
# 核对宿主摘要后解压，再运行（不要以管理员运行产品套件）。
powershell.exe -NoProfile -File C:\Tsukimi-Test\input-<runId>\run.ps1 -Suite Baseline
# 每轮重新 prepare；产品套件必须用指定标准测试用户。
powershell.exe -NoProfile -File C:\Tsukimi-Test\input-<runId>\run.ps1 -Suite Portable -ConfirmDisposableVm -LabParent 'D:\Tsukimi 测试' -CaptureScreen
```

支持 `Baseline`、`Portable`、`Server`、`Installer`。不更改执行策略；若系统阻止脚本，由所有者核验后按本地策略执行，不关闭安全机制。`CaptureScreen` 只在纯测试桌面使用，先关闭密码/二维码窗口。

Portable 校验成员并实跑生产 Daemon、认证 IPC、设置写回、正常停机/重开；**不等于桌面 GUI 通过**。Server 仅验 PE/IPC/持久化，不代替 Web 全链路。Installer 实跑普通用户静默自选目录安装、卸载和重装，检查 SQLite 与独立种子文件，不代替真实实例数据/两版本升级/可视安装。首次向导、托盘等按人工清单另取证。失败保留树和确切进程，不按名称杀进程。

`test-cases.json` 保存完整专项门禁的分组矩阵，默认 `NOT_TESTED`；已知未实现的产品功能不归为缺 VM。尚未提供运行环境/框架/更新自动驱动，沿用原生产 UI/IPC 和现有受审专项，不能拿空脚本代替它们。

## 3. 证据回传、报告与恢复

脚本即使 suite 失败也生成结构化结果、客体库存和 `evidence-<runId>.zip`。只导出白名单数据，不打包 discovery.json、数据库、机器人项目/凭据。完整第三方日志另行脱敏审阅，不自动上传。

```powershell
python -B -X utf8 scripts/acceptance/vmware/host.py import-evidence --run-id <runId> --archive <复制回宿主的ZIP> --sha256 <客体显示的摘要>
python -B -X utf8 scripts/acceptance/vmware/host.py report --run-id <runId>
```

导入检查 VM UUID、runId、原 input.json 摘要、文件覆盖及每项哈希，拒绝路径穿越/重名/链接/超限包。宿主收据 PASS **只代表回传完整性**。自动报告不因退出码 0 将未测项变成 PASS，不自动宣布 Release Ready。

确认基线后，所有者在忽略目录记录 `baseline.local.json`，含 `guestUuid`、`snapshot`、`confirmedByOwner:true`、`cleanBaseline:true` 以及对应环境文件摘要、快照时间/前置状态、Tools/运行库、测试用户、网络、磁盘和通信组件。不要预填 true，也不要把仅同名快照当基线。

```powershell
python -B -X utf8 scripts/acceptance/vmware/host.py restore-plan --baseline <baseline.local.json> --receipt <本轮host-receipt.json>
```

计划复核回传文件仍存在且哈希未变。随后人工确认它确为客体最新一轮（没有新增未导出证据），正常关机，在 VMware UI 恢复指定 VM 的指定快照。计划不是恢复成功收据；恢复后重采基线。不得删除原始快照。SSH 只能在另行授权、私钥保护和固定主机密钥/网络范围后接入，当前工具未开放它。

## 4. 自检

```powershell
python -B -X utf8 scripts/acceptance/vmware/test_host.py
```

原始证据在忽略的 `target/r5/`，总结在 `docs/internal/phase10-r5-*.md`。不要将本地配置/原始日志加入公开源码。修复后新建 run，不覆盖失败记录；每轮哈希绑定不同构建，旧 PASS 不自动继承。
