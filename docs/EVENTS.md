# API v1 事件与快照

`plugin.protectionChanged` 是本机 IPC 的变更通知。收到通知、连接恢复或快照重建后，客户端分页读取 `GET /api/v1/plugins/market/protection`，按持久化的已读状态显示弹窗。通报依据、路径和实例名称只从本机授权接口读取。

契约：[本机事件](../schemas/event.schema.json) · [本机流](../schemas/stream.schema.json) · [远端事件](../schemas/remote-event.schema.json) · [远端流](../schemas/remote-stream.schema.json) · [Bridge 私有协议](../schemas/bridge.schema.json)。Bridge 序号、一般列表、PTY 日志、Redis SCAN 和公共事件各自独立，不能互换。

## 读取与恢复

1. 绑定认证及主机上下文。本机 IPC 和回环读 `snapshot()`（`settings/instances/tasks/cursor`，viewer 无 settings）；HTTPS 先 `remoteHost()`，确认身份与 `remote.instances`、`remote.events`，再 `remoteSnapshot()`（`hostId/items/cursor`）。只有投影读取权时显式刷新快照，不调用未授权事件。
2. 从快照读 `events({after,limit})` 或 `remoteEvents({after,limit})`。`after` 为非负安全整数。**应用整页后**保存 `cursor`，即使 `items:[]`；`hasMore` 表示还有未扫描记录。不能用最后可见事件替代扫描游标，或假设 `seq` 连续。
3. `watchEvents` 通过 REST/IPC 轮询：`snapshot` 整体替换、`events` 幂等应用、`reconnecting` 显示退避、`resync` 标旧视图并等下一快照。`409 RESYNC_REQUIRED` 重新取快照；断线从最后接受页恢复。401/403、主机/授权变化、非法回复和重试预算耗尽交由 UI 处理，不隐式登录或回退 Mock。切换/注销/销毁时使用 `AbortController` 停止等待。

```ts
import { watchEvents } from "@tsukimi/sdk";

const controller = new AbortController();
for await (const update of watchEvents(transport, {kind: "local"}, {signal: controller.signal})) {
  if (update.kind === "snapshot") replaceState(update.snapshot);
  if (update.kind === "events") applyPageAndRememberCursor(update.items, update.cursor);
  if (update.kind === "resync" || update.kind === "reconnecting") markStale(update.kind);
}
```

上述处理函数由页面实现，外层捕获错误。HTTPS 传 `{kind:"remote",hostId}`。`cursor.hostId:"local"` 仅区分投影，不是跨本地 owner 的 ID；换数据根、连接或授权上下文时重置。

| 类型 | 前端动作 |
| --- | --- |
| `settings.*` | 重新读取设置或快照；保留未提交编辑，revision 冲突提示合并。 |
| `task.*` | 合并或读回该 task；终态再刷目标，事件未到时直接读取 Task，不猜测进度。 |
| `instance.*` | 失效相关页面并按 `instanceId` 精确读回；忘记登记后退出详情。`instance.logTailLost` 表示日志尾部未确认完整。 |
| `instance.isolationChanged` | 本机运行策略已提交，data 包含新 revision 与 mode。读回该实例策略，编辑冲突时由用户重新同步并确认。执行是否可用以能力响应为准。 |
| `RemoteEvent` | `taskId:null/data:{}`，只表示授权类型的变更；刷新远端投影，不查询本机私有详情。 |
| 即时 `telemetry/log` | 回环 admin 的 WebSocket 即时提示，非业务日志；真实 PTY 文本从 `instanceLogs` 独立游标读。即时帧不推进 durable cursor。 |

实际类型以 [生成枚举](../packages/sdk/src/event-types.ts) 为准。WS 是可选实时提醒：回环 `openEventStream(after,handler)`，HTTPS `openRemoteEventStream(hostId,after,handler)`，均需同源 Cookie；HTTPS 只走 WSS。底层 helper 不管理续接；收到 `resync` 或坏帧后重取快照，普通断线后用 REST 扫描游标补齐。一个视图只有一个权威应用流，另一流可仅用于失效提示。桌面远端不支持 WSS，本机 IPC 没有 push。
