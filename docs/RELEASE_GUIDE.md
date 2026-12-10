# 发行工作指南

2026-12-10 新增 [Windows x64 标签发行流程](WINDOWS_RELEASE.md)：检查 → 固定候选 → 独立签名验收 → 标签自动上传附件并公开 → Pages 签名更新。无 Authenticode 初版方向已批准，但仍无完整首发验收，不自动推送/创建标签。下方保留历史测试包/平台操作，不能替代当前门禁。

## R5 最新状态（2026-12-10）

当前内部候选可用`./scripts/acceptance/vmware/build-candidate.ps1`重建/打包；它归档旧dist、复制独立PE输入、固定工具哈希、按实际选中Cargo图生成NOTICE/SBOM并扫描。版本参数须来自本次工具链。操作与证据导出/安全恢复步骤见R5指南，脚本不签名、不安装、不发布。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

**当前仅允许本地验证制品，禁止把测试 ZIP/EXE 当正式版。** 逐平台准入见[发行就绪](RELEASE_READINESS.md)。

R4 额外门禁：从无旧 chunk 的生成目录构建 Vue，设置 `TSUKIMI_RELEASE_WEB_INDEX` 为 `target/` 下的新 JSON 文件，提供给 `scripts/build_windows_release.ps1 -FrontendIndex <该文件>`。不要覆盖既有候选；核对路径后保留上次生成目录。`scripts/windows_release_inventory.py collect` 记录构建依赖、发射模块、PE 导入与许可；给 ZIP/NSIS 脚本传 `--notices-dir`，再 `finish` 对实际容器做成员 SHA-256 核对，缺失的 NSIS 必须显式排除。留一份 `release_scan.py` 结果，不忽略失败。最新版状态和完整参数见 [R4](internal/phase10-r4-security-release.md)，干净机操作见 [VM 指南](internal/phase10-r4-windows-vm.md)。

1. 在目标平台准备锁定的 Node/pnpm 与 Rust，执行 `pnpm install --frozen-lockfile --ignore-scripts` 后 `pnpm build`，先产出正式 Vue。Cargo 和 Tauri 构建若缺产物应失败；运行安装版或嵌入 Server 不需要 Node/pnpm/Vite。
2. 在 PowerShell 7 用 `scripts/build_windows_release.ps1` 构建路径重映射 PE，分别检查 `apps/desktop/target/x86_64-pc-windows-msvc/release` 与 `target/x86_64-pc-windows-msvc/release`。`scripts/release_scan.py` 先核对本机路径及密钥标记，再按 [Windows 步骤](../apps/desktop/WINDOWS.md) 创建新 ZIP。用 `apps/desktop/tests/portable-smoke.py` 从解包实跑 owner generation、三种关窗与数据保留；显式 `--notification` 复验 Windows Shell 接受请求。
3. NSIS 用[固定工具与 staging 步骤](../apps/desktop/WINDOWS.md#nsis-安装器仅测试包)生成，CI 可手选 `bundle_nsis`，仅上传测试附件。用 7-Zip 核对包内两个 PE 与单独构建的摘要。安装验证仅在已授权可丢弃的 Windows VM：自选路径、WebView2 条件、升级、卸载保留、重装与数据读回。macOS 须在 Intel/Apple Silicon 原生机验证，再由授权身份签名、公证。
4. Linux GNU x64/ARM64 各自在原生 runner 执行[构建、ELF/依赖、嵌入页面、普通用户 Sigterm](../distribution/headless/README.md)；Desktop 单独验证 WebKitGTK 与发行包依赖。保持默认 `127.0.0.1`，不自动注册服务。
5. 附上[许可和依赖清单](THIRD_PARTY_LICENSES.md)、每文件 SHA-256、测试环境和失败记录。可用 `release_inventory.py --notice` 生成待批准归因，逐制品核对真实许可原文。正式身份签名、账号、远程 CI、发布、推送均需授权。Windows Server 隔离签名激活不替代安装器升级，见[更新说明](../distribution/manager-updates.md)。
