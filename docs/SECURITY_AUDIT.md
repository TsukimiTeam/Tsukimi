# Phase 10 安全审计

## R5 最新状态（2026-12-10）

R5两Cargo锁各保留Dalek4.1.3公告，实际候选stable+serial；桌面chrono维护性告警未进入修正后的Windows常规图。主npm252版本/1命中Vue I18n，Registry5/0，Miao336/56、TRSS257/3。458组件SBOM与18载荷扫描0标记不消除漏洞/许可/签名门禁。未采集VM密码或凭据管理器。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

**R4 最新复审见 [逐项公告、签名、IPC 和产物安全](internal/phase10-r4-security-release.md)。** 管理器 SQLite 3.54.1 已更新，编译配置规避 Dalek 的受影响后端但保留公告，Vue I18n 仍命中。R4 扫描仅部分类别且只对已构建、记名的制品有效；下列历史依赖计数不是当前门禁结论。

R2 增量见[信任模型](internal/phase10-r2-trust-model.md)：公开 HTTPS 用连接固定、拒非公开地址及任意重定向，Gitee 只允许实际官方同路径签名跳转，索引无执行能力。测试覆盖隔离 SQLite 签名/回放/撤销、私有任务读写授权、实际三次失败不破坏旧快照、同名和本地字节保护。不把长期信任当安全审查，不信任子模块、依赖和动态下载；没有生产 Registry、公网部署或恶意插件沙盒结论。

TRSS 复验发现一次 Redis 启动归属拒绝。Windows TCP 检查现区分缺失观测和已确认不同 PID；前者只对同一连接做有界查询，后者立即失败，不在验证成功前发送 Redis 凭证。真实回环 PID 回归和独立 TRSS 全链复跑通过，原失败另保留。

**这不是安全认证。** 本轮只测试自己的回环 owner、当前用户 IPC 和隔离项目。无需管理员权限。托管运行环境是依赖隔离，不是安全沙盒；上游框架、插件、配置 JS 与任何获授权的脚本以当前用户权限执行。

| 边界 | 本轮验证／源码核查 | 尚待验证的风险与处理 |
| --- | --- | --- |
| Web Session、CSRF、Host/Origin、CORS | `service/src/{auth,web}.rs`：恢复要求协议头、精确 Host、同源 Fetch Metadata（若有）和匹配 Origin（若有）；GET 仅取当前随机 CSRF，不轮换、不延长、不发 Cookie，`no-store`。浏览器回归覆盖 HttpOnly/Strict、跨 Origin 拒绝、F5 后 admin 写入、viewer 禁写和登出撤销。 | Web 会话不能作为本机执行权限；仍须在生产 HTTPS 身份、其他浏览器以及长时间连接下核查。 |
| 资源与 CSP | `service/src/web_assets.rs`：API 和 SPA 分离、MIME、非缓存 HTML、不可变哈希资源、精确同源 WS、每文档样式 nonce；Tauri 限内嵌 origin 与其 IPC。无 `unsafe-eval` 或脚本 `unsafe-inline`。 | `style-src-attr 'unsafe-inline'` 仅用于 Vue/xterm 样式属性，不授权 `<style>` 或脚本。Edge 通过；不是 WebKit、xterm 所有运行路径和主题的原生覆盖。 |
| Local IPC、远端、WS 与 RBAC | `local` 桌面适配器现用当前 SID Named Pipe/私有发现；Linux Unix socket；本轮原生 IPC、拒绝宽权限目录、角色过滤、会话失效、真实 WS 连与续订回归。桌面 `desktop_request` 仅主窗口；打开项目由 owner 按实例 ID 回查，日志目录固定。无任意 Shell 通道。 | 第二用户、macOS/Linux 原生权限、进程恶意逃逸强度、凭证系统密钥库及生产 TLS 身份未验；不要公网暴露。 |
| 文件、归档、路径和命令 | `runtime/src/{storage,archive}.rs`、`framework/src/project.rs`：拒绝越界/危险条目/链接，约束条数、大小，使用根身份与持有句柄；已有 junction、深中文路径、硬链接与 CAS 回归。新安装只允许新路径，固定 Git pin 和受管工具、禁脚本、私有 pnpm store。 | 用户可在自身权限下改文件；不宣称抵御同一账户的任意代码。网络/磁盘失败留新任务产物，禁止覆盖/删除用户内容。全路径与崩溃窗口并未穷举。 |
| Bridge、日志、数据库 | Bridge 锁定实例/会话、主动鉴权、心跳、帧限制、无任意请求；凭证不可进公开状态。日志拼接/脱敏及 SQLite、Redis、LevelDB 测试按报告区分；原始第三方项目日志不等同管理器脱敏输出。 | 未拿到可用测试账号；整实例含机密、加密恢复、外部 Redis TLS、生产 AOF 跨版本未验。 |
| 下载、更新签名和 DoS | Rust 下载器启用 TLS+哈希，独立签名/有效期/回滚门槛，限三次并测试取消续传；CLI 实测拒绝修改的签名制品。网络、进程任务拥有各自超时和限额。 | 生产 signing、信任轮换、框架子进程代理统一、实际更新应用，以及系统级压力/故障注入未完成。开发密钥不可发行。 |
| 依赖漏洞及许可 | `cargo-audit` 0.22.0 + 固定 RustSec 公告库；公开 npm OSV 完整下载后与本机锁离线比对。见下表与[许可](THIRD_PARTY_LICENSES.md)。 | 未对所有外部 runtime、框架 npm 锁、构建工具、原生库与第三方分发物完成完整认证。 |
| Windows 构建输入 | NSIS/Tauri 工具按固定 SHA-256 验证并在新目录 staging；未签名测试包不涉及系统 WebView 安装。校验了安装器两份 PE 与构建文件一致。 | 源码/只读包内容检查不覆盖默认安装路径、卸载/升级写入、签名以及第二用户。 |

固定启动适配在库可用前不启动框架，阻止上游私启 Redis/PM2，敏感值不回写框架配置，原生正向检查初始终端未包含实际 Redis 凭据；不据此证明任意插件输出都可脱敏。停止态快照要求明确授权，普通文件及私有 RDB 按 SHA-256 验证，拒活动 WAL、硬链接和 Web admin；归档可能含上游项目凭据，未加密，不能自动分享。

R1 安装链路复核保留固定 pin、TLS 与对象校验。真实 Git 低速超时、取消和目标占用均未登记实例或覆盖外来字节；重试不使用旧 Git 目录。Redis 冲突保留外来监听，缺失 Chromium 不改变 Node/Redis 所有权。安装过程中由同一用户或外部进程修改目录的竞争窗口、硬崩溃后的恢复和代理凭据仍属后续审计范围。见 [R1 专项](internal/phase10-r1-miao-installation.md)。

## 依赖及产物复审

- RustSec 快照提交 `35cac1c5054654c38bccc4e77818412dd03f1f3d`；两 Cargo 锁更新 `serde_json 1.0.157`，并把主 workspace `zip` 固定为 9.0.5、最小 deflate 组合。主锁 12→3，桌面锁 3→0（桌面仍有维护性警告）；归档安全负例及五种真实归档复验通过。
- `RUSTSEC-2026-0620` / `curve25519-dalek 4.1.3`：AVX-512 后端算术缺陷；信任清单与更新验签的传递路径可达。未完成编译目标与后端分派矩阵核查，不视为已处置。`RUSTSEC-2026-0459` / `libsqlite3-sys 0.30.1`：C SQLite，受影响版本可达，特别关注用户导入 DB/WAL；需在 SQLx 兼容约束内升级并回归迁移。`RUSTSEC-2023-0071` / `rsa 0.9.10`：锁中 MySQL 依赖，Windows Server `cargo tree -e normal -i rsa` 不含它，不把锁图条目写成已证产品利用路径。
- 公开 OSV npm 图，ZIP SHA-256 `3c5ac76c824bf66ca825258331bd5ebd6601567e25adaadcfe7dde04b7e100d0`。审查 233,356 份公告；`happy-dom` 从 17.6.3 升到 21.0.4，六项测试宿主公告移除；最终 253 个版本、5 命中。`glob 13.0.7` 两项与 `minimatch 10.2.6` 两项在 `@vue/test-utils` 的美化/测试传递分支，不进入正式 Vue；禁止以不可信输入运行测试工具。`vue-i18n 11.4.26`（`GHSA-mp7h-j8pr-w35w`）为生产依赖，受影响的动态 locale 合并 API 未被本项目调用，现用固定 `zh-CN`/`en`；仍须升级后复审。未上传私有依赖清单。
- 早期扫描保留失败证据：仅重映射仍在两个后台 PE 发现 `lzma-sys` UTF-16 路径。改用固定纯 Rust XZ（128 MiB 解码内存上限），重映射构建后 3 PE 无命中；最终 ZIP/NSIS/解包 PE/Server 的 **10 个载荷 0 标记**。生产路径扫描是阻断门禁，覆盖已知路径与 PEM 标记，不证明无任意泄漏。
- Server 本地签名激活在当前用户私有根使用独占锁、同一校验句柄、版本水位、全新私有数据目录 IPC 探活/正常退出和原子收据。实测失败候选撤回，原选择及数据不变。没有绑定服务迁移、上线信任轮换、桌面替换或真实业务库回滚，见 [ADR 0017](decisions/0017-phase10-local-server-activation.md)。

发行前每平台需复核数据保留、安装器和第三方动态库。未找到或未执行的测试不是通过，也不构成“无 P0”声明。
