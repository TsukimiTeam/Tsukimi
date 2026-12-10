# 平台兼容性（Phase 10）

## R5 最新状态（2026-12-10）

Windows x64重新构建正式四PE、ZIP、NSIS；选定features的SBOM/实际包匹配、宿主空PATH Server及PS5.1便携Daemon子集通过。VM加密认证/Tools/标准用户基线未确认，干净机安装/GUI/升级/卸载仍NOT_TESTED。macOS/Linux/Windows ARM64无本轮原生证据。

[完整报告](internal/phase10-r5-clean-windows-test.md) · [测试矩阵](internal/phase10-r5-test-matrix.md) · [操作指南](internal/phase10-r5-automation-guide.md) · [恢复点](internal/phase10-r5-progress.md)

## 安全执行能力

| 平台及架构 | 执行后端实现 | 当前产品状态 |
| --- | --- | --- |
| Windows x64 / ARM64 | AppContainer/LPAC 执行器与实例 WFP 策略尚未实现 | unsupported，保存 isolated 策略后阻止执行 |
| Linux x64 / ARM64，含 Headless | namespace、seccomp 和受控网关执行器尚未实现 | unsupported |
| macOS Intel / Apple Silicon | Virtualization.framework 辅助组件、客体及受限共享尚未实现 | unsupported |

Windows x64 已验证策略持久化、停止态 revision、鉴权及不可用阻断。安全模式的文件、进程与网络边界尚无通过证据，详见[专项记录](internal/phase10-multisource-isolation.md)。

## 既有普通运行与发行证据

| 目标 | 本轮实际证据 | Release Ready |
| --- | --- | --- |
| R4 Windows x64 候选 | 新未签名便携 ZIP 及四个 PE、静态导入核对；无独立 VC Redistributable DLL 的直接导入，Desktop 仍依赖 Windows UCRT、WebView2。新 NSIS 未编出，具体原因见 [R4](internal/phase10-r4-security-release.md)。 | 否：当前制品 GUI 与干净 VM、授权、签名未验。 |
| Windows x64 Desktop | 本机原生 WebView2、三种持久关窗、托盘及原便携同卷移动；两真实框架启动。R3 用测试签名在安装布局及便携布局真实更新配对 PE 与试验库；优化版未签名 NSIS 仍只核对载荷。 | 否：真实账号、选择器/自启、干净安装/升级/卸载、跨卷、生产更新信任仍有门禁。 |
| Windows x64 Headless 试验 | 实机 Windows PE、回环鉴权、正式内嵌 Vue、无 Node PATH、独立 Server 签名激活。R3 同机两数据根完成迁移协议和数据读回；不代表异机或 Linux。 | 否：仅开发联调。 |
| Windows ARM64 | 新手动 `windows-11-arm` native build 配方未运行；未生成可验原生包，运行时和 redis-windows DLL 组合未证。 | 否 |
| macOS Intel / Apple Silicon | 新双原生 build/依赖检查配置未运行；WKWebView、托盘、守护、Valkey、签名/公证均未验证。 | 否 |
| Linux Desktop x64 / ARM64 | 新原生 GNU 双架构 build/链接检查配置未运行；WebKitGTK/AppImage、DEB、RPM、libc 与浏览器依赖基线未知。 | 否 |
| Linux Server Web x64 / ARM64 | R4 在 Windows 用 Zig C＋Rust LLD 交叉生成 x64 musl 静态 ELF，无动态解释器、`DT_NEEDED` 或 GUI/Node 依赖；未运行该 ELF。GNU、ARM64 和 systemd 都待原生证明。 | 否 |

先按 [Linux Headless 部署](../distribution/headless/README.md) 在原生 glibc x64/ARM64 验正向运行、ELF、SIGTERM，再测 musl，独立记录 ABI。桌面和运行库不可借跨架构翻译或胶水冒充原生验证。无 Docker/WSL 前置。
