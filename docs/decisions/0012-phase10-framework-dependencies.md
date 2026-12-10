# ADR 0012：Windows x64 创建实例的冻结依赖准备

在本机 IPC `POST /api/v1/instances/plan` 的请求中新增可选 `prepareDependencies`，省略或 `false` 保持原有仅检出行为。需要由用户确认同一 plan，并复查根目录身份、工具版本、源码 pin 和锁 SHA-256。`instance.prepareDependencies` 仅在 Windows x64 本地 owner 可用，HTTPS、Web 和其他目标不借此扩权。

数据来源是 Phase 03 分别冻结并实测的两套 pnpm 10 锁，不把它们称作上游官方锁。只有新建目标允许写入锁；使用托管 Node 24.14.1、pnpm 10.32.1、实例私有设置及 store；固定官方源、TLS、完整性检查，禁用生命周期脚本、pnpmfile 及包管理器自动切换。当前该路径不能使用自定义源或代理。目标已存在直接拒绝；失败保留本任务创建的工作目录，避免删除后来产生的用户文件。Git checkout 与 pnpm 均可取消和超时。

响应仍为任务收据，成功结果的 `dependenciesStatus` 可新增 `installed_scripts_disabled`，`complete:false` 和 `startStatus:requires_review` 不变。此状态不包含原生绑定、运行配置、Bridge、Yunzai 进程或账号健康证明。事件、权限、实例生命周期和 Bridge wire 不变。旧客户端默认行为无变化；前端仅为宣告该能力的后端发送新字段。审阅生成差异后以 `pnpm contracts:freeze` 显式更新冻结基线。
