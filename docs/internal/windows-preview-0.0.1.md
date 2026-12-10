# Windows 0.0.1 测试预览

2026-12-10。用户授权先为自己与伙伴准备 GitHub `0.0.1` 测试 Release。已凭现有账号只读确认 `TsukimiTeam/Tsukim` 为私有仓库，默认分支预设 `main`，无提交/标签，该账号可推送。仅更新程序仓库；插件 Registry 不在本次发布范围。提交、推送和实际 Release 仍须以远端结果为准。

测试版版本与锁保持一致。`v0.0.1` 走专用 CI 与构建流程，核对制品摘要后只发布为 prerelease，关闭生产更新。测试者需要微软 Visual C++ Redistributable x64，包内不会捆绑它；便携版要求已有 WebView2，安装版提供其 Bootstrapper。正式稳定版继续执行原签名验收和静态 CRT 分发复审。

| 已核查范围 | 当前结果 |
| --- | --- |
| 前端生产构建、契约、lint、类型 | 通过；先备份历史 dist，干净产物逐文件核验。 |
| `pnpm test` | 93 通过/1 跳过，另有前端 52 通过。非沙箱 Windows 会话复跑，回环、Bridge、Guoba 回归通过。 |
| Rust 工作区全 feature、独立 Desktop | 主 workspace 190/25、Desktop 6/1（通过/忽略），均无失败。受管可执行文件拒绝多重硬链接，用户明确登记的健康外部 Node 走单独的已验证路径。普通 Windows 会话验证被持有的启动路径及受管进程防护。 |
| Rust 审计 | `RUSTSEC-2026-0620` 如实保留在 JSON。预发行编译用稳定 Rust 与 `serial`，符合公告给出的明确规避方案。正式版无此例外。 |
| 许可 | 修正 `LICENSES/` 与命名识别；`selectors` 使用 SPDX 的 MPL-2.0 全文，三份 WebView2 Rust crate 的 MIT 原文与固定上游提交核对。SDK 1.0.3800.47 的微软原始 BSD 许可来自 NuGet，包内 x64 加载器与 Rust crate 所用 `.lib` 的 SHA-256 完全一致。SQLite 归因来自实际链接头文件。 |
| 本机烟测包 | 新 0.0.1 Windows x64 四个 PE 已编译；缓存的 NSIS 工具验哈希后编译安装器，解包 Desktop/Daemon 与独立 PE 一致。已扫描未签名烟测载荷，不算干净 Windows 安装/升级/卸载验收。 |

测试文案见 [0.0.1 Preview](../../.github/release-notes/0.0.1-preview.md)。继续遵循[正式发行门禁](../RELEASE_READINESS.md)：预览发布不代表完整账号、隔离执行、备份、自动更新或任何平台已获得稳定支持。未经批准不把旧日志、宿主路径、样本用户数据或实际凭据推送到仓库。

GitHub Windows Runner 暴露了两个早期问题：自动转换生成的 Bridge JavaScript 行尾会破坏构件摘要；受管私有目录只指定 DACL 时，Windows 可能从进程令牌继承管理员组作为默认所有者。前者固定为 LF，后者在创建时为新数据、运行时目录及桌面对象明确指定令牌用户为所有者。已有目录、文件与内核对象仍需满足原有所有权、DACL 和路径校验；没有自动修复或放宽旧对象权限。

后续完整回归确认前两项权限用例通过，并发现下载器会先于运行时创建共享缓存。Windows 下载缓存的新目录和下载文件使用同样的私有描述符，供运行时安全读回；现有缓存路径及链接检查保留。
