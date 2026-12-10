# ADR 0009：受信远端投影与可校验发行

状态：已接受（Phase 07，2026-12-08）。Windows x64 私有回环及测试制品已验；目标平台、配置和授权边界见 [Phase 07 验收](../acceptance/phase-07.md)。

## 决定：HTTPS，不内置 SSH

`tsukimi-server` 默认只监听 `127.0.0.1` 的 HTTP，兼容原本的本机 Web、IPC 和 Daemon。非回环必须显式给出数字 `--host`、非零 `--port` 和匹配该端口的规范 `--https-origin`。禁止 HTTP 降级、匿名公网管理、任何开发测试任务与 HTTPS 同时开启。服务只接受该 authority 的 Host；写入和 WebSocket 必须给出准确 Origin，GET 若带 Origin 也必须准确。拒绝重复安全头，以及 `Forwarded`、`X-Forwarded-*`。TLS 握手并发、会话和流均有上限。

启用前由当前用户在已初始化的私有数据根放入 `tls-chain.pem`（叶证书在前）和 `tls-key.pem`。服务通过私有 owner 文件检查链接、所有者、ACL/权限和大小，再由 rustls 校验 TLS 配置。叶证书 SAN 必须覆盖用户访问的 DNS 名或 IP，客户端必须真正信任链；只在隔离测试里使用临时 CA。证书与密钥由部署者在私有目录准备、保管和轮换，换证后需受控重开；无 ACME、热载入或证书校验关闭选项。不把私钥、bootstrap secret、会话或 CSRF 通过日志、URL 或普通配置传播。远端跨网络部署还需宿主有明确访问范围、可信证书与独立审计，不能把本机回环结果当公网基线。

优先受控私网/VPN或保持 TLS 的 TCP 透传；Phase 07 不信任在代理处终止 TLS 后转发给明文后端的权限模型。代理必须保留终端 authority/端口以及 TLS，不能注入用于取信客户端的转发头。可以另行使用获授权的 SSH 本地端口转发，但它不替代证书验证、Origin/Host 或会话鉴权：转发后的客户端 authority 仍须匹配证书和 `--https-origin`。未交付内置 SSH、代理证书自动配置或上述真实网络拓扑的端到端验收。

## 决定：同一所有者，不复用本机会话

- 数据根独占锁与 schema 9 的 `hostId` 是管理状态身份；HTTPS cookie 使用该 ID 区分同域部署，HTTP/WS 仍用原本的本机会话。`hostId` 不是凭证，也不能替代 TLS。迁移同一数据根可保留 ID；不要把同一根克隆为两个同时管理的生产主机，独立部署使用各自初始化的根。
- 命名账号用每账号独立 Salt 的 Argon2id verifier；普通配置、API 回包和事件不持久化明文密码。管理 SQLite 和管理快照可能含 verifier 和授权，跟独立的 `admin.phc` 与 TLS key 一样只应由部署者私下保护。普通数据库备份不会隐式包含密钥文件。命名账号 `revision` 变更会使旧 HTTP/WSS 会话失效；注销是单会话撤销，重开后无旧 Web 会话。含初始化的全局 20 次/60 秒和最多 2 个认证哈希并发是本期基线，不是按账号、地址或网络边界的抗滥用承诺。内置管理员的管理/轮换体验、高权限短期运维令牌和生产密钥托管仍未交付。
- `admin`、`operator`、`viewer` 都不授予 OS `local` 身份。远端仅有 `instances.read`、`events.read` 和逐实例 `files.list`。后者只列出通过 registered root 检查的可见名称/类型，还需 CSRF，不能读文件内容或写入。名称本身可能包含业务信息，不将其对未知主体授权。PTY、插件安装、依赖脚本、写 DB、secrets、进程控制与远端账号管理不转发给 HTTPS。账号变更只能从该 HTTPS owner 的本地 IPC 注入；登录、注销、有效账号变更与目录尝试的审计记录固定动作/结果、主机/主体/实例、时间与请求 ID，不复制 secret 或请求体。
- 桌面 connector 只允许当前用户审阅的启动登记，以独立 reqwest/rustls 客户端、证书配置与内存会话连接。禁止自动代理、重定向、任意 URL/HTTP method 或任意路径 invoke。账号或存储会话不跨登记主机。读取实时状态的原生路径是事件轮询；浏览器是受信同源 REST/WSS。每个客户端保存独立 `(登记来源, hostId, 游标)` 和 `(登记来源, hostId, instanceId)`。当前没有加密持久化凭据库或持久主机目录。

## 决定：先验证制品，再讨论更新和分发

管理器 Ed25519 信任与 runtime catalog、Bridge、框架更新分离。`tsukimi verify-manager-update` 只验证操作者提供并独立信任的密钥、原始 manifest 签名、组件/渠道/目标、时间与版本下限及实际制品摘要；不下载安装、替换二进制或修改信任状态。验签不代表兼容迁移、可回滚或无中断。真实升级须在受权环境中停机、验读旧状态备份、验证协议/迁移并准备旧二进制与对应旧状态；详细见[手动升级方案](../../distribution/manager-updates.md)。

Windows Tauri 仍不持有实例，安装配置用平台用户目录，便携测试 ZIP 用 marker 和相对 `data/`；未验证的外部实例路径迁移不能自动推断。NSIS 当前仅准备当前用户 overlay，不运行 WebView2 引导，不自动删数据。Headless 独立打包，不能从 Windows PE 推断 Linux ELF 或 glibc/musl 支持；systemd 示例不含系统服务注册。测试产物必须标明未签名、只作验证，需单独进行生产签名、再发行、SBOM/NOTICE、正式构建和授权发布。CI 手动触发，不包含密钥，也未触发任何外部运行。
