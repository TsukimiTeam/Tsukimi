# Tsukimi（月见）前后端联调问题与后端接口缺口清单

> **维护阶段**：Phase 09（前端正式开发与实机联调）  
> **原则**：遵守 [ADR 0010](decisions/0010-v1-handoff.md) 边界——前端不擅自修改 Rust 后端、`packages/sdk/`、`schemas/` 或冻结契约。本清单如实记录在真实联调与浏览器验证中发现的 SDK/后端缺陷、打包嵌入缺口及产品能力阻塞，供 Codex 在 Phase 10 联调修复与审计。

---

## Phase 10 处理结果

| 编号 | 状态 | 实际修改与结果 |
| --- | --- | --- |
| FBI-001 | 已修复，列明平台通过 | SDK 绑定默认 `globalThis.fetch`，保留注入，删除前端临时包装；真实 Edge 成功，正式 Windows WebView2 本机 IPC 和 Rust 远程双 TLS owner 复验通过。其他 WebKit 未测。 |
| FBI-002 | 已集成，Windows 子集通过 | Tauri 和 Headless 仅用正式 Vue，品牌应用/托盘/favicon，图标不再被构建覆盖；Edge 下 SPA F5、MIME、缓存、CSP、WS 通过；WebView2 从便携 ZIP 启动。NSIS 已生成只核对载荷；Web 终端、Linux 原生、其他 WebView 和安装器实际运行未验。 |
| FBI-003 | 部分 | 限定选择/打开、受限当前用户自启、固定本地通知已接入。Windows Shell 接受最终便携包测试通知；三种关窗和双框架 GUI 接管实跑。仍缺通知视觉送达/后台事件全覆盖、设置控件/原生选择器完整交互及 HKCU 自启实际启停（需授权）。 |
| FBI-004 | 已修复，回环实跑 | `GET /api/v1/auth/session` 恢复内存 CSRF、现行角色和到期时间；不续签 Cookie，保留 Origin/CSRF/RBAC。Edge F5 后 admin 成功写入、viewer 403、登出后会话 401；生产 HTTPS 全页未验。 |
| FBI-005 | 已修复，回环实跑 | 外观、主题色与语言各浏览器/profile 保存，非全局服务器设置；Edge 实际 F5 保留 Jade、语言及浅色。 |
| FBI-006 | 部分 | Windows x64 两真实默认入口、私有 Redis、Bridge、浏览器截图＋TRSS 恢复，R1 正式创建页实际 Miao 冷装与任务页重试已通过。创建页有工具计划审阅，备份页支持项目＋RDB 非覆盖恢复；独立 Windows Server 签名激活与失败撤回已实证。账号/适配器、Valkey/AOF、字体、跨主机/加密、桌面/在线更新、暂停、自定义市场未交付。见[需求覆盖](REQUIREMENTS_COVERAGE.md)及[集成报告](INTEGRATION_TEST_REPORT.md)。 |

## Phase 09 历史问题总览

| 编号 | 严重程度 | 类型 | 关联页面 / 模块 | 现状 |
| --- | --- | --- | --- | --- |
| **FBI-001** | **P0（Critical）** | SDK 浏览器兼容缺陷 | 全部 Web 页面（`packages/sdk/src/transport.ts`） | **前端已在 `factory.ts` 临时规避**，待后端修复 `@tsukimi/sdk` |
| **FBI-002** | **P1（High）** | 静态产物嵌入、SPA 路由、CSP 与图标覆写 | `apps/desktop/tauri.conf.json`、`apps/desktop/build.rs`、`crates/service/src/web.rs` | **Phase 10 联调必改项**（按交接边界 Phase 09 未动 Rust） |
| **FBI-003** | **P1（High）** | 桌面端原生 OS IPC 能力缺口 | `/settings`、`/welcome`、`/instances/import`、桌面关闭/托盘/通知/自启 | 前端已按真实能力降级展示指引 |
| **FBI-004** | **P2（Medium）** | Web 刷新页面后内存 CSRF 丢失导致写操作 403 | 全部 Web 写操作页面（`/settings`、`/instances/new`、登出等） | 前端已增加刷新后顶部重认证横幅与 403 引导 |
| **FBI-005** | **P3（Low）** | `Settings` DTO 缺少可选 `accentColor` 字段 | `/welcome`、`/settings` | 前端暂存 `localStorage`（非敏感外观偏好），不跨设备同步 |
| **FBI-006** | **P2（Blocked）** | 后端既定 `unsupported` / `planned` 业务能力矩阵 | 实例完整安装/框架启动、账号登录挑战、Valkey/托管字体、整实例备份、自动更新 | 前端均按真实 `capabilities` 诚实降级展示 |

---

## 详细问题记录

### FBI-001：`@tsukimi/sdk` `HttpTransport` 在 Chromium/WebView2 中直接调用 `this.#send(...)` 抛出 `Illegal invocation`

- **严重程度**：**P0（Critical，阻塞所有未注入自定义 `fetch` 的浏览器消费者）**
- **关联页面**：全部 Web 回环与 HTTPS 远程页面（首次加载 `/api/v1/health`、`/api/v1/auth/setup`、`/api/v1/auth/login` 等）
- **相关 API / 源码**：[packages/sdk/src/transport.ts](../packages/sdk/src/transport.ts#L228) 及 `HttpTransport.request` 中的 `await this.#send(...)`
- **复现步骤**：
  1. 在真实 Chromium 浏览器中执行 `const t = new HttpTransport({ baseUrl: window.location.origin }); await new TsukimiClient(t).health();`。
  2. 观察控制台与网络面板。
- **实际结果**：
  - 浏览器中未发出任何 `/api/v1/*` 网络请求。
  - 由于 `this.#send = options.fetch ?? globalThis.fetch` 将原生 `window.fetch` 绑定为 `HttpTransport` 实例方法，`await this.#send(...)` 以 `this = HttpTransport` 调用 `window.fetch`，Chromium/Blink 抛出 `TypeError: Failed to execute 'fetch' on 'Window': Illegal invocation`。
  - 随后的 `catch` 块将该异常吞并并转为 `TransportError("TRANSPORT_UNAVAILABLE", "API fetch failed", true)`，导致前端误判后端离线且无法触发 401 登录跳转。
  - 注：Node.js 24 的 `globalThis.fetch` 不校验 `this` 绑定，因此 Phase 01–08 Node 回归未暴露此缺陷。
- **预期结果**：在 Chromium、Edge WebView2、Safari WKWebView、WebKitGTK 及 Node.js 中均可直接无参构造 `HttpTransport({ baseUrl })` 正常发起请求。
- **影响范围**：所有在浏览器/WebView 环境直接调用 `@tsukimi/sdk` `HttpTransport` 的调用方。
- **前端临时规避**：已在 [apps/frontend/src/transport/factory.ts](../apps/frontend/src/transport/factory.ts#L59) 显式传入包装函数 `fetch: (input, init) => globalThis.fetch(input, init)`，并新增回归单元测试（[apps/frontend/tests/stores.test.ts](../apps/frontend/tests/stores.test.ts)），经实机 Chromium 验证通过。
- **建议修复方式（后端 / SDK）**：在 `packages/sdk/src/transport.ts:228` 改为：
  ```ts
  this.#send = options.fetch ?? ((input, init) => globalThis.fetch(input, init));
  ```
  或调用处改为 `const send = this.#send; await send(...)`，并补充浏览器/strict `this` receiver 回归单测。

---

### FBI-002：桌面端与 Headless Server 尚未切换嵌入 `apps/frontend/dist`、SPA 回退路由、CSP 审查与正式应用图标

- **严重程度**：**P1（High，Phase 10 正式打包前置项）**
- **关联页面**：桌面端壳（`tsukimi-desktop`）与 Headless Server（`tsukimi-server`）入口
- **相关文件**：
  - [apps/desktop/tauri.conf.json](../apps/desktop/tauri.conf.json)（当前 `"frontendDist": "ui"` 指向 Phase 03/07 开发探针页，且 CSP 为 `default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost`）
  - [apps/desktop/build.rs](../apps/desktop/build.rs)（每次 `cargo build` 运行 `development_icon()` 覆写 `apps/desktop/icons/icon.png` / `icon.ico`）
  - [crates/service/src/web.rs](../crates/service/src/web.rs)（`GET /` 返回硬编码开发页 `phase01.html`，响应头含 `Content-Security-Policy: default-src 'none'`，未挂载 `apps/frontend/dist/assets/*` 静态资源与 SPA history fallback）
- **复现步骤**：
  1. 运行 `apps/frontend` 生产构建生成 `apps/frontend/dist/`。
  2. 直接访问 `tsukimi-server.exe` 根路径 `/` 或运行 `tsukimi-desktop.exe`。
- **实际结果**：仍展示 Codex Phase 01/03 开发探测页面而非正式 Vue 3 前端；访问 `/assets/*.js` 或 `/instances` 返回 404；桌面编译覆盖正式图标。
- **预期结果**：
  1. `apps/desktop/tauri.conf.json` 的 `frontendDist` 指向 `../frontend/dist`（并核验 `xterm.js` canvas/DOM 样式是否需要放宽或兼容 `style-src 'self'`，Vue 主样式已严格静态外联无 runtime `<style>` 注入；同时确认 `connect-src` 支持 WebView2/WKWebView 对本机或受审 WSS 的连接需求）。
  2. `crates/service/src/web.rs` 嵌入 `apps/frontend/dist/` 静态文件，为静态文档响应设置允许同源脚本/样式/图标/WS 的 CSP（保留 API 路由 `default-src 'none'`），对非 `/api/v1/*` 的前端路由（如 `/login`、`/welcome`、`/instances/*`）返回 `index.html`（或保持安全白名单路由）。
  3. 停止在 `apps/desktop/build.rs` 中覆写正式图标，改为从 [apps/frontend/public/tsukimi-mark.svg](../apps/frontend/public/tsukimi-mark.svg) 及托盘 SVG 生成标准多分辨率图标资产。
- **影响范围**：Phase 10 桌面安装包、便携 ZIP 与 Linux Headless Server 单文件分发。
- **前端已完成准备**：`apps/frontend/dist` 已生成干净的纯静态 ES 模块与外联 CSS 产物，无任何 `@tsukimi/mock` 依赖，全部图片/SVG 均为本地同源静态资源。

---

### FBI-003：桌面壳缺少原生文件/目录选择器、桌面通知、窗口关闭偏好持久化与用户级开机自启 IPC

- **严重程度**：**P1（High，桌面端体验完整性，与 `docs/RELEASE_READINESS.md` P2 一致）**
- **关联页面**：`/welcome`（路径选择）、`/settings`（桌面与后台行为）、`/instances/new`、`/instances/import`、全局任务/崩溃通知
- **相关文件**：[apps/desktop/src/main.rs](../apps/desktop/src/main.rs)（目前仅暴露 `tsukimi_request`、`tsukimi_remote_request`、`tsukimi_remote_hosts`，窗口关闭事件硬编码隐藏至托盘）
- **实际结果**：
  - 无法在桌面端弹出系统原生目录/文件选择对话框，用户目前需手动输入绝对路径。
  - 无法在设置页切换“关闭窗口最小化到托盘 / 退出界面保留后台 / 停止全部托管实例并退出”并记住选择。
  - 无系统托盘原生通知推送与可选当前用户级开机自启开关。
- **建议修复方式（后端 / 桌面壳）**：
  - 在 Tauri 壳中新增受限且显式声明于 `capabilities` 的桌面能力：
    1. `desktop.dialog.pickDirectory` / `desktop.dialog.pickFile`（仅返回路径字符串，不直接授予任意文件读写）
    2. `desktop.window.closeBehavior`（`minimizeToTray` | `exitUiKeepDaemon` | `stopAllAndExit`，需与原生托盘菜单行为同步）
    3. `desktop.notifications`（基于 Tauri 原生通知权限）
    4. `desktop.autostart`（仅限当前用户启动项，默认关闭，开启前明示路径与作用对象）

---

### FBI-004：Web 模式刷新页面（F5）后内存 CSRF 令牌丢失导致写操作返回 `403 csrf_denied`

- **严重程度**：**P2（Medium，影响 Web 浏览器端日常使用连贯性）**
- **关联页面**：所有 Web 回环与 HTTPS 远程可写页面（`/settings`、`/instances/new`、`/login` 登出等）
- **相关 API**：`POST /api/v1/auth/login`、`POST /api/v1/auth/setup`、`POST /api/v1/auth/logout` 及所有写接口（[crates/service/src/web.rs](../crates/service/src/web.rs)）
- **复现步骤**：
  1. 在浏览器完成登录/引导后，按 F5 刷新页面。
  2. 浏览器仍持有 `HttpOnly` 会话 Cookie，因此 `GET /api/v1/health`、`GET /api/v1/capabilities`、`GET /api/v1/snapshot` 与 WebSocket 均返回正常（页面显示已登录 `ADMIN`）。
  3. 此时执行任意写操作（如登记实例、保存设置或点击退出登录）。
- **实际结果**：由于后端仅在 `POST /auth/setup` / `POST /auth/login` 响应体返回 `csrfToken` 且不将其存入非 HttpOnly Cookie，页面刷新后 JS 内存中 `csrfToken` 为空，所有写请求与 `POST /auth/logout` 均返回 `403 csrf_denied`。
- **前端当前缓解**：
  - [connection.ts](../apps/frontend/src/stores/connection.ts) 已跟踪 `hasMemoryCsrf` 并在 Web 刷新后于顶部展示明确的“只读浏览正常，执行修改前请重新登录”横幅与一键跳转按钮；
  - `csrf_denied` 在 `ErrorBanner` 中明确引导重新登录；`webLogout` 即使后端返回 403 仍可靠清空本地状态跳转登录页。
- **建议修复方式（后端）**：评估新增受同源 `Origin` + `Sec-Fetch-Site: same-origin` + `HttpOnly` Session Cookie 保护的 `GET /api/v1/auth/session`（返回 `{ role, expiresAt, csrfToken }`），使已认证 Web 标签页刷新后可安全恢复内存 CSRF 令牌而无需重新输入密码，同时仍不把任何凭据写入 `localStorage`。

---

### FBI-005：`Settings` DTO 暂未包含 `accentColor` 字段

- **严重程度**：**P3（Low，体验增强）**
- **关联页面**：`/welcome`、`/settings`
- **相关 API**：`GET /api/v1/settings`、`PATCH /api/v1/settings`
- **实际结果**：后端 `Settings` 仅持久化 `theme`（`light|dark|system`）与 `locale`（`zh-CN|en`），未包含主题色预设字段。
- **前端当前处理**：六套可访问主题色（`indigo`/`silver`/`jade`/`wisteria`/`amber`/`sakura`）持久化在浏览器 `localStorage`（纯视觉偏好、非敏感数据），即时生效。
- **建议修复方式（可选）**：如希望桌面端与本机 Web 同步主题色偏好，可在未来契约版本为 `Settings` 增加可选枚举字段 `accentPreset`。

---

### FBI-006：后端既定 `unsupported` / `planned` 业务能力阻塞项（继承自 Phase 08 `GUI_CAPABILITIES.md`）

以下为后端明确尚未开放（前端已按实时 `capabilities` 诚实降级、未伪造功能）的核心业务能力，供 Phase 10 联调追踪：

| Capability ID | 当前后端状态 | 受影响前端页面 | 前端降级表现 |
| --- | --- | --- | --- |
| `instance.install` / `instance.frameworkStart` | `unsupported` | `/instances/new`、`/instances/:id/overview` | 仅在桌面 IPC 提供受审固定提交源码签出（`instance.checkout`）与受审自定义 JS 入口启动；明确说明默认框架全自动安装与启动尚未开放。 |
| `accounts.login` | `unsupported` | `/instances/:id/accounts` | 展示 Bridge 观测到的真实账号与过期时间；明确提示当前不支持前端内嵌扫码/验证码流程，引导至经授权的交互终端。 |
| `runtime.fonts` / `database.valkey` / `runtime.systemInstall` | `unsupported` | `/environment`、`/instances/:id/database` | 在运行环境与数据库页面展示原因码与说明（Windows 截图使用系统字体、仅 Windows `redis-windows` 已实测）。 |
| `tasks.pause` | `unsupported` | `/downloads` | 仅展示后端支持的取消与重试按钮，不提供虚假暂停按钮。 |
| `instance.update` | `unsupported` | `/instances/:id/versions` | 提供只读 Git 分支/提交/脏状态核查，明确提示自动切换/更新未开放。 |
| `backups.instance` / `backups.encryption` / `backups.migration` | `unsupported` | `/backups` | 专注已实测的 SQLite 一致快照与空路径恢复，并透明列出未开放能力清单。 |
| `updates.apply` | `unsupported` | `/updates` | 提供离线 Ed25519 验签 CLI 指引与手动更新渠道说明，绝不伪造自动下载或替换进度。 |
| `plugins.customSources` / `plugins.remoteIndex` | `unsupported` | `/market` | 仅展示内置审核目录（4 项），并提示自定义插件源未开放。 |
| `schedules.updateCheck` | `unsupported` | `/schedules` | 仅开放已实测的定时重启与定时 SQLite 快照。 |

---

## 联调附加记录：Dev Proxy 精确同源约束

后端 [crates/service/src/web.rs](../crates/service/src/web.rs#L96-L118) 严格拒绝包含 `Forwarded` / `X-Forwarded-*` 头或 `Host`/`Origin` 不精确匹配监听地址的请求（防 DNS rebinding 与反向代理混淆）。
前端已在 [apps/frontend/vite.config.ts](../apps/frontend/vite.config.ts) 中配置 `TSUKIMI_DEV_SERVER` 精确代理（同时覆盖 HTTP 与 WebSocket 升级），移除 `X-Forwarded-*` 并对齐 `Host`/`Origin`，经真实后端与 Chromium 浏览器联调验证稳定工作。
