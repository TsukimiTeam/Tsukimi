# Phase 01 验收：基础架构与契约

日期：2026-12-07 至 2026-12-08（Asia/Shanghai），Windows x64，当前普通用户。范围限 Phase 01。此前 Phase 00 的平台、许可与完整框架验证阻塞仍然有效；本轮没有安装环境 provider、启动用户机器人、注册系统服务、修改系统 PATH、使用容器、发布或提交 Git。

**Phase 01 开发与本机验收完成，有条件通过。** Windows Server/Daemon、SQLite、任务/事件、鉴权、生成 SDK 与真实 Tauri WebView 均已有进程证据。Linux/macOS/第二 Windows 身份未获原生运行验证；CI 文件不计为 CI 通过。本轮停在 01，不声明生产发行或全平台支持。

## 前置核查与交付

开工检查了无提交 `master`、未跟踪的既有规划/探针，保留原文件和用户修改；完整读取总纲、01 提示词、长期规范、PRD、架构、开发状态和 00 验收。Phase 00 证据检查确认 35 项需求、88 个当时本地链接、7 项模块、1 项 stdin 和 2 条真实 TRSS 指令记录。它是已有证据一致性检查，不是再次下载或重跑所有上游软件。前序第二身份和 Unix 实机阻塞按下文保留。

| 交付 | 实际实现与边界 |
| --- | --- |
| [Cargo workspace](../../Cargo.toml)、[pnpm workspace](../../pnpm-workspace.yaml) | 实测 Rust 1.100.0 / Node 24.6.0 / pnpm 11.25.0；锁文件、lint、测试与严格类型检查。核心按实际功能拆为 core/local/service；Tauri 独立 workspace/锁文件 |
| [Daemon](../../apps/daemon/)、[Server](../../apps/server/)、[CLI](../../apps/cli/) | 两种服务复用一个引擎；先取得数据根独占锁再打开 SQLite；CLI 通过受认证 IPC 查询，不直接打开数据库 |
| [本地 transport](../../crates/local/) | 当前 SID 私有 DACL/Named Pipe；Unix socket/0700/0600 的实现与原生 CI 待验。随机发现凭证、帧/超时限制、协议主版本、单 owner、同目录 daemon 启动；不向 renderer 交出秘密 |
| [最小 Tauri 2 壳](../../apps/desktop/) | 双语开发页、共享 SDK transport、唯一受限 `api_request`；窗口与 daemon 解耦。正式 Vue UI、托盘、自启与安装包不在本阶段 |
| [SQLite 与配置](../../crates/core/) | WAL、单 writer、事务、3 个校验和 migration、升级前一致备份、全局设置/实例覆盖、路径偏好与便携根迁移；独立实例 desired/observed/Bridge 维度。环境、运行会话、统计已有基础表，尚无相应产品能力 |
| [安全 Web](../../crates/service/) | 仅 IPv4 loopback；Host/Origin、JSON/CSRF、认证 WS、版本校验、请求 ID、统一错误；一次性 15 分钟初始化；带盐 Argon2id；内存会话一小时过期/注销/重启失效；viewer 降权 |
| [真实任务](../../crates/core/src/tasks.rs) | 开发双门控 SHA-256 任务，真实已处理块数；全局并行 2、资源并行 1、持久锁、取消、新 attempt、崩溃后 interrupted、合法转换、事务审计。没有脚本/命令/路径执行接口；该 executor 不支持 pause |
| [契约](../../schemas/openapi.json) 与 [SDK](../../packages/sdk/) | OpenAPI 3.1，25 DTO、18 操作；从同一来源生成 TS types/SDK/Mock 表及事件/配置 Schema。Bridge Schema 标记 planned；没有生产 Bridge endpoint |
| [事件流](../../crates/service/src/web.rs) | 事务持久事件、单调 seq、一致快照、权限过滤和扫描游标；WS 64 条通知缓冲、100 条补读窗口、发送超时、resync；即时数据只含真实 uptime/会话计数和受控操作日志 |
| [原生 CI](../../.github/workflows/phase-01.yml) | Windows/Ubuntu/macOS 构建、检查、E2E、独立 Headless Cargo/PE/ELF/Mach-O 依赖检查；Linux 桌面库仅在临时 runner 配置。未运行远程 CI |

## 实际命令与结果

命令从仓库根执行。此机 `stable` 已是固定版本 1.100.0，因此使用 `+stable` 避免重复获取工具链。`--offline` 使用已经验证并锁定的依赖缓存。普通用户命令审批用于越过执行器对项目祖先目录和当前用户 DACL 的限制，没有操作系统提权或放宽生产权限。

| 命令 | 实际结果 | 原始证据 |
| --- | --- | --- |
| `cargo +stable fmt --all -- --check` | exit 0；无格式差异 | [最终检查](../evidence/phase-01/workspace-fmt.log)、[真实工具版本](../evidence/phase-01/toolchain.log) |
| `cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings` | exit 0，0 warning | [Clippy](../evidence/phase-01/workspace-clippy.log) |
| `cargo +stable test --locked --offline --workspace --all-features` | **26 passed，0 failed**：core 2 单元+16 集成，local 7，service 1；子进程重复输出不重复计数 | [完整输出](../evidence/phase-01/workspace-tests.log) |
| `cargo +stable build --locked --offline --workspace --features dev-probes` | exit 0，构建三个真实进程入口 | [构建](../evidence/phase-01/workspace-build.log) |
| `cargo +stable clippy --locked --offline -p tsukimi-daemon -p tsukimi-cli --no-default-features --all-targets -- -D warnings` | exit 0，验证不含 Web 的组合 | [Clippy](../evidence/phase-01/local-only-clippy.log) |
| `cargo +stable build --locked --offline -p tsukimi-server --no-default-features --features headless` | exit 0；Windows 原生 Server | [构建](../evidence/phase-01/headless-build.log) |
| `python -B -X utf8 tests/phase01/headless_deps.py --toolchain stable --bin target/debug/tsukimi-server.exe` | exit 0；审计实际选中 normal 依赖闭包与 PE imports，不含 GUI/Node 依赖 | [机器结果](../evidence/phase-01/headless-dependencies.json) |
| `pnpm contracts:check`、`pnpm lint`、`pnpm typecheck`、`pnpm test`、`pnpm build` | 固定 Node 24.6.0 / pnpm 11.25.0 下全部 exit 0；**14/14 JS 测试**。HTTP fixture 与真实 Rust E2E 分别统计 | [最终完整输出](../evidence/phase-01/sdk-pinned-node-final.log)、[版本与修正](../evidence/phase-01/sdk.md) |
| `python -B -X utf8 tests/phase01/e2e.py --sdk-script tests/phase01/sdk-live.mjs` | exit 0；完整真实进程/鉴权/持久化/任务/WS/SDK/清理全部通过；四项路径拒绝与中文偏好读回通过 | [冻结契约后原始输出](../evidence/phase-01/native-e2e-contract-frozen.log)、[路径回归](../evidence/phase-01/native-e2e-final.log)、[恢复默认产物](../evidence/phase-01/default-workspace-restored.log) |
| 默认构建的 `target/debug/tsukimi-server.exe --enable-test-tasks`（Python 子进程断言） | 预期 exit 1，实际在参数解析阶段拒绝；未打开端口或创建数据目录 | [门控结果](../evidence/phase-01/default-feature-gate.log) |
| `cargo +stable build/clippy/test --manifest-path apps/desktop/Cargo.toml --locked --offline`；Clippy 加 `--all-targets --all-features -- -D warnings` | 真实 Tauri 2.13.0 / tauri-build 2.8.0；build、Clippy、fmt exit 0；test exit 0 但 **0 tests**，不能代替 UI 冒烟 | [构建](../evidence/phase-01/agent-desktop-windows-build.log)、[Clippy](../evidence/phase-01/agent-desktop-windows-clippy.log)、[test](../evidence/phase-01/agent-desktop-windows-tests.log) |
| Desktop `dev-probes` 构建后 `python -B -X utf8 apps/desktop/tests/smoke.py apps/desktop/target/debug/tsukimi-desktop.exe target/debug/tsukimi-daemon.exe target/debug/tsukimi.exe` | **exit 0**，两轮真实 WebView→SDK→IPC 健康、GUI 正常关闭、daemon 存活、重新附着同一 discovery、CLI 200；清理重试 2 次后自建树已删除 | [最终原始输出](../evidence/phase-01/desktop-native-smoke-final.log)、[首次清理失败](../evidence/phase-01/desktop-native-smoke.log)、[恢复默认构建](../evidence/phase-01/desktop-native-default-restored-build.log) |
| Local/CLI `cargo +stable clippy ... --target x86_64-unknown-linux-musl --all-targets -- -D warnings` | exit 0，**仅交叉类型检查** | [输出](../evidence/phase-01/agent-local-linux-clippy.log) |
| Server `cargo ... check --target x86_64-unknown-linux-musl` | blocked：缺少 `x86_64-linux-musl-gcc` 编译 SQLite；未安装系统工具或改用容器 | [记录与复现](../evidence/phase-01/linux-cross.md) |
| `python -B -X utf8 tests/phase00/check_evidence.py` | 35 项需求、当前本地文档引用、既有 00 记录及 12 个 Python/5 个 JS 语法检查通过；不冒充上游软件重跑 | [收尾一致性](../evidence/phase-01/final-evidence-consistency.log) |

最终根 workspace 与桌面二进制均已恢复为默认 feature 构建，Server 保留 Headless 并关闭开发任务开关；重跑 E2E 前必须先顺序执行带 `dev-probes` 的 workspace build，避免不同 feature 构建同时覆盖同一产物。桌面 `--test-hidden` 同样仅在 `dev-probes` 构建中可用。

## 验收观察及 API 示例

真实 E2E 使用专属临时目录、中文路径、系统分配的回环端口及随机凭证，结束后临时根已清理。以下不是固定返回值或 Mock：

- 匿名 REST/WS 401，错误 Host/Origin 403，协议主版本错误 426；弱密码 422、认证 URL 参数 400、非 JSON 415、错误密码 401；初始化令牌成功后删除，再用返回 409。
- CLI 附着 Server，另一个 daemon 对同一数据根启动失败。设置写入、幂等重放、不同载荷冲突、CSRF 拒绝、viewer 写入/读取设置拒绝均成立。实际拒绝 `../escape`、`path//child`、`AUX`、UNC 根偏好，中文相对路径保存读回。实例登记后项目目录仍为空、observedState 仍为 unknown。
- 生成 SDK 对真实服务校验 **8 个响应**并独立验证匿名拒绝。运行任务真实计算、取消并重试 attempt=2，完成 256 块且产生 SHA-256；core 另用独立黄金摘要验证算法。
- WS 从旧 seq 续订；注销后旧连接关闭；超过 100 条补读窗口发 resync。强制杀死拥有活跃任务的 Server，再启动后配置/实例保留、旧 cookie 无效、任务为 interrupted；未启用测试模式拒绝新 probe。
- Core 真实 SQLite 测试覆盖升级前备份与恢复校验、未来版本拒绝、并发幂等仅提交一次、事件失败事务回滚、快照同一读事务、背景审计请求 ID、portable 迁移与硬链接拒绝。

登录后的浏览器使用同一生成 SDK（初始化、CSRF、错误体和完整 DTO 见 [API 文档](../API.md)）：

```ts
const client = new TsukimiClient(new HttpTransport({ baseUrl: location.origin }));
await client.login({ password });
const health = await client.health();
const before = await client.settings();
const saved = await client.updateSettings(
  { revision: before.revision, locale: "zh-CN", onboardingComplete: true },
  crypto.randomUUID(),
);
const snapshot = await client.snapshot();
```

等价业务路径为 `GET /api/v1/health`、`GET/PUT /api/v1/settings`、`GET /api/v1/snapshot`；写入要求会话、准确 Origin、JSON、CSRF 和幂等键。密码由本次用户输入，令牌不写 URL/日志/普通配置。桌面使用 `DesktopTransport(invoke)`，通过相同 DTO 查询；renderer 不持有发现凭证。01 桌面事件采用轮询，Web WS 的重新取得快照/订阅由客户端负责。

## 发现与修正

- 收尾扩展到 migration 3 后，原测试仍预期版本 2，已按实际迁移更新并验证旧 audit 行保留。便携目录重命名暴露 scheduler/SQLite 释放时序，增加停止确认及池关闭；并发测试改为等第三个真实任务进入运行态，保留互斥断言。全量 Rust 复跑通过。
- viewer 的实例详情/快照原本可能带出继承设置，统一投影为 `effectiveSettings=null`、`overrides={}`；REST 与真实 E2E 均验证。服务 dispatch 向事务与背景任务注入独立 requestId。
- OpenAPI 校验器兼容、pnpm 缓存位置和跨 feature 产物覆盖的问题及失败结果保留在 [SDK 证据](../evidence/phase-01/sdk.md)。生成契约校验未关闭，未删除有效断言。最终 E2E 串行构建后通过。
- 收尾审查发现路径偏好的 OpenAPI 约束宽于 Rust，导致开发 Mock 接受真实 API 拒绝的输入；增加共享 `RootPreference` Schema、平台条件说明、Mock 的显式 hostPlatform/UTF-8 字节校验及回归，真实 E2E 也验证四项拒绝和有效中文路径。
- 同步密码、实例名称/framework/projectPath 的 Unicode/UTF-8 字节、控制字符、空白名与主机绝对路径限制到 Mock；新增 3 项回归后共 14 项。一次增量运行实际使用宿主另一个已有 Node 24.22.3，保留其证据；主任务再显式用固定 Node 24.6.0 / pnpm 11.25.0 完整通过，未安装或切换系统工具。
- 隐藏 GUI 首两次执行审批超时，未启动进程；之后取得普通用户审批，观察到真实双轮 WebView 健康和存活。首次清理失败保留；修正为先核对自建临时根身份、再对 WebView 延迟退出的文件竞争有限重试，最终完整复跑 exit 0。没有全局终止 WebView；原遗留测试树也经核对后清理。
- 桌面内嵌 transport 与最终共享 SDK 构建产物作 SHA-256 相等检查，确认没有拷贝漂移，见 [产物核对](../evidence/phase-01/desktop-sdk-consistency.log)。

## 未完成项、风险与复验

| 项目 | 原因与影响 | 复现环境、命令与判据 |
| --- | --- | --- |
| Linux/macOS 原生、架构矩阵 | 当前仅 Windows x64；交叉检查不能证明 Unix socket、权限或 UI 行为 | 独立原生普通用户 runner，按 [CI](../../.github/workflows/phase-01.yml) 依次构建、测试与 E2E；Unix ACL/socket 测试通过，实际 ELF/Mach-O 无 GUI/Node；桌面另需真实会话冒烟。结果到位前不声明平台支持 |
| 第二 Windows 用户 IPC 拒绝 | 未提供已授权第二普通测试账号；现有 DACL 和错误凭证测试不能替代第二身份 | 身份 A 在私有临时根启动 daemon；身份 B 对该根执行 `tsukimi health --data-dir <A根>` 并直接连接 A 的 pipe；必须在目录/管道边界拒绝，A 仍能查询。不要放宽 ACL 或临时创建系统账号 |
| musl Server/原生 SQLite | 缺目标 C 编译器；不是独立无 C 依赖的 Phase 00 探针 | 在已配置 musl 工具链的原生 Linux runner 运行完整 Server 构建、依赖审计和 E2E；没有这些条件则保持 blocked |
| 自定义路径、安全文件操作 | 01 只解析偏好和注册路径；不移库、不递归管理用户项目。SQLite 由私有数据根保护，path-based open 不等同于防御同身份恶意进程的沙箱 | 后续任何读取、下载、解压、移动须用对应授权和打开时验证；新增重解析/竞争测试后开放。runtimeRoot/projectRoot/dataRoot 改动本轮不产生外部文件操作 |
| 长期运行与授权边界 | 事件/幂等/审计无保留期清理；快照上限 1000 项；管理员降权 viewer 不是多用户管理；认证失败只做内存限流，未持久化安全登录审计 | 02 继续有限单机任务；07 前补日志/审计保留、轮换、TLS、逐用户/实例授权及原生跨身份验收，不能提前开放远程监听 |
| 客户端/产品范围 | 最小开发页无正式向导；没有托盘、自动重连 UI、安装/下载器、Bridge、真实账号或运行统计采集器 | 对应能力维持 planned/unsupported；按 02–09 的独立授权与真实环境逐项实现。测试任务不代表产品功能 |
| 00 继承的来源与许可 | Valkey 官方归档校验/原生运行、Windows 逐组件再发行许可、框架完整生命周期和签名身份仍未闭环 | 按 [Phase 00](phase-00.md) 和 [可行性报告](../FEASIBILITY.md) 复现；Windows 数据库继续使用指定社区构建，Linux/macOS 优先 Valkey。未审核不捆绑、不发布 |

## Phase 02 前置条件与停止点

本阶段基础配置、认证 transport、真实任务/事件和 SDK 可供 02 承接。进入 02 仍须用户明确发出指令；本轮不实现网络/运行环境 provider。

02 开工先复跑本阶段进程 E2E，固定可信源/目标版本/校验及逐组件许可，按 Windows 指定 redis-windows、Linux/macOS 优先 Valkey 的约束设计。下载、解压、代理、取消/失败补偿需要新的真实测试和临时环境；保持生产目录不变。第二身份和跨平台未验收项继续列入门槛，不以当前 Windows 成功推断其他平台。
