# Phase 00 验收：技术验证与架构设计

**2026-12-07：阶段交付完成，技术结论有条件通过，停在 00。** 本报告不授予发行许可，也不声称完成后端或跨平台支持。原始仓库是无提交的 `master`，保留全部既有规划提示词。Phase 00 初次交付没有初始化产品 workspace、安装系统服务、改 PATH、删除用户数据、打 tag、推送或发布；后续复核保留工作区已有的 01/02 文件，分别记录其所属阶段。

## 交付

- [AGENTS.md](../../AGENTS.md)：跨阶段工程纪律与安全边界；[PRD 与 TS-001–035 需求追踪](../PRD.md)：产品、能力、阶段、测试和状态。
- [架构](../ARCHITECTURE.md)：Daemon 唯一所有者、Server 共用引擎、Desktop/Bridge 边界；[IPC 与权限](../decisions/0001-transport.md)、[生命周期/任务](../decisions/0002-lifecycle.md)、[存储/providers](../decisions/0003-storage-and-providers.md)。
- [可行性/风险矩阵](../FEASIBILITY.md)、[开发状态及后续门槛](../DEVELOPMENT_STATUS.md)、[实测证据目录](../evidence/phase-00/)、[隔离探针](../../tests/phase00/)。没有产品 API 端点、产品 SDK 或下载器。

## 首轮执行与结果（2026-12-07）

以下命令从仓库根运行。准备命令、版本、平台和权限列于每项报告；不会自动安装系统工具。

| 执行项 | 观察 | 证据 |
| --- | --- | --- |
| `python -X utf8 tests/phase00/windows/run.py verify` | Windows x64 离线 fmt、Clippy（全部目标/features）、`cargo test`（1 项）、build 通过；真实窗口退出重连、协作停止、Job 崩溃回收、中文 ConPTY、测试目录清理通过 | [stdout](../evidence/phase-00/windows-native.log) |
| `python -B tests/phase00/runtimes/inspect_archives.py <cache>` | 五份真实归档检查；Node、MinGit、Redis 命中上游 SHA-256，pnpm 命中 registry SHA-512 SRI；CfT 命中对象传输 MD5，自测 SHA-256，**没有声称发布者签名** | [归档明细](../evidence/phase-00/runtime-archives.jsonl) |
| `python -B tests/phase00/runtimes/redis_probe.py <redis-zip>` | 真正的社区 MSYS2 前台进程；两轮核实 TCP PID/目录、匿名拒绝、随机凭证认证、中文值、保存关闭退出 0、重启从 RDB 恢复。探针改为校验和解压同一份内存快照后，使用原缓存再次通过；未安装服务 | [原运行](../evidence/phase-00/runtime-redis.jsonl)、[修正后实跑](../evidence/phase-00/runtime-redis-verified.jsonl) |
| `node tests/phase00/frameworks/run-probes.mjs <prepared-root>` | 7 条子探针通过：2 套真实插件 loader/断线重连、2 份 Guoba 支持文件、1 个伴随插件运行时 schema 读写、TRSS 的 restart 与 exit 两条真实方法。没有登录或发送机器人消息 | [逐项退出码与读回结果](../evidence/phase-00/framework-results.ndjson) |
| 同一框架命令加 `--stdin-only` | 第 8 项独立通过：没有平台账号的真实 TRSS stdin 适配器发出 `message.private`，生成回复 ID，历史文件成功读回中文。这一项未发送重启命令 | [实跑](../evidence/phase-00/framework-stdin-verified.ndjson) |
| `python -B tests/phase00/frameworks/dispatch_probe.py <prepared-root> <redis-zip>` | 两个新建的 TRSS 模块实例分别经真实 stdin、消息分派器和原指令插件执行 `#重启`、`#停机`，OS 退出码分别为 0、255，与框架 `restart`、`exit` 和私有 Redis 的 `isExit` 假、真一致。未监听框架 HTTP、未登录、未测新进程拉起 | [逐指令记录](../evidence/phase-00/framework-dispatch.ndjson)、[准备与复跑](../../tests/phase00/frameworks/README.md) |
| `python -X utf8 tests/phase00/headless/verify.py --musl` | Windows：fmt、Clippy `--all-targets -D warnings`、1 项真实 TCP test、run 通过；Linux musl：离线 release 构建成功，ELF 无动态装载器/链接需求。前两次失败保留，没有将交叉编译计为 Linux 运行通过 | [成功记录](../evidence/phase-00/headless-verified.log)、[失败与修正](../evidence/phase-00/platform.md) |
| `node tests/phase00/platform/browser.cjs <browser> <modules>` | Windows headless Edge 实测中文字体、截图、像素与真实 Node 原生扩展；不等同于 Linux/Puppeteer 全链路 | [stdout](../evidence/phase-00/browser-windows.log) |
| `python -B tests/phase00/platform/valkey_archive.py` | **blocked**：官方域名下载校验文件时 TLS EOF。未执行未经校验的文件，也未伪造依赖表 | [错误输出](../evidence/phase-00/valkey-elf.json)、[原生复现](../evidence/phase-00/platform.md) |
| `python -B -X utf8 tests/phase00/check_evidence.py` | 35 项需求、88 个本地链接、7 项模块、1 项 stdin、2 条实发指令的记录一致；12 个 Python、5 个 JS 文件语法检查通过。受限环境中的 `node --check` 首次因祖先目录 `lstat` 返回 `EPERM`；以当前普通用户只读复跑通过。这只检查既有记录与语法，不代替功能实跑 | [归档检查](../evidence/phase-00/snapshot-check.log) |
| 根 `cargo` / `pnpm lint`、`pnpm typecheck`、`pnpm test`、`pnpm build` | **不适用**：根目录尚无产品 Cargo/pnpm workspace、Vue/TS 包或相应脚本。两个独立 Rust 包均跑了适用的检查；JS 用真实 Node 探针。没有为了让命令返回 0 创建空脚本 | [阶段说明](../DEVELOPMENT_STATUS.md) |

## 复核结果（2026-12-08）

- **Phase 00 有条件通过。** 本轮保留已有 01/02 文件，不实施、不重新验收这些阶段。现有规范、架构、三份 ADR 及 35 项需求追踪保留为开发基线。
- 本轮再次执行 Windows 和 Headless 两个独立 Rust workspace 的 fmt、Clippy、各 1 项 Rust test 和构建：均退出 0。Windows 复现同 PID 重连、正常/异常分别回收、中文 ConPTY；Headless 实际回环 `401/403/403/200`，内嵌字节匹配。交叉构建的 musl x86-64 ELF 无 `PT_INTERP`/`DT_NEEDED`，未在 Linux 运行。
- 五份归档复验退出 0；社区 `redis-windows` 8.12.1 以未提升令牌前台启动，两轮鉴权、保存、退出与第二轮读回通过。此前复验还通过 7 个框架/插件模块、1 个真实 stdin 样本、2 条 TRSS 本地指令及 Windows 浏览器/字体/原生模块。未登录账号或验证整套框架冷启动/自动重新拉起。
- Valkey 9.2.1 jammy x86-64 官方归档匹配官方 SHA-256，解除了首轮验包阻塞；原生 Linux/macOS、Windows ARM64/第二用户、Miao PM2/Unix exec 运行、签名及再发行审查仍未完成。Windows 默认 `redis-windows/redis-windows`，Linux/macOS 优先 Valkey；不引入 Docker 或 WSL。
- 本轮检查命令、输出摘录、此前原始日志及复现条件收录于[复核报告](../evidence/phase-00/revalidation-2026-12-08.md)。
- [最终证据检查](../evidence/phase-00/closeout-audit-2026-12-08.log)退出 0；35 项需求、7 个模块/1 个 stdin/2 条指令归档，以及 5 个 JS/12 个 Python 探针语法一致。此结果不新增原生平台、完整框架启动或后续阶段通过声明。

## 准入与停止点

1. 发出 **01** 后，可先建设单一数据根所有权、受限 IPC、契约与事件的最小实现。须在该阶段准备原生 Linux/macOS runner 或将对应能力明确列为 blocked；不能把探针复制为生产授权/发行实现。
2. 01 对外开放本地 API 前，须完成单实例争用、认证与版本协商、第二身份拒绝、Host/Origin/CSRF、WS 权限、持久化/重启与事件对账验证。没有第二普通账号的环境应单列阻塞，不降低 ACL。
3. 后续 02–04 分别受再发行/完整性审核、完整框架启动和重启后的所有权核对、Miao PM2 指令及授权测试账号约束。Linux/macOS 原生和签名只在相应 runner/身份到位后验收。详见[风险与复验门槛](../FEASIBILITY.md)。
4. 现阶段不要求提供生产账号、用户数据或签名私钥。**等待用户明确发送 01；普通“继续”不跨过这个停止点。**
