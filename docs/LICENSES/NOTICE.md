# Tsukimi（月见）第三方 NOTICE

## R4 Windows x64 便携候选

Tsukimi 的 Windows x64 候选包含 Rust/Tauri 桌面、Daemon、嵌入的 Vue 及由 Cargo 构建的第三方代码。随候选提供设备系统内的 WebView2 **接口接线**，但不分发 WebView2 Runtime、任何外部运行时归档、框架、插件或用户内容。对该候选适用的归因由同一输入生成：便携包根中的 `NOTICE.txt` 按版本列出组件、声明和原文哈希；`THIRD-PARTY-LICENSES.txt` 保留无改写的 268 份原始材料。Windows 可选 Server/CLI 一并列在候选工具链清单；暂未生成的 NSIS 只作工具及预审记录，不算已发载荷。实际归因目录是 `target/phase10-evidence/r4/license/`；文件及版本关联见同目录 `license-manifest.json`。发行分发者应随制品保留其两份 NOTICE 文件及当前 SHA 证据，不用此网页或表格替换原许可全文。

这份归因不提供 Tsukimi 本体授权，也不替代第三方条款。货源未补齐的六个 Cargo 许可，以及原生 Microsoft CRT 条款、SQLite 来源、项目顶层许可仍为门禁。WebView2 需要系统独立提供，不在此声明微软运行库再发行权。NSIS 编译归档的 `COPYING`（含 LZMA/CPL 例外）及插件 MIT/Apache 材料均应随对应安装候选核对。本轮无公开发行或签名。参见 [R4 台账](../internal/phase10-r4-security-release.md)。

## 历史核查清单

2026-12-08 复核来源记录与锁文件。此文件是交接材料，不是授权决定、全量 SBOM、依赖许可证正文或生产包 NOTICE。仓库尚无获批准的项目顶层再发行许可声明。在发行负责人和法务完成审核前，不向外发布制品或捆绑第三方运行时、DLL、源码和插件。本阶段未发布。

| 对象 | 固定版本/实际来源证据 | 当前结论 |
| --- | --- | --- |
| Node Windows ZIP 24.14.1、pnpm 10.32.1、MinGit 2.56.1.windows.2 | [实际归档](../evidence/phase-00/runtime-windows.md)，`LICENSE`/`LICENSE.txt` 或 npm 包许可；SHA-256 / SHA-512 SRI 依据记录 | Node 发布者 OpenPGP、npm 附带材料、MinGit 随包程序和运行库逐份审查未闭环；只允许已校验下载/合规个人离线使用。 |
| redis-windows MSYS2 8.12.1 | [发行归档和内核标签](../evidence/phase-00/runtime-windows.md#固定对象)，包装仓库、Redis 本体、配套 MSYS2/OpenSSL/GCC DLL 分开 | 包装器许可不覆盖内核/DLL；无再发行授权。实际无服务版可运行不授权捆绑。 |
| Chrome for Testing 158.0.8127.107、Puppeteer-core 26.0.0 | [浏览器与实际截图](../acceptance/phase-02.md)，固定 win64 `LICENSE.headless_shell`、Node 锁与上游材料 | Chromium 三方 NOTICE、组件、字体、托管非 Windows 变体未审齐。Windows 系统字体实测不是 Noto 字体分发授权。 |
| Valkey、Unix Git 与其他平台资产 | [平台探针](../evidence/phase-00/platform.md)、[已审开发目录](../../manifests/runtimes/README.md) | 归档存在/格式证据不是原生端到端或分发权；其余平台不补虚假声明。所有当前 runtime manifest `redistributionAllowed=false`。 |
| 固定 TRSS/Miao、miao-plugin、planet-plugin、Guoba 样本 | [框架固定项](../../manifests/frameworks/README.md)、[市场固定项](../../manifests/plugins/README.md)、[Guoba 来源、许可和边界](../GUOBA_SCHEMA.md) | 不移植 GPL Guoba 源码或发布 checkout。根许可不等于所有资源/配套库授权；正式发行逐个 commit/asset 审核。 |
| Tauri 2、Rust crates、Node dev/Bridge 依赖 | [Tauri 来源记录](../evidence/phase-00/platform.md)、[根 Cargo 锁](../../Cargo.lock)、[桌面 Cargo 锁](../../apps/desktop/Cargo.lock)、[pnpm 锁](../../pnpm-lock.yaml) | Tauri 记录 MIT/Apache-2.0；其他以具体锁和许可证原文为准。仅依赖树/元数据不能代替实际二进制与 NOTICE。 |

正式交付需分别为每个 target/feature/安装包出实际文件摘要，把 PE/ELF、前端包、Bridge、可选运行时和动态库分别关联到 SPDX/CycloneDX 组件及原许可/例外，人工审阅归因内容、必要的源码提供和使用限制，再由被授权发布者签署。只准备审阅清单；不生成推断出的授权或签名。发行门槛见 [Release Readiness](../RELEASE_READINESS.md)。
