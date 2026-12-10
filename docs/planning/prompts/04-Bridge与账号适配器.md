# 阶段 04 — Tsukimi Bridge、运行时状态与账号适配器

遵守总纲，读取阶段 00–03 和实际框架源码。开发 packages/manager-bridge（TypeScript 源、兼容目标 Node 和框架插件加载的 JS 产物）及 Rust bridge service。基础功能不得依赖 Bridge。

- Bridge 轻量、可单独安装/更新/卸载/禁用、版本锁定与回滚；尽量无侵入不修改 Yunzai 核心，不强制安装锅巴本体。新建实例默认建议安装，已有项目由用户确认。对不兼容框架版本显示 unsupported。依赖安装不能污染其他插件；明确许可证和第三方依赖。
- Bridge 主动连接 daemon 的本地认证 endpoint（loopback WS 或已验证 IPC），每实例独立 token、启动 session ID、协议版本/能力握手、心跳、超时、重连退避、消息大小限制、RPC allowlist、速率限制、请求关联、event seq 与快照对账。启动时由 daemon 安全注入凭证；敏感值不打印、不放公开 URL，token 可轮换撤销。不能暴露公网监听或任意 JS eval/module import/shell RPC。一个 Bridge 失效不影响其他实例和进程操作。Bridge 的权限不等于安全沙盒，同进程插件可共享权限，记录风险。
- 实现框架专属 runtime adapter：运行时 ready、加载插件列表/失败状态（与磁盘安装状态分开）、Node process.uptime、RSS/heap/CPU（明确统计口径）、事件循环延迟、框架与 Redis 客户端状态、机器人在线列表、账号及 adapter 标识、头像/昵称仅在实际提供时展示、online/offline/connecting/unknown 等真实状态。不同平台同名账号用复合 ID；断连显示 stale/unknown 而非假 offline。获取首次在线时间以真实来源为准，未知则注明观测起始时间；持久化历史，不伪造累计在线。
- 运行会话：启动 ready、意图 restart/shutdown、进程退出、Unix exec 原地替换、会话 ID 变化、外部/未知事件分类。结合 supervisor 记录手动重启、机器人指令重启、计划重启、崩溃及恢复；去重，不把所有 exit 0 计为正常重启。不改变框架既有行为，确需钩子时用可撤销、版本验证的兼容方案。
- 适配器注册：优先支持 TRSS ICQQ-Plugin、OneBot v11、QQBot 等已验证上游接口，逐步覆盖 QQGuild、Telegram、Discord、KOOK 等实际存在且兼容的适配器；Miao 依据自身登录接口。提供安装状态、配置 schema、连接状态和可执行操作 capabilities；安装/依赖/配置由相应 service 处理。登录、扫码、验证码、设备验证、签名服务配置、退出/重连只通过已有适配器受支持接口或经过授权的终端交互；不得重新实现协议、绕过验证或使用未经授权的私有包。用户输入凭证通过受限 RPC、脱敏、无持久化临时数据；二维码和验证事件限制接收人、过期失效。不要假装所有适配器都支持所有动作。
- TS 插件发布产物和 Rust 协议互测，提供 mock bridge fixture 仅用于测试，记录每个 capability 的框架版本范围、依赖、失败降级和权限。公开账户 DTO 不包含 password/token/secret，避免记录私聊内容。支持用户禁用高级监控。

验收：两个实际框架最小加载/鉴权/断连重连、真实进程指标、运行会话识别和重启事件；使用受控 fixture 测账号事件与登录挑战过期，真实账号操作仅用户授权后；无 Bridge 时仍能安装、启停、日志；坏 token、错误实例 ID、版本不兼容、过大消息被安全处理。同步 OpenAPI、Bridge schema、SDK、Mock、验收与 capability 矩阵，停止等待 05。
