# Tsukimi（月见）前端设计系统与品牌规范

> **状态**：Phase 09 已交付并经 Windows Chromium 实机深浅色 / 移动端响应式验证  
> **主题视觉理念**：**Quiet Lunar Precision（静月精工）**  
> **核心代码目录**：[apps/frontend/src/styles/](../apps/frontend/src/styles/)、[apps/frontend/public/](../apps/frontend/public/)、[apps/frontend/src/components/](../apps/frontend/src/components/)

---

## 1. 品牌定位与设计原则

Tsukimi（月见）不是传统的高密度服务器后台，也不是装饰繁复的二次元主题工具，而是面向普通 Windows 用户与资深 Yunzai 运维者的现代化跨平台桌面管理软件。

- **静谧与清晰（Calm Clarity）**：以“月白（浅色）”与“静夜（深色）”两套克制的中性阶梯承载信息，留出呼吸感，拒绝廉价彩虹渐变、大面积重玻璃拟态、无意义装饰卡片与过大的营销式标题。
- **诚实状态（Honest Telemetry）**：未连接、未观测、数据过期、后端不支持或规划中的能力，在视觉上以**虚线边框徽章**（`.badge-dashed`）和明确占位符（`—`）区分，绝不用伪造的 `0`、模拟进度百分比或假在线态误导用户。
- **渐进披露（Progressive Disclosure）**：首次使用向导可跳过，默认使用推荐策略；普通用户能完成“引导 → 安装/导入 → 启停/看日志”，高级能力（YAML/JSON CAS 离线编辑、Redis SCAN/TTL、SQLite 只读查询、LevelDB 锁探测、诊断导出）在独立页签与折叠区内按真实 capability 动态呈现。
- **严格兼容平台 WebView 与 CSP**：样式全部通过静态外联 CSS（`tokens.css` / `base.css` / `components.css` + Vue SFC 静态提取 CSS）提供，无运行时 CSS-in-JS `<style>` 注入，满足 Tauri WebView2 / WKWebView / WebKitGTK 与 `style-src 'self'` 严格安全策略。

---

## 2. 技术栈选择与理由

| 层次 | 选型与锁定版本 | 选择理由 |
| --- | --- | --- |
| 框架与构建 | Vue `3.5.x` + TypeScript `5.9.3` + Vite `8.4.1` (`@vitejs/plugin-vue 6.1.1`) | 复用项目既定 Vue 3 / TS / Vite 规范；Vite 8 基于 Rolldown/Oxc，无 `esbuild` 二进制安装步骤，在 Windows `pnpm strictDepBuilds: true` 策略下零故障构建，生产构建仅 ~1.1s。 |
| 路由与状态 | Vue Router `4.5.x` + Pinia `3.0.x` | 轻量、强类型；Pinia 配合 `connection` / `workspace` / `theme` / `toast` 四存储清晰隔离 `hostId` / `sessionEpoch` 作用域与事件游标。 |
| 国际化 | `vue-i18n 11.1.x` | 完整支持简体中文（`zh-CN`）与英文（`en`），覆盖导航、全部页面、50+ 错误码、能力不可用原因与状态枚举。 |
| 图标系统 | `lucide-vue-next 1.0.x` | 统一的 1.5–1.75px 线性几何风格、支持按需 tree-shaking，无字体文件外链依赖。 |
| 设计系统与组件 | **原创语义 CSS Token + 轻量自研 Vue 基础组件库** | 避免重型组件库默认 Admin 样式与运行时 style 注入（兼容 Tauri `style-src 'self'` CSP），首屏 CSS 仅 `6.41 kB` gzip，全链路可控无障碍语义（ARIA / 焦点环 / 键盘导航）。 |
| 实时终端 | `@xterm/xterm 5.5.x` + `@xterm/addon-fit` + `@xterm/addon-search` | 按路由懒加载独立 chunk（`71.16 kB` gzip），不影响首页首屏性能；支持 ANSI / UTF-8 中文、终端 resize 与搜索高亮。 |
| 测试 | Vitest `5.1.2` + `@vue/test-utils` + `happy-dom` + ESLint `eslint-plugin-vue 10.1` + `vue-tsc 3.1` | 与 Vite 8 完整对齐，零 `@tsukimi/mock` 耦合，强制 `no-explicit-any` 与 `vue/no-v-html`。 |

---

## 3. 原创品牌标识与应用图标

所有品牌素材均为原创几何矢量（不借用任何上游或第三方商标），以弯月与三颗星芒象征“静夜守望多实例运行”：

| 资源文件 | 用途 | 视觉规范 |
| --- | --- | --- |
| [apps/frontend/public/tsukimi-mark.svg](../apps/frontend/public/tsukimi-mark.svg) | 应用图标 / 桌面快捷方式源稿 / 关于页展示 | 圆角静夜底板（`#131A2B`）+ 月白新月与星芒（`#F4F7FF` / `#99B4FF`），支持缩放至 16px–512px 无细节糊化。 |
| [apps/frontend/public/favicon.svg](../apps/frontend/public/favicon.svg) | 浏览器标签页 Favicon | 高对比度简化弯月几何，适配明暗浏览器标签栏。 |
| [apps/frontend/public/tsukimi-tray-dark.svg](../apps/frontend/public/tsukimi-tray-dark.svg) | 浅色任务栏系统托盘单色模板 | 纯深色轮廓（`#141821`），高 DPI 16×16 / 24×24 清晰可辨。 |
| [apps/frontend/public/tsukimi-tray-light.svg](../apps/frontend/public/tsukimi-tray-light.svg) | 深色任务栏系统托盘单色模板 | 纯浅色轮廓（`#F2F5FC`），适配 Windows 11 深色任务栏与 macOS 菜单栏。 |
| [apps/frontend/src/components/brand/TsukimiLogo.vue](../apps/frontend/src/components/brand/TsukimiLogo.vue) | 应用内品牌组件 | 内联 SVG，支持自定义尺寸与可选文字副标题。 |

> **交接说明**：桌面端 `apps/desktop/build.rs` 目前在编译时仍会生成开发占位图标（见 `docs/FRONTEND_BACKEND_ISSUES.md#FBI-002`）。Phase 10 打包阶段可直接从 `tsukimi-mark.svg` 与托盘 SVG 光栅化生成 `icon.ico` / `icon.icns` / `icon.png`。

---

## 4. 色彩体系与主题（浅色 / 深色 / 跟随系统）

定义于 [apps/frontend/src/styles/tokens.css](../apps/frontend/src/styles/tokens.css)，通过 `<html data-theme="light|dark" data-accent="...">` 切换，并监听 `prefers-color-scheme` 支持“跟随系统”。

### 4.1 表面与文字色阶

| Token | 月白（浅色 Light） | 静夜（深色 Dark） | 用途 |
| --- | --- | --- | --- |
| `--bg-canvas` | `#F6F7FA` | `#0E121A` | 页面画布底层 |
| `--bg-shell` | `#EFF1F6` | `#121722` | 侧边导航栏 / 框架层 |
| `--bg-surface` | `#FFFFFF` | `#151B26` | 卡片、面板、顶栏 |
| `--bg-surface-hover` | `#F3F5F9` | `#1C2333` | 交互悬停态 |
| `--bg-inset` | `#ECEFF4` | `#0B0F17` | 输入框、代码块、内嵌区 |
| `--border-subtle` | `rgba(18, 24, 38, 0.08)` | `rgba(226, 234, 250, 0.08)` | 常规 1px 细线边框 |
| `--border-default` | `rgba(18, 24, 38, 0.14)` | `rgba(226, 234, 250, 0.14)` | 表单边框与次级按钮 |
| `--text-primary` | `#141923` | `#EDF2FA` | 主标题与正文（对比度 > 13:1） |
| `--text-secondary` | `#4A5568` | `#9CA8BE` | 辅助说明文字（满足 WCAG AA） |
| `--text-muted` | `#69758B` | `#74829C` | 次要元数据、时间与提示 |

### 4.2 六套受控主题色（Accent Presets）

所有主题色均预先校验明暗两套模式下的文字/图标/按钮对比度，避免用户选出不可读配色：

| 预设标识 | 中文名 | 英文名 | 浅色主色 | 深色主色 |
| --- | --- | --- | --- | --- |
| `indigo`（默认） | 月靛 | Moon Indigo | `#445CE2` | `#7A93FF` |
| `silver` | 霜银 | Lunar Silver | `#475569` | `#94A3B8` |
| `jade` | 青瓷 | Celadon Jade | `#0F8C7C` | `#2DD4BF` |
| `wisteria` | 紫藤 | Wisteria | `#7249D6` | `#A78BFA` |
| `amber` | 琥珀 | Harvest Amber | `#B45309` | `#F59E0B` |
| `sakura` | 暮樱 | Dusk Sakura | `#BE185D` | `#F472B6` |

### 4.3 语义状态色

- **成功 / 运行中 / 实时**（`ok` / `running` / `fresh`）：浅色 `#148050`，深色 `#34D399`
- **警告 / 退避 / 重连 / 数据过期**（`warn` / `backoff` / `stale`）：浅色 `#B45309`，深色 `#FBBF24`
- **危险 / 失败 / 拒绝**（`danger` / `failed` / `denied`）：浅色 `#C82838`，深色 `#F87171`
- **中性 / 未知 / 不支持 / 规划中**（`unknown` / `unsupported` / `planned`）：中性灰底 + **1px 虚线边框**，明确与确定态区分。

---

## 5. 排版、间距、圆角与动效

- **字体族**：
  - 界面与标题：`Inter`, `Segoe UI Variable`, `Segoe UI`, `PingFang SC`, `Microsoft YaHei UI`, `Noto Sans SC`, sans-serif
  - 等宽数字与代码/路径/日志：`JetBrains Mono`, `Cascadia Code`, `Consolas`, `SFMono-Regular`, monospace；统计数值一律启用 `font-variant-numeric: tabular-nums` 防抖动。
- **字号层级**：页面主标题 `20px`（`font-weight: 650`）、面板标题 `14.5px`、正文 `13.5px`、次要说明 `12.5px`、元数据 `11.5px`；避免夸张的大字号占用桌面视口。
- **间距尺度**：4px 基准栅格（`4 / 8 / 12 / 16 / 20 / 24 / 32px`）；主内容区最大宽度 `1320px`，桌面侧边栏宽 `232px`（收起态 `64px`），顶栏高 `52px`。
- **克制圆角**：卡片与弹窗 `10px`（`--radius-md`），输入与按钮 `6px`（`--radius-sm`），状态药丸 `999px`（`--radius-pill`）。
- **克制动效**：仅在悬停、聚焦、弹窗与抽屉滑入使用 `120ms–200ms` `cubic-bezier(0.2, 0, 0, 1)` 过渡；在 `@media (prefers-reduced-motion: reduce)` 下自动归零。

---

## 6. 核心公共组件与无障碍规范

| 组件 | 路径 | 职责与无障碍实现 |
| --- | --- | --- |
| `AppShell` | [src/components/layout/AppShell.vue](../apps/frontend/src/components/layout/AppShell.vue) | 桌面可折叠侧边导航、`<860px` 移动端抽屉、顶栏连接/角色状态、跳过导航链接（`.skip-link`）、`Ctrl/Cmd+K` 全局命令面板、刷新后 CSRF 重认证提示条。 |
| `InstanceLayout` | [src/components/layout/InstanceLayout.vue](../apps/frontend/src/components/layout/InstanceLayout.vue) | 实例三态顶栏（进程观测态 / Bridge 态 / 托管数据库态）、启停重启二次确认、15 个响应式换行/滑动子页签。 |
| `StatusBadge` | [src/components/ui/StatusBadge.vue](../apps/frontend/src/components/ui/StatusBadge.vue) | 统一映射所有后端状态与能力枚举，不确定态强制虚线边框。 |
| `CapabilityGate` | [src/components/ui/CapabilityGate.vue](../apps/frontend/src/components/ui/CapabilityGate.vue) | 按实时 `/api/v1/capabilities` 动态展示或降级面板，显示后端真实原因码与本地化解释。 |
| `ErrorBanner` | [src/components/ui/ErrorBanner.vue](../apps/frontend/src/components/ui/ErrorBanner.vue) | `role="alert"`、人话标题 + 原始错误码 + `requestId`、已派发请求警示（`dispatched`）、一键脱敏诊断复制、可展开技术详情与按需重试/网络设置跳转。 |
| `ConfirmModal` | [src/components/ui/ConfirmModal.vue](../apps/frontend/src/components/ui/ConfirmModal.vue) | 区分普通操作确认与敏感数据授权，危险操作支持作用对象说明、影响列表与确认词二次校验，支持 `Escape` 关闭与焦点管理。 |
| `TaskProgressCard` | [src/components/ui/TaskProgressCard.vue](../apps/frontend/src/components/ui/TaskProgressCard.vue) | 真实字节/速率/ETA 展示；总量未知时显示诚实不确定进度条；区分可重试与不可盲目重试的任务类别。 |
| `SparklineChart` | [src/components/ui/SparklineChart.vue](../apps/frontend/src/components/ui/SparklineChart.vue) | 轻量纯 SVG 趋势图；遇到 `null` 或过期采样主动断线不连假值。 |
| `GuobaDynamicForm` | [src/components/config/GuobaDynamicForm.vue](../apps/frontend/src/components/config/GuobaDynamicForm.vue) | 渲染 `GUOBA_SCHEMA.md` 全部 14 种数据驱动中性控件；不支持类型显式降级；未改动敏感项保持省略；零 `v-html`、零 `eval`。 |
| `TextDiffViewer` | [src/components/ui/TextDiffViewer.vue](../apps/frontend/src/components/ui/TextDiffViewer.vue) | 纯文本行级 Diff 预览，用于离线 YAML/JSON/TOML 保存前核对与 CAS 冲突比对。 |

**键盘与屏幕阅读器检查**：
- 所有交互控件均支持 `Tab` 顺序聚焦和 `:focus-visible` 高对比度外环（`2px solid var(--accent)`）。
- 全部纯图标按钮提供明确 `aria-label` 与 `title`；静态模板通过 `vue/no-v-html: error` 杜绝不可信 HTML 注入。
