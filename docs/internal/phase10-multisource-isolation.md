# 多源市场与安全隔离

2026-12-10 开工。用户已确认在创建实例时选择运行模式，原生隔离优先并允许虚拟机后端，已有项目直接授权原目录。安全模式初始仅允许公网出站，额外目录默认只读。系统配置采用具体动作确认流程。

## 实施与验证安排

| 工作 | 依赖 | 验收判据 | 当前状态 |
| --- | --- | --- | --- |
| Registry v3 与多源身份 | 两个本地 Git 工作树、现有签名与继承校验 | 独立构建、v1/v2 兼容、逐源信任及多目标通报真实互操作 | 本机测试通过，生产信任材料未配置 |
| 市场合并与选源安装 | v3、现有固定目标计划和实例任务锁 | 选定来源绑定安装、更新及防护，跨源须重新审阅 | 已实现，在线 Git 切源端到端待验 |
| 隔离执行与权限 | 平台系统 API、受限辅助组件及原生环境 | 第三方代码执行前限制生效，失败阻断，文件与网络攻击夹具通过 | 执行器、网络网关和系统准备未实现 |
| 创建、导入、设置及契约 | 同一 owner、现有设计系统与生成器 | 双语、显式模式选择、停机变更、旧实例迁移、权限及漂移检查 | 策略读写和阻断回归通过，安全执行不可用 |
| 平台集成与证据 | 各架构原生主机、框架及运行库 | Miao/TRSS 生命周期、浏览器、数据库、终端及后台实跑 | 安全运行模式全链路未验 |

## 风险与边界

- 原项目、读写授权目录和实例凭证可被工作负载访问，互联网授权允许这些内容被发送出去。
- WFP 配置、虚拟化辅助组件和系统改动须由产品内具体授权流程执行。本轮开发验证使用独立临时数据。
- 当前开发主机为 Windows。Linux/macOS 和其他架构须分别原生验收，未验证能力以明确原因呈现。
- 保留已有 Registry 历史及迁移兼容。签名接收与运行时执行采用各自的版本与可用性检查。

## 已实现

- Registry v3 使用独立签名域。旧 URL 对应 `primary`，附加来源保存稳定 ID、URL、历史地址、镜像和可选仓库及所有者 ID。来源身份和历史校验禁止删除既有来源或用同一 ID 跨平台替换。CLI 增加 `source-add`，验证与撤销按来源登记，恶意通报支持多个独立目标。
- 市场按签名身份合并来源，选源后重新解析版本、清除旧确认和计划。目标缓存、正向验证、回执和恶意命中按来源处理。来源展示缓存版本风险及维护者原因。仓库身份 API 当前仅 GitHub 已接入，Gitee/GitCode 缺少实际身份凭据时保留待核实状态。
- 跨源更新保留之前的来源和快照。相同提交可切换仓库，dirty checkout 继续阻止更新。启用和回滚从实际恢复点取得 Git 来源或 JS URL，安全判定核对恢复内容。旧计划缺失可核实的加载来源时拒绝继续。迁移前已独立安装的多个来源仍可按原安装 ID 管理。
- 管理库 migration 14 保存实例策略与市场快照来源。旧实例读取为普通运行。创建、导入和元数据登记明确选择运行模式，设置页可编辑四类网络授权和额外目录。额外目录默认只读，策略修改要求当前用户 IPC、确认、停机、任务空闲和 revision 一致，并写入事件。
- 安全运行策略当前保存为 blocked，执行返回 `ISOLATION_UNAVAILABLE`。能力原因是 `ISOLATION_BACKEND_NOT_IMPLEMENTED`。普通运行保留现有用户权限。Windows AppContainer/LPAC/WFP、Linux namespace/seccomp/网关、macOS Virtualization.framework 执行器均尚未实现。
- OpenAPI、独立 Schema、SDK/types、开发 Mock 和中英界面已同步。冻结契约 39 份、DTO 279 个、操作 139 项。

## Windows x64 验证记录

Rust stable 1.100.0、Node 24.6.0、pnpm 11.25.0。Rust 全量测试使用仓库 `target/tmp` 作为 TEMP/TMP。测试数据为独立临时目录、无害插件和临时 Ed25519 密钥。

| 命令或入口 | 实际结果 |
| --- | --- |
| Registry 根目录 `node --test tests/registry.test.mjs`、`node scripts/validate.mjs` | 5 项通过，空生产清单校验通过。覆盖确定性构建、测试密钥签名、逐源身份与通报。 |
| Registry 根目录 `node scripts/build.mjs <独立输出目录>` | 测试 header 下独立构建两次，产物均为 255 字节，SHA-256 均为 `cfcc74138a3ecf4d7c54e1ca441ba834628e8565510e874ee7ef5607d836afe0`。输出保留在忽略的 `target/v3-build-*`。 |
| `node tests/phase10/registry-interop.mjs target/debug/examples/verify_registry.exe ../Tsukimi-Plugin-Registry` | Rust 读取独立 Registry 生成的 v1/v2/v3 签名产物，三个版本篡改均拒绝。Rust 与发布 CLI 均通过 v1→v2→v3 和直接 v1→v3 历史检查，签名撤回及重复/旧序号回放拒绝通过。 |
| `cargo +stable test --locked --offline --workspace --all-features --no-fail-fast` | 145 通过、42 失败、24 忽略。Core lib 为 34 通过、2 忽略。新增来源隔离、同提交切源、恢复点恶意命中、重开后风险保留和签名撤回回归通过。 |
| `cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings` | 通过。 |
| Rust 格式和构建 | workspace `fmt --all -- --check`、`build --workspace --all-features` 通过。Desktop 根目录的格式检查、全目标全 feature Clippy 及构建通过。所有命令使用 `cargo +stable`，Clippy 和 build 使用 `--locked --offline`。 |
| `pnpm lint`、`pnpm typecheck`、`pnpm build` | 通过，正式前端静态资源重新生成。 |
| `pnpm test` | Node 阶段 76 通过、15 失败、1 跳过，失败后未进入 UI 阶段。 |
| `pnpm --filter @tsukimi/frontend test` | 单独执行 31 项通过，含来源切换清空目标和确认、风险证据纯文本展示、显式模式及策略确认保存。 |
| 契约专项 | `contracts:check` 通过，生成物与 39 份冻结契约无漂移。实例与市场 Node 契约测试共 17 项通过。 |
| `market_javascript_replaces_and_rolls_back_exact_file_bytes -- --ignored` | Miao 与 TRSS 两个临时副本实际安装、跨 GitHub/Gitee URL 更新和回滚无害 JS，恢复原摘要及来源。只验证文件生命周期，框架进程未在安全模式启动。 |

原生日志位于忽略目录 `target/multisource-final-*.log`，其中 `rust-tests`、`js-tests` 保存完整失败信息，`interop`、`js-native` 和 `ui-tests` 保存专项结果。

## 未完成与验证条件

1. 三个平台的安全执行器、系统辅助组件及授权安装/撤销流程尚未实现。缺少统一受限执行链，Node、浏览器、数据库、依赖安装、插件更新和终端的完整进程树仍须接入。策略保存与不可用阻断已有实现。
2. 细粒度网络强制控制、IPv4/IPv6 实际目的地址分类、连接返回流量、入站映射以及辅助组件崩溃后的停止机制尚未实现。目录持久身份、授权后路径替换和硬链接逃逸的执行期边界也待实现及攻击夹具验证。
3. macOS 客体镜像、同架构依赖准备、受限共享及数据库模式切换预检未实现。Linux/macOS 和 Windows ARM64 原生环境未提供，当前只有 Windows x64 实测。
4. 本次再次确认可以绑定 Windows 回环端口，但连接同一端口报 WinError 10013。硬链接/重解析点创建和命名管道客户端访问报错误 5。全量 Rust/Node 失败位于这些链路及依赖它们的 Bridge 超时。Git 反代重跑还在校验本机硬链接 Git 可执行文件时收到 `UNSAFE_PATH`。既有隔离反代夹具与本轮网络请求测试均未提供成功在线传输证据。
5. 完整在线多源 Git 切换、反代 Raw/Release、真实 GUI 断线补显及安全运行模式中的 Miao/TRSS、浏览器、数据库、终端、重启与后台运行仍需验收。当前全部平台的 `instance.secureExecution` 保持 unsupported。

可复验命令从本体根执行，Registry 路径显式传入。原生 JS 夹具要求 `TSUKIMI_PHASE05_FRAMEWORK_ROOT` 指向专用临时 `t3f-*` 固定框架副本，TEMP/TMP 使用该副本的父目录。Git 反代夹具要求 `TSUKIMI_FRAMEWORK_GIT` 指向符合现有单链接文件校验的完整本机 Git，网络必须允许回环连接。

```powershell
cargo +stable test --locked --offline -p tsukimi-market
cargo +stable test --locked --offline -p tsukimi-core --lib
cargo +stable test --locked --offline -p tsukimi-framework --test plugins_native market_javascript_replaces_and_rolls_back_exact_file_bytes -- --ignored
cargo +stable build --locked --offline -p tsukimi-market --example verify_registry
node tests/phase10/registry-interop.mjs target/debug/examples/verify_registry.exe ../Tsukimi-Plugin-Registry
python -B -X utf8 tests/phase10/install-relay-git.py
pnpm contracts:check
```
