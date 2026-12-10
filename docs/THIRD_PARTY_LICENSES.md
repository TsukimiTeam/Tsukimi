# 第三方许可清单（Phase 10）

本文件是审阅入口，不是分发授权。R4 已为通过构建的 Windows 候选输出 [NOTICE](LICENSES/NOTICE.md) 和实际装载范围的 `SBOM.windows-x64.cdx.json`（502 组件，未包含未生成的安装器）。查看 `target/phase10-evidence/r4/license/license-manifest.json` 的逐组件声明、原文 SHA-256 与缺失项，以及同级 `runtime-supply.json` 的 5 归档、453 个已核验成员。对依赖图和实际 Vite 材料分别取证，不把 SDK/前端开发测试包当作正式载荷。尚未批准再发行，工程缺口见 [R4 报告](internal/phase10-r4-security-release.md)。

## 历史审阅记录

2026-12-09：最终 Windows x64 锁图有 **445 个组件、0 个缺失声明许可**，证据 `target/phase10-evidence/resume-windows-x64/locked-dependencies.cdx.json`、`NOTICE.licenses-review.txt`。固定纯 Rust `lzma-rust2 0.25.0`（Apache-2.0）替代 C `xz2/lzma-sys`；原生 Shell 通知未引入新 crate。NOTICE 为归因草案，仍需逐件原文、外部运行时/EXE/DLL 和项目再发行审批。

| 组成 | 本轮证据与分发范围 |
| --- | --- |
| Cargo 主 workspace、独立 Tauri workspace、正式前端传递依赖 | `scripts/release_inventory.py` 读取 `cargo metadata --locked --offline` 和 `pnpm ... licenses list --prod --json`；`target/phase10-evidence/windows-x64-dependencies.cdx.json` 有 447 个有许可元数据的第三方依赖组件。`incomplete`：构建图含 dev/build，前端列表不等同实际 tree-shaken 字节；未分析 PE DLL、资源或逐件许可原文。 |
| Node 24.14.1、pnpm 10.32.1、MinGit 2.56.1.windows.2、redis-windows 8.12.1 MSYS2、CfT | 使用运行时已核查开发归档，便携包不包含它们。分别核查发布者/摘要、配套 DLL 和 notice；不以包装仓库许可覆盖 Redis 内核、MSYS2 或 WebView2。 |
| 两框架、miao-plugin、已审 Guoba 样本 | [固定来源与候选锁](../manifests/frameworks/README.md)；安装时从上游按 pin 检出，不打包框架、插件、原生库或 npm 包物料。依赖锁不等于授权。 |
| Miao SQLite Windows x64 补件 | TryGhost/node-sqlite3 `6.0.1`、BSD-3-Clause；按 [ADR 0013](decisions/0013-phase10-miao-sqlite.md)的两层摘要运行时下载并验证，安装器与 ZIP 不携带补件。 |
| Windows NSIS 打包链 | 用固定的 Tauri CLI 2.13.0（CLI 两个 npm 包均声明 Apache-2.0 OR MIT）、NSIS 3.13 与 Tauri NSIS 插件 0.6.1。详细工具摘要见 `apps/desktop/scripts/stage_windows_nsis.py`。CLI 不随应用分发；NSIS stub、插件和安装器内嵌组件仍需逐件核对分发义务。 |
| Tsukimi 品牌资产 | 从 Phase 09 仓库已有 SVG 派生；不另外再发行第三方素材。项目顶层许可和最终发布者批准仍缺失。 |

生产前生成逐制品 SBOM 与 NOTICE、核对每条许可证和再发行义务，另用已授权漏洞数据库审核。无生产签名、不公开发布测试制品。
