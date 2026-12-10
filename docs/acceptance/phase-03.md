# Phase 03 验收：实例与进程守护

日期：2026-12-08，Windows x64，当前用户权限。范围仅 Phase 03；Git 为无提交的 `master`，全部原有内容保留。未注册服务、修改系统 PATH、全局安装、发布、推送或操作用户生产 Yunzai。Docker 排除，未启用 WSL。

当前结论：**partial，生产实例/进程/数据库链路已真实运行，完整两框架安装与默认启动未通过，不能宣称 Phase 03 全部完成。** 本报告保留失败记录，最终检查逐项追加。无账号进程 fixture 是测试程序，不是 Yunzai；固定源码 checkout 也不是冻结依赖安装完成。

## 前置复核和实现范围

已读取总纲、03 提示词、长期规范、PRD、架构、开发状态和 00/01/02 验收，开工计划/依赖/风险记入[开发状态](../DEVELOPMENT_STATUS.md)。实际重跑 02 workspace/API 与 01 认证/设置/任务/SDK，保留原始输出：[02 基线](../evidence/phase-03/phase02-baseline-e2e.log)、[01 复跑](../evidence/phase-03/phase01-baseline-e2e-recheck.log)。这些只证明相应基线，不替代本阶段的实例测试。

| 交付 | 实际实现及证据 | 限制 |
| --- | --- | --- |
| framework 与安全项目根 | 固定 TRSS/Miao、Miao 必需插件、真实 Git checkout 与独立元数据只读 inspect、版本/磁盘/路径预检、持久化源码计划与检查点；[原生源码测试](../evidence/phase-03/framework-native.log)、[只读 Git](../evidence/phase-03/framework-git-readonly-final.log) | 上游缺工具 pin，候选锁不能等同上游锁；完整依赖/启动保持 unsupported |
| core 实例 | migration 5、详细配置、规范路径去重、session/意图代次、运行期 leases、stop 优先、过时 lifecycle retry 拒绝、forget 保留项目/数据库 | 不是机器人账号/Bridge 状态；外部 PID 不接管 |
| supervisor | Windows 挂起创建→Job→执行、ConPTY、创建身份、树回收、真实 CPU/RSS、输入/输出背压；[原生进程检查](../../tests/phase03/supervisor-native-complete.log) | Unix 源码/类型检查不代表原生通过 |
| 数据库 | redis-windows 8.12.1、独立私有目录、随机凭证与 loopback 端口、预留及 TCP owner 复核、鉴权、中文值、SHUTDOWN SAVE/RDB 重启 | 外部服务不停止；Valkey 原生/AOF/跨版本未验 |
| 终端和日志 | 中文/ANSI/UTF-8、resize、历史序号/轮转 gap、脱敏、有限队列与 SQLite 保留；真实进程 fixture 交互 | xterm UI、高级过滤搜索/下载尚未完成；queued 仅表示输入入队 |
| 文件 | local 确认、敏感路径/越界/链接/硬链接拒绝、SHA-256 冲突、运行中拒绝、真实 SQLite 审计失败补偿 | 通用编辑不代表 YAML 语义保存；进程崩溃跨存储原子性未承诺 |
| 契约 | OpenAPI/Schema/生成 types/SDK/开发 Mock；Web 拒绝 local 实例任务/事件与输入执行；原生回包另验 | 正式前端和 Bridge 不在本阶段 |

## 真实执行与失败修复

第三轮生产 API E2E [exit 0](../evidence/phase-03/native-api-third.log)：实际安装 Node 24.14.1、MinGit 2.56.1.windows.2、pnpm 10.32.1、Redis 8.12.1；只读导入两源码目录；两个显式进程 fixture 独立数据库端口与 session；中文输入、真实指标、客户端断开后继续、日志续读、重启及 RDB 值保留；日志保留 50 行/64,410 字节并报告 gap；清空绑定后仍持有两个 lease；自动重启达到两次后 crash_loop；文件 CAS、forget 保留数据及 owner 重开均实际执行。

| 记录 | 实际结果与处理 |
| --- | --- |
| [第一轮 API](../evidence/phase-03/native-api-first.log) | 请求缺幂等键而失败，修测试请求；没有修改服务放宽要求 |
| [第二轮 API](../evidence/phase-03/native-api-second.log) | Redis 在完全清空环境后 DATABASE_EXIT；改为仅补子进程所需 SYSTEMROOT/WINDIR/TEMP/TMP，第三轮通过 |
| [第四轮扩展 API](../evidence/phase-03/native-api-fourth.log) | TRSS API checkout 成功，Miao Git exit 128；原始 stderr 未保存，不能猜原因。另发现只读 .git pack 清理失败，harness 加入验证自有目录范围后的只读文件处理；后续复跑另记 |
| [framework 冻结依赖](../evidence/phase-03/framework-frozen-dependencies.log) | 两框架 pnpm 11 exit 1；TRSS 普通/copy import 在 240 秒超时；没有执行依赖脚本，没有把测试诊断返回成功当安装成功 |
| [深路径原始失败](../evidence/phase-03/framework-trial-runtime-health.log) | 生产 Node 安装在深中文目录 validate_installed_file 返回 Win32 osCode 3；修原生 Win32 路径转换为 extended 路径，保持句柄/ACL/reparse 检查；[超过 350 字符的实际文件操作回归](../evidence/phase-03/runtime-long-path-final.log)和[同深度真实 Node/pnpm/Redis 安装/摘要/健康复验](../evidence/phase-03/framework-trial-runtime-deep-root-fixed.log)均通过，未改系统长路径设置 |
| [安全审查原始失败](../../tests/phase03/supervisor-core-contract-review.log) | 通用事件泄漏 local instance task 结果；增加关联任务/实例投影过滤，[8 个核心回归](../evidence/phase-03/security-contract-fixes.log)通过并验证空页 cursor 推进 |
| [IPC 取消修复](../evidence/phase-03/local-cancellation-fix.log) | 8 项通过；真实等待超过 10 秒客户端超时，已鉴权 handler 在 owner 停止接受连接后仍完成，不被 transport timeout 取消 |
| [pnpm 10 冻结依赖](../evidence/phase-03/framework-pnpm10-frozen.log) | 新建短测试根，Node 24.14.1/pnpm 10.32.1，两框架各自候选锁的冻结安装通过，lock/package.json 均未变，脚本保持禁用；原生模块健康及默认启动仍需独立验证，生产完整安装尚未开放 |

终端单次收据已增加真实 SQLite fault 测试：审计失败不提交，发送收据第二事务失败保留 unknown，同键不再发送，审计不含原始输入。树回收未确认、日志排空和最终原生故障回归的收尾结果在下节追加，未追加前不计为通过。

## 最终检查记录

本节只记录实际结束的命令。最终 workspace、JS/SDK、更新后的原生 E2E 和桌面检查仍在收尾，不能将先前的 build/test 结果推定为最新产物通过。

## 未完成项、影响与可复现条件

| 项目 | 原因 / 当前行为 | 复现环境与判据 |
| --- | --- | --- |
| 两框架完整安装和默认启动 | 缺上游精确 pnpm pin，冻结依赖真实失败；固定 profile `verified=false`，返回 FRAMEWORK_START_NOT_VERIFIED | 使用[框架验证脚本](../../tests/phase03/framework.ps1)固定实际 Node/pnpm 和独立候选锁；冻结安装后逐项审阅必要 native addon/生命周期脚本；无账号启动、缺账号提示、日志、正常退出和重启均通过才开放默认启动 |
| TRSS external/Miao PM2/机器人指令重启 | 当前生产 E2E 是 fixture；00 源码分派器探针不等于 03 完整运行 | 在新建隔离框架/私有 Redis 执行上游实际 stdin 指令且不发送外部消息，确认 app_type、Windows 自重启树和 stop intent；不修改框架核心冒充支持 |
| GUI 三种关闭与完整实例恢复 | 后端 IPC 客户端重连已验；桌面新增行为须原生 WebView/托盘另验 | 独立桌面构建与原生脚本，关闭→保持后台→重新附着同 session/日志→正常停止 owner；实际结果单列，不能以 CLI 代替 GUI |
| Unix/macOS/ARM/第二 Windows 身份 | 无对应原生 runner/已授权身份；类型检查不能替代执行 | 原生普通用户运行 workspace 与 supervisor/framework 测试，再用平台受审 Node/Git/Valkey 验两实例；另身份访问 IPC/凭证必须拒绝 |
| 外部进程、更新、资源限制、自启 | 无安全 stdio 收养、授权更新/备份或系统服务实现 | capabilities unsupported；后续提供明确计划和新授权后实施，不按旧 PID 或进程名操作 |
| 网络/字体/签名/再发行继承项 | 私有代理凭证/机器人注入、Noto/Fontconfig、生产签名、逐 DLL 许可及 SBOM/NOTICE 未完成 | 继续遵守[02 限制](phase-02.md)，不捆绑或发布未经审核产物 |

Phase 04 前置条件：用户明确下达下一阶段指令；选择完成验证的框架/Node/pnpm/依赖组合；补齐真实默认启动、独立数据库配置和重启意图证据；修复仍影响所有权/凭证/事件隔离的缺陷。Bridge 与账号状态在本阶段继续 planned，不提前实现。
