# Phase 00 可行性报告

**结论（2026-12-07）：可以继续 Windows x64 优先的单所有者架构；没有任何平台的完整产品通过验收。** Windows 下关窗保活、Job 回收、ConPTY、社区 Redis、两个框架的插件加载路径、Guoba 读写均取得可复核证据。Linux/musl 只取得交叉构建和 ELF 结构证据；本轮没有启动 Linux/macOS 或登录真实账号。

**2026-12-08 复核：** Windows 生命周期、Headless、五份归档和 Redis 再次通过。Valkey 9.2.1 Ubuntu jammy x86-64 官方归档已匹配官方 SHA-256，并实际检查 server/cli 的 ELF；仍未在 Linux/macOS 启动 Valkey，不改变原生运行限制。见[复验命令与证据](evidence/phase-00/revalidation-2026-12-08.md)。

本报告的“未创建正式 workspace/API/SDK”描述 Phase 00 初次交付时的范围。工作区已有后续阶段成果，全部保留，未纳入本轮 Phase 00 验收。[收尾检查](evidence/phase-00/closeout-audit-2026-12-08.log)核对现有需求、文档链接、原始记录及探针语法；该检查不替代下表的实际功能实验。

Phase 08 复验当前生产入口、Windows GUI 和固定上游子集，与本报告的独立探针分别计证。最新版 [验收](acceptance/phase-08.md) 与 [发行就绪性](RELEASE_READINESS.md) 不取消 Linux/macOS、第二身份、生产证书/许可等原生闸门。

## 六项验证与证据

| 总纲验证项 | 实际做了什么 | 阶段判断、复现入口 |
| --- | --- | --- |
| 1 · 普通用户、Daemon 和终端 | 真实 Win32 窗口创建独立 daemon/worker；销毁窗口、退出 GUI 后重新打开受当前 SID DACL 限制的管道，连接到同一对进程。分别观察协作停机与仅终止 daemon，后者触发 Job 回收。ConPTY 读入中文并回传含实际中文 cwd 的不同字符串 | **该 Windows x64 环境通过。** 未测第二账号、ARM64、Tauri 托盘和系统注销。[原生报告/复现](evidence/phase-00/windows-native.md) · [原始日志](evidence/phase-00/windows-native.log) |
| 2 · 运行时归档与数据库 | 实取 Node ZIP、MinGit ZIP、pnpm npm 包、redis-windows MSYS2 无服务 ZIP、CfT win64 headless shell。Redis 8.12.1 两次以前台运行，先核对 TCP 所有者，再认证并核对私有目录；`PING/SET/GET → SHUTDOWN SAVE → 重启 GET` 读回同一随机中文值。记录 DLL、相对/盘符路径和实际 RDB | **归档核查及 Redis 样本通过。** 不是所有归档均安装/启动。直接路径未加载 .NET CLR，不推及服务包装器；不能据包装器许可再发行整包。[版本、许可、复现](evidence/phase-00/runtime-windows.md) · [归档日志](evidence/phase-00/runtime-archives.jsonl) · [数据库日志](evidence/phase-00/runtime-redis.jsonl) |
| 3 · TRSS/Miao 生命周期 | Windows external 模式下，由真实 TRSS stdin 适配器、消息分派器和原始指令插件处理 `#重启`、`#停机`。私有 Redis 中两次 `Yz:restart` 记录的 `isExit` 分别为假、真；框架原因与 OS 退出码分别为 `restart/0`、`exit/255`。另有方法直调对照，管理端协作停止由 Win32 探针单独测量 | **TRSS 本地指令至退出通过。** 没有测重启后拉起新进程、完整冷启动或远端账号消息。TRSS internal 的 Windows cmd、Unix exec 及 Miao PM2 只有源码证据。[指令原始记录](evidence/phase-00/framework-dispatch.ndjson) · [版本、矩阵与复现](evidence/phase-00/frameworks.md) |
| 4 · Bridge、Guoba、账号与数据库 | 两个上游 loader 都发现并加载最小 JS 插件，各观察到两次认证连接及一次认证拒绝。调用两份 Guoba 自身的支持文件（11/6 项 schema）与 miao-plugin（35 项运行时生成 schema），经真实 `getConfigData`、`setConfigData`、`Result` 写临时配置并读回 | **部分通过。** 不是 Rust/WS 生产 Bridge、账号登录、任意插件/异步条件 schema 或所有 DB 类型的产品验收。来源、适配器与访问限制见[框架证据](evidence/phase-00/frameworks.md) |
| 5 · Linux、macOS、浏览器与原生扩展 | Windows 原生 Axum/Tokio 探针处理真实回环 HTTP 并逐字节校验嵌入资产；同源交叉编出静态 x86-64 musl ELF，无 `PT_INTERP`/`DT_NEEDED`。本机 Edge 以 `chromiumSandbox: true` 启动，实际命令行未含 `--no-sandbox`；CDP 确认四个中文字形，真实 Node 原生扩展解码截图。核查 Valkey 官方产物与许可 | **Windows 实跑、Linux ELF 实检；Linux/macOS 原生运行 blocked。** 未独立测量浏览器进程的 OS 沙箱状态。原生 glibc、musl 与双架构签名分列复验。[平台报告与命令](evidence/phase-00/platform.md) · [ELF/HTTP](evidence/phase-00/headless-verified.log) · [浏览器](evidence/phase-00/browser-windows.log) |
| 6 · 契约、边界及验收 | 形成三份 ADR，冻结 transport/认证、生命周期/状态机、存储/数据库所有权的方向；35 个需求 ID 对应阶段、能力、测试和状态 | **设计交付完成。** API/SDK/正式 workspace 未创建。[产品追踪](PRD.md) · [架构](ARCHITECTURE.md) · [阶段验收](acceptance/phase-00.md) |

`通过` 仅适用于指定版本、环境与观察；`部分通过` 保留已通过的子路径；`blocked` 需要新的测试条件。未把源码核查、未来 CI 或探针响应计作已经上线的能力。

另实跑 TRSS 自带 stdin 适配器：普通中文输入触发 `message.private` 事件，回复产生消息 ID，并从临时历史文件读回中文。[适配器原始记录](evidence/phase-00/framework-stdin-verified.ndjson) 与第 3 项指令实验分开，不需要远程账号。

## 风险、影响与解阻

| 风险 | 影响及当前决策 | 可复现的解除门槛 |
| --- | --- | --- |
| 高 · 双守护、PID 再用、框架自行重启 | 用户停止后可能被旧 watcher 再启动，或误管外部进程。意图、观测、Bridge session 独立；不能判明时停止自动接管 | 私有实例运行真实命令序列，记录启动代次、进程创建时间、Job/进程组、会话、日志和退出原因；比较停止、重启、崩溃且外部进程不受影响。见[生命周期决策](decisions/0002-lifecycle.md) |
| 高 · 本地 IPC、远程会话与同用户代码 | DACL 成功不证明第二用户拒绝；插件与 Bridge 在同进程，不是权限沙盒。IPC/远程控制、终端输入分别鉴权 | 用已授权的双普通账号按原生报告做拒绝测试；01 做单实例、错误主版本、无凭据、Host/Origin、会话吊销和慢订阅重新同步。未经验证不开控制入口 |
| 高 · 归档许可与供应链 | Redis 内核、包装器、DLL 和浏览器条款各异。自测哈希非发布者签名；未经校验的下载不可执行 | 逐组件锁版本、校验可信来源、核准 NOTICE/源码义务；缺少受信摘要或许可结论时关闭相应分发能力。没有执行镜像、离线捆绑或发布 |
| 高 · 数据保留与所有权 | 外部/共享数据库不能随实例停止；跨版本 RDB/AOF、UNC/跨盘、已有数据导入未验证 | 仅在新临时目录以随机数据跑跨盘、跨版本和备份恢复，校验值、权限与哈希；非托管服务只断开连接；导入前后比较用户目录、Git 状态 |
| 中 · Linux ABI、浏览器、原生扩展/字体 | ELF 无 GTK 与浏览器可运行是不同结论。Valkey 官方归档已验哈希，但其实测 glibc 装载器及 `libsystemd.so.0` 依赖不能外推至 musl 或 macOS；Windows 的字体和模块结果也不能外推 | 平台报告列有 `readelf`/`ldd`、无桌面启动、`fc-match`、实际截图和 Unix Valkey 两次启动脚本。按 CPU/libc 分别记录，变更系统库须另行授权 |
| 中 · 平台/凭证缺口 | 缺 Windows ARM64 Redis 匹配包、macOS 双架构宿主/签名身份、授权测试账号；账号状态、签名与平台支持不能声明 | 无可靠包使用受测 system/custom 或外部服务；在原生普通用户设备运行同一探针，授权账号仅用于受限测试；签名公证在发行阶段独立授权 |
| 中 · 锅巴运行时代码/动态能力 | 部分插件随上下文、框架在线状态或分支改变表单；离线时不能安全求值 | 用受信插件与最小权限调用白名单；区分配置已写盘与已生效，保留未知字段/错误降级。异步选项、上下文不足、超时、权限及重载另做矩阵 |

## 冻结与延期

Windows 先采用当前用户 IPC 和前台数据库；目标 Unix/macOS 采用受限 socket 和优先 Valkey；Headless 复用相同引擎且不引用桌面壳。正式接口使用 `/api/v1`、OpenAPI/Schema、能力协商、快照和游标；Bridge 不是基本管理的依赖。冻结架构和安全边界，**没有把产品版本号、所有平台支持、再发行许可或 PM2 接管写成已经实现**。
