# Phase 05 验收：插件依赖与锅巴配置

2026-12-08，Windows x64 普通用户，**partial**。未进入 Phase 06。只使用固定上游源码、私有隔离目录、受信运行时和回环端口；没有执行用户生产项目、账号登录、发布、注册服务或修改系统环境。Phase 04 的验收回填和本次前置回归分开记录，见 [Phase 04](phase-04.md)。

## 已有实际证据

| 核查 | 结果 | 证据 |
| --- | --- | --- |
| 前置 Bridge | 生产部署、原生 IPC、版本/撤销、无 Bridge 的管理回归 exit 0；两固定上游 Node/Redis 启动、认证重连、原生加载器、TRSS 实际退出意图通过 1 项 | [生产 API](../evidence/phase-05/phase04-api-regression.log)、[两框架](../evidence/phase-05/phase04-upstream-nonce-recheck.log) |
| 插件 | 真实 HTTPS Git 安装 `planet-plugin` 两固定提交，升级、回滚、停用、启用、保留式卸载；同名/dirty 拒绝。两份实际 loader 只在启用后发现；不是执行插件入口。1 项原生综合测试通过 | [复现与许可](../evidence/phase-05/plugins-native.md)、[日志](../evidence/phase-05/plugins-native-fourth.log) |
| 依赖 | 3 项只读检查与 2 项原生检查通过。真实 Node/pnpm 及官方 `is-number@7.0.0` 完成根/workspace/独立插件冻结安装，锁不改，脚本不跑；篡改摘要、缺包、过期计划拒绝，发布前取消保留旧状态后重试成功 | [复现与边界](../evidence/phase-05/dependencies.md)、[原生](../evidence/phase-05/dependency-native-final.log) |
| 生产插件/依赖 API | 在线根 + 离线 workspace/插件及三种纯离线 scope 两轮均 exit 0；已绑定 Node 实际加载包，重开后计划与收据有效，幂等且拒绝覆盖外部改动；实际插件 install/disable/enable/uninstall，Web/私有任务拒绝，19 + 7 个真实响应校验 | [复现](../evidence/phase-05/project-api.md)、[在线](../evidence/phase-05/project-api-third.log)、[离线](../evidence/phase-05/project-api-offline-recheck.log)、[最终契约回检](../evidence/phase-05/project-schema-final.log) |
| 离线编辑 | 2 项实际磁盘/SQLite 定向测试通过：BOM/CRLF、注释/未知字段、危险 YAML 和非法 JSON/TOML、SHA 冲突、备份、恢复、审计失败补偿及 Web/敏感确认拒绝 | [真实文件测试](../evidence/phase-05/core-offline-third.log) |
| 生产本体配置 | 两套固定真实源码中的默认/覆盖读取、敏感遮蔽和重启建议；无 Bridge、无框架启动，真实生产 YAML API 读写恢复和外部冲突保留，退出 0 | [复现](../evidence/phase-05/profile-owner.md)、[真实日志](../evidence/phase-05/profile-owner-first.log) |
| Guoba 真实模块 | 原版、TRSS fork、miao-plugin 的真实 `supportGuoba`、实际读/写、文件读回，3/3；对端是专用回环测试 peer，**不等同于生产 owner API** | [源码与许可审计](../evidence/phase-05/guoba-audit.md)、[原生 Node 24.14.1](../evidence/phase-05/guoba-upstream-final.log) |
| 生产 Guoba API | exit 0：真实 Rust owner、托管 Node、固定 TRSS 模块宿主和原版 `Guoba-Plugin` 1.4.2，读取 11 项，实际保存 `base.loginInGroup` 并从 YAML 读回；受控动态 fixture 验证 resolve、敏感确认、源码变化拒绝及离线降级 | [原生 owner 日志](../evidence/phase-05/guoba-native-final.log)、[运行命令](../evidence/phase-05/guoba-audit.md#生产-owner-验证)；模块宿主不等于完整框架启动/Guoba Web 或账号登录 |
| Guoba/契约 | 实际 fixture 调用异步/动态/上下文回调、错误降级、授权和掩码；坏帧拒绝、旧 `welcome` 重放拒绝。严格 Ajv、SDK/types/Mock/Schema 无漂移（156 DTO、79 操作） | [JS 全套](../evidence/phase-05/js-checks-final.log)、[表单交接](../GUOBA_SCHEMA.md) |
| Rust/JS | fmt、全 workspace 所有 targets/features 严格 Clippy 和默认构建通过；Rust **125 passed / 0 failed / 18 ignored**；JS **55 passed / 0 failed**，lint/typecheck/test/build 通过 | [fmt](../evidence/phase-05/workspace-fmt-final.log)、[Clippy](../evidence/phase-05/workspace-clippy-final.log)、[Rust 套件](../evidence/phase-05/workspace-tests-first.log)、[默认构建](../evidence/phase-05/workspace-build-final.log) |

常规 Rust ignored 含显式原生入口、child fixture 和已有阻塞的 Miao handoff，不把忽略算通过。本阶段相关的插件、两项依赖及真实两框架 Bridge 原生项按上表单独执行。[Windows Headless feature 检查](../evidence/phase-05/headless-check.log) exit 0，不是 Linux 原生验证；此轮没有 GUI/跨平台冒烟或远程 CI 结果。

## 初次失败与回归方法

- OpenAPI 初版使用多类型 `type` 被严格 Ajv 拒绝；改为 `anyOf`，未放宽检查。Clippy 首次拒绝过宽的计划枚举，改用 `Box<PluginPlan>`。配置编译首次因锁尚未同步、依赖实现未落盘失败，随后完成锁与实现，均保留原始日志。
- pnpm 11 首次计划自动重装 modules 目录时因无 TTY 中止。复跑仅在当前测试命令设 `pnpm_config_verify_deps_before_run=false`，使用已有锁定依赖执行各脚本；未批准删除目录、未重装或修改系统配置。
- Git 双硬链接、初次 loader 缺必要 Miao 文件和 pnpm CLI 不支持的选项均以修正试验准备或真实 API 行为解决，不放宽路径和锁保护。逐条失败见[插件证据](../evidence/phase-05/plugins-native.md)与[依赖证据](../evidence/phase-05/dependencies.md)。
- 项目 API 首两轮把 `LOCAL_AUTHORIZATION_REQUIRED`、`not_observed` 误判为测试断言失败；确认实际返回契约后修复断言并保留[首轮](../evidence/phase-05/project-api-first.log)和[次轮](../evidence/phase-05/project-api-second.log)。
- 纯离线首轮拒绝错误的缓存摘要；恢复同一官方固定归档后重验成功，没有跳过摘要或联网回退。详见[项目 API 复现](../evidence/phase-05/project-api.md)。
- 真实 TRSS 模块宿主初次在没有用户配置目录时调用上游 `fs.cpSync` 递归复制，Windows 上原生退出 `0xC0000409`。无 Bridge 控制试验亦复现；只在自建试验副本预建空目录，走原上游逐文件初始化分支后复跑成功。未改框架代码；从空目录完整冷启动仍不能标通过。[定位日志](../evidence/phase-05/guoba-native-config-bootstrap-probes.log)
- 最终 JS 的五个 `pnpm` 检查均 exit 0，但独立生产结果校验首次误用相对输入路径；按脚本要求传绝对路径后 [19 个真实响应通过](../evidence/phase-05/project-schema-final.log)。

```powershell
cargo +stable fmt --all -- --check
cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo +stable test --locked --offline --workspace --all-features
cargo +stable build --locked --offline --workspace
pnpm contracts:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
```

仓库工具为 Rust stable 1.100.0 / Node 24.6.0 / pnpm 11.25.0；生产托管 Node 24.14.1 / pnpm 10.32.1 / MinGit 与 redis-windows 固定版本来源见 [Phase 02](phase-02.md)。Guoba 真实模块独立测试按[上游准备](../evidence/phase-05/guoba-audit.md)执行；生产 E2E 用已验固定源码和归档缓存，不接受用户现有项目。

## 未完成项、影响与复验门槛

| 能力 | 当前限制与影响 | 下一次复验判据 |
| --- | --- | --- |
| 市场与插件管理 | 未开放远端/自定义索引、自定义 repo、热切换、非托管插件接管、桌面打开目录或彻底删除。目录与真实加载分开，缺观测为 `not_observed` | 确认索引来源、许可和风险字段，验证缓存与用户逐项目授权；按原生 loader 测试停机/运行态和 dirty 保护，不隐式启用脚本 |
| 依赖策略 | 仅经审核的 Windows 同卷、无预有 `node_modules` 安装和自己的收据幂等。无指定包增删更新/重锁、缓存清理、实例代理/自定义 registry、native addon 构建或完整框架安装 | 在专用新项目验证每个 manager/锁、代理/registry、自有/外部模块更新与故障恢复；单独授权脚本，检查 ABI 及 Node 切换，不覆盖现目录 |
| 配置 | 本体字段只覆盖已固定框架的子集；文件只支持已有受限 8 KiB UTF-8 文本，不承诺 YAML round-trip 序列化、未知框架热更新或字段级写入 | 固定真实上游样本逐字段对照默认/覆盖与生效时机；在崩溃恢复前按当前 SHA 和私有归档核对，不能把 SQLite 结果当跨介质事务 |
| Guoba 与账号 | 不支持任意自定义控件/JS/通用 RPC。回调在目标进程权限内，不提供任意插件副作用的通用备份或事务。超时后可能继续，不能自动重试、取消或回滚。无真实平台账号认证 | 新插件先审 source pin 和依赖，使用真实插件及单独授权的隔离账号/项目，核对保存后的磁盘、可回读状态、敏感值与 stale 处理 |
| 平台/分发 | Linux/macOS/ARM 原生、第二 Windows 身份、Valkey、生产签名、再发行和逐组件 SBOM/NOTICE 仍阻塞；当前任何插件归档均不自动再发行 | 需目标系统原生普通用户 runner、第二测试身份、已审原生归档和签名/许可授权；不使用 Docker 或 WSL 代替原生测试 |

Phase 06 前置条件：用户明确授权；保留实际实例标识、私有 runtime/数据库目录、运维互斥与权限边界；先在隔离目录验证备份不泄露凭证、失败可恢复、各数据库所有权与一致性。当前阶段到此停止。
