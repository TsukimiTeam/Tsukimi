# Phase 10-R2 试验与复现

2026-12-09，Windows x64 开发机，当前普通用户；没有运行用户的 Yunzai 目录、没有账号、没有生产签名、没有发布。正式运行证据与受控测试密钥、源码核查分别记录。以下本机日志位于 `target/phase10-evidence/`，不属于公开发布输入。

## 实际运行

| 命令 / 入口 | 实际结果 |
| --- | --- |
| 两站 `git ls-remote --symref`、固定提交 Raw HTTPS；`cargo +stable run --locked --offline -p tsukimi-market --example audit_index -- target/phase10-evidence/r2-index/github` | 两站同一 `main@3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16`。5 类解析数 **5/158/42/15/179**，405 候选→402 身份；13 行无可确认安装坐标。实际下载、哈希见 [市场报告](phase10-r2-plugin-market.md#固定上游与解析结果)；未重新分发源清单。 |
| `python -B -u -X utf8 tests/phase10/r2_market.py --server <本轮 Server> --temp-parent <专用证据目录>` | 退出 0。Windows Named Pipe 生产 API：两个渠道 402 身份、相同五文件 SHA、合并活动请求；添加等价个人 Git 来源并收藏，保持单条且个人信任不授予验证；停机重开缓存和分页保留。隔离回环代理报 503，实见 `GitHub→Gitee→GitHub` 三次 CONNECT，五份缓存逐字节摘要/时间不变。`r2-market-ipc-final.log`。 |
| `python -B -u -X utf8 tests/phase10/r2_plugin_runtime.py --server <本轮 Server> --cache <五个已审 R1 归档目录> --sqlite-archive <已审 Node sqlite3 归档> --temp-parent <专用证据目录> --frameworks miao trss` | 退出 0。两套新框架由生产 API 冷装，根依赖 frozen、禁 scripts；Miao `de0971381cc168038e740559be28cf354acf6985`，TRSS `d94cb7f884b13206649b48701b1a9a5d47a2e2f4`。`planet-plugin` 的 `1889eaf3c96cb886fb91c064a2d663e6ac528135` 安装、更新 `cbc89caf859843489a5fe988c1fdec60cd809890`、回滚原 HEAD；固定问候 JS 安装、实际两框架默认入口由 fresh Bridge 观察到两个插件，停机禁用、重新启动查排除、启用后重载、保留式卸载及私有 RDB 均通过。两框架的修改后 JS 更新拒绝，本地改动和 Git 插件旁的用户 JSON 字节保留。`r2-framework-plugins-3.log`，测试 PE SHA-256 `ffe8b73a7ccf708a7a1f3ea0d7d98122da9f569fe47cc18e134f85e1003bb7d2`。 |
| 同一真实 Miao 运行链路 | 上游默认 `app.js` 真 QQ 提示，无账号。使用上游配置 `skip_login` 后正常加载，Bridge 返回 16 插件及真实会话；第三方 `miao-plugin` 的实际 `guoba.support.js` 给出 35 字段，`rankNumber` 经实际 API 回调修改、读回、恢复。没有执行假 Guoba 入口；TRSS 的独立第三方 Guoba 读改未在这次 R2 重跑。 |
| `cargo +stable test --locked --offline -p tsukimi-framework --test plugins_native market_javascript_replaces_and_rolls_back_exact_file_bytes -- --ignored --exact --nocapture`（`TSUKIMI_PHASE05_FRAMEWORK_ROOT` 为已审 `t3f-*` 专用样本） | 1 通过，真实 Windows 文件/目录迁移及固定 TRSS loader 签名保护，不执行测试 JS。安装两版实际不同字节，错哈希拒绝，回滚实读第一版 SHA；区别于两真实框架使用同一上游 JS 版本。 |
| `node tests/phase10/browser.mjs <本轮嵌入 Server> <已安装 Edge> <专用截图目录>` | Edge `158.0.4370.61`，正式 SPA、会话恢复/CSRF/CSP/WSS、真实市场同步、搜索/单 JS 分类、去重、无生产钥不显示已验证、版本 latest 与固定 Commit（更换选择后清除旧预览）解析、来源状态、Web 禁止本机安装、viewer 拒写。截图 `r2-delivery-shots/r2-market-{desktop,dark-zh,mobile}.png`；目视检查亮/暗桌面和 390×844 移动，无横向溢出。嵌入 PE SHA-256 `b029ab68f79db3f23848dda0742a82ed93c54d1d4add0a0011018cc8f6cffdc6`。生产 IPC 安装另验，不冒充在 Web 允许执行。 |

单 JS 选社区收录的 `gitee.com/oldcitynight/yunzai-js-plugins` 问候回复，先审阅代码，仅用 `513f7b4583fadfa13a8d93a1bdb2ff7348073fdf` 的 `问候回复.js`，固定 SHA-256 `7d53a182f9122fa590085409fcdbef07255db190ac7effe37801851598291237`。测试在每次加载前确认该字节；之前试阅的启动会下载词库的样本没有执行。不会把这些测试变成正式信任授权。

复跑 `r2-framework-plugins-final.log` 的不同制品（Node `--check` 加入计划后）：Miao 全流程通过，TRSS 完成安装与真实加载，但一次重启返回 `TCP_OWNER_MISMATCH`，不能计为整轮通过。旧实现把缺失 TCP 行和已观察到外来 PID 都报成这个错误，初次失败的具体原因不可由日志反推。随后只为缺失行增加有限观测窗口，不改变始终校验确切四元组和 PID 后才发凭证；已知不同 PID 立即拒绝。以新 PE `c8c67c9790c0154d9205aba279138bb5ea4b9dcfca434b9e4cdd4afebe042807`、同一命令限制 `--frameworks trss` 重新独立冷装与运行，退出 0，三次真实启动及插件启停/保留式卸载通过（`r2-trss-owner-guard.log`）。原始失败保留；不据此断言与端口竞争无关的所有失败均已排除。

## 自动化与安全边界

- `cargo +stable fmt --all -- --check`、`cargo +stable clippy --locked --offline --workspace --all-targets --all-features -- -D warnings` 通过。`cargo +stable test --locked --offline --workspace --all-features`：165 通过、0 失败、22 默认忽略；含真实回环只接受正确 PID 的归属测试。上表 JS 原生专项独立计数。`r2-workspace-tests-owner-guard.log`；前两轮旧 schema 断言失败已保留并更新为实际 v11，旧数据、备份和未来不兼容版本的断言未删。
- `cargo test -p tsukimi-market` 的 GUOBA 与信任测试，以及 `cargo test -p tsukimi-core market::tests` 的真 SQLite 聚合、签名、回放和 RBAC 通过。过期、身份/所有权不符、Fork、分支锚点、固定内容、撤销优先/显式恢复均使用隔离证据测试，不声称一组生产插件已获授权。`cargo test -p tsukimi-network --lib` 当前用户 27/27，初次受限令牌的路径安全拒绝单独留证。
- `pnpm lint`、`pnpm typecheck`、`pnpm test`（含 `pnpm run build` 和真实 `TSUKIMI_PHASE08_SERVER`）：89 Node、26 Vitest，无失败或跳过。OpenAPI 255 DTO/128 操作、37 份冻结契约；显式生成及冻结后 `pnpm contracts:check` 通过。Bridge 产物字节未改，用现有 wire 观察。开发 Mock 生成契约不参与正式程序。
- 在 `Tsukimi-Plugin-Registry/` 实跑 `pnpm --ignore-workspace install --frozen-lockfile --ignore-scripts --offline`、`node scripts/validate.mjs`、`node --test tests/*.test.mjs`，离线安装 5 包、空正式清单、3 项测试通过。测试临时 Ed25519 校验确定性字节、篡改失败、重复/镜像冲突及信任条件；没有运行或冒充远端 Actions 发布。
- `cargo +stable build --locked --offline -p tsukimi-market --example verify_registry` 与 `node tests/phase10/registry-interop.mjs target/debug/examples/verify_registry.exe` 通过：独立 Node 聚合/签名由 Rust 生产 Ed25519 验证函数直接读回，添加单个空格也拒绝。`cargo +stable check --locked --offline --manifest-path apps/desktop/Cargo.toml --all-features` 通过（构建检查，不是原生窗口测试）。

## 尚未跨过的验收门槛

- **未部署**：正式 Registry 的独立远程、许可、保护规则、公钥/签名与持续静态发布。主程序正常显示未配置。测试签名与 SQLite 持久化并非生产签名；尚无独立远程 Registry 到正式 UI 的全链路、真实已验证插件安装或处置撤销实证。
- **仍有限制**：其他托管平台无稳定仓库/所有者 ID 时持续信任不授权；别名由维护者明确登记，未验证任意跨平台迁移；签名 Git 镜像可选且检查固定内容，但未用正式镜像关系做该路径原生端到端。历史分支证据不足时拒赋信任。JS 镜像、未确认 GitCode Raw、不支持的安装/依赖结构、子模块和动态下载不自动执行。独立插件有依赖的完整现场、所有自动同步异常组合、过期后在线信任 UI、以及同一已验证版本被上游条件并发修改的现场仍未穷举。
- **仍需目标环境**：Windows x64 新功能正向主链路有证；其他平台、第二用户、发布制品及真实账号未验证。此轮正式 UI 验证是 Server 嵌入 Edge，不是新 Tauri WebView2 界面完整验收。R2 仍为 `partial`，没有进入 R3 或发行。
