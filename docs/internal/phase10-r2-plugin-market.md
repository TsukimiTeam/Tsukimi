# R2 市场：来源与接管审计

2026-12-09，旧 `GET /plugins/catalog` 实读 `manifests/plugins/catalog.json`，4 项（Guoba、planet、Miao 配套、TRSS QQBot），2 项允许固定审核检出。`PluginMarketView` 原来只做客户端分类、框架和文本筛选；`InstancePluginsView` 使用 `scanPlugins / planPluginChange / applyPluginChange`。Rust `framework::plugins` 加 `core::project_operations` 已有固定树、提交、许可 blob 检查、变更前快照、拒绝 dirty/同名目录、停机启停/更新/回滚/保留式卸载；`.tsukimi-plugins` 保留代次，SQLite 的 `project_plans`、任务与事件持久化。独立冻结依赖有单独的计划/授权，Bridge 的 fresh 观察、锅巴受限回调独立于磁盘扫描。原来只发现单 JS，没有单 JS 安装管理器、远程索引或维护者验证。R1 的 `r1-start-faults.log` 最终在浏览器故障注入握手超时，不计通过；真实冷装、两个实际框架和锅巴正向链路另有 `r1-gui-2.log` 的独立证据。

上游实读：`git ls-remote --symref` 两个社区源均为 `main@3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16`。GitHub `https://raw.githubusercontent.com/yhArcadia/Yunzai-Bot-plugins-index/` 和 Gitee `https://gitee.com/yhArcadia/Yunzai-Bot-plugins-index/raw/` 的 `main/README.md` 均为 HTTP 200/4,954 B；Gitee 固定提交 Raw 也实际为 200。不同时间不假定两源同版。五文件及 `CONTRIBUTING.md` 已按固定提交读回，未把上游清单打包。根 `LICENSE` 是 HTTP 404；README 说明只供查询、不保证质量，以 V3 为主、V2 自行判断。未取得再分发授权。稳定 Repo ID 查询遇 GitHub 匿名 API 403 rate limit，不将 URL 或昵称等同于所有者身份。

锅巴为 `guoba-yunzai/guoba-plugin@eab9cb27c0a4af105307568a84fee33ba6413b95`，GPL-3.0-or-later。读取 `server/helper/pluginsIndex.js`：本地读 README、Function、Game；Raw 依序 Gitee、GitHub、OSS，只取 README；按标题、三列正则和链接解析，硬编码 V3/V2 标志。没有将这段代码复制进月见。月见单独使用 `pulldown-cmark` 表格事件，按文件的确切 GUOBA HTML 注释限定范围。只解释名称/仓库、作者、源码和说明所在列；不执行备注、脚本或 HTML。`Easy-Use.md`、`Resource.md` 非市场分类。

## 固定上游与解析结果

2026-12-09 两端独立 `git ls-remote --symref`：`main@3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16`。实际下载分别为 `https://raw.githubusercontent.com/yhArcadia/Yunzai-Bot-plugins-index/3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16/<file>` 与 `https://gitee.com/yhArcadia/Yunzai-Bot-plugins-index/raw/3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16/<file>`。本轮生产 IPC 逐类 SHA-256 一致，不推断长期同步。Gitee `302` 到 `raw.giteeusercontent.com` 的同路径；第二跳 TLS 校验且不保存签名查询值。未获得原索引再发行许可，只保存私有 `target` 样本；检入的 Markdown 回归样本独立编造结构，不复制插件条目。

| 分类 / 标记 | 文件 | 行数 / 解析数 | 无法规范化 | 实际 SHA-256 |
| --- | --- | ---: | ---: | --- |
| 社区推荐 / `TOP` | `README.md` | 5 / 5 | 0 | `274be27e0e9b017dbef938c713861f3ddd7bd0affff2d3bcdde4cb4d45e15ff3` |
| 功能 / `FUNCTION_PLUGIN` | `Function-Plugin.md` | 158 / 158 | 2 | `1fd2410a74e0db353f9a8c939b7fa2e793981a079d6e7d0ff6f571d70bc74209` |
| 游戏 IP / `GAME_PLUGIN` | `Game-Plugin.md` | 42 / 42 | 0 | `f8f2bc31524958ebeff7d9d00e9c3da793262ac5d3b176b999321285b73a9dfc` |
| 文游 / `WORD_GAME_PLUGIN` | `WordGame-Plugin.md` | 15 / 15 | 0 | `e6a84c77a3c98a2cf1f06887e13d1a2573bcc691536f6dfa2fe63980c36557bb` |
| 单 JS / `JS_PLUGIN` | `JS-Plugin.md` | 179 / 179 | 11 | `1a71a640cf2d1d6d4437e9327ff72326d486d4ba46ccdeb83243cf642ee8336c` |

399 个上游行、0 畸形、405 个候选身份、402 个不同身份。13 行缺少可可靠规范化的 Git 仓库或具体 `.js` 资源（例如只有主页/合集、失效/不支持的文件坐标），去重后 11 个 `source_not_identified`。另有 1 个仅能识别坐标但未确认 Raw 交付的 GitCode 单 JS，以 `file_provider_unverified` 降级。共 12 个身份仍可浏览但不自动安装；“来源可识别”不是成功安装或安全认证。

## 数据与安装链路

- `crates/market` 解析、规范化、验证签名和计算版本信任。GitHub 统一仓库大小写、去 `.git` 和尾斜杠，常见 SSH 形式规范化为 HTTPS 身份，不使用 SSH 执行。JS 加 path/ref 变体；直接 `.js` 只以原始 HTTPS 文件地址和哈希证明。无依据的跨平台同名、Fork、多个文件或不同变体不能合并。
- `core::market` 与 migration 10/11 分离来源、每分类快照（含 ETag/Last-Modified、hash、时间、上一份字节）、聚合行、个人偏好、防回放、目标证据与安装收据。相关来源按原始身份聚合，签名别名/镜像保留历史映射。保留来源、分类、字段出处、作者/目标集合及冲突；月见未验证条目也是普通搜索结果。已安装数据不随源失效、删除或撤销而卸载。
- 同一源合并活动请求，后台按缓存 TTL（默认 6 小时）调度，失败最多在下一恢复周期再排队；每分类独立事务。有效保留后按缓存浏览，单分类失败不覆盖其他结果。实际生产 IPC 的 503 测试三次 CONNECT `GitHub→Gitee→GitHub`，五份缓存摘要和时间完全保持。当前 JSON 自定义源只提供声明与公开下载，除签名 owner 配置外不能授予信任。
- 安装从市场详情或个人目录发起当前用户 IPC 计划，再明确批准应用。受管 Git 使用连接地址固定、TLS、禁重定向/非 HTTPS 协议/钩子/子模块、fsck、短工具命令；固定 HEAD/树、检查路径与文件数量/大小。指定维护者镜像仍以原始源目标 Commit 为准。前后两个解析结果不一致就要求新计划。独立上游 pnpm 锁可选绑定已验证 Node/pnpm、禁脚本并在发布前进行冻结安装；用户可选择仅源码。未知依赖不猜测。
- 单 JS 从浏览链接转换为实际原始文件地址，按关联 commit 获取，或直接 HTTPS 文件按内容固定。预览纯文本、限制字节、UTF-8 和模块/HTML 检查，不执行。文件与收据作为专属加载目录的代次一起同卷发布。禁用/卸载移至 `plugins` 以外；回滚用原快照，不重抓可变内容。dirty 更新和占用拒绝，保留外来的配置/数据。插件全部代码仍以真实 Yunzai 进程权限运行。

[独立 Registry](phase10-r2-plugin-registry.md) · [信任边界](phase10-r2-trust-model.md) · [可复现测试与未验项](phase10-r2-test-report.md)。
