# Windows 全功能首发实施记录

2026-12-10。用户已批准 Windows 全规划功能、Fluent 风格重设计、全部已规划账号适配器、GPL-3.0-only、无 Authenticode 的初版，以及标签通过门禁后自动公开发行。

## 执行顺序与依赖

1. 修复检查/构建入口，建立统一仓库配置、候选清单与发布门禁。
2. 重构导航、引导、动效、任务观察和跨会话状态；复用现有 SDK 权限边界。
3. 按 PRD TS-001～TS-036 补齐 Windows 后端、账号适配、隔离执行器及原生测试。
4. 构建候选，完成干净 Windows 安装/升级/卸载与真实账号验证，关联提交和制品摘要后才允许标签发布。

仓库：主程序 https://github.com/TsukimiTeam/Tsukim；插件库 https://github.com/TsukimiTeam/Tsukimi-Plugin-Registry。主仓库拼写按用户指定，不自动改成 Tsukimi。

## 风险与边界

- 工作区尚无 HEAD；全部现有文件保留。未提交、推送、打标签或公开发行。
- 本机 pnpm 启动器版本 11.3.0，项目要求 11.25.0；自动选择版本时报 SQLite 打开失败。先定位，验证命令不能假报通过。
- 本轮 GitHub API 查询因 api.github.com DNS 解析失败，尚未确认远端内容及默认分支；本地实现不依赖网络查询成功。
- 系统修改、真实账号和生产密钥分别需要对应运行环境；不能以测试身份代替生产身份。
- 安全执行、账号及其余未实现能力仍须真实实现与验证。本轮记录不是 Release Ready 声明。
- 用户后续明确授权先为小范围伙伴发布 `0.0.1` 测试预发行版。本次专用 workflow 仍要求全套 CI/候选检查成功，不调用完整稳定版生产签名/证据渠道；预发行说明清楚列出未完成能力和风险。

## 已实现的增量

- Windows 固定工具链 CI、独立 Desktop workspace、IPC/WebView 冒烟入口、Rust/npm 在线审计 job 和报告；候选工作流依赖全部检查成功。跨平台 recipes 保留手动入口。
- 干净提交候选、正式 Vue 资源清单、静态 CRT/路径重映射、独立 PE、固定摘要的 NSIS 工具、许可原文缺失阻断、NSIS/ZIP/SBOM/源码/校验和。修复 NSIS 的 release 开关被目录变量覆盖；测试模式仍跳过 WebView 安装，发行模式提供 Bootstrapper。
- 标签不重建程序：核对同提交已有候选和独立 Ed25519 验收，先草稿上传、再公开，拒绝覆盖已有 Release。Pages 用独立更新私钥签署 21 天索引，每周续签；Desktop 限定 GitHub 仓库/版本/载荷和重定向域名，继续核验签名、大小、摘要。
- 根 GPL-3.0-only、产品 manifests 许可与准确仓库地址；源码归档排除历史机器证据但保留构建输入。未创建生产密钥、远端设置或正式 Registry。
- 主导航收敛、工具页、任务抽屉、实例常用/更多页签、快速开始、页面/弹窗/抽屉动画、持久动画开关、尊重 reduced-motion、共享焦点/键盘管理。
- 创建页使用结构化真实计划摘要、折叠技术明细、输入变更失效、过期拒绝、防重复提交；默认准备已审环境，Bridge 仍需选中，启动仍需主动操作。导入保留原项目、已有环境及配置失败后的重试。
- task store 和观察延迟提取；workspace/连接 bootstrap 的迟到响应、引导/创建/导入/实例操作按主机、会话及页面生命周期清理。中止观察不取消已受理任务。
- `Capabilities.frameworkRequirements` 可选只读增量来自安装器同一份 `framework_info`。同步 OpenAPI、SDK/types、开发 Mock、显式冻结和真实 Service 分发测试：39 契约、280 DTO、139 操作。

## 实际验证（2026-12-10）

| 命令/范围 | 结果与边界 |
| --- | --- |
| 缓存 pnpm 11.25.0 + target/dev-bin 临时 shim | 嵌套命令可运行。仅修改当前进程 PATH，无全局安装/系统 PATH 变更；原全局启动器仍失败。 |
| `pnpm lint` / `pnpm typecheck` | 通过；导航测试 fixture 的 lint/functional-route 问题修复后重验。 |
| `pnpm --filter @tsukimi/frontend test` | **52/52**，15 文件；主机迟到响应、计划失效/过期、监听清理、嵌套焦点和导航生命周期。不是原生 WebView 实跑。 |
| `pnpm build` | 通过；39 契约/280 DTO/139 操作无漂移、TS workspace、Bridge 和正式 Vite 产物。 |
| `node --test tests/phase10/*.test.mjs` | **7/7**；完整性、签名、证据缺失、路径拒绝及更新签名。测试密钥/载荷/证据不代表产品验收。 |
| `python -B -X utf8 tests/phase10/release-packaging.test.py` | **2/2**；ZIP 许可/格式/危险成员、NSIS 两种 overlay。不代表安装器编译/安装通过。 |
| 主 workspace fmt / 全 targets/features Clippy | 通过。使用 `+stable`，实际 `rustc 1.100.0 (0ef1bc386 2026-11-09)` 与 pin 一致；命名 toolchain 写 rustup tmp 被拒绝，未修改全局工具链。CI 安装命名 pin。 |
| Service all-features lib tests | **7/7**，真实 SQLite/Service 分发，含框架要求与权限。 |
| Desktop fmt / 全 targets/features Clippy / 默认 tests | 通过；**6 passed / 1 ignored**（双真实 HTTPS owner 需独立 fixture）。修复 test module 位置后重验。 |
| YAML / PowerShell | 4 个新 workflow + Dependabot 可解析；两个构建脚本语法通过。未做 GitHub 远端执行。 |
| 全 Node（同轮前序） | **78 passed / 15 failed / 1 skipped**。HTTP 回环和 Bridge/Guoba fixture 连接失败；live-owner 未配置。全量不标通过。 |
| 全 Rust workspace all-features（同轮前序） | **9 target 失败**：CLI manager_update；core bridge_transport/engine；framework lib/project_files；local lib；network lib；runtime lib；supervisor native。代表错误 Win32 5 / Winsock 10013，含 IPC、loopback 和硬链接。未删除测试、放宽 ACL 或伪装通过。 |
| 独立 Node TCP 探针 | `127.0.0.1` connect 返回 **EACCES**。证明当前会话通信限制，不据此断言每一项未逐查失败均与产品无关。 |
| GitHub 查询 | API DNS 失败；远端分支/设置/工作流及 Registry 未确认。 |
| 候选/原生 UI/安装 | 本轮未生成可发布候选：无 HEAD，无法绑定受审提交；网络/IPC 受限。未新增原生 GUI、账号、安装/升级/卸载 PASS；旧 R5 制品未替换。 |

## 全功能首发尚未完成

本次完成的是发布基础设施、部分前端架构/流程和缺陷修复，**不是全部后端规划的实现**。

| PRD | 剩余工程/验收 |
| --- | --- |
| TS-001～007、017 | 自定义托管根、系统安装、字体/FFmpeg、代理凭据/机器人注入；干净机双框架冷装与完整依赖/健康路径。 |
| TS-008～014 | Windows 导入/多实例/进程/终端矩阵；框架更新/回滚未实现，故障及长期后台实证不足。 |
| TS-015 | Miao native、TRSS ICQQ、OneBot v11、QQBot、QQGuild、Telegram、Discord、KOOK 生产登录适配与授权测试账号。终端提示/无账号加载不算登录完成。 |
| TS-016、018～024 | Registry 生产信任和部署、AOF/外部库、LevelDB 安全访问、加密备份及异机恢复仍有缺口。 |
| TS-025～027、034 | IANA/DST、持久远端凭据/系统凭据库、多用户/第二 Windows 身份安全边界。 |
| TS-029～031、033 | 原生选择器/自启、全页键盘/DPI/动效、干净 Win10/11 安装/升级/卸载保留、WebView2 缺失、跨卷迁移、生产更新回滚。 |
| TS-035 | 在线公告解决、原始许可和再发行审查、实际候选签名验收及远端 Actions 成功记录。 |
| TS-036 | AppContainer/LPAC/WFP 实际隔离执行器未实现；文件/进程/IPv4/IPv6 能力继续 unsupported 并阻止执行。 |
| TS-032 | 非 Windows 继续按原生证据单独声明，不将交叉编译算支持。 |

顺序：补齐功能/安全/许可 → 可通信的隔离 Windows 全量检查 → 提交受审源代码 → 配置公开信任和签名环境 → 候选 → 干净机/真实账号验收 → 签名回执 → 同提交标签自动发布。[操作说明](../WINDOWS_RELEASE.md) · [ADR 0026](../decisions/0026-windows-release-and-navigation.md)。
