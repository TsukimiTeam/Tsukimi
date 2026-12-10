# R2 独立维护者插件库

维护者项目位于与月见本体并列的独立 Git 仓库 `../Tsukimi-Plugin-Registry/`，可单独安装、校验、测试、构建和签名。在本体仓库可运行 `node tests/phase10/registry-interop.mjs <Rust 验证程序> <Registry 仓库路径>` 检查签名互操作。正式地址、密钥和许可证由项目所有者在发布前配置。

- `pnpm registry:add` 登记社区尚未收录的 Git 或单 JS；默认只收录。已有社区插件用同一原始身份登记补充元数据，不需要复制社区文件。
- `pnpm registry:verify <id>` 选择 `repository`，显式授权符合范围的未来提交，并设置全分支/指定分支、Tag、例外、日期和身份。具体分支填经确认的历史锚点；固定提交/文件模式填实际完整 Commit 或 SHA-256。
- `pnpm registry:revoke <id>` 填范围和理由；省略分支、Commit 与路径则撤销全部。恢复用新签名记录引用旧撤销，修改范围用 `supersedes`，取消收录保留 `listed:false` 及历史。
- `pnpm registry:validate`、`pnpm test` 检查 JSON Schema、重复/镜像、模式、撤销和签名字节。`pnpm registry:build <新目录>` 与 `pnpm registry:sign <目录>/registry.json` 生成 JSON、分离式 `.sig` 和独立 `.sha256`；测试以进程内临时 Ed25519 验证，未用生产发行密钥。

后续发布由项目所有者决定。请在同级 Registry 仓库查阅 `CONTRIBUTING.md`，其中包括许可证、受保护的 `main` 分支和 `registry-production` 环境、离线签名密钥及清单和签名的托管要求。owner 的可信地址与公钥由部署者配置。本次仅在本机验证，远端工作流尚待运行。
