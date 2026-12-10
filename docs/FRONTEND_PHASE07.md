# Phase 07 前端交接：按连接范围启用能力

这是当前已实现 transport 和 capability 的交接，不是 UI 实现或验收。以 [API](API.md#phase-07-远程-https-桌面与发行)、[OpenAPI](../schemas/openapi.json) 与 [测试证据](acceptance/phase-07.md) 为准。

| 界面上下文 | 使用方式 | 不显示或降级 |
| --- | --- | --- |
| 本机 Tauri | `DesktopTransport` 和 `TsukimiClient`；原生 `main` 窗口可访问已注册命令 | 不接受 renderer 任意 shell/fs。停止本机 owner 使用原生菜单的确认和收据，不让远程选择影响本机操作 |
| 桌面已审阅 HTTPS 登记 | `listDesktopRemoteHosts(invoke)`，选择登记名后 `DesktopRemoteTransport(invoke, name)`；`probe()` 仅测试 TLS/观察身份，`login()` 后才协商角色/权限 | 只支持 host/snapshot/事件轮询和登录生命周期。隐藏远端文件浏览、WSS、账户管理和所有远程控制；不弹本机选择器。重开后需要重新登录，不能默认记住密码 |
| 同源 HTTPS Web | `HttpTransport` → `login` → `remoteHost`；`remoteSnapshot` + 同主机 `remoteEvents` 或 `openRemoteEventStream` | `remote.files` 可用时才请求远端相对目录，功能只限名称/类型。没有本机托盘、目录打开、窗口控制、自启或凭证存储按钮 |
| 默认回环 HTTP Web | 原 `HttpTransport`、`openEventStream` 与回环角色 | 不显示远端能力；Web admin 不获得本机 IPC 的实例、数据库或终端权限 |

- 数据与选择使用 `(连接来源, hostId, instanceId)` 键；显示名、实例 ID 或原始游标数值不能单独代表连接。主机切换后只渲染新连接的数据。快照与事件页使用该主机的游标；过滤掉所有事件的页也可能推进，不能把序号间隔列为丢包。浏览器订阅断开后优先使用该主机的最后确认点续订；收到 `resync` 或权限变化须丢弃旧视图并重新取快照。
- 将 `offline`、`authenticationRequired`、`identityMismatch`、`incompatibleProtocol`、`resyncRequired` 和作用域 403 显示为不同状态。401 要求重新登录，不把旧快照标为当前。身份不符、证书不受信、重定向均不提供跳过验证操作。账号角色变更后不复用旧缓存或 CSRF；勿将密码、Cookie、CSRF、私钥或 URL 认证参数写入日志、持久配置、Web Storage、事件或诊断。
- 同时检查服务端 `remote.instances`、`remote.events`、`remote.files` 和当前客户端入口；存在 capability 不代表该角色对所有实例有效。管理员维护命名账号和审计只在 HTTPS owner 的本机 IPC；无可用 transport 或 capability 给出原因，不模拟成功。保守隐藏尚未实现的远程动作、OS 凭证库、自启、系统通知、通用选择器和线上更新。
- Web 仍嵌入明确标识的开发页；桌面远端 WebView、正式移动页面及真实用户可访问性未验收。正式界面工作等下一阶段授权；文本资源须提供简体中文与英文。
