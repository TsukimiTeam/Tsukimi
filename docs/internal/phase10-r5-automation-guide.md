# Phase 10-R5 · 自动化验收使用指南

工具入口为 [`scripts/acceptance/vmware/README.md`](../../scripts/acceptance/vmware/README.md)。当前可重复的是构建、包清单、基线/子集执行脚本、证据校验与报告；VM 安全认证、文件传输及 GUI 为待验证的人工衔接。没有“全套无人值守已通过”的结论。

## 构建当前内部候选

在主仓库根目录的 PowerShell 7 中运行。现有 Python、Rust stable、Node/pnpm、MSVC 与 7-Zip 是**宿主构建工具**；不要带进干净客体。工具下载沿用 `.github/workflows/phase-10-desktop.yml` 中的固定输入，四个归档必须通过 `stage_windows_nsis.py` 的 TOOL_PINS，不允许临时换源/关校验。当前审核过的归档目录为 `target/r5/installer-tools`。

```powershell
& ./scripts/acceptance/vmware/build-candidate.ps1 `
  -InstallerTools target/r5/installer-tools -Offline `
  -SqliteVersion 3.54.1 -MsvcVersion 14.44.35207 -NodeExecutable D:/node/node.exe
```

版本参数要从本次使用的 SQLite 源头 `SQLITE_VERSION`、MSVC 工具目录/编译日志取得；示例是 R5 本机实测值，不应无条件用于未来工具链。脚本保留旧 dist 到新 evidence 目录，重新构建正式 Vue，然后执行现有路径重映射、静态 CRT、Dalek serial 的 Windows 构建；将 Cargo 硬链接产物复制为独立文件并复核 SHA-256。随后生成 ZIP、NSIS、NOTICE、实际解包匹配的 SBOM、敏感标记扫描与 `build.json`。不执行安装器、不签名、不发布。许可缺项在 `inventory-collect.log`，生成候选不代表许可通过。

已有本轮正式 PE 和对应 frontend receipt 时可用 `-ExistingBuild <四PE目录> -FrontendIndex <JSON>` 只重打包。该入口只核对现有 dist 和 receipt，不能证明未知 PE 的构建来源；只用于已有构建日志及摘要的受控产物。R5 已实际复核完整构建步骤和此打包入口。

## 选择 VM、安全认证与准备

仅修改被忽略的 `config.local.json` 中非敏感字段；模板不含所有者路径。运行 `host.py discover` 绑定名称/路径/UUID。认证步骤见[环境报告](phase10-r5-vmware-environment.md)。禁止把密码交给聊天、环境变量、参数、配置、日志或管道。

先生成纯基线包；基线确认后每个套件生成**新 run**：

```powershell
python -B -X utf8 scripts/acceptance/vmware/host.py prepare
python -B -X utf8 scripts/acceptance/vmware/host.py prepare `
  --portable <本轮ZIP> --installer <本轮NSIS> --server <本轮Server.exe>
```

传输仅限输出的 `input.zip`，通过已有专用受控通道或 VMware UI；不要共享宿主整盘。当前没有实际完成传输。将宿主输出摘要与客体 `Get-FileHash -Algorithm SHA256` 独立比对后，解压到新目录。输入清单绑定 runId、VM UUID、版本和每个文件摘要；不包含仓库、node_modules 或开发运行库。

## 执行专项与全套门禁

在客体普通测试用户的**已登录桌面**执行；先核实实际盘符，下面 D 盘只是示例。

```powershell
powershell.exe -NoProfile -File C:\Tsukimi-Test\input-<runId>\run.ps1 -Suite Baseline
powershell.exe -NoProfile -File C:\Tsukimi-Test\input-<新runId>\run.ps1 -Suite Portable -ConfirmDisposableVm -LabParent 'D:\Tsukimi 测试' -CaptureScreen
```

Suite 还有 `Server`、`Installer`。每个套件独立输入和证据；不要在同一 run 下覆盖执行。Portable 实跑解包和 Daemon/IPC/设置持久化；Server 实跑独立 PE/IPC；Installer 实跑用户级静默安装、卸载、同版本重装与数据标记保留。标记文件不是真实 Yunzai/Redis，重装不是两版本升级。缺用户权限/制品、功能失败分别记录，不把进程启动当 GUI 成功。脚本不修改系统执行策略。

完整验收按 `test-cases.json` 和[人工清单](phase10-r5-manual-test-checklist.md)依次完成 R5-D～J。运行环境、真实双框架、插件/Guoba、迁移、两版本更新等仍需接入生产 UI/IPC 或已有受审专项；没有一个已验证的 `all` 开关。不要在未确认基线前执行安装，不要将旧 R1～R4 结果导入新 guest run 冒充重测。

## 回传、截图、失败重跑与恢复

每轮输出 evidence 目录/ZIP 与摘要。`-CaptureScreen` 只在纯测试桌面、无密码/二维码的前提下使用；非交互会话截图失败时用 VMware UI 留图。结构化结果记录失败代码、异常类型与脚本行号；未知第三方完整日志、发现令牌、数据库和用户项目不自动打包。要调查原始日志，先留在客体，人工脱敏后另行导出。

```powershell
python -B -X utf8 scripts/acceptance/vmware/host.py import-evidence --run-id <runId> --archive <客体回传ZIP> --sha256 <客体显示摘要>
python -B -X utf8 scripts/acceptance/vmware/host.py report --run-id <runId>
python -B -X utf8 scripts/acceptance/vmware/host.py restore-plan --baseline <已确认baseline.local.json> --receipt <本轮host-receipt.json>
```

导入收据 PASS 只证明传输字节/身份关联；报告保持未测项与未实现项，永不自动将整个平台设为 Release Ready。恢复计划再次核对导出文件，随后由所有者确认最新证据已回传，在 VMware UI 正常关机并恢复指定 VM/快照；计划不是恢复执行记录。不能删除原始快照或失败证据。

失败后先保存日志和界面，分为产品、脚本、环境、凭据/人工/签名四类；在宿主修复并回归，重新构建产生新摘要，导出旧 evidence 后再恢复基线，生成新 run 重测失败项及受影响项。不得在客体改包内代码掩盖问题。当前恢复点和具体下一动作见[进度](phase10-r5-progress.md)。
