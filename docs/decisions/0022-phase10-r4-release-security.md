# 0022：R4 依赖与制品收据

- 保留 SQLx SQLite，更新 SQLx `0.9.1` 与 `libsqlite3-sys 0.39.1`（bundled SQLite `3.54.1`）。旧管理库 schema 仍为 12；启动验证实际链接 SQLite 至少为 `3.54.0`。SQLx 的动态 SQL 检查不全局放开：只承认由经核对且转义的 SQLite 标识符生成的查询和内部整数迁移版本；普通值仍通过 bind。工程选择和实测见 [R4 审计](../internal/phase10-r4-security-release.md)。
- Windows 无独立 VC Redist DLL 的直接导入，不等于无 OS UCRT/WebView2。候选用固定 stable 和 Dalek `serial`，扫描保留未修复版本匹配。Vite 收据列出发射模块，发行库存对整个目录查验，以免旧编译 chunk 被嵌入。NOTICE 与实际原文 SHA 随 ZIP；SBOM 按制品说明依赖关系，未生成的 NSIS 不伪装成已审制品。
- Linux 仍保留 Git 子进程组与不覆盖发布。`waitid` 的原生结构只活在同步函数中；直接使用 Linux `renameat2` syscall，失败时拒绝，不降级为可覆盖的重命名。Zig 只编译目标 C，Rust LLD 使用随目标安装的静态 musl sysroot。在 Windows 已交叉链接，但原生运行另验。
- 安全报告不设漏洞忽略；区分可达性、已修补、编译规避和外部按需组件。不授予生产渠道、签名或再发行权。候选应用级与平台级测试可分开失败，各有证据。
