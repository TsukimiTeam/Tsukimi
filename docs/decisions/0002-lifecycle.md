# ADR 0002 · 生命周期、任务与恢复

2026-12-07 采纳以下决策。两框架随 commit 演进，实际启动方式由有证据的框架适配器提供。

| 维度 | 状态或转换 | 界限 |
| --- | --- | --- |
| 实例意图 | `stopped`、`running`，手动重启另记带 ID 的操作意图 | 先持久化意图和操作代次，停止优先于旧代次的自动重启 |
| 进程观测 | `unknown → starting → running → stopping → stopped`，另有 `failed`、退避中 | 进程存在不等于 runtime ready；创建/退出/接管均需所有权证据 |
| Bridge | `unavailable`、`connecting`、`ready`、`stale`、`incompatible` | 会话变更重新握手，账号状态从新快照获得 |
| 任务 | `pending → running → succeeded/failed`；支持时 `running ↔ paused`；`pending/running/paused → cancel_requested → cancelled`；失去执行者可为 `interrupted` | 原子提交点后按已提交的真实结果结算；新 attempt 重检查点与资源锁，保留原记录 |

正常启动按数据库就绪、框架进程、可选 Bridge ready 顺序。只在授权且拥有服务时管理数据库，停止顺序相反。Windows 持有 Job Object，最后所有者关闭时回收托管树；子进程进入 Job 后才能运行。Unix 用进程组/PTY，daemon 异常退出后必须重新核验，不能保证所有遗留子进程自动清理。PID 加创建时间、可执行文件和会话共同校验。所有权不确定时保持 `unknown` 并阻止重复启动。

GUI 退出只切断客户端。daemon 崩溃与系统重启都要求取得锁、读取持久化意图、核验现存进程/数据库、标记中断任务，再决定恢复。正常停止先撤销重启意图，向被管理的框架发出对应的优雅停止，超时才清理已确认的进程树。外部服务/导入进程有独立所有权，不按名称或裸 PID 停止。

机器人命令、手动操作、计划操作和崩溃分别记录。结合 framework commit、模式、进程事件、Bridge 会话和明确意图判定；Unix 原地 exec 可能保留 PID，Windows 新进程可能脱离旧父子关系。退出码本身不足以解释意图。未知记录为 `unknown`，重复事件按 session/operation 去重。限制滑动窗口重启次数、指数退避并提供手动恢复，避免 PM2 与 Daemon 同时重启。

**本轮约束的由来：** Windows 实测中，协作停止和 daemon 崩溃后被 Job 回收的 worker 都报告退出码 0。固定 TRSS 的 Windows external 路径中，两条经真实 stdin 分派的指令产生不同结果：`#重启` 为 `restart/0`，`#停机` 为 `exit/255`；同时核对了专用 Redis 中的上游意图记录。该实验止于进程退出，既不证明已经拉起新进程，也不代表别的框架或版本退出 `0` 就是重启。固定 Miao 的前台指令存在转入 PM2 的路径，因此在完成单所有者、真实指令和进程树复验前，不能开放无人值守的自动接管。详见[原生实验](../evidence/phase-00/windows-native.md)、[指令实验](../evidence/phase-00/framework-dispatch.ndjson)与[方法直调对照](../evidence/phase-00/framework-results.ndjson)。
