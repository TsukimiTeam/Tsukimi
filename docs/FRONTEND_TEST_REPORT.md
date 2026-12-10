# Tsukimi（月见）Phase 09 前端测试与联调验证报告

> **测试日期**：2026-12-08  
> **测试环境**：Windows x64（OS Build `10.0.26300`），Node.js `24.6.0`，pnpm `11.25.0`，Rust stable `1.100.0`，隔离临时数据目录与本机回环端口（未触碰系统 PATH、未注册服务、未触碰用户生产 Yunzai 目录）

---

## 1. 验证结果总览

| 验证类别 | 执行命令 / 脚本 | 结果 | 关键证据与指标 |
| --- | --- | --- | --- |
| **前端生产构建** | `apps/frontend`: `vite build` (`Vite 8.4.1`) | **PASS** | `1884` 模块，耗时 `1.12s`；主样式 `6.41 kB` gzip，`@xterm/xterm` 独立懒加载 chunk `71.16 kB` gzip；产出位于 `apps/frontend/dist/`。 |
| **前端 TypeScript 类型检查** | `apps/frontend`: `vue-tsc --noEmit` | **PASS** | `0` 错误（启用 `strict`、`exactOptionalPropertyTypes`、零 `any`）。 |
| **前端 ESLint 规范检查** | `apps/frontend`: `eslint src tests --max-warnings=0` | **PASS** | `0` 错误、`0` 警告（强制 `@typescript-eslint/no-explicit-any: error` 与 `vue/no-v-html: error`）。 |
| **前端单元测试 / 组件 / Store / 终端与包体审计** | `apps/frontend`: `vitest run` | **PASS（24/24）** | 5 个测试套件全通过，包含生产包零 Mock 泄漏断言、xterm/WS 断线续订与 4096B 分片测试、Chromium `fetch` 绑定回归测试。 |
| **v1 契约防漂移与 Phase 01–08 回归** | `node scripts/contracts.mjs --check` + `tests/phase01..08/*.test.mjs` + `TSUKIMI_PHASE08_SERVER` | **PASS（83/83）** | 34 份冻结契约、226 DTO、112 操作零漂移；`apps/` 静态零 `@tsukimi/mock` 引用检查通过；真实 Rust loopback owner 测试通过。 |
| **仓库根 ESLint / TypeScript / Bridge 检查** | `eslint scripts packages tests/phase01..09 --max-warnings=0`；`tsc -b`；`node packages/manager-bridge/build.mjs --check` | **PASS** | 全部 `0` 错误、`0` 警告；Bridge 产物 SHA-256 校验通过。 |
| **真实后端 API + WS 断线重连 + Daemon IPC 联调** | `node tests/phase09/live-backend.mjs` | **PASS** | 启动真实 `tsukimi-server.exe` 与 `tsukimi-daemon.exe`，验证 401 拒绝、引导初始化、82 项能力、设置修改、平台/运行时/插件目录、实例登记、`watchEvents`、真实 WebSocket 实时推送与断线重连续读、`viewer` 403 隔离、登出及 Named Pipe `tsukimi.exe health`。 |
| **Tauri 桌面壳构建与 Rust 测试** | `cargo +stable test --locked --manifest-path apps/desktop/Cargo.toml --all-features` & `cargo +stable build --locked --manifest-path apps/desktop/Cargo.toml` | **PASS** | `3 passed, 0 failed, 1 ignored`；`apps/desktop/target/debug/tsukimi-desktop.exe` 编译通过。 |
| **Chromium 实机浏览器 E2E、视觉、主题与响应式审查** | `scripts/phase09-live-preview.mjs` + 浏览器自动化（`http://127.0.0.1:5179`） | **PASS（发现并修复问题后复验通过）** | 全链路通过真实后端登录引导、5 步向导、实例登记与详情页、运行环境、插件市场、设置保存、浅色/深色（静夜 + 青瓷）切换、中英切换、82 项能力搜索、`1280×800` 与 `390×844` 移动端抽屉零横向溢出；控制台 `0` 未捕获 JS 异常。 |

---

## 2. 前端自动化测试明细（Vitest 24/24）

| 测试文件 | 用例数 | 覆盖内容 |
| --- | --- | --- |
| [apps/frontend/tests/utils.test.ts](../apps/frontend/tests/utils.test.ts) | 9 | `RootPreference` 词法与平台路径校验、代理 URL 禁内嵌凭据、HTTPS 覆盖源校验、普通环境变量黑名单、远程用户名/密码字节边界、UTF-8 终端分片 ≤4096B、十六进制与行级 Diff、错误码脱敏诊断导出。 |
| [apps/frontend/tests/components.test.ts](../apps/frontend/tests/components.test.ts) | 6 | `StatusBadge` 虚线不确定态、`CapabilityGate` 能力可用/不可用降级、`ErrorBanner` 原始码展示与展开、`TaskProgressCard` 未知总量不确定进度条与不可重试任务限制、`GuobaDynamicForm` 动态控件/不支持字段降级/敏感字段未改省略、`ConfirmModal` 确认词门控。 |
| [apps/frontend/tests/stores.test.ts](../apps/frontend/tests/stores.test.ts) | 6 | 本机快照加载与增量事件更新、`viewer` 只读权限隔离、远程主机切换 `hostId` 隔离与旧状态清空、断线诚实离线态不造假、深浅色与主题色切换、**Chromium `globalThis.fetch` 严格 receiver 绑定防 `Illegal invocation` 回归**。 |
| [apps/frontend/tests/terminal-ws.test.ts](../apps/frontend/tests/terminal-ws.test.ts) | 2 | 终端分片串行发送与 `queued` / `unknown` 收据处理；`watchEvents` 游标续订、断线重试与 `409 RESYNC_REQUIRED` 自动全量快照恢复。 |
| [apps/frontend/tests/production-bundle.test.ts](../apps/frontend/tests/production-bundle.test.ts) | 1 | 扫描真实构建产物 `apps/frontend/dist/**`，断言不包含任何开发 Mock 或模拟场景符号，且核心入口存在。 |

---

## 3. 真实后端联调与实时 WebSocket / IPC 验证（`tests/phase09/live-backend.mjs`）

在隔离临时目录下启动编译后的真实 `target/debug/tsukimi-server.exe` 与 `target/debug/tsukimi-daemon.exe`，实测结果摘要：

```json
{
  "status": "PASSED",
  "health": { "protocolVersion": 1, "status": "ok", "version": "0.1.0" },
  "daemonHealth": {
    "status": 200,
    "body": { "protocolVersion": 1, "status": "ok", "version": "0.1.0" }
  },
  "capabilitiesCount": 82,
  "platform": "windows/x86_64",
  "runtimeCatalogCount": 5,
  "pluginCatalogCount": 4,
  "liveWsPushSeq": 3,
  "liveWsKinds": ["telemetry", "log", "event"],
  "reconnectReplaySeq": 4
}
```

- **WebSocket 断线重连续订实测**：建立带真实 Session Cookie 与同源 `Origin` 的 WebSocket 连接（`/api/v1/events/ws?after=2`）→ 触发 `updateSettings` 立即收到实时推送帧（`telemetry` / `log` / `event`，`seq = 3`）→ 主动断开 Socket → 离线期间再次执行 `updateSettings` → 使用 `?after=3` 重连，成功收到漏掉的补发事件帧（`seq = 4`）。
- **本机 Daemon Named Pipe IPC 实测**：启动 `tsukimi-daemon.exe --data-dir <temp>` 并通过 `tsukimi.exe health --data-dir <temp>` 验证返回 HTTP 语义 `200 / ok`。

---

## 4. 实机浏览器 E2E 与视觉审查记录（Chromium）

通过 [scripts/phase09-live-preview.mjs](../scripts/phase09-live-preview.mjs) 启动真实 `tsukimi-server.exe` + Vite 同源精确代理（`http://127.0.0.1:5179`），并由浏览器自动化逐页交互检查。

### 4.1 实机发现并当场修复的缺陷

1. **P0 发现（`FBI-001`）**：首轮浏览器打开时发现 `@tsukimi/sdk` `HttpTransport` 在 Chromium 中调用 `this.#send(...)` 触发 `TypeError: Illegal invocation`。已在 `apps/frontend/src/transport/factory.ts` 通过 `fetch: (input, init) => globalThis.fetch(input, init)` 规避并补充单元测试，复验后 49 个 API 请求全部 `2xx`。
2. **登录页与错误横幅体验优化**：修复登录页主题切换按钮与窄屏退出按钮缺失 `aria-label`、去除错误横幅中标题与正文重复文案、去除未登录页内冗余“重新登录”与“检查网络与代理”按钮、修复完成初始引导后默认进入 `/welcome` 向导而非直接跳过。
3. **Web 刷新后 CSRF 重认证引导**：针对刷新页面（F5）保留 Cookie 但清空内存 CSRF 导致写接口返回 `403 csrf_denied` 的后端机制（见 `FBI-004`），在 `AppShell` 新增刷新后只读提醒条与一键重登录入口，并在 `errors.ts` 将 `csrf_denied` 标记为需重新认证。
4. **设置联动与细节中文化**：修复顶栏切换语言/主题后 `/settings` 表单下拉未同步的问题、完善保存成功 Toast 说明、修复 `/instances/new` 返回按钮无障碍标签、将 `/welcome` Step 4、`/market`、`/about` 中的英文表头与字段标签全部纳入双语 i18n，并将实例 15 个子页签在桌面宽屏改为自然换行（窄屏保持横向滑动）避免最右侧页签被截断。

### 4.2 视觉与响应式复验要点

- **浅色（月白）与深色（静夜 + 青瓷主题色）**：两套模式文字对比度清晰、阴影与边框克制、弯月品牌标识在不同背景与尺寸下边缘锐利。
- **桌面 `1280×800`**：首页概览、4 项 KPI 卡片、实时同步状态徽章、已登记实例卡片、运行环境 5 项目录、插件市场 4 项、能力矩阵 82 项筛选均布局整齐无溢出。
- **移动端 `390×844`**：实测首页与实例列表 `scrollWidth === innerWidth === 390px`（零横向溢出），移动侧边抽屉展开与切换流畅，控制台零未捕获错误。

---

## 5. 未验证项与客观边界

- **跨平台原生实机未测**：Linux Desktop（WebKitGTK）、macOS Desktop（WKWebView）、Linux Headless Server 原生二进制与移动真机 Safari/Chrome 未在本 Windows 主机执行实机运行，不可宣称已通过对应 OS 验收。
- **桌面壳内嵌正式 Vue UI 冒烟**：因遵守 Phase 09 不修改 Rust 后端与 `tauri.conf.json` 边界（见 `FBI-002`），当前 `tsukimi-desktop.exe` 仍加载 `apps/desktop/ui` 开发探针；正式 Vue 产物嵌入 Tauri WebView2 与 Headless Server 静态路由的端到端实测将移交 Phase 10。
- **后端 `unsupported` 能力交互**：如框架完整自动启动、账号扫码登录、Linux Valkey、托管字体、整实例备份、自动更新应用等仅验证前端诚实降级展示，未（也不可）执行不存在的后端执行链路。
