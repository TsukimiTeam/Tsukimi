# R5 证据索引

原始文件在 Git 忽略的 `target/r5/`；本目录除了本索引也默认忽略。不要提交本机配置、原始日志、截图、数据库、凭据或整份 VMX。

- `host-regression/`：Rust、Node/Vue、lint/typecheck/contracts、原生专项、PowerShell helper、构建和失败重跑日志。
- `vmware/`：只读发现、宿主版本、vmrun 帮助、按 runId 的输入包、回传收据与报告。当前没有 guest import 收据。
- `release-build/`：正式四 PE 的 Cargo 输出；`candidate/`：第一份独立发行输入、ZIP、NSIS、SBOM。
- `build-*/`：新统一构建入口的每轮证据；失败轮保留，成功轮由 `build.json` 指明摘要。最终报告指向确切成功轮。
- `rust-audit.json`、`desktop-audit.json`、`npm-audit.json` 和 `advisory-db/`：公开公告快照的本地对照；不上传内部锁图。
- `dependencies-before-repair/`、`dependencies-custom-store/`、`frontend-before-clean-build/`：保留的搬迁依赖和旧前端输出，不是发行内容。

失败记录不覆盖。宿主合格结果不复制为客体 PASS；导入哈希的 PASS 不代表软件验收。每次快照恢复前必须独立确认最新证据已导出且仍可读。
