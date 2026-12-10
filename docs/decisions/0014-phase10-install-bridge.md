# ADR 0014：在冻结依赖计划中单独确认安装 Bridge

`bridgeRequested` 仍只记录意向，不能替代授权。新增可选 `installBridge`（缺省 `false`），要求 `bridgeRequested:true`、`prepareDependencies:true`、Windows x64 当前用户 IPC 及可用本机 listener。审阅显示 `bridgeArtifact` 的附带版本、包摘要、框架 pin 表摘要及关闭高级监控的默认值。只有经过同一计划的 `confirmed:true` 才生效，应用前重查记录的摘要。不接受客户端提供的脚本、地址或摘要。

复用现有 Bridge 安装与真实上游源码 pin 校验。Bridge 配置、登记、绑定与任务收据同一 SQLite 事务提交；内容寻址预加载文件可以保留为未登记缓存。失败不注册半成的实例或覆盖已有目标。`bridgeConfiguration` 只记录真实持久状态，不声明预加载已执行、实例在线或账号登录。未选择该步骤仍可在实例页面独立安装 Bridge。监听、认证、事件、权限和 Bridge wire 不变。

旧客户端未指定新字段的授权语义保持不变；`bridgeRequested:true` 单独应用继续拒绝。同步更新 OpenAPI 的条件与生成物，以及选择器、v1 契约和实际 IPC 回归后，显式再冻结。
