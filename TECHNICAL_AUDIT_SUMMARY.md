# Tsukimi（月见）源码技术审计简报

审阅日期：2026-12-08。对象：当前工作区真实Rust/TS/Vue/Bridge、运行时/框架/插件/adapter清单、契约、数据与网络模块、构建发行、CI及自动化测试。只新增审计交付，没有修改业务代码、安装系统软件、运行正式安装器或发布。工作区无HEAD且有开发方并行改动；检查截点和新旧证据分开保存。

- **软件已有实质能力**：单数据根owner、Desktop/Server共用引擎、真实任务/Windows环境/进程树/终端、固定框架准备、有限插件与配置、Bridge、Redis/SQLite和运维。
- **不能理解为全功能完成**：默认框架的新受审启动与旧验收不同；安装不自动登录或启动。市场只是4项本地受审目录，扫码登录、Unix/ARM环境、全实例备份/迁移、远端写、自动更新应用/回滚等尚有缺口。
- **最新留存证据**：TRSS 单框架默认启动走过初始化、Bridge、external 重启、停机 RDB 与清理；Miao 重试仍 `TOOL_TIMEOUT`，双框架、GUI 与干净机未验。
- **支持与安全边界**：Windows x64有内部便携续测证据，缺干净机安装/升级/卸载、跨账户/跨卷和全部UI旅程；Mac/Linux/ARM与发布信任/许可/漏洞/SBOM尚未闭环。托管不是不受信插件沙盒。
- **本轮实际检查**：只读契约检查曾观察并行漂移；开发方更新后及审计截点（21:44:37）两次核查均为34份契约、226 DTO、113操作无漂移。没有把历史测试算作本轮实跑或完成率。

## 阅读入口

- 报告索引与总论：[`docs/internal/technical-audit/README.md`](docs/internal/technical-audit/README.md)
- 完整白皮书/实现合并版：[`docs/internal/technical-audit/TSUKIMI_TECHNICAL_REPORT.md`](docs/internal/technical-audit/TSUKIMI_TECHNICAL_REPORT.md)
- 生命周期重点：[`docs/internal/technical-audit/05-Yunzai托管与生命周期.md`](docs/internal/technical-audit/05-Yunzai托管与生命周期.md)
- 35项需求与风险：[`docs/internal/technical-audit/14-功能完成度与风险审计.md`](docs/internal/technical-audit/14-功能完成度与风险审计.md)
- 源码与验证索引：[`docs/internal/technical-audit/16-审计方法与源码证据索引.md`](docs/internal/technical-audit/16-审计方法与源码证据索引.md)

其余章节的实际路径均列在审计README中，包含运行环境、两框架安装/导入、插件/依赖/Guoba、账号、数据库/高级运维、代理/下载、通信/安全、各平台发行、目录生命周期及第三方来源。未经独立验收和授权，不能据本报告进入正式或公开测试版发行。
