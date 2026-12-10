# Phase 05：磁盘插件管理接线

实施中。依赖固定的 Miao/TRSS `plugins` loader、Windows 当前用户、安全项目根及托管的 Git；Phase 04 生产 fixture 的 Bridge 成功不能代替真实框架运行验收。运行状态不从本库磁盘信息推断。源码、Git config、数据和脚本均不读取执行文本以外的内容；安装仅 checkout，不执行插件、npm 包、hooks 或 lifecycle scripts。

## Core 调用接口

- `tsukimi_framework::plugins::catalog() -> Result<Vec<CatalogEntry>>`：只读取内嵌审计清单；网络索引、自定义源无执行入口。`CatalogEntry` 提供 `id`, `name`, `directory`, `repository`, `frameworks`, `license`（nullable）, `versions`, `category`, `checkoutAvailable`, `reason`（nullable）, `reviewedOn`, `redistributionAllowed`。`CatalogVersion` 提供 `commit`, `tree`, `version`（nullable）, `dependencies`（名称→上游声明的版本范围）, `lifecycleScripts`（名称）, `licenseBlob`（nullable）。CLI/API 搜索或分页由调用方处理。
- `plugins::discover(project: &ProjectRoot, git: Option<&GitExecutable>, cancellation: CancellationToken) -> Result<Vec<DiskPlugin>>`：异步安全扫盘；没有绑定 Git 时不猜非托管 checkout 的 dirty。自行区分磁盘存在、启用、保留、版本与运行态。无 Bridge 仍可用。`guobaSupportFile`、`guobaSupportSha256` 均可空；只有通过 `ProjectRoot` 的普通、非链接支持文件且不超过 256 KiB 才对真实字节计算 SHA-256，不返回正文，也不推断为已加载或已授权。
- `plugins::plan(project: &ProjectRoot, framework: FrameworkProvider, request: &PluginRequest, git: Option<&GitExecutable>, cancellation: CancellationToken) -> Result<PluginPlan>`：只读，生成本次明确操作、将被更改的受管目录、源 pin、所需检查和保留路径。
- `plugins::apply(project: &ProjectRoot, plan: &PluginPlan, git: Option<&GitExecutable>, cancellation: CancellationToken) -> Result<PluginReceipt>`：重验持久化的审核计划；执行不重新选版本。`PluginRequest { plugin_id: String, action: PluginAction, commit: Option<String>, snapshot_id: Option<String> }`，动作 `install`, `update`, `disable`, `enable`, `uninstall`, `rollback`；安装/更新需精确 commit，回滚需具体 snapshotId。DTO 使用 camelCase，action 用小写。请将审核计划的 `operationId` 与原任务一同持久化并在 retry 使用同一计划。
- 接線状态：插件写入在 Windows 实现，`plugins::mutation_available() -> bool`。`PluginAction::requires_git()` 定义 install/update 需要托管 Git。计划公开 `operation_id`, `request`, `framework`, `target`（相对目录）, `repository`, `source: Option<CatalogVersion>`, `requires_git`, `warnings`；还封存项目与目录身份、当前快照和回滚输入。结果 `PluginReceipt { operation_id, plugin_id, action, state, commit, path, snapshot_id, scripts_executed, data_retained }`。`state` 为 `enabled`/`disabled`/`uninstalled`；可重放原义。取消 token 在下载、逐文件检查、写入前检查，第一次目录迁移后不拆断短提交；不绑定 core 所有权。插件一旦提交，SQLite 任务结算失败应使用同计划重新核对并取得收据。
- 调用方需先校验已登记项目身份、当前用户 IPC 的逐动作确认、实例已停止且无运行期租约，并以同一实例资源锁串行文件/配置/依赖/插件/开始操作。不向客户端接受可执行路径、远端 URL 或应用计划原文；只接受 pluginId/action/commit/snapshotId 后由 core 生成并持久化计划。Windows 变更优先；未验的平台不宣布支持。

## 安全与验证计划

1. 核对两份真实 loader 的固定散列及真实插件许可、版本、不可变提交和仓库选项；从实际目录采样，不造包版本或 Guoba 状态。
2. 只用已审 HTTPS 固定源，在 loader 之外分阶段检出；目录句柄/身份复验、同卷 no-replace move、保留原 checkout。现存无登记的同名目录只读，不接管，不覆盖。检查本地修改、未跟踪内容和链接；操作中止后保留可识别的阶段目录/旧版本。
3. Windows 当前用户的自有隔离目录和可重跑回归：真实插件安装、版本切换、dirty 拒绝、停机禁用/启用、回滚、卸载保留配置与数据；另用两份固定 loader 验证不扫描隔离存放区。真实框架的运行状态另验；不能把磁盘安装宣称为依赖已安装或插件成功加载。
