# Tsukimi（月见）开发提示词套件

本套件用于两个 AI Agent 协作：Codex 负责 Rust 后端、Tauri 壳、Bridge、API 与 SDK，另一 Agent 负责正式前端。它是执行提示词，不是已经实现的程序。

## 怎么使用
1. 创建空目录 Tsukimi（或打开已有仓库），在 Codex 中将其设为工作目录。无需预装所有 Yunzai 运行环境；允许 Codex 在隔离测试目录使用必要的构建工具和网络访问，涉及系统安装/提权/真实数据/发布仍应单独批准。
2. 把本目录的提示词放到仓库外的独立目录，或者仓库内 docs/planning/prompts（由你决定）；先把 00-项目总纲.md 完整发给 Codex。它会建立长期约束、需求文档和技术验证。不要直接要求一次性完成全部功能。
3. 按顺序发送 01 到 08。每个阶段检查 docs/acceptance/phase-XX.md、DEVELOPMENT_STATUS.md、真实命令与测试；阻塞的核心功能先修复。对未能验证的 macOS/Linux 目标保留诚实状态。可在 01 契约稳定后提前让前端 Agent 做设计系统及 Mock 页面，但后端 API 冻结前不将其视为正式联调。
4. 将同一仓库（建议不同分支/worktree，避免并行覆盖）与 09-前端Agent正式提示词.md 交给前端 Agent。Codex 负责后端/契约，前端负责 UI；接口变更走契约同步。优先真实接口联调。
5. 前端完成后，把 10-最终联调与发行验收.md 交回 Codex。先验收、修复、构建、审计，再决定是否发行。不要因为 AI 说完成就直接发布。

| 顺序 | 执行者 | 阶段 |
|---|---|---|
| 00 | Codex | 总纲、AGENTS、PRD、技术 PoC |
| 01 | Codex | 基础架构、daemon、API 契约、任务、SDK |
| 02 | Codex | 环境安装、代理、镜像、redis-windows |
| 03 | Codex | Yunzai 安装导入、多实例、进程守护、终端 |
| 04 | Codex | Bridge、运行时、账号与适配器 |
| 05 | Codex | 插件、依赖、Guoba、YAML |
| 06 | Codex | 数据库、监控、备份迁移、诊断、计划任务 |
| 07 | Codex | 远程权限、Tauri、自动更新、跨平台发行基础 |
| 08 | Codex | 后端审计、修复、契约冻结、前端交接 |
| 09 | 前端 Agent | Vue 正式 UI、真实接口联调 |
| 10 | Codex | 最终联调、跨平台验收、发行准备 |

## 避免上下文丢失的续接提示词
每次开启新 Codex 会话时发送：

> 继续开发当前仓库 Tsukimi（月见）。先读取 AGENTS.md、docs/PRD.md、docs/ARCHITECTURE.md、docs/DEVELOPMENT_STATUS.md、最新 docs/acceptance/ 与本阶段提示词，检查 git status 以及真实代码。不要重复初始化，不覆盖已有用户改动，不把计划当成已完成。先验证前置依赖，再继续本阶段，完成测试、更新契约/SDK/文档及实际状态。遇到阻塞如实记录，并继续安全可验证的部分。不要跳到下一阶段。

## 通用返工提示词
> 暂停新增功能。请根据当前阶段验收报告、PRD、真实实现逐项核查未完成、失败和仅 Mock 的功能，复现问题、修复根因、添加回归测试、重新执行实际测试；同步 OpenAPI、SDK、Schema、Mock 及交接文档。禁止用跳过测试、伪造成功、硬编码结果或删除需求换取通过。输出剩余阻塞和证据。

## 已确定事项与尚需验证
- Windows 默认使用 Yunzai-Bot.com 文档推荐的 redis-windows/redis-windows；Linux/macOS 默认 Valkey。上游 Redis Windows 社区移植存在平台限制，必须验证路径、运行库、数据持久化、许可证和真实版本，不能硬编码示例资产。
- Docker 不在范围内；WSL 不作为 Windows 默认或强制依赖。
- 默认采用混合兼容安装策略、托管隔离运行、自动代理（验证 7890）、官方优先可镜像回退、网络错误共三次尝试、GUI 关闭默认托盘。用户可以更改，不自动修改系统。
- 技术架构及选型为开发目标，不是现成实现。尚待验证：Windows Redis ARM64、Linux 浏览器依赖与各发行版 ABI、Node 原生扩展、Guoba 动态 schema 兼容率、不同上游 commit 生命周期、macOS/Windows 签名及真实跨平台运行。版本、下载 URL、哈希、许可证由 Codex 在实际开发中核对。
