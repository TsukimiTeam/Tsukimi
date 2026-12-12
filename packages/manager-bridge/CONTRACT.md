# Phase 04 · Tsukimi Bridge

## 集成位置与验收计划

两个固定上游 loader 都扫描 `plugins/<目录>/index.js`，枚举模块导出的插件 class，然后调用实例的 `init()`。本包将发布入口固定为 `plugins/tsukimi-manager-bridge/index.js`，使用已提交的单文件 ESM `packages/manager-bridge/artifact/index.js`。不需要复制 package.json、运行包管理器或安装第三方 npm 依赖。Rust 安装器可直接嵌入产物字节。构建用仓库已有 TypeScript，版本 0.1.0。构建工具不会改写上游源码。

2026-12-13 Windows x64 增量见[兼容清单](framework-pins.json)与 [ADR 0027](../../docs/decisions/0027-portable-instance-compatibility.md)。TRSS 增加 dev 提交 `33202c6780c3ccf8d35f42dda015d024479eeec4` 的完整文件摘要组合，允许 Node 24.6.0 和 24.14.1。Miao 保持原提交与 Node 24.14.1。兼容检查只规范 CRLF，不允许拼接不同版本的文件。新增组合验证了本机预加载，未验证真实账号或完整平台登录。

同一产物还支持 daemon 从私有位置使用 Node `--import` 加载，不写项目目录；两个入口互斥。预载模式等待真实框架的 `global.plugin` 和 `global.Bot`，随后仅针对已固定版本读取 loader 单例。TRSS 的 `Bot.stat.online === 2` 表示框架 ready，`Bot` 的 `exit` 监听携带 `restart`/`exit` 原始意图。Miao 的 `Bot.uin === 88888` 可能是 `skip_login` 内置占位，不能作为在线账号；Miao 没有与 TRSS 相同的退出意图事件。

1. 从固定 TRSS/Miao loader、运行时、账号适配器和退出事件核对可观察字段。原生源、私有 pnpm 依赖、受审试验 Node/Redis 使用上一阶段专用目录。
2. 接入 Rust Bridge 冻结的 challenge/response、心跳、快照及有限 RPC。只从 daemon 注入的子进程环境读取连接信息，环回 URL 不携带凭证，秘密不写日志/异常/产物。
3. 真实加载插件，验证两个框架启动/无账号状态、真实进程指标、Redis、断线重连、TRSS 原生退出意图；不可观察的失败与 Miao 内部意图保留降级。测试 fixture 只进入测试目录。

实际 Rust 对接、双框架加载和失败边界见 [Wire](../../crates/core/BRIDGE-WIRE.md) 与 [Phase 04 验收](../../docs/acceptance/phase-04.md)。未验证的外部账号或框架版本仍明确降级。

## Phase 05 · 已授权 Guoba 配置

原运行指标/快照协议仍可独立工作。启用 [Guoba 扩展](GUOBA-WIRE.md) 需要按实例的启动态插件授权和每连接客户端 nonce，机内配置回调只经 `guoba.config` 的五个操作执行。单文件产物从 `src/index.ts` 和 `src/guoba.ts` 可复现生成，仍只向框架 loader 导出一个插件 class。禁用 Guoba 不能阻断进程运行和 Bridge 观察。中立字段、真实上游兼容矩阵与 SDK 用法见 [Guoba 表单](../../docs/GUOBA_SCHEMA.md)。
