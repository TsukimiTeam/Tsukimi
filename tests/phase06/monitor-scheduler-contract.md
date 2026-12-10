# Phase 06 资源历史与计划任务接线

以下均为当前用户 `local` IPC 专用实例路由，复用 `Engine::mutate` 的幂等键事务。注册 `mod resource_history; mod schedules;` 和迁移 `0008_resource_history_schedules.sql`，在 owner 恢复后调用 `Engine::start_resource_history()`、`Engine::start_schedules()`。

| 方法 | 实例相对路由 | Engine 方法 |
| --- | --- | --- |
| GET | `resource-history?resolution=raw&after=0&limit=50` | `read_resource_history(id, query)` |
| GET | `run-history?after=0&limit=50` | `read_run_history(id, query)` |
| GET | `schedules?after=0&limit=50` | `read_schedules(id, query)` |
| POST | `schedules` | `mutate_schedule(transaction, id, None, body, actor)` |
| PUT | `schedules/{scheduleId}` | `mutate_schedule(transaction, id, Some(schedule_id), body, actor)` |
| GET | `schedules/{scheduleId}/runs?after=0&limit=50` | `read_schedule_runs(id, schedule_id, query)` |

- 任务执行分发：`instance.scheduledRestart` → `execute_scheduled_restart(work, cancellation)`；`instance.scheduledSqliteBackup` → `execute_scheduled_backup(work, cancellation)`。拒绝任务 retry 路由重放这两种任务。定时重启复用 `execute_lifecycle`，采用 `expectedSessionId` 和原 `intentGeneration`；`stop_instance` 中要复核该活动会话仍关联当前 owner 以及拿到内存句柄后的相同 session ID 和非关闭状态，检查失败不得续启动。
- 所有页均为 `{items,cursor,hasMore}`，`after` 默认 `0`、`limit` 默认 `50`，允许 `1..100`。质疑缺样时看采样条目时间和完整性，不用 0 填空。资源页再附 `{resolution,sampleIntervalSeconds,rawRetentionSeconds,hourlyRetentionSeconds}`。
- `raw` 资源条目：`{seq,sessionId,timestamp,processCount,residentBytes,cpuTimeMs,cpuCores,processUptimeMs,complete,limitations,bridgeState,bridgeSampleAt,node,accounts,plugins,ready,projectAvailableBytes,redisMemoryBytes}`。`bridgeState` 枚举 `unavailable|connecting|fresh|stale|incompatible`；Node 复用 `BridgeMetrics`，只使用同会话新鲜观察。账号聚合 `{online,offline,connecting,unknown,longestObservedOnlineMs}`；插件聚合 `{loaded,failed,unknown}`，均无标识。`cpuCores` 是相邻同会话完整样本累计 CPU 时间除以单调进程 uptime 差，1 代表一个核，不百分比。RSS 对共享页会重计，Unix 进程组可能不完整。`projectAvailableBytes` 是项目卷可用空间，不是项目用量。`redisMemoryBytes` 仅从同一自有 Windows DB 已验证的状态取得，400 毫秒上限，外置/禁用/未知/超时为 null。每实例 30 秒时间槽，每 5 秒最多处理四实例，拥塞会留空；原始保留 24 小时。
- `hourly` 条目：`{seq,startAt,endAt,samples,completeSamples,residentSamples,residentBytesAverage,residentBytesMax,cpuSamples,cpuCoresAverage,cpuCoresMax}`。仅返回已结束的 UTC 整小时桶，保留 30 天；平均值以真实观察为分母，分母为零返回 null。该分辨率只聚合进程 CPU/RSS，不补历史 Bridge/数据库样本。
- 运行事件条目：`{seq,timestamp,type,classification,taskId,sessionId,reason,exitCode,restartAt}`。`type`：`instance.started|instance.stopped|instance.exited|instance.startFailed|instance.ownerInterrupted`；分类 `started|automatic_recovery|scheduled_restart_started|manual_restart_started|start_failed|unknown_exit|unknown_cleanup|scheduled_restart_stop|manual_restart_stop|framework_restart_intent|framework_shutdown_intent|manual_stop|owner_stop|abnormal_exit`。框架 intent 不等于框架重启完成；历史事件来自原持久化日志，不重新计数。`exitCode=null` 和不带可信 intent 的零退出均不猜测。
- 调度写入 `{confirmed,revision?,action,sqlitePath?,confirmedSensitive?,recurrence,missedPolicy,enabled}`，返回 `{id,index,instanceId,action,sqlitePath,recurrence,missedPolicy,enabled,revision,nextRunAt,createdAt,updatedAt}`。创建不得携带非空 revision；更新必须提交读到的 revision。`action` 仅 `restart|sqlite_backup`。Windows `sqlite_backup` 需显式 `confirmedSensitive:true` 和受限 `data/db/` 相对 `sqlitePath`，复用 WAL 一致快照、归档限额和路径校验。不可在此填写命令、凭证或外部库位置。`restart` 不接受数据库参数，只对已运行的当前 owner 会话生效。检查更新未开放。
- `recurrence` 为 `{kind:'interval',intervalSeconds:300..604800}` 或 `{kind:'daily',hour:0..23,minute:0..59,utcOffsetMinutes:-840..840}`。固定偏移不自动调整 DST；不支持隐式本地时区和 IANA 区域。首次触发在启用/编辑之后。`missedPolicy` 为 `skip`（最新窗口迟到超 90 秒跳过）或 `run_once`（只处理最新窗口，超 24 小时跳过），不补发逐条历史。失去原 owner 的实例不会被固定调度自动启动。忙时跳过，不后台重试。变更/禁用阻止未领取执行权的窗口，不撤回已经获取持久化 dispatch receipt 的任务。
- 调度历史 `{seq,id,scheduleId,revision,scheduledFor,observedAt,missedOccurrences,state,taskId,skipReason,errorCode,dispatchedAt,finishedAt}`；状态复用现有 TaskState 并加 `skipped`。跳过原因 `missed_window|catch_up_expired|instance_busy|instance_not_owned_running|instance_forgotten|platform_unsupported|task_queue_full`。按窗口去重、推进游标与任务入队同一事务。历史 30 天；普通任务/audit 不由该历史保留规则删减。排除挂起操作中的任务不提前清理。

本文件是接口和安全语义，不作为执行证据。测试日志与实际平台结论见 Phase 06 验收。
