# Phase 03 固定框架来源

查询和固定依据：[Phase 00 源码及许可记录](../../docs/evidence/phase-00/frameworks.md)。Windows x64 实际 HTTPS checkout 核对于 2026-12-08。程序的有限 provider registry 在 `crates/framework/src/types.rs`，不读取远端命令描述。

| Provider / 相对位置 | HTTPS 源 / 完整提交 | 上游分支、包版本 | 许可证据 |
| --- | --- | --- | --- |
| TRSS / 根 | `https://github.com/TimeRainStarSky/Yunzai.git` / `d94cb7f884b13206649b48701b1a9a5d47a2e2f4` | main，3.1.3 | 根 LICENSE GNU GPL v3 文本 |
| Miao / 根 | `https://github.com/yoimiya-kokomi/Miao-Yunzai.git` / `de0971381cc168038e740559be28cf354acf6985` | master，3.1.3 | 根 LICENSE GNU GPL v3 文本 |
| Miao 配套 / `plugins/miao-plugin` | `https://github.com/yoimiya-kokomi/miao-plugin.git` / `7eb13927ec6cc9b3d55516a61adfcd5de353656f` | master，2.3.3 | 根 LICENSE MIT 文本 |

`git fetch --depth=1` 的 `FETCH_HEAD^{commit}` 与 checkout 的实际 `HEAD` 均需匹配。不是签名验证或再发行许可。不得打包源码、插件素材、浏览器、原生库和依赖，直到分别完成许可/来源/完整性审核。没有复制上游代码进入 Tsukimi。

固定框架根均不提供 `pnpm-lock.yaml`、`engines` 或 `packageManager`。实际依赖存在版本范围、pnpm 局部模块/patch 和原生构建风险。Phase 00 的独立探针锁与 Phase 02 的 SDK/浏览器验证不是两框架新项目的依赖锁。Phase 03 `source_ready` 不等于依赖安装、Redis/浏览器配置、健康、Bot 在线或支持一键启动。

## 独立验证候选锁

2026-12-08 在新建私有 `t3f-V1BRZM` 试验根，使用固定 Node 24.14.1 和 pnpm 10.32.1 解析、审阅并执行 `--frozen-lockfile --ignore-scripts --ignore-pnpmfile`，两框架均成功。保存原样锁文件供复验，不自动替换用户锁或宣称生产认可所有生命周期脚本。

| 框架 | 原样候选锁 | SHA-256 | 原生补充 |
| --- | --- | --- | --- |
| TRSS | `candidates/trss-pnpm10-lock.yaml` | `1681495e8dbd6680163bc960c537cd4a27c80ccf69680f9e390ff87e53c767f3` | `@karinjs/sqlite3@0.4.3` 所带 N-API Windows 包、LevelDB 真实加载和读写通过 |
| Miao | `candidates/miao-pnpm10-lock.yaml` | `b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76` | sqlite3 6.0.1 官方 N-API 6 Windows x64 预编译绑定单独审核后补到本次试验目录；未运行 install/node-gyp |

候选锁元数据可以复验包完整性，不代替所有传递依赖/素材/原生库的许可证审核或 SBOM；不再发行依赖归档。完整试验与失败见 [框架验证](../../docs/evidence/phase-03/framework-validation.md)。Miao 插件包声明版本为 2.3.3，固定提交的实际初始化日志显示 2.5.20；提交哈希为身份依据。

Phase 10 将两份原样锁接入 Windows x64 的显式依赖准备，不覆盖用户锁，不自动执行任何 lifecycle script。真实 IPC 安装测试见[集成报告](../../docs/INTEGRATION_TEST_REPORT.md)；未把原生补件、Bridge 装载、默认启动、健康或账号标成该步骤成功。
