# v1 状态机与恢复边界

状态由当前管理 owner 保存，界面不从框架名、进程名、退出码、连接断开或按钮行为补造状态。以 [OpenAPI](../schemas/openapi.json) 的 DTO、[事件规则](EVENTS.md) 与 [SDK](../packages/sdk/src/generated.ts) 为接口来源；这里解释状态之间的区别。

## 管理 owner 和窗口

| 观测 | 界面可据此判断 | 不能判断 |
| --- | --- | --- |
| 经私有 IPC 获得健康响应 | 已连接到该数据根的当前 owner；Desktop 和 Server 均复用同一业务引擎 | 框架、数据库或平台账号已经就绪 |
| 窗口隐藏或仅退出 GUI | 不请求停 daemon；重开经鉴权重新附着，重新读取状态/日志 | daemon 崩溃或系统重启后仍能保活 |
| 停止确认接受，返回 `{stopping:true}` | 该请求已获接受；owner 停止认领新任务并等待已认领操作收尾，再停止自有实例 | 所有子进程已退出，数据库已保存 |
| 同一 `ownerGeneration` 的成功停止收据 | Windows GUI 可据此退出；未经过确认的窗口关闭仍走托盘 | 不同 generation、无收据、Socket 断开或发现文件消失均不能作为成功证据 |
| 失去连接或 owner 换代 | 提示断线，重新获取认证连接和 snapshot；恢复过程可将任务标记 `interrupted`、进程标记 `unknown` | 不能据旧 PID 发信号、发终端输入、自动接管或重放旧停止请求 |

Windows 单实例 GUI 的范围为同一登录会话、SID 和数据目录文件身份；重复启动只激活窗口，不转发命令、不提高权限，也不替已打开窗口补启离线 daemon。远程主机各自维护认证、`hostId` 和游标，不因本地退出、托盘或停机而产生远程控制。

## 任务

```text
pending → running → succeeded | failed
pending | running | paused → cancel_requested → cancelled
pending | running | paused | cancel_requested → interrupted
```

- 接口返回任务 ID 表示已入队，不等于运行或完成。`paused` 保留在状态枚举中，目前不能由界面暂停或恢复。进度看 `progress` 的实际阶段和单位；没有总量时显示不确定进度。
- `cancel_requested` 表示正在处理取消，不承诺已回滚。确认启动/重启的取消可能排入新的停止补偿并使旧代次失效；仍要读最新实例进程。某个动作已经提交时，任务收据/检查点可能保留实际结果；不要以任务失败或断线推断无副作用。
- 同一资源排队且互斥，任务状态及事件在 SQLite 内一并提交。owner 启动或正常关闭后清理失去执行者的工作，以 `interrupted` 结算未完成任务和释放任务锁，不自动执行原任务。
- 允许重试的 `failed`、`cancelled`、`interrupted` 才能创建新任务 ID，记录 `attempt` 加一和 `retryOf`；旧记录不改回 pending。旧实例生命周期/计划任务、配置提交或恢复要求重新读取、重新审核并确认，禁止用通用 retry 重放。HTTP/IPC 超时不表示业务未入队；先对照原幂等键、任务/读取结果，不自动创建新动作。

## 实例意图、实际进程与数据库

| 维度 | 实际状态 | 前端行为 |
| --- | --- | --- |
| 意图 | `desiredState: stopped` 或 `running`，另以代次区分用户操作、调度和取消 | 启停按钮根据权限、当前动作及复验后的会话启用；不抢跑更新观察状态 |
| 进程 | `state: unknown`、`starting`、`running`、`stopping`、`stopped`、`failed`、`backoff` | 启动预留 session 和 runtime leases 后才创建 OS 进程。`running` 不代表 Bridge 或账号就绪；用当前 `sessionId` 区分历史 PID/新会话 |
| 有界重启 | 意外退出可能进入 `backoff` 并有 `restartAt`；预算耗尽转 `failed/crash_loop` | 停止请求清除旧意图和退避；计划重启还需匹配原 session、意图代次和配置。界面不在计时结束时自行 POST 启动 |
| 框架退出提示 | 具有最近的同 session、同 runtime ID 的 `restart_intent` 或 `shutdown_intent` 时推导对应 `reason` | 提示并非进程控制回执。有证据的框架停机提示不排自动重启；无证据保留 `unknown_exit`。不根据 OS 码 `0` 推断重启 |
| 树回收/保存 | 正常停止先协作中断，再回收自有树；仅对自有 Redis 请求 `SHUTDOWN SAVE` | `tree_cleanup_unconfirmed` 保留句柄、身份和租约，显示 `unknown`，不可绕过启动/forget。树已退出但保存未确认仍报告错误，不能显示数据库已保存 |
| 崩溃后的旧会话 | `owner_interrupted`，清除自动重启时间并展示 `unknown`；Windows 以可证实的旧身份查询判断是否能释放租约 | 没有活句柄不接管。身份缺失、无法核实或 Unix 回收不能证明时，保持 `OWNER_RECONCILIATION_REQUIRED`；连接或重新打开 GUI 不解除保护 |

管理多个实例或进程树不等于权限沙盒。Windows Job 分配成功后才恢复挂起进程；Unix process group/PTY 的能力和恢复限制按原生验收矩阵声明。计划、UI 或渲染器不能按进程名或裸 PID 杀进程。外部数据库/进程不会成为托管树，也不会被“停止所有实例”关闭。

## 终端和日志

- 终端输入需 `local` 权限、单独确认和当前 `sessionId`；入口限制 UTF-8 字节数，先提交不含原文的审计及 `unknown` 单次收据，再试入有界队列。`queued` 只表示入队，不证明子进程读到或执行；`not_sent` 带错误码；`unknown` 需看日志或重新读状态。相同幂等键只取已存收据，禁止用新键自动重放。resize 也必须针对当前可交互会话；终端不可用不代表实例未运行。
- 日志是实例自己的游标，不是全局事件游标。`sessionId` 可分段识别前一进程的记录；`gap=true` 表示前段已轮转，`earliestSeq` 给当前最早保留项，游标超过最新位置返回 `RESYNC_REQUIRED`。`instance.logTailLost` 表示关闭时尾部未完整交付，不与轮转 gap 混用。
- 重连拉取新的过程快照，比较 session，分页追赶后再启用输入。保留 ANSI 的输出仍是文本/终端数据，不能作为 HTML、凭证链接或代码执行。原生进程授权不因看到远端日志或拥有 Web admin 而获得。

## Bridge 新鲜度与权限

| 传输观测 | 含义及展示 |
| --- | --- |
| `unavailable`（实例投影） | 未配置、无 live session 或不支持，基础启停、文件、日志和 OS 指标不因此失效 |
| `connecting` | 已预留或已握手、等待匹配的完整快照；无足够证据显示账号在线 |
| `ready` | Bridge 通道能提供观测；框架 `snapshot.ready` 仍可为 `null`，独立于数据库与账号 |
| `stale` / `fresh=false` | 掉线、心跳/样本失效或需要补完整快照。旧样本用于历史，不作为当前指标；账号/Redis 可投影为 unknown，不默认填 offline、0 或新的在线时间 |
| `incompatible` / `revoked` | 协议能力不兼容或当前会话撤销。撤销清理活连接/挑战授权；观察数据不能再用于调用 Guoba 等回调 |

重连通过实例及会话认证、随机 challenge 和协商能力。相同 Node runtime 的 seq 继续递增；新 runtime ID 在同一会话是 `runtime_replaced` 观测，不证明发生了 Unix exec 或 PID 变化。缺帧/不一致请求完整快照；不以 `ready` 代替 `fresh`。登录/挑战、Miao PM2 接管、TRSS internal/Unix exec 和非 Windows 原生未通过的能力保持禁用。动态配置回调超时可能已经修改数据，需重读结果，不宣称自动回滚。

演进依据：[ADR 0002](decisions/0002-lifecycle.md)、[ADR 0006](decisions/0006-instances-lifecycle.md)、[Bridge Wire](../crates/core/BRIDGE-WIRE.md)；本轮复验见 [Phase 08 生命周期证据](evidence/phase-08/lifecycle.md)。
