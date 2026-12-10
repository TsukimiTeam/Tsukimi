# Phase 06 监控与调度核验（Windows x64）

## 已实测

- `scheduler-rust-first.log`：3 项通过。固定偏移日界、错过窗口合并、实例忙跳过、并发轮询去重、owner 重开历史不变、版本撤销与单次执行回执。时间和部分控制面状态使用隔离 fixture，不是模拟进程验收。
- `resource-history-rust.log`：2 项通过。SQLite 时间槽去重、原始分页、小时均值/峰值/样本数、原始清理仍留降采样、不同会话/过期 Bridge 值不投影。
- `scheduled-live-recheck.log`：1 项通过。启动当前测试所有的真实 native 子进程，等待其确实退出；持久状态仍指向该会话时拒绝定时停止，实例未写 `stopping`，无 `instance.stopRequested` 事件。正常手动停止路径行为保留。
- `monitor-scheduler-clippy.log`：离线 core 全 targets/features `-D warnings` exit 0。`monitor-scheduler-native-build.log`：离线默认 `tsukimi-server` 构建 exit 0。
- `monitor-scheduler-native-first.log`：生产 Named Pipe + 实际 Node/Redis 拿到 2 条样本，Job RSS、CPU 速率、私有 Redis 内存、卷可用空间均通过；无 Bridge 字段为 null。整次 exit 1：全新的 SQLite WAL 夹具未先 checkpoint 初始表结构，主文件 UTF-8 格式校验严格拒绝。夹具已校正，不改格式校验。
- `monitor-scheduler-native-second.log`：3 条真实样本、40 秒量级的 Bridge 未握手过期（`handshake_not_observed`）、stale 时 Node/就绪/账号/插件均 null；真实 SQLite Online Backup 验 `integrity_check=ok`、包含只在 WAL 中的已提交中文数据、不含源连接未提交行、源未被修改。同步窗口中的重启 `instance_busy` 跳过。整次 exit 1：归档确实存在并可读，但当时的生产 SQLite 归档列表查询只识别 `'instance.sqliteBackup'`，没有列出 `'instance.scheduledSqliteBackup'`。这一版未执行后续正常定时重启和真实 owner reopen 断言；不得标全链通过。

日志均在 `docs/evidence/phase-06/`，两个原生失败执行均确认只清理本轮 fixture，重试数为 0。无 GUI、真实账号或生产 Yunzai 项目。两框架仅固定源码配置切片，运行的是显式独立 Node 进程夹具。

## 接线与待验

- `lifecycle::stop_instance` 的定时分支先持有原会话 mutex，再取 SQLite writer，在写 `stopping` 前复验 `expectedSessionId`、本 owner、generation、`desired/observed=running`、session 无结束原因、实际进程和受管数据库未退出。原会话 mutex 持有至停止/清理，以免检查后被 owner 替换。目标消失返回 `SCHEDULE_INSTANCE_CHANGED`。后续启动依然复用原 intent，若用户发出新 stop，不恢复旧 intent。
- 原生列表及恢复预览的 `maintenance_backup.rs` 两条任务查询须同样接受 `instance.scheduledSqliteBackup`，保持原 instance resource、备份 ID、清单和摘要复核；本分支不修改其他 agent 拥有的备份模块。`monitor_scheduler.py` 最新版保留这项判据，且将其移到独立的重启/重开检查后并验证恢复预览。
- 复现：用构建出的实际 Windows `tsukimi-server.exe`、Phase 00 已验固定 Git/Node/pnpm/Redis 归档目录及固定框架源码目录，运行 `python -B -X utf8 tests/phase06/monitor_scheduler.py --server <exe> --runtime-cache <archives> --framework-sources <sources> --observe-bridge-expiry --capture <new-phase-06-evidence.json>`。需要现有测试资源和 Windows x64；不联网、不注册服务。不等待 5 分钟，脚本只改本轮私有 manager SQLite 的下一次触发时间，实际 owner 始终走生产定时轮询与任务锁。
- 通过判据：stdin 进程 fixture 有真实 Job/RSS/CPU，实例退出前采样正常；第一次定时备份真实 WAL 快照，冲突重启跳过；第二次定时重启确认不同 session，重投相同窗口无第二次进程；手动停止、定时重启类别可区分；归档列表与恢复预览可定位定时快照；安全退出重开后回执及原采样仍在。全链应 exit 0，生成采集 JSON 后可用 `tests/phase06/operations-results.mjs` 验证 Schema。
- 仍不等同于 IANA/DST 支持、定时检查更新、全实例/跨平台迁移、真实账号在线统计或 Unix 原生实机验收。`--observe-bridge-expiry` 只证实真实 listener 未握手过期，不证明真实在线框架 Fresh→Stale 链路。
