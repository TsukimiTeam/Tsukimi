# Windows x64 发行流程

本流程已接入仓库，但当前产品仍未满足完整稳定版首发条件。用户已要求先发布 `0.0.1` 给小范围测试者；该版本使用独立 GitHub prerelease 工作流，明确标为未签名预览。当前本地仓库仍无提交和 remote，未发布 Release。当前功能与本地验证见 [实施记录](internal/windows-first-release.md)，所有产品缺口继续由 [PRD](PRD.md) 追踪。

## 0.0.1 测试预览

`v0.0.1` 只触发预览流程；正式版流程排除该标签。它在私有程序仓库的 `main` 有首个提交后运行，排除本机证据和日志，验证版本、原生 Windows 回归、制品与源码摘要，上传全部附件后将 Release 标记为 prerelease。下载权限与仓库一致。它不使用正式更新渠道或签名密钥。

测试版链接微软系统提供的 Visual C++ Runtime，不分发 VC Redistributable 程序或 DLL。测试者需要先安装 [Visual C++ Redistributable x64](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)。便携版需要已有 WebView2；安装版按需下载微软的 WebView2 Bootstrapper。测试说明见 [Release 文案](../.github/release-notes/0.0.1-preview.md)。

Rust 审计保留原始报告。唯一允许的预览例外为 `curve25519-dalek 4.1.3` 的 `RUSTSEC-2026-0620`，因为实际包由稳定版 Rust 强制构建不受影响的 `serial` 后端；别的公告、审计错误及正式版依旧按原有门禁处理。

## 仓库与权限

- 程序：<https://github.com/TsukimiTeam/Tsukim>，注意仓库名为 `Tsukim`。
- 插件 Registry：<https://github.com/TsukimiTeam/Tsukimi-Plugin-Registry>。它独立维护，程序发布不写入 Registry，也不绕过 Registry 的签名信任。
- GPL-3.0-only；初版允许没有 Authenticode，下载页和便携包会说明未知发布者提示。这不免除更新清单签名、第三方许可和 Windows 实际验收。
- Actions 默认只有 `contents: read`。仅上传发行附件的 job 具有 `contents: write`；更新渠道部署使用 Pages/OIDC 权限。PR 不接触私钥。

## 一次性仓库配置

1. 将审阅过的源代码提交到主仓库的 `main` 或 `master`。版本必须同时匹配根 `package.json`、根 `Cargo.toml`、Desktop Cargo/Tauri 配置和前端 package。当前本地仓库无 HEAD，候选脚本会拒绝将这种工作树标成发行候选。
2. 设置仓库 Variables：
   - `TSUKIMI_DESKTOP_UPDATE_FEED` = `https://tsukimiteam.github.io/Tsukim/updates/`
   - `TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY` = 更新 Ed25519 公钥的原始 32 字节小写 hex，不是 PEM。
   - `RELEASE_ACCEPTANCE_PUBLIC_KEY` = 独立验收者的 Ed25519 SPKI PEM 公钥。
3. 建立 `release-signing` Environment，将更新用 PKCS#8 PEM 私钥存入该 Environment 的 `DESKTOP_UPDATE_PRIVATE_KEY` Secret。验收私钥由验收者离线保管，**不放入 Actions、源码、制品或证据分支**。这两套密钥用途不同。
4. Pages 的发布来源选 GitHub Actions，配置 `github-pages` Environment，确保对应站点路径可用。每周自动更新签名索引的任务运行在默认分支；保留发布及更新 workflow。
5. 建立受保护的 `release-evidence` 分支。每个版本对应 `vX.Y.Z/` 目录，只放脱敏证据及验收回执。对默认分支、版本标签、工作流和证据分支设置写入保护；验收签名不会替代 GitHub 的仓库管理权限。

配置私钥和启用外部发布由仓库维护者完成。本次实现未创建密钥、修改远端设置、推送提交或创建标签。

## 检查 → 候选 → 验收 → 标签

PR/功能分支执行 `ci-windows.yml`。主分支执行 `windows-candidate.yml`，先复用完整检查，再构建候选。检查包括固定工具链、契约、lint/类型、前端和 Node 测试、Rust 格式/Clippy/测试、打包回归、真实 IPC/WebView 冒烟，以及 Rust/生产 npm 在线依赖审计。审计失败或无法获取公告均阻止候选，JSON 报告保留；不能把历史扫描当作当前安全结论。

候选只使用已提交且干净的工作树，拒绝未跟踪输入；构建正式 Vue 后将相同字节嵌入 Desktop/Server。Windows MSVC 静态 CRT、路径重映射、独立 PE 副本、固定摘要的 NSIS/Tauri 工具、原始第三方许可、载荷核对和敏感标记扫描都在 `scripts/build_candidate.ps1` 中。缺原始许可会失败。WebView2 缺失时，发行安装器提供 Bootstrapper 安装流程；便携版要求已安装 WebView2。实际普通用户/离线/提权行为仍须干净机测试。

输出 artifact 为 `windows-candidate-<40位提交>`，保存 90 天。其中包含：

- `tsukimi-X.Y.Z-windows-x64-setup.exe`、`tsukimi-X.Y.Z-windows-x64-portable.zip`
- `tsukimi-X.Y.Z-windows-x64-tools.zip`（Server/CLI）
- `tsukimi-desktop.exe`、`tsukimi-daemon.exe`（签名更新清单引用的配对载荷）
- `tsukimi-X.Y.Z-source.tar.gz`、`BUILDING.md`、`LICENSE`
- `SBOM.windows-x64.cdx.json`、`NOTICE.txt`、`THIRD-PARTY-LICENSES.txt`
- `candidate.json`、`SHA256SUMS`

源码归档遵循 `.gitattributes`，包含构建所需源码、锁文件和脚本；排除机器证据、日志及三份含本机路径的历史说明。排除项仍保留在仓库。附件不捆绑未经许可再发行的机器人、下载运行时、用户数据或 WebView2。

下载候选并在独立目录初始化验收模板：

```powershell
node scripts/release.mjs init-acceptance candidate evidence/v0.1.0
```

模板只写 `not-tested`，不会生成 PASS 或证据。`acceptance.json` 格式为 `tsukimi.release-acceptance.v1`，绑定 `repository`、`version`、`sourceCommit` 和 `candidateSha256`。验收者填写 `reviewer`、UTC ISO 时间 `reviewedAt`，并逐项填写 `checks` 中的：

| 字段 | 要求 |
| --- | --- |
| `id` | 保留模板全部 ID，不得缺项、重复或另造 ID |
| `status` | 实际通过后才改成 `passed`，其它值阻止发布 |
| `environment` | 系统版本、身份、工具/框架版本等可复现环境 |
| `evidenceFile` | 同目录内普通文件名，不接受子目录、链接或路径穿越；每份不超过 8 MiB |
| `evidenceSha256` | 对该文件实际字节计算的小写 SHA-256 |

完整检查 ID 由 `scripts/release.mjs` 的 `requiredChecks` 管理，包括 Windows 10/11 安装、WebView2、升级/卸载数据保留、跨卷便携、双框架冷装、多实例后台/终端、插件/锅巴、备份、DST、远程 RBAC、第二用户 IPC、隔离文件/进程/IPv4/IPv6、更新防篡改回滚、故障恢复、键盘/DPI/动效，以及所有规划账号适配器。现有 `unsupported` 功能必须先实现，不能靠填写回执通过产品验收。

实际完成后由独立验收者离线签名：

```powershell
node scripts/release.mjs sign-acceptance evidence/v0.1.0 <验收私钥文件>
$env:GITHUB_REF_NAME = 'v0.1.0'
$env:RELEASE_EVIDENCE_DIRECTORY = 'evidence/v0.1.0'
# RELEASE_ACCEPTANCE_PUBLIC_KEY 应为已配置的公开验收公钥
node scripts/release.mjs verify candidate <候选的完整提交>
```

签名字节为 `tsukimi:release-acceptance:v1\0` 后拼接原始 JSON 字节。签名后不要重新格式化 JSON。将已脱敏的回执、`acceptance.sig` 和证据放到证据分支的版本目录，再由维护者在候选的**同一提交**打 `vX.Y.Z` 标签。

标签工作流不重新编译：它下载该提交已成功工作流的候选，验证所有文件大小/摘要、精确文件清单、版本、更新信任信息及独立验收签名。任何缺失或不匹配都会中止。通过后先创建草稿并上传全部附件，再公开 Release。已存在的草稿或正式 Release 不自动覆盖；失败草稿需维护者审查处理。不要移动已发布的标签。

## 签名更新渠道

发布后复验并签署 installed/portable 两份索引，Pages 部署到 `updates/{flavor}/manifest.json` 和 `manifest.sig`。清单有效期 21 天，每周一 UTC 03:23 自动续签，亦可手动触发。续签只重签最新稳定发行的已验收字节，不重建程序。

更新私钥必须匹配候选编译时公钥。客户端只从指定仓库的同版本 Release 下载两个 EXE，最多两次跳转且目标限 GitHub 的 HTTPS 资产域名；仍校验清单签名、有效期、版本、大小和摘要。Pages 失败不会让无签名更新生效，但发行版可能暂时无法检查更新，需要恢复部署。密钥轮换需单独设计，不应直接更换 Variable 后假设旧客户端会信任新钥匙。

## 当前阻塞

当前尚无真实 Actions 成功记录、完整 Windows 10/11 干净机验收或生产更新渠道；全部账号适配、安全执行后端、IANA/DST、加密备份等也未完整实现。依赖公告和再发行材料仍须解决。详情以 [发行就绪性](RELEASE_READINESS.md) 为准；本流程不会把未完成产品变成正式发行版。
