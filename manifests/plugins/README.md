# 审核插件目录与 Guoba 样本

`catalog.json` 是内置只读目录。每个版本来自固定上游 Git commit/tree，记录当次审核日期、显示版本、依赖范围、脚本名和许可 blob（如已核实）。`checkoutAvailable` 仅表示可审阅并检出；未知许可、超预算或不兼容显示明确原因。该文件不执行脚本、不自动信任仓库，也不是第三方/自定义市场索引。`redistributionAllowed` 当前全部为 `false`；不捆绑插件代码、素材或 npm 包。

`guoba-compat.json` 记录独立源码审计样本和支持模块的实测 SHA-256，不是生产执行白名单或自动授权。真正的 local 授权与实例、插件目录和当前摘要绑定。固定框架的账号能力另见 [适配器清单](../adapters/phase04.json)。

逐项核查：[真实插件与许可](../../docs/evidence/phase-05/plugins-native.md)、[Guoba 审计](../../docs/evidence/phase-05/guoba-audit.md)、[阶段验收](../../docs/acceptance/phase-05.md)。
