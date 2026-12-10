# Web 首次设置的终端代码提示

2026-12-10，Phase 10 用户反馈：命令行启动 Server 后应直接看到一次性引导代码，无需翻找私有文件。

计划：认证初始化返回短生命周期提示对象，仅首次未初始化时产生。绑定监听成功并建立路由后，由 Server 直接向交互式终端输出访问地址、代码及 15 分钟有效期；不经过 tracing，不加入 HTTP、事件或诊断。stdout 重定向时可用交互式 stderr；两个流都非终端时只告知私有文件位置，兼容自动化和服务运行。已有管理员不再生成/显示代码，保留过期、一次性使用和文件删除逻辑。同步中英 Web 提示、使用文档，构建更新本机版本目录。

依赖/风险：复用现有认证逻辑与 std::io::IsTerminal，不增加依赖或 HTTP 契约。必须验证屏幕代码与实际验证器一致、无效/过期/重复使用拒绝、重启未初始化会换码、已初始化无输出、重定向不泄漏。测试只在隔离根与内存输出中使用临时凭证，不打印真实测试凭证到证据日志。当前自动会话存在回环网络与 Named Pipe 权限限制，不能以单测代替全链路网络实测。

## 完成结果

实现短生命周期 SetupCode，生成后只由 Server 启动提示消费；stdout 为终端时写 stdout，否则使用 stderr（仍需为终端才显示代码）。没有新增 CLI 参数、依赖、远端接口或权限。终端显示访问 origin、真实 64 位十六进制代码、15 分钟/一次性和未初始化重启换码说明。中英 Web 表单、README、构建/Headless 指南同步。

验证：service headless lib 7 项通过，覆盖真实 Auth 验证器及终端输出、换码、过期、重复使用、已初始化、重定向不含代码；临时凭证仅在内存输出中测试，没有进入证据日志。service headless all-target Clippy 与全仓 fmt 通过；frontend vue-tsc / ESLint 通过，Vitest 11 文件 / 40 项通过；39 contracts / 279 DTOs / 139 operations 无漂移。前端干净构建、四个路径重映射 Windows release 程序、便携 ZIP/SBOM/许可清单通过，13 项载荷扫描没有敏感标记。

新的 Server 在隔离目录启动并公布监听地址，既有 Headless 冒烟在 HTTP 客户端连接时遭 Windows 10013 拒绝；没有全链路 HTTP 或实际终端代码复制 PASS。脚本已清理自己创建的测试进程/临时目录，未使用用户数据。此限制与此前自动会话回环权限一致，保留 headless-smoke.log，不把 Auth 测试替代为 HTTP 端到端结果。

完整程序部署在 `local-deployment/versions/web-setup-console-2026-12-10/`，逐文件 SHA-256 校验；更新原桌面启动入口并新增前台 `启动Web.cmd`，均显式使用原 `local-deployment/data`。没有启动/停止用户后台、初始化账号或改用户数据，旧版本目录保留，脚本/元数据备份在 `deployment-logs/before-web-setup-console/`。用户使用相同数据根时需先正常停止旧 owner，再选择 Desktop 或 Web 其中一个启动。

证据：`target/web-setup-console/{service-tests.log,clippy.log,frontend-index.json,frontend-build.log,release-build.log,headless-smoke.log,inventory.log,inventory-finish.log,release-scan.json,deployment-verification.json}`。完整使用步骤在 `local-deployment/使用说明.txt`。
