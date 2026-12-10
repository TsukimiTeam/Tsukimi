# Phase 06 验收：数据库监控备份与诊断

2026-12-08，Windows x64 当前用户。**状态：partial；下列本机运维链路实测通过，不代表整个阶段、多平台或生产发行验收。** 只使用已审核的本地缓存、隔离项目、私有数据根和回环；没有执行用户实例、真实账号登录、修改系统环境、注册服务或发布。工作树为无提交的 `master`。未进入 Phase 07。

## 前置与本轮修复

- 重新读取 Phase 00/06 约束、架构、需求追踪以及 [Phase 05 验收](phase-05.md)。[Rust 定向回归](../evidence/phase-06/phase05-targeted-baseline.log)实际通过 Bridge 12 项、实例契约 11 项。[本体配置生产 API](../evidence/phase-06/phase05-profile-baseline.log)复跑两个固定源码的默认/覆盖、配置编辑与回读、冲突补偿和脱敏，exit 0；不是完整框架或 Guoba 上游重跑。
- 首轮调度发现快照文件已正确落盘而归档列表只认手动任务类型。列表、恢复预览及已提交结果复核统一识别 `instance.scheduledSqliteBackup`，仍独立复查实例归属、快照清单与摘要。[失败原样](../evidence/phase-06/monitor-scheduler-native-second.log) · [定向回归](../evidence/phase-06/sqlite-scheduled-lookup-regression.log) · [修复后原生复跑](../evidence/phase-06/monitor-scheduler-native-final.log)。
- 定时重启在改变状态前重新核对原会话、owner、意图代次和真实进程是否在运行。已退出的原目标不写 `stopping`、不发停止事件；[真实子进程复核](../evidence/phase-06/scheduled-live-recheck.log)通过。

## 已实测

| 核查 | 实际结果与证据 |
| --- | --- |
| Redis 受限读写和 RDB | 固定 `redis-windows` 8.12.1 MSYS2，复核连接归属再认证。真实 INFO/SCAN、String/Hash/List/Set/ZSet、二进制与 TTL、游标边界，预览确认后修改/删除小 String，竞争冲突、审计失败阻止提交、结果落库失败保留 `unknown` 且不重放，正常保存并重启读回。[原生用例单独执行 1/1](../evidence/phase-06/redis-native-final.log)。生产 IPC 再证替换、二进制回读、持久 TTL 状态、拒绝不确认/过期、Web 403 及脱敏单次审计。 |
| AOF 独立探针 | 相同已验归档 `8.12.1 → 8.12.1`；隔离进程 `WAITAOF` 确认 fsync 后只结束本轮子进程。无 RDB 文件，DB 2 的 36 字节值逐字节恢复、删除记录重放、DB 0 无此键，重开后正常退出。[实际输出](../evidence/phase-06/redis-aof-replay.jsonl)。不改变生产 RDB 配置，不代表跨版本迁移。 |
| SQLite WAL 与恢复 | 真实普通表/索引、二进制、导出、只读限制和管理库隔离。在线快照只含已提交 WAL 行、原主库/WAL 字节不变，独立 SQLite 3.49.1 校验 SHA、完整性及 ROWID；占用、篡改、硬链接和旧预览拒绝。真实 SQLite 审计触发器和延迟外键提交失败分别证实补偿。[Core、生产 IPC 及命令](../evidence/phase-06/sqlite.md)。同实例空路径恢复，不是跨平台迁移。 |
| LevelDB 锁 | 固定 TRSS `lib/util.js` 上游调用点已复核，Node 24.14.1、`level` 10.0.0 和 `classic-level` 3.0.0 实际写入/读回并持有 Windows 锁。生产探针在持有时返回 `busy`，释放后 `notObserved`，不打开引擎、不读库。用的是独立依赖夹具，不是完整 TRSS。 |
| 资源与调度 | [历史 2 项](../evidence/phase-06/resource-history-rust.log)和[调度 3 项](../evidence/phase-06/scheduler-rust-first.log)定向通过，证实采样去重、保留/聚合、错过窗口和 revision。真实 owner 采到 Job CPU/RSS、Redis 内存和项目卷空间；Bridge 握手过期时内部指标为 `null`。在线 SQLite 定时快照可列表/预览，忙窗口的重启跳过。后续真实定时重启只更换一次会话，owner 重开后历史和收据保留。[生产调度 exit 0](../evidence/phase-06/monitor-scheduler-native-final.log)；测试加速私有窗口，不依赖 GUI。 |
| 诊断与修复 | 本机实际占用 TCP 回环端口，报告区分冲突、未知原生模块/镜像；导出不包含令牌、配置值、项目路径或日志正文。修复不确认/过期 revision 拒绝，真实审计写入失败后配置不变；合法修复改为自动端口，外部 listener 保持响应、项目字节不变。 |
| 端到端与契约 | [综合生产 IPC exit 0](../evidence/phase-06/owner-operations-final.log)，诊断/LevelDB/SQLite/Redis/历史/调度与 owner 重开，schema 8，清理只针对本轮树、重试 0。[23 个综合](../evidence/phase-06/owner-operations-schema-final.log)及[8 个调度](../evidence/phase-06/monitor-scheduler-schema.log)真实回包通过严格 OpenAPI。此处验证捕获的服务响应，不声称 SDK 已控制真实 GUI。 |

## 工作区验证

- Rust：`cargo +stable fmt --all -- --check`、`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings`、`cargo +stable build --locked --offline --workspace` 通过。[fmt](../evidence/phase-06/workspace-fmt-final.log) · [Clippy](../evidence/phase-06/workspace-clippy-final.log) · [build](../evidence/phase-06/workspace-build-final.log)。
- `cargo +stable test --locked --offline --workspace --all-features`：**134 passed，0 failed，19 ignored**，不重复统计父测试启动的子测试。显式 `ignored` 包含需要额外原生资产、child fixture 或既有阻塞的用例；新增真实 Redis 项另行执行通过。[原始日志](../evidence/phase-06/workspace-tests-final.log)。
- Node 24.6.0、pnpm 11.25.0：`pnpm contracts:check`、`pnpm lint`、`pnpm typecheck`、`pnpm test`（**61/61**）、`pnpm build` 全部 exit 0。生成 **209 DTO / 102 操作**；SDK/types/Schema/开发 Mock/事件无漂移。[完整输出](../evidence/phase-06/js-checks-final.log)。
- Windows `cargo +stable check --locked --offline --manifest-path apps/server/Cargo.toml --no-default-features --features headless` exit 0，[日志](../evidence/phase-06/headless-check.log)。不等同于 Linux 实跑。本阶段无 GUI、非 Windows native、第二身份或远程 CI 结果。
- 保留失败原始记录：新建 WAL 夹具先写行导致主文件尚未持久化 UTF-8 表头，先 checkpoint **空表结构**、再提交测试行，验证目标行仍在 WAL，未放宽格式校验；见[初轮](../evidence/phase-06/owner-operations-expanded-first.log)。AOF 探针改为识别实际 `startoffset` 和可能为空的 base AOF，保留[差异](../evidence/phase-06/redis-aof-replay-shape.log)。旧契约的原生路由清单缺新增项，已补全后重跑，不关闭严格验证。

## 本机复现

从仓库根、Windows 普通用户运行。先准备 [Phase 00 固定源码](../../tests/phase00/frameworks/README.md)、[审核归档](../../manifests/runtimes/README.md)；`$sources`、`$archives` 指向隔离缓存。`$trial` 为含已核对 `lib/util.js`、冻结 Node 依赖的临时 TRSS 副本，见[原生框架准备](../evidence/phase-03/framework-validation.md)；不能替换为生产项目。`$node24` 是已审核的托管 Node 24.14.1，`$nodeTool` 为构建用 Node 24.6.0。`$redisZip` 只指向已审 8.12.1 MSYS2 归档。本机 Rust stable 1.100.0，依赖已存在时用 `--offline`；JS 使用已锁定的依赖，不使用自动重装或全局安装。

```powershell
cargo +stable build --locked --offline --workspace
$server = 'target/debug/tsukimi-server.exe'
$env:TSUKIMI_RUNTIME_ARCHIVES = $archives
$env:PYTHONIOENCODING = 'utf-8'
cargo +stable test --locked --offline --manifest-path crates/core/Cargo.toml --all-features --lib real_windows_redis_admin_scan_types_ttl_and_rdb_restart -- --ignored --nocapture
python -B -X utf8 tests/phase06/redis_aof_replay.py $redisZip
python -B -X utf8 tests/phase06/sqlite_owner.py --server $server --runtime-cache $archives --framework-sources $sources
python -B -X utf8 tests/phase06/owner_operations.py --server $server --runtime-cache $archives --framework-sources $sources --node $node24 --level-project $trial --capture docs/evidence/phase-06/owner-operations-recheck.json
python -B -X utf8 tests/phase06/monitor_scheduler.py --server $server --runtime-cache $archives --framework-sources $sources --observe-bridge-expiry --capture docs/evidence/phase-06/monitor-scheduler-recheck.json
& $nodeTool tests/phase06/operations-results.mjs (Resolve-Path -LiteralPath docs/evidence/phase-06/owner-operations-recheck.json).Path
& $nodeTool tests/phase06/operations-results.mjs (Resolve-Path -LiteralPath docs/evidence/phase-06/monitor-scheduler-recheck.json).Path
```

捕获路径须是新的 Phase 06 JSON 文件，不覆盖记录。脚本使用真实 transport、私有监听器和应用数据的隔离夹具；为了验证调度将测试库中的下一次触发时间提前，不改变生产调度。AOF 强制退出只用于它自己启动且验证归属的独立测试进程。所有校验以命令 exit 0 和日志中的明确观察为判据，Mock 测试不计为原生功能成功。

## 未完成、风险与复验前提

| 缺口 | 影响 / 可复验门槛 |
| --- | --- |
| Valkey、系统/外部 Redis、TLS/ACL、AOF 生产与版本升级（blocked / unsupported） | 所有权与凭证授权未打通；只有被启动并复验的实例自有 Redis 才可操作。仅同一 Redis 版本有 AOF 证据。需要原生 Linux/macOS 普通用户 runner 与审核 Valkey 包，用 [原生 Valkey 复验步骤](../evidence/phase-00/platform.md)验证鉴权/关闭/读回，再用两个已审核版本在各自私有路径验证 RDB/AOF 转换、只读预检及回滚。外部 TLS/ACL 需单独批准端点及凭证，用隔离证书/角色验证权限与拒绝，不得枚举或停掉共享库。 |
| LevelDB 数据浏览/备份（unsupported） | 锁检测只有瞬时证据，不能作为离线快照许可。需审核并复用真实版本的现有连接或经明确停止授权验证一致快照、链接防护和恢复；用隔离持锁夹具重验，不能另外打开运行目录。 |
| 通用备份、保留、加密、迁移（unsupported） | 只支持每实例至多 128 个 SQLite 快照（单库/快照至多 64 MiB），不自动删除、覆盖或加密，不备份配置/插件/Git/运行环境/外部凭证。数据库行可能含敏感值；文件系统与 manager SQLite 不共享事务，硬崩溃后可能遗留无收据文件。需在两个原生平台以清单/哈希、相对路径、停机恢复、目标 ABI 与重新绑定/冻结安装做迁移 fixture；不得复用 Windows `node_modules` 或自动迁移凭证。 |
| 统计与调度（partial） | 只验收固定偏移、重启/SQLite 快照，IANA/DST 与检查更新尚无生产实现；需明确 DST 跳时/重复时刻规则和可信更新来源，在跨日、跨时区、重启及忙冲突下验证每窗口至多一次。新鲜度观测不是 QQ 账号在线认证；验真实账号须单独授权。 |
| 诊断与平台（partial / blocked） | 不做任意修复、原生 addon 编译链审计或深层网络探测。未知保持未知；本机通过不等于第二 Windows 身份、Linux/macOS/ARM、默认框架全量或发布许可通过。需原生 runner、受控项目和第二个获授权身份；签名、SBOM/NOTICE、再发行仍需独立审核。不使用 Docker 或 WSL 代替原生验证。 |

Phase 07 仅在用户明确授权后开始。承接时须保留本机授权与状态/回执边界，先在目标原生 runner 复验需要对外声明的能力，明确远程信任、签名身份和分发许可；本阶段不开放远程运维或进行发行。
