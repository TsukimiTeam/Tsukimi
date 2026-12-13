# ADR 0003 · 数据根、迁移与平台 provider

2026-12-07 采纳路径和所有权模型。数据根在打开数据库、创建监听端点或启动进程前解析并锁定。

| 类型 | 安装版默认或逻辑位置 | 移动、备份与卸载 |
| --- | --- | --- |
| 管理器状态 | Windows `%LOCALAPPDATA%\TsukimiData`，macOS `~/Library/Application Support/Tsukimi`，Linux `$XDG_DATA_HOME/tsukimi`（默认 `~/.local/share/tsukimi`）。`state/` 存 SQLite 和 schema 版本 | 实例引用和数据根可独立配置 |
| 托管程序 | `runtimes/<provider>/<version>/<target>/` | 只读复用，验证后提交，引用中禁止删除 |
| Yunzai 项目 | 默认 `instances/<id>/project/`，导入目录登记为外部绝对路径 | 导入时只读，移除登记保留原目录 |
| 数据库/日志/备份 | `databases/<id>/`、`logs/<id>/`、`backups/`，独立于程序 | 数据库按实例归属，卸载默认保留实例、数据库、备份 |
| 缓存 | 独立 `cache/`（可映射到 OS 用户缓存目录） | 可重建，清理前检查引用 |
| 凭证/临时 IPC | OS 凭证库或用户专属、密钥分离的秘密存储；Unix 可用受限运行目录，Windows 为当前用户 pipe | 普通设置、日志、备份清单和 URL 不携带秘密 |

Windows 安装器默认将程序装到 `%LOCALAPPDATA%\Tsukimi`。若旧目录存在 `owner.lock` 或 `state`，则继续在原位置读取数据并执行原有权限检查。选择新默认位置时不迁移文件。便携标记及显式 `--data-dir` 仍优先。

安装版允许自定义各可迁移目录。便携版以可执行文件旁的 `tsukimi.portable` marker 选择相对数据根 `data/`，内部资源以相对引用重定位；外部导入目录保留绝对路径，迁移时提示重新绑定。可执行文件目录不可写时明确提示选择数据位置。拒绝把程序目录、Program Files 或工作目录隐式当作可写数据根。

SQLite 使用版本化迁移、事务与单 writer 策略，迁移前一致性备份，写入失败回滚。识别更新版本的 schema 时阻止降级写入。应用/守护协议、产品 schema、Bridge 协议和 runtime 版本分别管理。恢复走 staging、校验和同卷替换，失败保留旧数据。跨盘迁移校验完毕再切换引用。

Windows x64 默认 `redis-windows/redis-windows` 前台方式；选择具体归档/入口前验证 DLL、路径、认证、持久化和许可。Linux/macOS 优先 Valkey，逐 OS/架构/libc 验证；缺少受信产物时支持经探测的 system/custom 或授权的外部兼容服务。外部和共享服务只关闭本方连接。禁止注册系统服务作为先决条件。Node、Git、pnpm 和浏览器同样逐版本匹配架构、ABI、启动入口、上游校验与许可证。第三方依赖再发行需逐组件核准，许可或完整性未明时阻止捆绑；按需获取仍需验证来源与完整性。
