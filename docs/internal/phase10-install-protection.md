# 安装反代、插件风险通报与双仓迁移

开工状态为两个目录共用本体的无提交 master。计划先核对未跟踪文件清单与摘要，同卷移动本体，再初始化独立 Registry。两仓以签名清单为交付接口。

安装反代依赖明确授权的端点、固定目标与同一重试预算。风险通报依赖受信签名、防回放水位、实例操作锁、同卷移动及可恢复记录。处置须区分已停止、仍在运行、手装混合目录和本地改动；旧数据和默认设置须兼容。以隔离目录、回环服务、无害插件和临时签名密钥验收。

## 本次交付（2026-12-10）

- 本体和 Registry 已成为同级工作树。分别在两个子目录运行 `git rev-parse --show-toplevel` 可读回各自的根。本体保留原有无提交的 `master`，Registry 使用无提交的 `main`。移动完成时校对了 1,289 份可见文件的 SHA-256 及原 Git 元数据。外层原 `.git` 的 ACL 拒绝移动，原件保留在父目录，本体子目录使用核对过的完整副本。两个子仓库均无远程。
- 本机桌面的「设置 → 网络」可保存或清空 GitHub 安装反代。Miao、TRSS 及其配套插件、市场 Git 和单 JS、旧插件目录的 Git 操作及固定的 Miao SQLite 补件使用同一前缀规则。计划保留上游坐标，任务回执记录实际传输地址或缓存。反代和回退共用每次传输的三次预算，保持提交、摘要和证书校验。普通网络设置的旧客户端读写会保留这项本机设置。
- Registry 维护者用 `pnpm registry:alert <插件 ID>` 追加通报，用 `pnpm registry:withdraw <插件 ID>` 追加撤回。v2 清单使用独立 Ed25519 签名域，兼容读取 v1。只有受信维护者的签名通报会触发防护。当前正式清单为空，生产地址和公钥由部署者配置。参见同级 Registry 仓库的 `CONTRIBUTING.md`。
- 桌面跨页弹窗和设置历史显示通报依据、实例、匹配版本与处理状态。自动隔离默认开启，关闭后仍会告警并拦截命中版本的安装、启用、回滚和再次启动。运行中的实例可由用户确认停机。隔离保留原文件，撤回后手动恢复会重新核对文件、其他有效通报与目标占用。
- 初次导入若缺少可靠的停机记录，或插件含本地改动、混合文件，Daemon 保留原现场并要求人工核实。GitHub 全仓通报使用官方仓库 ID、所有者 ID 与提交归属。已核实的绑定供离线使用，已知来源缺少身份凭据时提示核实。签名通报和用户设置可跨 owner 重启保留。

## Windows x64 验收

使用 Rust/Cargo 1.100.0、Node 24.6.0、pnpm 11.25.0 和 Python 3.13.5。测试仅使用自建临时根、无害脚本、本地 Git 夹具和临时密钥。

| 实跑项目 | 结果 |
| --- | --- |
| 两仓互操作与 Registry 独立构建 | Node 独立生成并签署 v1、v2 清单，Rust 两种均验签通过，修改原始字节后均被拒绝。Registry 校验通过，4 项测试通过。使用相同测试 header 的两次独立构建均为 257 字节，SHA-256 均为 `7ff5ff928df0a6b909c563f57b822d7f800cf27508d294018460d5c492ce533c`。 |
| Daemon 防护、实际 SQLite 和文件系统 | 4 项专项通过。覆盖默认开关、权限、旧客户端、运行与停机状态转换、自动移动、关闭开关后拦截、撤回后恢复、重开后保留、混合目录和已改动的托管脚本。进程状态使用隔离记录；文件移动、保留和还原则实读原字节。 |
| Windows 原生 Git | 使用真实 Git 创建手装插件，SSH 形式的 origin 可被识别。已跟踪的改动和被 Git 忽略的私有文件均阻止自动移动。干净 checkout 隔离后保留 Git 提交，恢复拒绝覆盖，目标空闲后原样还原。 |
| 反代与信任规则 | 前缀、Git/Raw/Release 目标范围、身份 API 排除、HTTP 限制和授权内网绑定专项通过。市场信任 8 项通过，覆盖内容变化、分支归属、签名排除与回放。 |
| 契约和前端 | `pnpm contracts:check` 通过，38 份冻结契约、268 个 DTO 和 136 项操作一致。市场契约 3 项通过，Vue 独立套件 28 项通过，含弹窗与设置测试。`pnpm lint`、`pnpm typecheck`、`pnpm build` 通过。 |
| Rust 构建 | `cargo +stable fmt --all -- --check`、workspace 的 `clippy --workspace --all-targets --all-features -- -D warnings` 和 `build --workspace --all-features` 通过。独立 Desktop 的格式检查、全目标全 feature Clippy 和构建通过，桌面单测 4 项通过、1 项原生远程场景忽略。 |
| 工作区全量回归 | `cargo +stable test --locked --offline --workspace --all-features --no-fail-fast` 为 133 通过、42 失败、24 忽略。`pnpm test` 的 Node 阶段为 75 通过、15 失败、1 跳过。失败集中在 Windows 回环连接、命名管道、NTFS 硬链接和重解析点的访问限制。Vue 套件已单独运行。 |

## 待复验的环境条件

- 当前 Windows 会话拒绝 TCP 回环连接（WinError 10013）。真实 Git Smart HTTP 试验耗尽三次预算并返回 `GIT_NETWORK_UNAVAILABLE`。Git、Raw、HTTPS 及固定 Release 补件经反代成功传输、失败后从上游成功完成，仍需在允许回环的主机复验。预期为接收正确字节、保留上游 origin 和固定摘要，并能从回执辨认实际来源。
- Daemon 能在私有数据根创建发现文件。原生客户端打开其命名管道时收到 Windows 访问拒绝（错误 5）。设置跨进程读回与关闭 GUI 后重新显示未读告警，仍需在同一普通 Windows 用户的交互会话做端到端验证。当前已分别验证引擎重开持久性和前端告警组件。
- 本体 pnpm 依赖原有指向迁移前路径的绝对目录链接。原目录已保留在忽略的 `target/dependencies-before-relocation`，本机检查使用已锁版本的依赖副本。网络解析和创建目录链接在当前环境受限，干净工作树的全新冻结安装待复验。正式发布、外部 CI、生产信任材料和其他原生平台不在此次实测内。

以下命令从本体仓库根执行。Windows 原生 Git 两项使用 `TSUKIMI_FRAMEWORK_GIT` 指定经检查的 Git 可执行文件绝对路径；IPC 试验使用自建数据根和当前用户管道。

```powershell
cargo +stable build --locked -p tsukimi-market --example verify_registry
node tests/phase10/registry-interop.mjs target/debug/examples/verify_registry.exe ../Tsukimi-Plugin-Registry
cargo +stable test --locked -p tsukimi-core --lib market::tests::protection
cargo +stable test --locked -p tsukimi-framework --test plugins_native quarantine_preserves -- --ignored
cargo +stable test --locked -p tsukimi-network --lib tests::install_relay
python -B -X utf8 tests/phase10/install-relay-git.py
cargo +stable build --locked -p tsukimi-daemon
python -B -X utf8 tests/phase10/protection_ipc.py target/debug/tsukimi-daemon.exe
```

用户设置入口见[使用指南](../USER_GUIDE.md)，信任与处置规则见 [ADR 0023](../decisions/0023-install-relay-and-plugin-advisories.md)。
