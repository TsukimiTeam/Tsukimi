# Phase 02 原生验收复现

仅运行运行时、网络、任务与契约测试，不安装框架、不登录账号、不改系统 PATH、不注册服务。当前完整原生证据来自 Windows x64；Linux/macOS/ARM 的原生 provider 矩阵尚未验证。所有测试使用专用临时根；常规套件不会自动执行 ignored 的第三方程序检查。

## 基础检查

从仓库根使用锁定 Rust 1.100.0、Node 24.6.0、pnpm 11.25.0 与已有依赖执行。没有离线缓存时先按项目说明获取锁定依赖；不要关闭 TLS 或自动安装系统工具。

```text
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --all-features
pnpm contracts:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
```

Windows 本机结果：71 Rust 测试通过，4 native ignored；25 JS 测试通过。四项 ignored 都已在显式选择真实程序/归档的独立运行中通过，不能仅凭常规套件成功认定原生验收。

## 五归档与生产 API

以下 PowerShell 命令中的缓存路径是本次专用目录。`fetch-assets.mjs` 先核对内置开发 catalog 的签名/时间/sequence，再核对真实归档大小/摘要；它是测试准备器，不替代生产 Rust 安全下载器。只在当前用户控制、没有其他写入者的目录使用；JavaScript 辅助脚本不宣称具备生产层的原生目录句柄竞争保护。清单过期时需重新审核，不能自行关掉有效期验证或自动签发。

```powershell
$phase02Cache = Join-Path $PWD 'target/phase02-assets'
node tests/phase02/fetch-assets.mjs $phase02Cache
$env:TSUKIMI_RUNTIME_ARCHIVES = $phase02Cache
cargo test --locked --offline -p tsukimi-runtime real_windows_archives_install_health_offline_and_rollback -- --ignored --nocapture
cargo build --locked --offline --workspace
python -B -X utf8 tests/phase02/e2e.py --cache $phase02Cache --sdk-script tests/phase02/sdk-live.mjs
```

判据：五组件的实际版本/健康通过；Redis 匿名拒绝、鉴权、TCP owner 与 RDB 重启读回；篡改归档拒绝、retry 新 attempt；修复/导出摘要、SQLite 卸载事务故障恢复、extract 中取消、引用保护、重启持久化、14 SDK 响应及私有测试树清理均通过。API harness 的重启等待上限 60 秒，记录真实 startup_seconds；启动会复验全部 generation 文件，不能通过跳过 rehash 消除耗时。

## Puppeteer 与外部程序

独立 [Puppeteer 驱动](puppeteer-driver/README.md) 锁定 `puppeteer-core@26.0.0`。仅安装该测试目录的锁定依赖，不下载浏览器；按其说明准备后，在上一命令加：

```powershell
python -B -X utf8 tests/phase02/e2e.py --cache $phase02Cache --sdk-script tests/phase02/sdk-live.mjs --puppeteer-modules tests/phase02/puppeteer-driver/node_modules
```

脚本使用刚由生产 API 安装的托管 Node 和 CfT，检查真实 CDP 版本、无禁用沙箱参数、平台字体、四个中文字形与 PNG。写入 `docs/evidence/phase-02/puppeteer-browser.png` 和同名 JSON 后清理临时 profile。`PUPPETEER_EXECUTABLE_PATH`/`PUPPETEER_SKIP_DOWNLOAD` 仅影响已通过独立健康检查的测试子进程；不修改全局环境或 Yunzai 配置。

外部程序测试需显式选择可信现有程序路径；下列本机路径是已验收样本，不适用于其他机器：

```powershell
$env:TSUKIMI_RUNTIME_NODE = 'D:\node\node.exe'
cargo test --locked --offline -p tsukimi-core --test runtime_native -- --ignored --nocapture
$env:TSUKIMI_RUNTIME_BROWSER = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
cargo test --locked --offline -p tsukimi-runtime real_external_windows_browser_headless_health -- --ignored --nocapture
cargo test --locked --offline -p tsukimi-runtime real_managed_windows_browser_install_and_recheck -- --ignored --nocapture
```

Node 测试实际执行固定 health 命令、核对 admin/register/health/retry 拒绝，幂等不重复入队；移除登记前后文件哈希与进程 PATH 必须相同。该测试直接调用核心，transport 鉴权仍由 Phase 01 IPC/HTTP 和本轮真实 Web API 回归分别验证。

## 其他平台与未完成项

在原生 Linux/macOS 普通用户 runner 先执行基础检查、独立 Headless 构建及 `tests/phase01/headless_deps.py`；具体 CI 见 `.github/workflows/phase-01.yml`。当前没有 Unix 受审 managed Git/Valkey 产物，Windows 三个 runtime native 测试不能移植为 Unix 已通过证据。系统/custom 候选检测与固定 health 必须在对应 OS 上另行验证；尚未完成时保持 unsupported/blocked，不制造包或借助 Docker/WSL 代替原生测试。

Noto/Emoji/Fontconfig、系统安装授权、自定义 runtimeRoot、项目生命周期脚本与原生 addon、代理凭证填写/机器人注入、第二 Windows 身份、AOF/跨版本、生产签名/再发行未完成。原因、影响、所需环境与验收判据见 [Phase 02 验收](../../docs/acceptance/phase-02.md)。手动 Windows CI 仅上传本次新生成截图，未实际远程触发；本机 Puppeteer 是独立补验，不纳入该 CI 的已实现检查。
