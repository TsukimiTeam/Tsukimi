# 05 · Yunzai 托管与进程生命周期

**给项目所有者。** 月见托管的是自己启动的机器人进程树，不是系统里所有叫 Node 的进程。关窗口或单独退出 GUI，后台 owner 仍可维持机器人、私有 Redis、日志和计划任务；显式退出 owner 会停止自有实例。没有跨系统重启自动拉起，也不会接管别人用 CMD、PowerShell、PM2 或 systemd 启动的机器人。当前源码另有 Windows x64 固定提交默认启动分支；知道框架已初始化或正在提示登录，不等于机器人已经上线。

## 运行模式和绑定

| 设置 / 模式 | 实际执行 |
| --- | --- |
| 托管环境 | `core/lifecycle.rs::reserve_start → bound → managed_runtime`：Node 必须是健康的托管版本，实例绑定覆盖全局绑定；启用私有数据库须再解析 `redis_windows`（Unix 分支名 `valkey`，但实际数据库 owner 限 Windows）。浏览器同理，按需解析。建立 session 和 runtime lease 后才执行，取消绑定不会解除活跃 lease。 |
| `runtimeMode=system` / `custom` | `core/model.rs::Settings`、向导和设置页可存偏好，并不使 `reserve_start` 改用 PATH 里的 Node 或随意选外部 exe。系统候选登记与实际启动绑定是两道门。不能把「自定义运行模式」等同于「自定义项目 JS 入口」。 |
| 自定义 JS 入口 | `core/instance_types.rs::InstanceConfiguration::validate` 与 `lifecycle.rs::spawn_reserved` 支持经过本机授权的项目相对入口、cwd、参数和受限变量（工作目录可为项目内子目录，默认 `.`）。用绝对托管 Node 直接执行，不经过 shell；它不是一个框架支持证明，但依然提供真实 Job/PTY、日志和私有数据库。 |
| 安装策略 `portable` / `hybrid` / `system` | 属于环境与计划层偏好；影响候选/准备的条件，不替换进程 owner、不会开系统级安装，也不是三套独立 supervisor。与安装版或带 marker 的 ZIP 数据布局是不同概念。[03](03-运行环境管理.md) 说明资产、登记和策略限制。 |

构造 `LaunchSpec` 时默认清空继承；基础继承仅 `SYSTEMROOT/WINDIR/TMP/TEMP/TMPDIR`，可选 locale、时区和终端类型小名单，叠加经过验证的用户变量。子进程 `PATH` 是所选 Node 的父目录，不写系统 PATH。浏览器路径以 `PUPPETEER_EXECUTABLE_PATH` 提供；自定义入口需自己使用。数据库 `managed` 模式先起独立进程；回环端口与 PID/创建身份、未授权 PING 受拒、认证 PING 成功后才拉起机器人，传 `TSUKIMI_DATABASE_HOST/PORT/PASSWORD`；`external` 仅检查指定回环端口的无凭证 PING，不拥有该服务，不会停止它；`disabled` 不启动也不探测。[09](09-数据库与高级运维.md) 说明数据持久与查询范围。

## 固定框架默认启动：与历史文档的差异

当前 `service/src/lib.rs::Service::dispatch` 只在本机 IPC + Windows x64 发布 `instance.frameworkStart`。`framework/src/types.rs::execution_profile → managed_launch.rs::verify_managed_launch` 校验实际 HEAD、`manifests/frameworks/launch-pins.json` 中受审文件、冻结锁、目录与 Miao 指定原生补件；不接受其他 commit、改过的受审文件或任意第三方框架。`spawn_reserved` 还要求 Node `24.14.1`、托管浏览器、私有数据库、项目根 cwd、没有自定义参数。没有准备好的导入实例并不会自动满足这些条件。

启动前 `runtime/src/launch_storage.rs::ManagedLaunchStorage::prepare` 在 owner 下分出实例私有 home/cache 和会话 temp/browser，写入受审 `bootstrap.mjs`。`spawn_reserved` 用 Node `--import` 加载它，向其提供经验证的 source pin、数据库与回环端口、会话信息；不改写上游入口文件。`framework/src/managed_bootstrap.mjs` 在模块加载时重新校验受审脚本字节，再以内存钩子覆盖 Redis（禁止上游自拉起）、浏览器（固定路径和独立 profile，过滤已知不安全启动选项、不重用外部连接）、部分上游定时选项、日志脱敏及框架启停逻辑。TRSS HTTP 端口由 owner 临时预留再交给框架、配置绑定回环；它不是月见服务 API。不是把上游代码无条件原样执行，也不是用 Node 环境隔离替代 OS 安全沙盒。

| 问题 | TRSS-Yunzai / `trss` | Miao-Yunzai / `miao` |
| --- | --- | --- |
| 启动实际形态 | `<托管 Node> --import <受审 bootstrap URL> [可选 Bridge preload] app.js start`。固定 profile 去掉上层 `app_type`、`NODE_OPTIONS`、`NODE_PATH` 等；正常转入固定上游 external 路径，不启动 CMD launcher。 | `<托管 Node> --import <受审 bootstrap URL> [可选 Bridge preload] app.js`。初始化先接私有 Redis，再处理账号；`checkRun` 内存适配禁止启动/探测 PM2。私有 `PM2_HOME` 并不意味着启动 PM2。 |
| 初始化条件 | 上游 `run` 返回、框架状态就绪、Redis ready，且 HTTP listener 已起来，发 `initialized`。 | `awaiting_account` 作为可交互初始化边界；若正常完成且 Redis ready，按上游状态写 `initialized` 或 `initialized_without_account`。未登录时不会谎报在线。 |
| 框架内重启和停机 | 包装 `exitEvent`，识别上游的 `restart` / `exit`，保留上游正常清理；签发当前 session 的意图，由 Daemon 决定重拉，不使用 CMD 脱管接力。 | 包装受审 `Restart.prototype.restart/stop` 以保留上游主人权限检查，回复、发退出事件、短延迟退出，生成受审意图替代 PM2/外部重启。不能推及所有插件自有重启机制；勿把实现等同于实际 Miao 命令验证。 |
| 退出码 | 与退出原因分开记录；0 不是重启证据，也不是账号健康。 | 适配器正常请求重启/停机分别由显式意图分类；硬退出、未发收据或不同 PM2 模式不猜测。 |
| 非 Windows 原地 `exec` | 默认 profile 由编译目标直接拒绝；同 PID 原地替换不会触发「退出后重启」，没有已验专用识别。 | 同左；Unix PTY 代码不能证明 Unix Miao/PM2 适配。 |

收据路径 `core/managed_launch.rs::verify_notice` 校验 instance/session、时间、动作和 HMAC；退出意图限时 10 秒。`spawn_reserved` 每 50 ms 检查进程与初始化收据，最长 120 秒、可取消。接受 `awaiting_account`、`initialized_without_account` 或 `initialized` 才提交 running；失败或提前退出走回收及 `instance.startFailed`。`read_process` 只从活跃会话投影可选 `frameworkPhase`；Bridge 是另一个独立可选的采样层，也不能以此视为账号在线。旧验收与 `docs/API.md` 中「默认入口未开放」记录的是此前基线；新代码至少完成受审分支及测试定义，原生执行证据、Schema 和构建闭环见 [14](14-功能完成度与风险审计.md)。

## 进程所有权、退出、恢复

```mermaid
stateDiagram-v2
  [*] --> stopped
  stopped --> starting: 已授权的启动任务与租约
  failed --> starting: 新的授权启动
  starting --> running: spawn + 初始化门禁 + 提交
  starting --> failed: 启动失败且确认清理
  starting --> unknown: 启动失败且清理未确认
  running --> stopping: 用户、计划或 owner 停止
  stopping --> stopped: 确认回收与数据库结算
  stopping --> unknown: 无法确认进程树退出
  running --> stopped: 可信 shutdown 意图与确认退出
  running --> failed: 无重启策略或超过预算
  running --> backoff: 可恢复异常或可信 restart 意图
  backoff --> starting: 到期且代际仍匹配
  backoff --> stopped: 取消运行意图
  running --> unknown: owner 中断, 不能接管
  unknown --> starting: 仅通过前次身份及回收门禁
```

`crates/supervisor/src/windows.rs::ManagedProcess::spawn` 使用进程创建属性把 Node 放进 Job（`KILL_ON_JOB_CLOSE`）；配置 ConPTY 提供终端，Redis 则是独立 Job 与 pipe。停机先发送终端中断，超时以 Job 强制回收；显式等待并校验树结束。Unix `supervisor/src/unix.rs` 使用 PTY、`setsid`/控制终端及进程组，发 `SIGINT`/`SIGKILL`，改窗大小用 PTY ioctl；Linux `/proc` 的 boot id + start time、macOS `proc_pidinfo` 与 Windows 创建时间辅助防 PID 复用。Unix 进程组不是 Job 等价物，不覆盖所有可能主动逃离组的后代，也没有通用 owner 崩溃自动清理证明。

`core/lifecycle.rs::{stop_owned,end_owned,finish_session}` 收尾先停机器人，再对自有 Redis 发送 `SHUTDOWN SAVE`，校验进程退出；强制停虽可收回进程却不保证最后一次保存，返回 `DATABASE_SHUTDOWN_UNCONFIRMED` 或保留未知状态。不能确认子树清理则 retain handle/lease，不能立即复用绑定。`recover_instances` 不重放旧运行期任务，写 `owner_interrupted` 和新的代际，清掉旧退避。`verify_previous_owner` 在 Windows 对前次 Node 和 Redis 的创建身份进行保守复核，存活或不可判定就拒绝；Unix 不自动认领旧会话。这些都是安全降级，不是 PID 扫描式外部接管。`desired_state`、`observed_state`、session、进程身份与代际由管理 SQLite 记录，而 live handle 只在 owner 内存。

```mermaid
sequenceDiagram
  participant Y as 当前受管 Node
  participant S as 本会话收据
  participant E as owner 生命周期监视器
  participant D as SQLite / 任务系统
  Y->>S: 经框架适配记录 restart intent
  Y-->>E: 实际结束, 独立记录退出码
  E->>E: 清理旧 Job/PTY, 私有 Redis 保存, 排空日志
  E->>S: 验当前会话、有效期和 HMAC
  E->>D: 提交退出原因和退避时间
  D-->>E: 时间到且仍希望运行、没有互斥任务
  E->>D: 创建 frameworkRestart, 校验 generation, 新版租约
  E->>Y: 新 Node 会话, 不复用旧 PID 或终端
```

监视轮询约 150 ms。`finish_session → restart_delay` 默认异常自动恢复关闭；若开启，以默认 60 秒窗口、最多 3 次、2 秒指数等待、30 秒上限控制。可信框架 restart 即使异常恢复开关关闭也可按同预算触发，shutdown 意图则不自动重启。清理失败、手动停止、owner 正在停止都禁止这种重拉。`instance.frameworkRestart` 与 `instance.autoStart` 是不同任务，用户/计划重启另有独立分类；`resource_history.rs::run_json` 以事件及真实退出码区分，不用「启动次数－停止次数」猜测崩溃。长期稀疏失败仍可能在各窗口内反复重试，预算并非永久熔断。

## GUI 退出与终端恢复

```mermaid
flowchart LR
  A[GUI 关闭或单独退出] -. 不发送停机 .-> O[同一个 owner]
  O --> J[Node Job 或 Unix 进程组]
  O --> R[独立私有 Redis]
  O --> S[(SQLite 会话、日志和事件)]
  J --> S
  B[GUI 重新打开] --> O
  B -->|按日志游标续读| S
```

`core/instance_logs.rs::{consume_logs,store_logs,read_instance_logs}` 以有界 UTF-8 decoder 消费 stdout/stderr 合并终端流（保留 ANSI，处理跨块字符和已知凭据的跨块出现）；以 `instance_logs` 持久化 seq/session，默认 8 MiB / 10,000 行阈值，淘汰记 gap，异常尾部丢失单独记录。`InstanceTerminalView.vue::startLogLoop` + xterm.js Fit/Search 按游标取日志，切换 session/断连可续读；输入走绑定 instance/session、幂等收据和有限队列，按确认后的字节收据显示，不重放结果不确定的输入。Resize 改 PTY 而不是向进程执行文本命令。Web 事件 WebSocket 是事件/唤醒通道，本机输入走受鉴权请求，不是裸远程 shell；见 [11](11-前后端通信与安全.md)。

## 证据与维护风险

- 历史实跑：`tests/phase03/e2e.py`、`crates/supervisor/tests/native.rs`、`apps/desktop/tests/phase03-results.md` 索引里的 Windows 双实例、中文 ConPTY、GUI 退/重连及 Redis RDB；多条用的是自定义 fixture 或原生子入口，不证明框架自身启动。
- 独立上游试验：`docs/evidence/phase-03/framework-validation.md` 的 TRSS `app.js start` external、回环、上游重启意图，及 Miao `skip_login`/必需插件，与当时未完成的 PM2/npm 接力探针分别计证。据此可解释为何选 external 和替换 Miao 控制逻辑，不能充当新版生产启动测试。
- 当前测试定义：`tests/phase10/framework_defaults.py::{create,start,exercise_trss}` 用本机 owner、受审缓存及 `--frameworks` 选择单/双框架固定安装，检查初始化/登录提示、归属正确的 Node/Redis、TRSS 受控重启、无凭据写回、正常停机及 RDB；不包含真实账号或 Miao 上游重启指令与 Unix。新增会话收据单测与该 E2E 是不同层。
- 最新开发方留存（2026-12-08 21:10）：`continued-trss-defaults.log` 的单框架路径依次出现初始化、Bridge 就绪（24 个插件、0 个账号）、external 重启后新会话、正常停机 RDB 和私有测试树清理。该日志没有记录总进程退出码，且不是本审计重跑；只能支持 TRSS 单框架的这一子集，不证明双框架并存、Miao、GUI 或干净机。
- 最新 Miao 留存：`continued-miao-defaults.log` 的安装/启动链因文件共享冲突与清理重试未完成，`continued-miao-defaults-retry.log` 以 `TOOL_TIMEOUT` 结束。应把 Miao 默认启动判为未取得本轮通过证据，而不是判为已实现、已验收或所有环境必然失败。
- 高优先级复验：用一致的快照构建正式 UI 与 owner，分别做两框架安装→默认启动→退出/重启→第二次启动、项目散列与监听端口对照、无脱管子进程、owner 崩溃后安全回收。内存钩子依赖上游源码形态；每次换 pin 要重审行为和测试，不能只重算摘要。会话 home/temp/browser 文件的长期保留和清理见 [13](13-数据存储与目录结构.md)。
