# Windows 便携版实例修复和新建流程

2026-12-13，Phase 10，TS-003/007/008/009。计划从便携版只读日志核对项目版本和环境选择，修复 Bridge 兼容性、插件扫描、依赖计划和 Windows 子进程环境，简化新建页面的路径、环境和确认步骤。

依赖现有本机 IPC、已验证的运行时、框架源文件摘要及安装计划。用临时目录和独立数据根验证，保留现有程序和用户数据。不能因版本相同放行未知代码，不能继承不必要的环境变量，不能替用户执行插件、安装依赖或登录账号。新建流程保留运行权限选择、下载确认和计划校验。

## 实现和验证范围

- TS-003/007/009。新建页根据后台的框架要求和本地清单检查组件，先展示下载清单，再单独检查安装计划。支持选择上级目录、自动生成子目录、手填路径和恢复建议。Windows 普通路径与扩展路径前缀在默认父目录判断中等价。只有管理器自己的默认目录可以在检查时创建。计划过期或选项变化后必须重新检查。
- TS-008/014/016/017。2026-12-13 对照本地 TRSS dev 提交 `33202c6780c3ccf8d35f42dda015d024479eeec4` 的 Git 对象核验 app、bot 和插件 loader。摘要见[兼容清单](../../packages/manager-bridge/framework-pins.json)，仓库不新增上游源码或分发内容。Windows x64、系统 Node 24.6.0 与 Git 2.51.0、临时 CRLF 项目通过只读导入、扫描、Bridge 安装和预加载。修改 loader 一个换行后再次操作，返回 `BRIDGE_FRAMEWORK_UNSUPPORTED`。没有执行真实项目及其插件。
- 临时项目以最小无账号入口验证命令解释器和预加载。另用托管 Node 24.14.1、Git 2.56.1、pnpm 10.32.1、Redis 8.12.1 和 Chromium 158 核对两种框架的计划。依赖计划选择唯一匹配的托管工具，原绑定保持不变，没有写入 `node_modules`。
- 原生 WebView2 复核空环境的缺失组件、下载量审阅、切换框架清空计划，以及组件齐全时两框架的安装确认和返回修改。中文标题及侧栏使用「月见」。没有确认下载完整框架、登录或执行真实账号操作。

## 自动检查

- `pnpm lint`、`pnpm typecheck`、`pnpm test` 通过。后者包含 `pnpm build` 和 39 份契约冻结检查，Node 测试通过 93 项，缺少独立 Server 的 1 项跳过。前端 15 个测试文件、55 项通过。
- Rust stable 使用 `--locked --offline`。工作区和独立 Desktop 均运行格式检查及 `clippy --all-targets --all-features -- -D warnings`。工作区 `cargo test --workspace --all-features` 通过 194 项，忽略 26 项。独立 Desktop 通过 6 项，忽略 1 项。忽略项需要原生依赖、平台或独立服务。
- 另行执行 `existing_git_node_import_start_stop_without_managed_installation` 与 `private_launch_can_resolve_framework_plugin_commands` 原生测试，确认导入、扫描、启停、租约和私有命令路径。安装提交重试的单测覆盖 Windows 拒绝访问、非瞬时冲突和等待中取消。

## 保留限制

导入项目有自定义包管理配置、未支持的工作区、已有依赖目录或跨卷写入时，依赖安装仍可能被拒绝。该流程保留原有文件。运行时版本检查和源码摘要匹配无法证明第三方插件、登录或机器人业务功能可用。未做独立干净机、Unix 或正式签名发行验收。

## 最终 Windows x64 本地构建

早期独立导入曾遇到 Git 版本探测超时，以及验证完成后重命名目录返回 Windows 错误 5。前者单独复测通过，原因未确定。后者在原句柄上增加可取消的有限重试。最终构建在全新私有数据根按顺序导入并检查 Node、Chromium、Git、pnpm 与 Redis 五个离线归档，随后通过依赖计划和两套框架安装计划。WebView2 复核长路径完整换行、运行授权、返回编辑和两个框架的安装摘要。

以 Rust stable 的 `--release --locked --offline` 构建，使用路径重映射。对以下两份 PE 执行 `scripts/release_scan.py`，本机路径、凭证和测试特征标记均未命中。清单保留 0.0.1，标记为本地测试构建。原目录仅替换两个程序和清单，正常重启后本机 IPC 健康，实例配置、运行时选择及 Bridge 设置与备份一致。

| 文件 | SHA-256 |
| --- | --- |
| tsukimi-desktop.exe | `13a03a2a9cd7bd6ac094dc5bdd4a40ec85ab727b8057765c38d09d661dc11b6e` |
| tsukimi-daemon.exe | `898b293b3ce7b655a5f4bddaf2d6497de2518c363b5cef5d660885035014dff6` |
