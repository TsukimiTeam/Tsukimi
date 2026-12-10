# ADR 0010：冻结 API v1 并交接前端

- 状态：已采纳，Phase 08；当前工作树无提交，未发布。
- 背景：后端与正式前端需独立推进。接口存在、运行平台、当前用户授权和已验收范围不能互相替代，开发 fixture 也不能代替生产数据或行为。

## 决策

1. 冻结路径 `/api/v1`、wire major 1、OpenAPI `info.version:0.1.0`。独立 JSON Schema（本机与远端事件、Bridge、Guoba/form 及其他 DTO）和 OpenAPI 进入 [冻结清单](../../schemas/v1.freeze.json)，以 UTF-8/LF SHA-256 验证；当前 `sourceCommit:null` 表示没有 Git HEAD。未来有提交时 `sourceCommit` 记录生成时的基础 HEAD，不声称未提交字节已被 Git 提交；清单摘要才绑定实际冻结字节。
2. `pnpm generate` 只更新生成 artifacts；`pnpm contracts:check` 校验 OpenAPI/Schema、生成结果和冻结清单；只有后端确认兼容及测试后可显式 `pnpm contracts:freeze`。CI 检测漂移，不自动修写。该清单不是可信发布签名。
3. 生成 SDK 不掺传输策略。三种 transport 共用 `RequestOptions.signal`，发送后不承诺服务器撤销。快照+分页 `watchEvents` 可在 HTTP/IPC/桌面远端使用，游标/失败类型见 [EVENTS](../EVENTS.md)。同源 WS/WSS 保持可选提醒，不将前端实时恢复委托给推测的序号连续性。
4. 页面按实际 transport、capability 和实例前置条件渐进启用。开发 Mock 明确选择、校验 v1 fixture、不认证或执行生产任务，不进入生产依赖。真实联调使用一次性私有 owner 与独立证据。
5. 前端负责 `apps/frontend`、`packages/ui`、可访问性/语言与 UI 测试；后端负责 Rust、Bridge、契约和 SDK 生成。接口提案注明权限、状态、错误、兼容和复验；后端同步并审核。正式静态产物规划 `apps/frontend/dist`，Tauri/Server 当前只嵌开发页，正式接入需后续明确授权和 CSP/原生验收。

## 影响

改动契约不能靠重新生成掩盖漂移；现场升级仍需单独签署和验收。账号/默认启动/系统安装/Unix 原生等不因冻结而自动可用。正式交接见 [FRONTEND_HANDOFF](../FRONTEND_HANDOFF.md)。
