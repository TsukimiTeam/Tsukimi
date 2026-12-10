# Phase 03 真实验收

仅在专用临时目录、回环端口、当前用户权限验证；不安装服务、不修改全局 PATH、不启动用户项目。两个源码目录和 `process-fixture.cjs` 的证据必须区分：fixture 验证进程/数据库/终端接口，不能证明真实框架依赖安装或默认启动。

## 常规检查

```text
cargo fmt --all -- --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --all-features
cargo build --locked --offline --workspace
pnpm contracts:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
python -B -X utf8 tests/phase00/check_evidence.py
```

## Windows 原生 API/SDK

先按[运行时说明](../phase02/README.md)准备经核验的归档缓存；源码根中 `trss`、`miao` 必须是真实固定上游快照。脚本复制到新建中文测试根，不修改输入目录。Python 3.13+，固定验收 Node 24.6.0；服务管理的实际 Node 是 catalog 中 24.14.1。

```powershell
python -B -X utf8 tests/phase03/e2e.py --cache '<审核归档缓存>' --projects '<包含 trss/miao 的固定源码根>' --node 'D:\node\node.exe' --sdk-script tests/phase03/sdk-live.mjs
```

加 `--install-sources` 额外通过生产 API 下载固定源码及 Miao 配套插件，核对 reviewed commit、`complete=false` 和 forget 保留目录。需要实际上游 HTTPS 可达；错误分类保留，不能把源码 checkout 改成 complete=true 绕过依赖验收。Git 只读 pack 的清理只作用于脚本创建且重新核对范围的私有树。

也可加 `--sources-only --prepare-dependencies --prepare-native-addons` 单独验证两套冻结依赖和 Miao 的官方 SQLite Windows x64 预编译件。检查未授权组合被拒绝、实际二进制与审阅摘要一致、绑定 Node 的 SQL 查询返回版本，以及未执行生命周期脚本、未声明启动就绪。

判据：两实例独立 session/Redis 端口、中文输入与真实指标、外部 listener 保留、重复启动拒绝、日志断连/轮转 gap、RDB 重启读回、绑定清空仍持有 lease、崩溃退避上限、停止优先、文件冲突、owner crash unknown/正常退出、SDK 严格校验及 Web 拒绝。终端审计故障必须未发送，收据失败返回 unknown，同键重放真实命令计数仍为一次。

## 固定框架与其他平台

`framework.ps1` 需要显式的 Git、Node 和 pnpm entry，运行真实文件/只读 Git/固定源码检查。`-CandidateLockTrial` 只在新的受控短目录生成独立候选锁；随后 `framework-install-trial.mjs` 执行冻结依赖且禁脚本，输出真实退出结果/超时。失败时保留项目和锁，后续脚本授权与无账号启动必须另行核查，不能因诊断工具 exit 0 就声称安装成功。

原生 supervisor 测试位于 `crates/supervisor/tests/native.rs`，明确 ignored 的 fixture entry 不单独当验收通过。Unix 与 macOS 必须在原生机器执行；Windows 上的 musl 类型检查只记录编译结果。当前已运行、失败与阻塞详见[03 验收](../../docs/acceptance/phase-03.md)。
