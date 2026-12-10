# Phase 07 验收：远程安全桌面与发行

2026-12-08，Windows x64 当前用户。**状态：partial；下列本机链路通过，不代表公网、跨平台、安装器或生产发行验收。** 只使用隔离数据根、固定缓存和回环；没有访问生产实例、注册服务、变更系统 PATH 或信任库、使用 Docker/WSL、提交、推送或发布。Git 为无提交的 `master`。止于 Phase 07。

## 前置和修复

读取总纲、Phase 07 提示词、长期规范、PRD、架构、开发状态和前序验收。[Phase 06](phase-06.md) 的 Windows Redis、调度和原生 IPC 证据可复核；本轮 [12 项定向回归](../evidence/phase-07/phase06-baseline.log)实际重跑实例授权/契约 11 项和 SQLite 运维 1 项，未把全部 Phase 06 夹具计作重跑。

- OpenAPI 首轮因 DTO 深层引用不受独立 Schema 生成器支持而失败。改用精确状态枚举、独立的 `RemoteEvent` 与 `RemoteStreamMessage`，仍以严格 OpenAPI/Ajv 验收。
- [首轮原生](../evidence/phase-07/remote-native-first.log)停在 Python HTTPS 连接未用可关闭包装；[第二轮](../evidence/phase-07/remote-native-second.log)通过 TLS、RBAC、WSS 后在 Node 测试入口导入失败。使用实际生成的 SDK 入口、保留证书校验后复验通过。一次目录错误脱敏改动的 [编译类型错误](../evidence/phase-07/workspace-build-final.log) 修正后，[默认重新构建](../evidence/phase-07/workspace-build-recheck.log)通过。

## 实际结果

| 验收项 | 结果及范围 |
| --- | --- |
| HTTPS 安全边界 | 两个真正生产 Server 使用独立私有根和隔离测试 CA（OpenSSL 3.2.4）；验收无信任链、明文、匿名、错/重复 Origin、错 Host、转发头、错协议、无 CSRF、越权与项目穿越均拒绝。能力仅为授权状态、脱敏事件、受限目录元数据；没有远程进程、文件内容/写操作、PTY 或运维。 [最终原生 exit 0](../evidence/phase-07/remote-native-final.log) |
| 主机、RBAC 与账户 | 同名实例在两个实际 owner 隔离，角色授权与跨主机 cookie、host ID、游标拒绝；三角色真实登录、named account 只允许本机 IPC 管理、重复操作键/CAS 拒绝、轮换和注销、失败限速为 429（该轮 17 次匿名错误凭证失败后达到预算），脱敏审计包含主体/实例/结果。管理器 A 停机期间 B 仍读；A 同根重开保持身份、账户和事件水位，旧会话不能用。 |
| WSS 与 SDK | 真实 TLS WebSocket 握手，事件只含获授实例及允许类型；隐藏事件不会卡住扫描游标。拒绝越权或跨主机订阅；账号禁用使旧 REST 和实际已打开 WSS 失效。Node 使用实际生成 SDK 在该 TLS 服务做登录、协商、状态、事件、目录与注销；[17 个真实回包](../evidence/phase-07/remote-schema-final.log)严格验证。 |
| 升级及默认回环 | [真实 8→9](../evidence/phase-07/schema8-to-9-migration.log)保留旧设置/实例/事件/调度，旧版本备份可独立读且完整。同根主机 ID 重开保持，两个根不同。[本机旧 HTTP/WS/IPC 回归](../evidence/phase-07/local-http-regression.log) exit 0，8 个 SDK 响应通过，不以 HTTPS 测试替代；[恢复默认构建](../evidence/phase-07/workspace-default-restored.log)。 |
| 多主机桌面客户端 | [原生 Rust 双主机](../evidence/phase-07/desktop-remote.md) exit 0：两台 HTTPS owner、同名隔离、断线重开及游标恢复，拒绝替换主机/错误证书/错误 SAN/重定向，不请求环境代理诱饵。此项是桌面 Rust transport，不是远端 WebView UI；桌面仅轮询。 |
| Tauri 与便携 ZIP | [Windows 真实 WebView 与测试包](../evidence/phase-07/windows-desktop.md)：关闭托盘、同根重复启动恢复窗口、停止确认取消及原 owner 成功收据、仅退出 GUI 后重连。默认编译未签名 x64 ZIP 通过摘要/解包/启动、同卷中文路径移动、SQLite 字节及 `quick_check=ok`、九个迁移、临时树清理。不等同安装/卸载或跨卷验收。 |
| 签名与 Headless | [实际制品验签与独立 PE](../evidence/phase-07/manager-update-and-headless.md)通过。最终制品再次 [通过 Ed25519 校验](../evidence/phase-07/manager-update-pe-recheck.log)，错误签名域、公钥、时间、相等或回滚版本、内容篡改拒绝；只验证，不替换。[独立编译](../evidence/phase-07/headless-build-final.log)和[依赖审计](../evidence/phase-07/headless-dependencies-final.log)无 Tauri/GTK/WebKit/Node。[空 PATH 启动](../evidence/phase-07/headless-smoke-final.log)：内嵌测试页、业务匿名 401/鉴权健康 200，探针终止自有进程，非优雅退出验收或 Linux ELF 证据。 |

## 工作区检查

- Windows Rust stable 1.100.0：`cargo +stable fmt --all -- --check`、`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings`、`cargo +stable test --locked --offline --workspace --all-features`、`cargo +stable build --locked --offline --workspace` 通过。主 workspace **138 passed、0 failed、19 ignored**，不重复统计测试启动的子进程。既有平台/网络/框架或显式子入口仍按忽略原因，不计作通过。[fmt](../evidence/phase-07/workspace-fmt-final.log) · [Clippy](../evidence/phase-07/workspace-clippy-final.log) · [测试](../evidence/phase-07/workspace-tests-final.log) · [生产构建](../evidence/phase-07/workspace-build-recheck.log)。
- 独立 Desktop workspace fmt、全 targets/features 严格 Clippy、默认 build 通过；[测试](../evidence/phase-07/windows-desktop-checks-final.log) 3 passed、1 ignored，忽略的生产双主机入口另行真实执行通过。Windows WebView 另外使用实际进程/窗口验证。
- Node 24.6.0、pnpm 11.25.0：[五项 JS 检查](../evidence/phase-07/js-checks-final.log) `contracts:check`、`lint`、`typecheck`、`test`、`build` 全部 exit 0。**68 passed、0 failed**；生成 **226 DTO / 112 操作**，无 Schema/SDK/开发 Mock 漂移。开发场景测试与上表真实服务严格分开。
- [Windows 手动 CI](../../.github/workflows/phase-07.yml)与 [Linux GNU x64/ARM64 手动 CI](../../.github/workflows/phase-07-headless.yml)已准备。Windows 的主要命令已本机运行，Linux 仅作 YAML 核对和错误宿主拒绝验证。收尾发现原 Linux `run` 单行含 `: ` 导致 YAML 解析失败，改成块标量后[两份均通过解析](../evidence/phase-07/phase07-local-syntax-final.log)，保留[首轮失败](../evidence/phase-07/phase07-local-syntax.log)。未触发远端 runner 或上传、发布任何制品。
- [归档与需求一致性](../evidence/phase-07/evidence-consistency-final.log)通过；校验本地引用及保留的 Phase 00 记录，不重跑或替代历史原生探针。

## Windows 原生复现

在仓库根、获准的普通用户会话运行。`$archives`、`$sources` 指向 Phase 00 已审归档/固定源码缓存（只离线取 MinGit 与固定 TRSS 文件，不启动框架），`$openssl`、`$node` 为已审核 OpenSSL 与固定 Node 的绝对路径；`$capture` 是新的绝对目标文件。临时 TLS 私钥和测试凭证不保留为证据，脚本只清理自己的临时树。

```powershell
pnpm contracts:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
cargo +stable build --locked --offline --workspace
$server = 'target/debug/tsukimi-server.exe'
python -B -X utf8 tests/phase07/remote_owner.py --server $server --openssl $openssl --node $node --runtime-cache $archives --framework-sources $sources --capture $capture
& $node tests/phase06/operations-results.mjs $capture
cargo +stable test --locked --offline --manifest-path crates/core/Cargo.toml --test engine version_eight_upgrade_preserves_state_backup_and_host_identity -- --exact
```

SSH/TLS 约束见 [ADR 0009](../decisions/0009-remote-and-distribution.md)。多主机 Rust、便携 WebView 与手动签名/Headless 使用各自证据页的复现命令。对照实际退出码、受信链/权限拒绝、清理及签名判据。不用生产项目或账号作为试验材料。

## 未完成、风险及复验条件

| 项目 | 原因、影响及复验判据 |
| --- | --- |
| 外部 HTTPS、安全存储和权限（partial / unsupported） | 回环临时 CA 不能代替生产证书、轮换和网络边界。没有内置 SSH、可信代理终止、DPAPI/Keychain、持久主机登记、管理令牌或远程写/控制。账号 verifier 可能随私有管理库备份保留；仅限可信部署。需受授权的两受信主机/独立身份，按 ADR 复验实际 TLS 证书轮换、同源/证书拒绝、账户持久策略和断线；将来有 OS vault 时用隔离用户验证跨用户拒绝、恢复及无明文配置，不使用真实凭证测试夹具。 |
| 桌面 UI、自启与 NSIS（unsupported / blocked） | 本期无桌面远端 WebView、通用选择器、通知、主题/窗口持久化、自启；高 DPI 和第二 Windows 身份未验。当前无 Tauri CLI/NSIS，只有配置类型检查；无 WebView2 时不自动引导安装。按 [Windows 说明](../../apps/desktop/WINDOWS.md) 在另获授权的交互环境验证自选安装位置、卸载默认保留实例/库/备份、可用性和跨卷。自启须在将来实现后经明确启用、取消与撤销测试，不能静默写系统。 |
| Linux/macOS/ARM（blocked） | 无目标原生 runner；CLI musl 交叉类型检查通过，但完整 Server 因 `x86_64-linux-musl-gcc` 缺失未产出 ELF。按 [Headless 说明](../../distribution/headless/README.md) 用原生 x64/ARM64 复验依赖、glibc 下限、空 PATH 启动、SIGTERM 和归档；独立复验 musl、Unix IPC/Valkey、macOS 两架构 app/dmg、Linux AppImage/deb/rpm 与 Windows ARM64。 |
| 更新与发行（partial / blocked） | 离线签名验证不安装或回滚；无生产发布密钥、镜像/代理下载、自动替换、更新顺序实测、正式 SBOM/NOTICE 和许可授权。须按 [签名约定](../../distribution/manager-updates.md) 在独立状态副本验旧版本备份、受控停机/迁移/回滚；按产物逐项审核再发行，完成签名、依赖扫描、校验和与复跑，另获外部 CI/发布授权。开发 runtime catalog 仍不是生产签名。 |

**Phase 08 前置条件：** 用户明确授权；以前端 capability、目标主机和身份/游标为边界，用生成契约和已验本机链路交接。正式界面必须显式降级上述未完能力，不以 Mock 模拟成功。需对外声明某平台或发行形式时，先取得对应原生证据与签名/分发授权。本轮不进入 Phase 08。
