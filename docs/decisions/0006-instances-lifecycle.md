# ADR 0006：实例、进程树、数据库与输入提交边界

日期：2026-12-08。状态：Phase 03 的 Windows 实现已接入，原生及故障注入结果逐项见[验收报告](../acceptance/phase-03.md)。完整框架默认启动、其他平台和发行尚未验收。

## 所有权与启动

Daemon 或独立 Server 是同一数据根的唯一 owner。Desktop 只通过当前用户 IPC 控制它，不持有子进程。新增 `framework` 处理固定源码与安全项目根，`supervisor` 处理 OS 进程与终端；数据库、日志及生命周期状态留在 core，避免创建空 provider crate。

迁移 5 增加实例详细配置、源码安装计划、进程会话、运行时租约、重启历史与日志表。旧版本迁移先保存真实一致备份。实例导入只读识别，并依据规范路径和目录身份防止别名重复；forget 仅删除管理关联，不删除项目、数据库或备份。

启动前复验项目根、JS 入口、运行时哈希和绑定；持久化新的 session/意图代次及 runtime lease。Windows 进程挂起创建、分配 Job 后才执行，并使用 ConPTY；不继承全局 PATH 改动。环境继承默认关闭，仅注入必要 Windows 系统变量、显式普通配置和受保护的实例数据库凭证。用户确认的 JS 入口仍可执行当前用户代码，不是权限沙盒。

固定 TRSS/Miao profile 未完成真实冷启动和内部重启验证时保持 `verified=false`，默认启动明确拒绝。`instance.checkout` 表示固定源码和 Miao 必需插件就绪；`instance.install` 仍为 unsupported，任务返回 `complete=false`、依赖检查点及剩余授权要求。不得以 fixture 或 checkout 成功替代安装成功。

## 停止、故障与数据库

每个受管 session 保存 PID 和创建身份，并持有实际进程句柄/Job。停止意图优先于退避和自动启动，取消启动会生成停止补偿；旧 lifecycle 任务不能通过通用 retry 重放。优雅中断超过期限才回收已拥有的树，不通过可执行文件名杀进程。

只有确认实例树和自有数据库树已退出才能释放租约。保存失败与进程回收未确认分别记录；后者保留身份与引用，阻止重复启动。日志消费者在终端关闭后继续排空，超过期限必须记录尾部丢失。未经证实的退出归类 unknown，不把某个退出码当作机器人停机/重启指令。

Windows 默认 redis-windows，每实例独立 loopback 端口、私有目录和随机密码。预留端口后启动，随后用真实 TCP owner、鉴权与健康检查复验；框架进程结束后发送 `SHUTDOWN SAVE` 并确认树回收。共享/外部数据库不由 Tsukimi 停止。Valkey 原生管理须在 Linux/macOS 另验，不能由 Windows 结果推断。

owner 异常退出默认不承诺进程无损保活。重新打开数据库时记录 `owner_interrupted/unknown`，不凭持久化 PID 收养或杀进程；显式新启动先检查旧身份是否仍活跃。正常 owner shutdown 等待请求提交与停止补偿，并保存停止原因。自动重启使用滑动窗口、指数退避和次数上限；手动操作需读取当前 session。

## 权限、事件与不可逆输入

本阶段实例执行、终端、项目文件及任务结果仅授权 `local`。HTTP admin/viewer 的 capabilities 显示权限原因；任务详情/retry/cancel 也重新检查权限，不能利用通用入口绕过。关联私有实例或 `instance.*` 任务的事件从通用 HTTP/WS 流中过滤。游标根据扫描到的原始 seq 前进，空可见页仍有效。

终端输入具有独立确认、session 绑定和 4096 字节上限。先提交不含原文的审计及 `deliveryState=unknown` 幂等收据，再尝试一次有界队列发送；随后保存 `queued` 或 `not_sent/errorCode`。后续收据持久化失败仍返回 unknown。相同幂等键返回已保存收据，绝不再次发送；queued 只表示队列接收，不证明应用读取或执行。未知输入需要用户根据真实日志判断，不能自动改键重试。

IPC 的帧读取和响应写入有超时，已鉴权业务 future 不因客户端超时、断连或停止接受新连接而取消。这样文件字节补偿与 SQLite 提交不会被 transport timeout 截断。进程崩溃仍可能发生在文件与 SQLite 两种存储之间；当前不宣称跨存储崩溃原子性。文件编辑使用 expected SHA-256、同目录原子替换、目录句柄和失败补偿，拒绝运行中修改、链接、越界及敏感目录。

## 边界

本决策不实现 Bridge、账号、任意 shell/RPC、PM2/外部进程接管、系统服务、自启、跨主机执行或资源限制配置。未完成项必须通过 capabilities 和验收报告可见，后续阶段不得把这些设计决定当作已运行证据。
