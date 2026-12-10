# ADR 0011：Web 会话恢复与 Phase 10 契约变更

延续 [ADR 0010](0010-v1-handoff.md) 的 API v1、显式冻结、兼容与证据门禁。新增 `GET /api/v1/auth/session` 与 SDK `resumeSession()`。复用 `Session` DTO，原有登录、退出、Cookie 名称、写权限、事件及 Bridge wire 不变。

- 只允许 Web 回环及已配置 HTTPS，当前 Cookie、权限与时效按原鉴权实现校验。精确 `Host`，有 `Origin` 则必须匹配；必须显式发送 `X-Tsukimi-Protocol: 1`；存在 `Sec-Fetch-Site` 时须为 `same-origin`。不开放 CORS，不在 URL 放凭证。
- 返回当前角色、到期时间与同一 CSRF proof，不发 `Set-Cookie`、不续期、不轮换，响应 `no-store`。只在 owner 内存持有可恢复的随机 CSRF proof；高权限 Cookie token 仍只留摘要。写请求仍要求匹配 Origin 与 CSRF，旧会话撤销与权限规则不变。
- 浏览器先恢复再引导 Web 页面访问。旧 Server 如报告无该路由，前端保留读与重新认证提示；不自动重放写操作。桌面 IPC 和原生 HTTPS 连接不依赖该端点。

审查：与 `target/phase10-evidence/takeover-source.zip` 内的原始 OpenAPI 结构比较，移除新路径后完全相同。新操作在生成的 SDK 与开发 Mock 路由表中都有映射；Mock 只接收显式 Session 场景，不模拟登录或真实会话。允许以 `pnpm contracts:freeze` 记录这一项兼容增量，冻结校验保持启用。
