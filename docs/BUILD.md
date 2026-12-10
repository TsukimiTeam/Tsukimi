# 构建、联调和运维

当前为工作树开发产物，不是生产发行。使用 Rust 1.100.0、Node 24.6.0、pnpm 11.25.0 和 Python 3（CI 用 3.13）。使用已批准的工具，不修改系统 PATH。依赖已缓存时可给 Cargo 加 `--offline`，未缓存则按项目授权补齐，不删除锁文件。

## 构建与检查

```powershell
pnpm install --frozen-lockfile --ignore-scripts
pnpm contracts:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo build --locked --workspace
```

pnpm `build` 校验冻结契约、构建 SDK/types/开发 Mock、校验 Bridge 并生成正式 `apps/frontend/dist`。Tauri 用独立锁；先 `pnpm build`，再 `cargo build --locked --manifest-path apps/desktop/Cargo.toml`。需要匹配 Windows SDK/MSVC/WebView2 或对应桌面的已安装依赖；不会静默装系统组件。同一 manifest 运行 `fmt --all -- --check`、`clippy --all-targets --all-features -- -D warnings`、`test --all-features`。macOS/Linux 须在原生 runner 执行，见 [CI 配方](../.github/workflows/phase-01.yml)。

## 本地联调

- Mock：`pnpm dev:mock local`；不联网、不执行后台，[其它场景和前端用法](FRONTEND_HANDOFF.md)。
- Daemon：`python -B -X utf8 scripts/dev-owner.py daemon`；使用输出的 `development_data_dir` 设为 `$root`，第二终端运行 `target/debug/tsukimi.exe health --data-dir "$root"`（Unix 去 `.exe`）。Ctrl+C 正常停止并等待退出。
- Desktop：生成正式 Vue、构建 daemon 及 desktop 后 `python -B -X utf8 scripts/dev-owner.py desktop`。重复启动脚本会创建不同根；同根重连复验应运行同一隔离目录里的同一二进制并传同一 `--data-dir`，见[桌面说明](../apps/desktop/README.md)。菜单停止仅处理归属资源。
- Server：`python -B -X utf8 scripts/dev-owner.py web`，绑定 `127.0.0.1` 动态端口。用脚本输出的精确 `listening` 值作 `$origin`。根 URL 是内嵌正式 UI，无默认账号。交互式启动会直接显示一次性设置代码，复制到网页即可（15 分钟有效、仅用一次；未初始化时重启会换码）。stdout 重定向时优先用交互式 stderr；两个输出流都非终端时不输出代码，保留私有文件供自动化读取。以下为 API 联调示例；另一个 PowerShell 7 终端设置 `$root`、`$origin`，在**新测试根**执行以下真实认证；不要回显、保存或复用该临时凭证。

```powershell
$bootstrap = [IO.File]::ReadAllText((Join-Path $root 'bootstrap.secret')).Trim()
$devCredential = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(24))
$originHeaders = @{ Origin = $origin; 'X-Tsukimi-Protocol' = '1' }
$setup = @{ token = $bootstrap; password = $devCredential } | ConvertTo-Json -Compress
$session = Invoke-RestMethod -Method Post -Uri "$origin/api/v1/auth/setup" -Headers $originHeaders -ContentType 'application/json' -Body $setup -SessionVariable webSession
Invoke-RestMethod -Uri "$origin/api/v1/health" -Headers $originHeaders -WebSession $webSession
$originHeaders['X-CSRF-Token'] = $session.csrfToken
$null = Invoke-RestMethod -Method Post -Uri "$origin/api/v1/auth/logout" -Headers $originHeaders -ContentType 'application/json' -Body '{}' -WebSession $webSession
Remove-Variable bootstrap, devCredential, setup, session, webSession, originHeaders
```

脚本保留自己的开发目录，测试时禁止打开用户真实项目。如果需要继续用同根的开发账号，只在本次终端内持有自选临时凭证。自动化 `tests/phase01/e2e.py --sdk-script tests/phase01/sdk-live.mjs` 会生成并丢弃凭证和数据；该用例需要单独的 `dev-probes` 构建，发布/冒烟构建不能含此功能。真 HTTPS 的固定临时 CA 与命名账号由[原生入口](acceptance/phase-08.md)生成，不写入信任库。

## 打包和运维

- Tauri `frontendDist:"../frontend/dist"` 使用默认 `custom-protocol`，不嵌入旧探针页。启用 `headless` 的 Server 将同一 Vue 产物编入二进制，缺资源时构建失败；HTML、哈希资源、API 与 SPA 由不同规则处理。运行不需 Node、Tauri、GTK 或 WebKitGTK；机器人依赖独立解析。
- Headless：`cargo build --locked -p tsukimi-server --no-default-features --features headless`、`python -B -X utf8 tests/phase01/headless_deps.py --bin target/debug/tsukimi-server.exe`、`python -B -X utf8 tests/phase07/headless_smoke.py --server target/debug/tsukimi-server.exe`（Unix 去 `.exe`）。[Linux 原生命令及试验包](../distribution/headless/README.md)；Windows PE 不能替代 ELF 验收。
- Windows [便携试验 ZIP 和 NSIS](../apps/desktop/WINDOWS.md)、[手动验签](../distribution/manager-updates.md)、[许可核查](LICENSES/NOTICE.md)。仅在授权临时根打包；确认 owner 停止再迁移，保留项目、DB 和备份。无生产签名、安装器/跨卷或应用更新回滚验收，不上传或发布。
- 运维默认普通用户前台/托盘。用户级 unit 仅供另行审阅，不自动注册。无 Docker、WSL 或 system service 前置；不要直接复制活跃 SQLite 单文件，不覆盖已有恢复目标，不用重试掩盖未知写入。
