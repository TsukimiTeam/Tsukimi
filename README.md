# Tsukimi（月见）

面向 Yunzai 的跨平台管理器。**Phase 10 已产出 Windows x64 测试制品，尚不可正式发行。** Desktop 和独立 Server 均嵌入正式 Vue，默认回环。开发机已实跑两真实默认入口、独立 Redis、受管浏览器、Bridge 和关闭 GUI 后接管；Miao 从已审固定项目导入后验证，在线冷装和真实账号仍待验。已验证停止态项目与私有 Redis 快照恢复。NSIS 安装器只核验载荷。

[构建与联调](docs/BUILD.md) · [Phase 10 验收](docs/acceptance/phase-10.md) · [发行门槛及测试制品](docs/RELEASE_READINESS.md) · [测试用户指南](docs/USER_GUIDE.md) · [开发规范](AGENTS.md) · [需求追踪](docs/PRD.md) · [架构](docs/ARCHITECTURE.md) · [当前状态](docs/DEVELOPMENT_STATUS.md) · [API 与 SDK](docs/API.md) · [前端交接](docs/FRONTEND_HANDOFF.md)

本目录是 Tsukimi 本体的 Git 根目录。维护者插件库位于同级的独立仓库 `Tsukimi-Plugin-Registry`。本机构建只需要本体仓库。安装反代与恶意插件通报的配置见[测试用户指南](docs/USER_GUIDE.md#github-安装反代与插件防护)。

## 开发构建

实际验证版本：Rust **1.100.0**、Node **24.6.0**、pnpm **11.25.0**。工具版本与依赖分别固定在 `rust-toolchain.toml`、`.node-version`、`package.json` 和 Cargo/pnpm 锁文件。本机已有 `stable` 恰为 1.100.0，故验收记录使用 `cargo +stable`；其他环境应使用仓库锁定工具链。构建命令不会安装系统服务、修改 PATH 或配置 WSL。

```text
pnpm install --frozen-lockfile --ignore-scripts
pnpm build
cargo build --locked --workspace
cargo build --locked --manifest-path apps/desktop/Cargo.toml
```

桌面构建需要目标平台的 Tauri/WebView 前置依赖；[桌面说明](apps/desktop/README.md) 包含开发运行与真实 WebView 冒烟方法。桌面 workspace 独立，核心和 Headless 无 Tauri/GTK/WebKit 依赖。启用 Headless 构建仍需先执行 `pnpm build`；**运行**已构建的 Server 不需要 Node/pnpm：

```text
cargo build --locked -p tsukimi-server --no-default-features --features headless
```

## 运行

从仓库根可启动内存 Mock 或真实回环 Server：

```powershell
pnpm dev:mock local
python -B -X utf8 scripts/dev-owner.py web
```

访问终端公布的回环 origin 打开正式界面。选择首次设置，复制启动终端显示的一次性代码（15 分钟内有效，仅可使用一次）；后台运行或 stdout/stderr 都重定向时仍可从私有根 `bootstrap.secret` 获取，按 [构建联调](docs/BUILD.md#本地联调) 初始化测试会话。认证后刷新可以恢复同源会话。业务请求均鉴权；Mock 不访问真实 Server。

在另一终端用 `target/debug/tsukimi.exe health --data-dir <同一绝对路径>` 查询实际所有者。只需要 IPC 时运行 `tsukimi-daemon --data-dir <绝对路径>`。同一数据根只允许一个 Daemon 或独立 Server；CLI 只附着，Desktop 可启动同目录 daemon。Linux/macOS 二进制不带 `.exe`，原生运行状态以验收矩阵为准。

省略 `--data-dir` 时使用平台用户目录；同目录 `tsukimi.portable` marker 选择相对 `data/`。自定义路径必须为受当前用户保护的规范绝对路径。设置中的 runtime/project/data 路径是偏好，不会搬动现有文件。当前托管安装只允许默认 `runtimes/`；其他 runtimeRoot 返回 `CUSTOM_RUNTIME_ROOT_BLOCKED`，不会静默写入未授权目录。数据根、凭证与日志不应提交版本控制。

## 远程与发行

`tsukimi-server` 的非回环地址需要显式 `--host`、匹配监听端口的 `--https-origin` 和受当前用户保护的证书/密钥。只建议部署到受限可信网络或经过审核的隧道，不开启匿名公网访问，不关闭 TLS 验证。远程角色仅能按授权读取状态、订阅脱敏事件；经额外授权可列远端项目相对目录。没有远程操作进程、终端、写文件、数据库写入或安装入口。

[远程信任与部署](docs/decisions/0009-remote-and-distribution.md) · [Windows 桌面与测试 ZIP](apps/desktop/WINDOWS.md) · [Headless 部署](distribution/headless/README.md) · [管理器签名校验](distribution/manager-updates.md)。签名校验不安装、不替换二进制；除明确标记的本机测试制品外，不提供经过认证的发行物。

## 运行环境

Windows x64 已在中文与空格私有路径实际安装并复查 Node 24.14.1、MinGit 2.56.1.windows.2、pnpm 10.32.1、指定社区 redis-windows 8.12.1 MSYS2 和 Chrome for Testing 158.0.8127.107。此处是固定验收样本，不是自动更新政策。Redis 使用随包 DLL 直接前台运行，未注册服务；测试验证了鉴权、TCP 进程归属和 RDB 重启读回。浏览器保留沙箱默认设置并真实生成中文截图，不能据此宣称 OS 沙箱强度已认证。

`/api/v1/runtimes/plan` 展示实际归档、展开和安全空间预算，install/import/health/repair/uninstall/export 返回真实后台 taskId。多版本 generation、显式绑定继承、引用保护、校验失败、取消及事务失败恢复均有独立测试。system/custom 程序执行只允许当前用户鉴权 IPC，Web admin 不能执行任意本机路径；现有 CLI 仅提供 health，运行时操作通过同一 SDK/IPC 契约调用。

生产下载器使用 reqwest/rustls，固定可信摘要，支持来源策略、代理、三次总预算、强 ETag/Range 续传和缓存复验。管理器/机器人代理分别保存，凭证写入与机器人进程注入尚未完成；目录隔离不是恶意插件安全沙箱。严格便携不使用系统包管理器，允许兼容的现有系统字体/库；系统安装、自定义托管根、Noto/Fontconfig、Linux/macOS managed 产物仍显式降级，不能视为已经支持。

## 实例运维

数据库数据、备份、诊断和调度操作要求当前用户原生 IPC，回环 Web 管理员不能替代。本机也只浏览正在运行的自有 Redis；不会操作外部/共享库。SQLite 只读浏览，在线快照保存已提交的 WAL 数据；恢复至同实例的空路径，绝不默认覆盖。快照在私有目录保存，但行内可能有敏感数据且默认未加密。LevelDB 只检查锁，不打开数据库。调度由 owner 执行，不依赖界面打开；每日规则使用固定 UTC 偏移，不自动转换夏令时。见 [运维契约](docs/API.md#phase-06-数据库监控备份与诊断)。

## 验证

实例控制只允许当前用户鉴权 IPC，Web 管理员不能执行本机项目、读取项目文件内容或输入终端命令。只读导入不安装依赖、不改框架核心、不重置 Git。`instances/install` 默认仅检出；Windows x64 可明确选择为新项目执行两个固定框架的冻结依赖安装，禁用脚本。结果明确 `complete=false`；未验证的框架默认启动返回 `FRAMEWORK_START_NOT_VERIFIED`。显式授权项目 JS 入口可使用生产 supervisor，但隔离进程夹具不是完整 Yunzai 运行证据。

每次启动持有运行时租约、独立 session 与进程创建身份。正常停止先回收实例树，再关闭自有数据库并保存 RDB；共享/外部数据库不由管理器关闭。未知进程回收状态保留引用并阻止再次启动。终端输入先保存 `unknown` 收据再尝试一次排队，同幂等键不重放；`queued` 不代表应用已执行。细则见 [实例生命周期 ADR](docs/decisions/0006-instances-lifecycle.md)。

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
pnpm lint
pnpm typecheck
pnpm test
pnpm build
cargo build --locked --workspace --features dev-probes
python -B -X utf8 tests/phase01/e2e.py --sdk-script tests/phase01/sdk-live.mjs
```

最后两条以自建临时目录、回环端口和真实进程验证设置持久化、认证、取消/重试、异常退出恢复及 SDK。测试任务还必须在启动时启用 `--enable-test-tasks`，只进行受限 SHA-256 运算；默认运行不开放此能力。开发 Mock 单独放在 `packages/mock`，生产客户端没有 Mock 降级。

真实运行时验收另需经过签名和摘要验证的归档缓存；[清单审核与准备](manifests/runtimes/README.md)说明来源和权限。Windows 命令不安装系统软件，也不在用户生产项目运行：

```powershell
$env:TSUKIMI_RUNTIME_ARCHIVES = '<经过审核的专用归档缓存绝对路径>'
cargo test --locked -p tsukimi-runtime real_windows_archives_install_health_offline_and_rollback -- --ignored --nocapture
cargo build --locked --workspace
python -B -X utf8 tests/phase02/e2e.py --cache $env:TSUKIMI_RUNTIME_ARCHIVES --sdk-script tests/phase02/sdk-live.mjs
```

CI 配置已更新，本轮未触发远程运行或发布。实际命令、通过、失败及缺少的环境见 [Phase 10 集成报告](docs/INTEGRATION_TEST_REPORT.md)。

## 源码与许可证

Windows 首发正在准备：已接入检查、候选构建、签名验收、版本标签发布和构建附件。项目当前仍未达到完整首发门槛；使用前请查阅 [当前验证与缺口](docs/internal/windows-first-release.md)。维护者配置及操作见 [Windows 发行流程](docs/WINDOWS_RELEASE.md)。

本项目采用 [GNU GPL v3.0 only](LICENSE)。第三方组件各自遵循原许可证，详见随包 NOTICE 和 THIRD-PARTY-LICENSES。源码仓库为 https://github.com/TsukimiTeam/Tsukim；维护者插件库为 https://github.com/TsukimiTeam/Tsukimi-Plugin-Registry。
