# ADR 0021：离线实例交接和桌面成对激活

- **迁移契约。** 冻结增量评审范围为五个 `local` IPC 操作：`migrationTarget`、`exportInstanceMigration`、`instanceMigrationTicket`、`importInstanceMigration`（`reviewOnly` 或提交）、`activateInstanceMigration`。输入仅 ID、确认、清单摘要和交接码，不接受网络 URL、命令、任意路径或源 runtime ID。三种 `instance.migration*` 事件只投影迁移 ID；两种任务不允许通用重试。旧客户端仍能调用原备份接口，闭合任务/事件枚举的本机客户端须同步升级。Web/HTTPS 无迁移权限，开发 Mock 不执行交接。
- **交接及兼容性。** v1 固定 Windows x64 MSVC；目的 owner 的随机 ID 和 128 位独立交接码承诺绑定包，清单 SHA-256 与逐文件 SHA-256 同时验证。只有提交源启动围栏后才可取交接码；源文件保留，不提供盲目解除围栏。目标同一源和同一票据只能登记一次，先 held 后复核激活，仍需另行手动启用。运行环境、端口、凭证、任务/Bridge 授权不跨主机转移。离线包不是加密介质；项目文件中内含的秘密仍需保护。
- **独立匹配。** 桌面更新不是 Server `apply-server-update`。成对签名限定稳定渠道、架构、发行形态、有效期、协议和管理库 schema。安装版使用安装器/快捷方式原入口和私有用户数据槽；便携版对同一根相对定位。都不覆盖基座 PE，不运行更新下载中的安装器，不提升权限。无编译时 HTTPS 来源和独立发布公钥时不激活生产更新。
- **停机与回滚。** `/owner/shutdown` 保留 `{confirmed:true}`，增量 `{confirmed:true,onlyIfIdle:true}` 在当前 writer 屏障里拒绝有实例、任务、运行期租约或未确认清理的 owner，随后才停止接纳。GUI 校验配对 Daemon 的映像路径、版本和代际收据。持有离线 owner 锁，校验无 SQLite 侧车后保存 SHA-256 快照；只在独立副本对候选执行真实 schema 迁移和 WebView 启动探活。失败保持原选择且重新连原 Daemon；启动日志有持久 pending。发布新选择后禁止自动降级，即使再次打开失败，也不得让原版本自动接触新库。恢复需要独立核验的旧快照和新旧服务均停机，不在产品中提供破坏性自动恢复。
- **试验隔离。** `update-test-channel` 与生产 trust 分支编译互斥，只认标记过的私有数据根、显式安装数据根或便携 marker、IPv4 回环和运行时提供的一次性测试公钥。标准发布构建不读取这些环境变量。Web 没有 Tauri 控制权限。
