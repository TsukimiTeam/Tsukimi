# Tsukimi（月见）长期开发规范

本规范适用于整个仓库。产品基线为 [项目总纲](docs/planning/prompts/00-项目总纲.md)。每次开工先读本文件、[产品需求与追踪表](docs/PRD.md)、[架构](docs/ARCHITECTURE.md)、[开发状态](docs/DEVELOPMENT_STATUS.md)、上一阶段的 `docs/acceptance/phase-XX.md` 和本阶段提示词。执行 `git status --short --branch`，保留已有文件和用户修改。先登记计划、依赖、风险，再执行验证。阶段 00 无上一阶段。阶段结束等待用户发出下一阶段指令。

## 职责与技术栈

- 对用户使用 Tsukimi（月见），工程标识使用 `tsukimi`。Desktop、Daemon、Server 的二进制分别为 `tsukimi-desktop`、`tsukimi-daemon`、`tsukimi-server`，可选 CLI 为 `tsukimi`。按打包平台约束统一命名。
- Daemon 唯一拥有业务状态和机器人进程。Tauri 2 只负责桌面壳与 OS UI。Linux Headless Server 使用同一管理引擎并内嵌静态前端。核心 crate 不依赖 Tauri、GTK、WebKitGTK。运行 Headless 管理器不要求 Node。
- 使用 Rust stable、Tokio、Axum、Serde、SQLite/SQLx、reqwest+rustls、tracing、Cargo Workspace；更换 SQLx 需要 ADR。前端采用 Vue 3、TypeScript、Vite、xterm.js、pnpm Workspace。前端 Agent 决定组件库和设计系统，保证可访问性。提交实际验证的版本与锁文件，按实际复杂度拆包。
- 桌面和 Web 共享 OpenAPI、JSON Schema、生成的 TS SDK 和业务实现。插件、框架、运行环境、数据库通过 provider/adapter 和 capability registry 接入。按能力启用 UI。标识使用英文，界面资源同时支持简体中文与英文。
- Windows 数据库默认使用 Yunzai-Bot.com 推荐的 `redis-windows/redis-windows` 社区构建。Linux 和 macOS 优先 Valkey；声明架构回退须有产物和测试证据。排除 Docker、容器管理和容器运行模式；WSL 非前置条件。

## 安全与数据

- 默认使用当前用户权限。未经明确授权，禁止修改系统 PATH、注册系统服务、全局安装软件、提升权限、关闭 TLS/沙箱/安全软件、删除用户数据、发布、推送、创建外部仓库或覆盖用户提交。只在专用临时目录和回环端口验证，不在用户的生产 Yunzai 项目运行破坏性测试。
- 普通运行模式中的第三方插件、配置模块和安装脚本可执行当前用户权限范围内的代码。安全隔离模式必须由原生或虚拟机执行后端落实文件、进程和网络边界，完成平台验证后按能力开放，未就绪时阻止执行。授权应指明动作和对象。基础管理独立于 Bridge。禁止 `eval`、任意 RPC 和任意 shell API，交互式终端独立鉴权。
- 本地和远程 transport 均鉴权。桌面优先当前用户 ACL 的 Windows Named Pipe 或权限受限 Unix socket。loopback HTTP 必须具备本地鉴权、Host/Origin 限制、CSRF 与 DNS rebinding 防护。协议版本、单实例、重连、事件续订与重新同步均为契约。
- 文件访问检查穿越、符号链接和重解析点，包括打开与使用之间的竞争。解压限制条数、展开大小和可用空间，下载验证来源与完整性。凭证与普通配置分离。日志和诊断脱敏。长任务可取消、有超时，并发操作加锁，重试幂等，持久化使用事务或补偿，清理自有资源。
- 管理器数据、运行环境、实例、数据库、缓存、日志、备份分目录。安装版使用平台用户目录并支持自定义，避免写入 Program Files。便携版用 marker 和相对路径迁移。升级兼容旧数据并有 schema migration；卸载默认保留实例、数据库、备份，只有用户明确选择才删除。

## 证据与阶段验收

- 逐项维护 `docs/PRD.md` 中的需求 ID、阶段、API/capability、测试与状态。尚未实现的能力标记 `planned`、`unsupported` 或 `blocked` 并在产品中可见降级。生产代码不可使用开发 mock。禁止用空 handler、TODO、固定数据、虚构地址或哈希、模拟登录/进度/测试通过替代功能。
- 外部契约变动同步更新 OpenAPI、Schema、SDK、开发 Mock、文档与契约测试。固定上游 commit/tag，记录许可、查询日期、校验与实测平台。每个组件、运行库和归档分别审核再发行权限。
- 各阶段运行适用的 `cargo fmt --all -- --check`、`cargo clippy`（指明 targets/features）、`cargo test`、`pnpm lint`、`pnpm typecheck`、`pnpm test`、`pnpm build`。记录命令、结果及跳过原因。不得删除有效测试或添加无依据的 `allow`。跨平台用原生 CI 和实机冒烟，按证据发布支持矩阵。
- 更新 `docs/DEVELOPMENT_STATUS.md`、`docs/decisions/`、`docs/acceptance/phase-XX.md`。区分已运行、源码核查、设计决定与阻塞。未能验证须记录原因、影响、可复现命令/环境、预期判据；发现前阶段缺陷优先修复。阶段 00 只允许独立验证、设计和文档。

## v1 契约与前端交接

- 先读 [前端交接](docs/FRONTEND_HANDOFF.md) 与 [能力矩阵](docs/GUI_CAPABILITIES.md)。正式前端、组件、i18n 与 UI 测试归前端负责人，Rust、Bridge、`schemas/**`、生成的 SDK/types/Mock 契约归后端负责人。未经协调，不更改彼此的业务或生成边界。
- 接口改变提出请求/响应、权限、错误/事件、客户端兼容和验收说明，由后端同步契约、生成物、Mock、文档及真实回归。`pnpm generate` 不能更新冻结；评审后显式 `pnpm contracts:freeze`，`pnpm contracts:check` 与 CI 检验漂移。见 [ADR 0010](docs/decisions/0010-v1-handoff.md)。
- Phase 10 由集成负责人协调必要的前后端修改，保留前端设计系统。发行版 Desktop 与启用 `headless` 的 Server 都应先构建 `apps/frontend/dist`，禁止嵌入历史开发页或依赖 Vite 运行；参见 [Phase 10 进度](docs/PHASE10_PROGRESS.md)。
- 安装计划准备源码、冻结依赖、原生补件或 Bridge 不等于框架已通过启动及健康检查。打包、静态载荷校验、原生运行、安装/升级/卸载分别记录；发布结论依据[逐平台门禁](docs/PLATFORM_COMPATIBILITY.md)。
- Windows x64 发行候选使用[发行指南](docs/RELEASE_GUIDE.md)的路径重映射与本机敏感标记扫描，原生试验按二进制摘要记录。签名激活探活使用独立私有数据根，禁止拿用户已迁移业务库测试回退。
