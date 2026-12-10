# Runtime provider 实现计划与接口（Phase 02）

本 crate 只管理自有 `runtimes/`、`cache/` 与 staging，不打开 SQLite、不接入 Tauri、不修改 PATH/系统环境，不运行 manifest 下发的命令。根引擎持有任务、DB、引用与授权；网络 crate 返回经过来源策略下载的归档路径，runtime 再独立验证可信 manifest 摘要并用同一不可变快照解压。

## 计划、依赖与风险

1. 固定 provider/target DTO、真实已核查的 Windows 资产与签名 catalog 验证。
2. 内部 ZIP/TAR.gz/TAR.xz 解压，拒绝路径/链接/设备/reparse 与数量/空间越限。
3. provider 版本/健康测试、同卷提交、旧环境保留、取消/失败补偿与离线缓存。
4. Windows 中文空格路径真实安装/运行；其他平台原生能力明确标记未验证。

拟采用 serde/serde_json、sha2、hex、Tokio（process/fs）、fs2、getrandom、zip（仅 deflate）、tar、flate2、xz2、ed25519-dalek、base64；Windows windows-sys、winreg；Unix libc。不依赖 downloader/core，避免 core→runtime→core 循环。根 Agent 管理根 Cargo manifest/lock，本 crate 自有 manifest 用显式依赖声明。

catalog 将使用实际生成的内部开发审核密钥签名与内置公钥验签，和生产发行身份明确分离；不生成虚假的发布者签名。Node/MinGit/Redis 使用已核查上游摘要，pnpm 保留 registry SHA-512 SRI；CfT 本地 SHA-256 只能通过明确审核且签名的本地清单信任，绝不称为发布者摘要。生产签名身份、逐组件再发行授权与原生 Unix 验收仍为阻塞，不捆绑或发布二进制。

## 根集成冻结点（2026-12-08）

`Manifest.id` 为 slug；`Installed.id` 为随机 32hex；`Installed.relativePath` 指向唯一已健康验证的 owned generation。DTO 已定义于 `src/types.rs`。同步方法为 `RuntimeManager::open(root)`、`plan(&Manifest)`、`inventory()`、`remove(&Installed, reference_count: u64, confirmed: bool)`、`export_cached(&Manifest, confirmed: bool)`、`import_cached(&Manifest, CancellationToken)`。异步方法为 `install_archive(&Manifest, &Path, Option<&Path>, CancellationToken, ProgressCallback)` 和 `health(&Installed, Option<&Path>, CancellationToken)`。

模块函数 `bundled_catalog() -> Result<Vec<Manifest>>`、`bundled_catalog_checked(minimum_sequence: u64) -> Result<CatalogVerification>` 同步，后者返回 `sequence/issuedAt/expiresAt/channel/manifests`，由 core 持久化水位；`detect(root) -> Result<PlatformReport>` 与 `health_external(Provider, &Path, Option<&Path>, CancellationToken) -> Result<HealthReport>` 异步。catalog 验证失败必须显式返回错误，不能悄悄返回空列表。除浏览器外的外部健康仅运行 provider 固定版本命令，不将其说成数据库持久化完成；外部浏览器在私有目录真实启动 headless、执行固定中文 glyph 探针、生成截图，版本由页面的浏览器版本 API 返回（不可得时使用 UA），截图字节数和 SHA-256 返回后清理临时目录。字体注册明确返回 unsupported。

root/网络 executor 负责 download 阶段，然后传入位于 root/cache 或 root/inbox 的归档路径。runtime 不直接依赖 network crate。离线导入固定为 `root/inbox/{sha256}.archive`；导出固定为 `root/exports/{sha256}.archive`，API 不接受任意文件路径。内部 cache 为 `root/cache/runtimes/{sha256}.archive`。任务/引用迁移与 DB 提交由根负责，失败时用新 generation 的确切 Installed 记录补偿删除。

Windows 规范化路径可能带 `\\?\` 前缀，所有契约中的 `/` 分隔相对路径必须先验证再逐个 component 拼接；不能将带斜杠的整串 `relativePath` 直接拼接到该根。浏览器文件 URL 通过 `url::Url::from_file_path` 处理扩展路径、中文、空格和 URL 保留字符。Windows 在执行期间持有最终文件及所有祖先目录的不可删除句柄，针对父目录替换和最终文件删除有原生回归；Unix 保留 no-follow 打开句柄，但原生执行与竞争验证仍未验收，不宣称同身份恶意进程隔离。浏览器使用固定参数，不设置 `--no-sandbox`；不把参数选择写成 OS 沙箱强度已验证。

## 只读项目版本解析

`requirements::resolve_project_versions(package_json, node_candidates, pnpm_metadata, lockfile_format)` 仅处理传入字符串和已验证候选元数据，无文件、网络、进程或环境写入。结果包含 `selected` 或结构化 `diagnostics`，另原样保留有界 `lockfile_format`；`lockfileVersion=9.0` 不推断 pnpm major。`packageManager` 必须是精确 `pnpm@x.y.z`（可含合法 prerelease）；缺失、范围、tag、其他管理器及尚未支持的 Corepack integrity 后缀均返回诊断，不替换成其他 pnpm。

同时检查项目 `engines.pnpm`、框架 `engines.node` 与对应 pnpm 包的实际 `engines.node`，再从调用方给定的 Node 候选中选择最高满足版本。pnpm 元数据必须恰好匹配一个记录，缺失或歧义拒绝；不硬编码 pnpm 11 与 10 的 Node 下限。支持精确/部分版本、wildcard、比较器、caret、tilde、空格交集与 `||`；沿用 npm prerelease 排除语义。不支持的 hyphen/括号/alias 等形式返回 `unsupported_range`，不得猜测。该函数不读/改锁文件、不运行生命周期脚本，也不执行安装；框架缺少 pin 时需要后续显式选定策略，不能以实验依赖锁代替上游项目要求。
