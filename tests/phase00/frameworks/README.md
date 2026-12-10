# Phase 00：复现两个真实框架加载器与 Guoba 模块验证

只在新的当前用户临时目录运行，勿传入已有框架或插件目录。不会调用 `Bot.run()`、启动 PM2、注册服务、安装全局软件、访问账号或提交数据；不执行 package 生命周期脚本。运行真实第三方 JS 仍然有当前用户权限，须先审查 [固定版本和实验范围](../../../docs/evidence/phase-00/frameworks.md)。不要将这些依赖作为上线依赖。本探针不是正式 Bridge 或 daemon。

已验证前置条件：Windows x64、PowerShell 7、Python 3.13、Git、Node 24.6.0、npm 11.5.1；GitHub/codeload 与官方 npm registry TLS 可达。预留约 2 GB 临时空间。由**仓库根目录**执行下列 PowerShell；首轮需要联网。无同名现有目录，所有 `node_modules`、原生二进制、源码、配置和日志均在该临时目录。源码包字节数、文件数量、展开大小和路径均有边界；若上游更改同提交 ZIP 打包格式导致摘要变化，停下审核，不要跳过验证。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$tools = (Resolve-Path -LiteralPath 'tests/phase00/frameworks').Path
$scratch = Join-Path ([IO.Path]::GetTempPath()) ("tsukimi-frameworks-" + [Guid]::NewGuid().ToString("N"))
python (Join-Path $tools 'fetch_sources.py') $scratch

$companion = Join-Path $scratch 'miao-plugin-objects'
$pin = '7eb13927ec6cc9b3d55516a61adfcd5de353656f'
git init -q $companion
git -C $companion remote add origin https://github.com/yoimiya-kokomi/miao-plugin.git
git -C $companion config remote.origin.promisor true
git -C $companion config remote.origin.partialclonefilter blob:none
git -c http.version=HTTP/1.1 -C $companion fetch --no-tags --depth=1 --filter=blob:none origin $pin
git -C $companion sparse-checkout set --no-cone '/components/' '/tools/*.js' '/models/*.js' '/models/**/*.js' '/config/' '/resources/**/*.js' '/resources/**/*.json' '/package.json' '/CHANGELOG.md' '/LICENSE' '/guoba.support.js'
git -c http.version=HTTP/1.1 -C $companion checkout --detach $pin
if ((git -C $companion rev-parse HEAD) -ne $pin) { throw 'companion commit mismatch' }

Copy-Item -LiteralPath (Join-Path $tools 'probe-deps/package.json'),(Join-Path $tools 'probe-deps/package-lock.json') -Destination $scratch
npm.cmd ci --prefix $scratch --cache (Join-Path $scratch 'npm-cache') --registry=https://registry.npmjs.org --ignore-scripts --no-audit --no-fund
python (Join-Path $tools 'fetch_sqlite.py') $scratch
node (Join-Path $tools 'run-probes.mjs') $scratch
node (Join-Path $tools 'run-probes.mjs') $scratch --stdin-only
```

`fetch_sqlite.py` 只接受实验专用锁、已知源码 pin 及不存在的非链接目标文件。只下载 node-sqlite3 上游 `v6.0.1` 的 `sqlite3-v6.0.1-napi-v6-win32-x64.tar.gz` 并分别验证归档和原生文件 SHA-256，绝不执行回退编译。实测第一次还通过了该包的官方 `prebuild-install -r napi` 路径；禁用 prebuild 直接运行则出现真实 bindings 缺失。不要复制为全局模块。

预期 7 条 NDJSON，都应为 `status=passed`，父进程退出码 0；两条 `bridge` 各有 `accepted=2`、`rejected=1` 和上游 `priority` 注册结果。静/动态 schema 长度及具体输入输出见原始结果。`trss:exit` 的子进程 255 **是预期值**。本轮使用相同的仓库锁在空目录 `npm ci --offline --ignore-scripts`（352 个包）复跑了七项。每次重跑创建全新 `phase00-*`，不复用可能被探针修改的目录。

另行执行 `--stdin-only` 预期 1 条 `trss:stdin`：父进程通过匿名 stdin 管道送入 UTF-8 文字，验证上游 `message.private`、真实适配器返回的回复 ID 与历史文件。这没有调用机器人重启指令。没有 `$scratch` 或父进程许可的 `probe-child.mjs miao dynamic` 应退出 1 并报告 `probe requires its isolated parent`，不能访问配置。

要单独复现 **真实 TRSS 指令**（Windows x64），在上述 `$scratch` 已准备好的情况下执行：

```powershell
$cache = & .\tests\phase00\runtimes\fetch_archives.ps1 -Selection Redis
python -B (Join-Path $tools 'dispatch_probe.py') $scratch (Join-Path $cache 'Redis-8.12.1-Windows-x64-msys2.zip')
```

该脚本复用同阶段 Redis 归档 SHA-256、TCP 归属和路径核对工具，只启动新临时 Redis；独立生成口令、实例标志和回环端口。只加载上游 stdin 适配器与重启插件，用原消息监听器分派管道输入而不启动 HTTP 或登录平台。两条指令分别在临时的新 Node 实例运行，断言框架事件、OS 退出码、Redis `Yz:restart` 源记录；最终仅关闭自己验证归属的前台 Redis 并回收自己的新建子目录。预期 `#重启: restart/0/isExit=false`，`#停机: exit/255/isExit=true`；未验证进程复活。

不要直接运行 `probe-child.mjs`。它只接受随机生成的父目录、随机许可文件与匹配的动作/路径，拒绝在用户工作目录运行。测试器在回环上为插件分配临时端口及随机 HMAC 密钥，不输出秘密；15 秒父侧超时只处理它自己创建的子进程。验证完成后没有后台监听。为保留可查证输出，本工具不自动递归删除任何目录；确需清理由测试者核对上述唯一 `$scratch`，勿笼统清理临时根或用户数据。
