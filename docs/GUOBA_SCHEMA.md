# Guoba 表单与前端接入

此契约描述 Tsukimi 自己的中立 JSON，不是通用 Guoba Web API。使用 [OpenAPI](../schemas/openapi.json)、[GuobaForm JSON Schema](../schemas/guoba-form.schema.json) 和生成的 `@tsukimi/sdk`；开发 Mock 仅验证契约，不提供真实回调。`config.guoba` 表明本地入口可用，实际会话仍需 `instanceBridge(id)` 的 `runtime.fresh` 与 `guoba.config`、已停机授予且未变化的支持文件。Web admin 不可绕过本机授权；缺 Bridge 时提供离线文件编辑入口，不提交缓存表单。

## 权限与字段

1. 从 `scanPlugins` 真实结果取得目录和可空 `guobaSupportSha256`，让用户审阅确切文件及来源。停止实例后 `setGuobaGrant`；`pluginId` 是该目录名，不一定等于市场 ID。授权启用不会启动实例或自动加载第三方模块。支持该入口运行在重启后的 Bridge 中；撤销也要求停机。
2. 跑在同一机器人进程中的插件代码**不是沙盒**。只调用 `schema`、`read`、`validate`、`resolve`、`save`；不提供源代码、任意路径、任意 RPC 或用户脚本。重新检查当前进程、连接和摘要；变更 `guoba.support.js` 后必须重新审查。没有支持其他文件名变体的上游证据。
3. `GuobaForm` v1 包含 `plugin`、有序 `fields`、`writable`。字段包括 `id`、`component`、`label`、`description`、`link`、`defaultValue`、`sensitive`、`readOnly`、`visible`、`required`、静态 `options`、动态目标、`dependsOn`、`constraints` 和 `unsupportedReason`。空 `id` 是分组，不可提交；显示 `unsupported`/只读字段的原因，不猜测实现。
4. 私密字段只在 `masked` 出现，**保留原值必须省略该字段**。不提交星号/掩码、不记录值；独立确认对应 `allowSecrets`，单次写入再传 `confirmedSensitive: true`。敏感默认值也不回显。验证/动态计算对普通字段开放，不借此读取私密值。`revision` 是不透明的会话读回令牌，不是配置文件 SHA。
5. 标签、说明和选项用纯文本渲染；不得使用 `v-html`。链接仅允许审核规则下无凭证/查询/片段的 HTTPS，可选择显示目标并在外部打开；不嵌入插件端页面。动态回调只接受 `options`、`visible`、`required`、`validator` 和已声明字段；未知函数或组件不回退到浏览器执行。

| 支持级别 | 控件与行为 | 证据边界 |
| --- | --- | --- |
| 中立数据控件 | input、textarea、number、password、switch、select、multi-select、radio、array、object、group、color、slider、date | 按已识别映射和校验；不承诺插件每种原组件的 UI 行为；日期是 `YYYY-MM-DD` 支持子集 |
| 动态回调 | 可等待 options/visible/required/validator、依赖字段、受限 context/Result | [受控动态测试](evidence/phase-05/guoba-bridge-final.log)验证函数被真实调用；并非所有上游插件都含这四类回调 |
| 安全降级 | 自定义组件、slot/render、未知规则/异步超时、任意远端加载函数 | `unsupportedReason`、安全字段错误或 `GUOBA_*`；不回传第三方异常正文 |

## 兼容矩阵（固定源码，Windows x64）

| 样本 | 实际验证 | 不代表 |
| --- | --- | --- |
| [`guoba-yunzai/guoba-plugin`](https://github.com/guoba-yunzai/guoba-plugin) `eab9cb27c0a4af105307568a84fee33ba6413b95` | 独立 Bridge 及生产 owner 的固定 TRSS 模块宿主：11 个字段/分组，实际 YAML 读写，排除 JWT；GPL-3.0-or-later | 未启动 Guoba Web 管理站点或使用平台账号；没有移植 GPL 源码 |
| [`TimeRainStarSky/Yunzai-Guoba-Plugin`](https://github.com/TimeRainStarSky/Yunzai-Guoba-Plugin) `22f78a71b1d7ed2542be76aa464d3b42fc0f8bed` | 独立真实 Bridge 回调试验：6 个字段/分组，实际 YAML 读写，支持 `Divider`；GPL-3.0-or-later | 不等于 fork 所有自定义组件或所有版本可用 |
| [`yoimiya-kokomi/miao-plugin`](https://github.com/yoimiya-kokomi/miao-plugin) `7eb13927ec6cc9b3d55516a61adfcd5de353656f` | 独立真实 Bridge 回调试验：35 个字段/分组，实际用户配置覆盖读写；MIT 根许可 | 未审计整仓库资产再发行；非 Miao 所有第三方插件的验证 |
| `phase05` 动态 fixture | 真 Node 调用 async/dynamic/context、故障回执和掩码；不属于上游兼容证据 | 不宣称真实账号、全量市场或其他平台通过 |

来源、许可证、实测入口差异见[源码审计](evidence/phase-05/guoba-audit.md)与[阶段验收](acceptance/phase-05.md)。一律不自动再发行。

## SDK 调用示例

`client` 为用当前用户桌面 transport 初始化的 `TsukimiClient`。以下将实际发现的 `instanceId`、`pluginId`、`supportSha256` 作为输入。只在用户确认时调用写操作，且不要把 `revision` 或 `values` 写进日志、URL 或持久浏览器缓存。

```ts
await client.setGuobaGrant(instanceId, {
  pluginId, sha256: supportSha256, enabled: true, confirmed: true,
  allowSecrets: false, confirmedSensitive: false,
}, crypto.randomUUID());
```

确认实例已启动、匹配的 Bridge 已 fresh 之后：

```ts
const { fields, writable } = await client.guobaForm(instanceId, { pluginId }, crypto.randomUUID());
const { values, masked, revision } = await client.readGuobaConfig(instanceId, { pluginId }, crypto.randomUUID());

const selection = fields.find(field => field.id && field.dynamic.includes("options"));
if (selection?.id) {
  await client.resolveGuobaField(instanceId, { pluginId, field: selection.id, target: "options", changes: {} }, crypto.randomUUID());
}

const validation = await client.validateGuobaConfig(instanceId, { pluginId, changes }, crypto.randomUUID());
if (validation.valid && writable && userConfirmed) {
  const { taskId } = await client.saveGuobaConfig(instanceId, {
    pluginId, changes, revision, confirmed: true, confirmedSensitive: false,
  }, crypto.randomUUID());
  await followTask(taskId);
}
```

`changes` 仅包含实际编辑、可写且非掩码字段；`followTask` 读取本地 `task` 或续订事件直到终态，不把 `202` 视为保存。`GUOBA_CONFLICT` 重新读取并对比，`GUOBA_OFFLINE` 关闭动态控件，`GUOBA_UNSUPPORTED` 显示级别/原因，`GUOBA_SAVE_UNCERTAIN` 明确要求读回后再评估。`restart: "unknown"` 不等于已热更新。超时回调可能延迟提交，不能自动 retry 或假装回滚；Guoba 不提供任意回调的通用备份。离线编辑另见 [Phase 05 API](API.md#阶段-05项目变更与配置)。

Phase 08 已同步 [InstanceBridge Schema](../schemas/instance-bridge.schema.json) 对真实 `runtime.capabilities` 的 `guoba.config` 枚举。真实隔离测试中，回调保存成功但管理器回执事务失败也返回 `GUOBA_SAVE_UNCERTAIN`；原任务不可重放，先重新读配置，再判断是否有新的经确认操作。证据见 [数据面复验](evidence/phase-08/data-and-runtime.md)。
