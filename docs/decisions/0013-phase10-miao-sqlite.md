# ADR 0013：Windows x64 喵版 SQLite 原生预编译补件

旧 v1 行为保持不变。当前用户 IPC 的 `instance.plan` 在 `prepareDependencies: true` 且选用固定喵版源码、Node 24.14.1、pnpm 10.32.1、Windows x64 时，可另外明确选择 `prepareNativeAddons: true`。缺省为 `false`。前端只有在 backend 声明 `instance.prepareNativeAddons` 时显示；Web 和远端不获得权限。停止、事件序号、任务状态机和 Bridge wire 均不变。

审阅计划额外显示 `review.nativeAddon`，包含平台、官方 URL、许可、两层大小/SHA-256。`instance.install` 在确认后重验计划，使用现有 `addon` 网络策略及完整性缓存。先下载并验包，再创建新目标；确认锁和安装阶段、受管 Node、包路径及元数据，拒绝重解析点、不覆盖已有补件或已有目标。解压只接受预期构件，不使用归档路径写磁盘。验证独立 Node 进程中真实的内存 SQLite 查询、版本与中文绑定后写入用冻结锁安装的 `sqlite3` 目录，不执行 npm 生命周期脚本或 node-gyp。取消/失败保留已经开始的独立 checkout，不删除用户数据。

预编译件为 [TryGhost/node-sqlite3 v6.0.1](https://github.com/TryGhost/node-sqlite3/releases/tag/v6.0.1) 的 `sqlite3-v6.0.1-napi-v6-win32-x64.tar.gz`，BSD-3-Clause，2026-12-08 核对上游 release 和实物。归档 1,049,180 B，SHA-256 `e0bbbb6e43b45378e6d6e2c5cc096e61e4c8932dbc2d2c9c08b8e3aaa80c9adf`；原生文件 1,980,416 B，SHA-256 `5e1d1275e126c3fc584bcf5752fbf747bff89454bfcf8bc76c982b24e7815057`。下载使用 SHA-256 固定而非发布者独立签名；不随 Tsukimi 包再分发。

实际成功的任务 `result.nativeAddon` 记录 `artifact` 和查询所得 `sqliteVersion`，与实例登记一起写入。`checkpoint.scriptsExecuted:false`、`complete:false` 与 `startStatus:"requires_review"` 保留；补一个依赖不代表 SQLite 的生产数据已配置、框架已通过运行健康判定，或用户已登录。基线更新仍须审查、生成并显式冻结。
