# Tsukimi API v1 与 SDK

当前用户 IPC 使用 `GET/PUT /api/v1/plugins/market/protection` 分页读取通报与切换 `automatic`，`POST /api/v1/plugins/market/protection/action` 可确认已读、隔离、停机隔离或恢复。每次动作绑定记录 ID 和幂等键；需要实例处理的回执返回 `taskId`。`plugin.protectionChanged` 提醒重新读取持久记录，重连后也需读取。网络设置 `manager.githubInstallRelay` 省略时保留，显式 `null` 清除，仅本机可见可写。详见 [ADR 0023](decisions/0023-install-relay-and-plugin-advisories.md)。

契约以 [OpenAPI 3.1](../schemas/openapi.json) 为准，当前 **279 DTO、139 操作**。多源与运行权限增量见 [ADR 0024](decisions/0024-multisource-and-execution-policy.md)。[TypeScript DTO](../packages/types/src/generated.ts)、[SDK](../packages/sdk/src/generated.ts) 和[开发 Mock](../packages/mock/src/generated.ts) 从同一文档生成。`202 {taskId}` 表示受理。

市场 `pluginSources` 按签名登记列出独立来源，`sourceId` 将解析、缓存和安装计划绑定到选定来源。可选 `risk` 描述缓存目标与已接受通报的匹配情况，实际安装和加载仍重新核验。来源切换要求重新解析及确认。

当前用户 IPC 提供 `GET /api/v1/isolation/capabilities`、`GET /api/v1/instances/{id}/isolation` 和 `PUT /api/v1/instances/{id}/isolation`。PUT 使用幂等键及 `{revision,policy,confirmed:true}`，要求实例停止且任务空闲。策略默认 `normal`，保存 `isolated` 后当前执行仍返回 `ISOLATION_UNAVAILABLE`，原因是平台后端尚未实现。网络和目录字段保存授权意图，边界执行依赖后续平台后端。该响应如实返回 `available:false`。

`InstanceProcess.frameworkPhase` 可报告初始化、等待账号以及真实初始化完成，账号在线仍由 Bridge 实际观察。Windows x64 当前用户 IPC 可操作 `/api/v1/instances/{id}/backups/instance/{list,create,restore}`。创建要求 `confirmed`、`confirmedOffline`、`confirmedSensitive`；恢复匹配已提交备份 ID 和 SHA-256，并接收新实例名称，不允许请求方指定写入路径。Desktop 新增 `desktop_request` 的固定类型通知与受限自启状态，其权限独立于 HTTP。Windows Server CLI 本地签名激活的参数与保障见[更新说明](../distribution/manager-updates.md)。

接口声明不等同于平台或业务验收；实际支持、独立进程/transport 测试、未知与降级见 [阶段 08 验收](acceptance/phase-08.md) 与 [能力矩阵](GUI_CAPABILITIES.md)。冻结摘要在 [v1.freeze.json](../schemas/v1.freeze.json)，工作树无提交；变更见 [ADR 0010](decisions/0010-v1-handoff.md)。

## R2 市场和安装

生产路径均在 `/api/v1` 下，浏览器只读取管理器的声明式结果，不直接下载第三方索引或执行预览。

| 路径 | SDK / 结果 | 权限与内容 |
| --- | --- | --- |
| `GET /plugins/market`、`GET /plugins/market/items/{id}` | `marketPlugins(query)`、`marketPlugin(id)` | 公共源可供回环 admin/viewer；本机另含私有索引、收藏、个人备注及安装收据。分页可组合来源、类别、类型、搜索、已验证、信任模式、框架和本机已安装筛选；源更新后重新分页。 |
| `GET /plugins/market/sources` | `marketSources()` | 每源最近尝试/成功、TTL、数量、逐文件修订/哈希/诊断及 Registry 配置状态。 |
| `POST /plugins/market/sync`、`POST /plugins/market/resolve` | `syncMarketSource`、`resolveMarketTarget` → `202` | admin 可同源同步固定社区源、解析公开目标；本机可处理私有源。`resolve` 需要确认及明确 `latest/branch/tag/commit`，返回真实目标、可列举版本、SHA、签名信任和限长纯文本源码。未检出不代表 Commit 可用于安装。 |
| `PUT /plugins/market/sources`、`POST /plugins/market/{remove-source,clear-cache}` | `setMarketSource`、`removeMarketSource`、`clearMarketCache` | 当前用户 IPC、确认及幂等；不删除插件、用户文件、Registry 安全状态。冲突返回 `MARKET_SOURCE_BUSY`，等当前任务结束再尝试。 |
| `PUT /plugins/market/{personal,preferences}` | `addPersonalPlugin`、`setMarketPreference` | 当前用户 IPC；个人信任/收藏/备注绝不赋维护者标签。 |
| `POST /instances/{id}/market-plugins/{plan,apply}` | `planMarketPluginChange`、`applyMarketPluginChange` → `202` | 当前用户 IPC、已审停机 loader、绑定运行时；计划显式授权未知兼容性，可选已签 Git 镜像、冻结依赖或只允许当前已验证目标。apply 重新核对来源与目标，失败不授权其他版本。 |

任务继续使用 `task.*`、`instance.pluginChanged` 与原有取消/重试。私有市场任务不进入 Web 的 task、snapshot 或事件；不要重试 `PLUGIN_REFERENCE_MOVED` 或不可追认的数据写入，先读回并重新审阅。`MarketReceipt` 区分实际 Commit/哈希、依赖状态及 `not_observed`，不会在落盘后声明加载成功。成功后由实例扫描投影 fresh Bridge 状态，Guoba 仍单独授权实际模块哈希。旧的 `/plugins/catalog` 和实例 `plugins/{plan,apply}` 保留固定内置执行目录，不等同于新市场能力。

## 本地与 Web 入口

- Desktop 经当前用户鉴权 IPC，与 CLI 共享 daemon。`DesktopTransport` 使用 `invoke("api_request", {request})`，返回 `{status,body}`。本地身份不能通过这个传输访问 Web 的 `/auth/*` 或 WebSocket 升级；远端使用独立的 `DesktopRemoteTransport`。
- Web Server 默认仅监听 IPv4 回环 (`127.0.0.1`)，来源为真实监听地址。默认 HTTP/WS 与显式 HTTPS/WSS 的路由面不同，均要求匹配 Host、同源写/订阅和有效会话；浏览器页面或本地 IP 不自动获得权限。
- 请求使用 `/api/v1`。SDK HTTP 发送 `X-Tsukimi-Protocol: 1`；版本不兼容时返回 426。浏览器 WebSocket 不传自定义鉴权头，由同源、会话 cookie 和 API 路径校验。客户端不得在 URL、日志、事件、普通配置中保存凭证。
- Web 首次设置通过受当前所有者保护的 `bootstrap.secret` 中一次性随机 token 完成，请求体为 `{token,password}`。至少 12 个 Unicode 字符、至多 256 个 UTF-8 字节的密码经 Argon2id 保存；具体时限、保护措施和重试边界以服务实现为准。`POST /api/v1/auth/login` 请求 `{password,readOnly?:boolean}`，后者仅降权创建 viewer 会话，**不是**新增账号。
- 两个入口都返回 `{csrfToken,expiresAt,role}`，`expiresAt` 为 Unix 秒；`tsukimi_session` 是 `HttpOnly; SameSite=Strict; Path=/api/v1` cookie，有效期 1 小时。浏览器不得读取或复制 session cookie；CSRF 仅在内存保留。会话重启失效，注销 `POST /auth/logout`（JSON `{}`）立即撤销该 cookie 的会话。
- 成功重新登录时，若请求带有该 owner 同名有效 cookie，原会话被替换、旧流重新鉴权后断开；失败登录不撤销现有会话。无 cookie 的独立客户端不因此注销。HTTPS 使用本页 Phase 07 的主机专用 cookie。
- Web 所有写操作要求精确同源和 JSON body；除首次设置与登录外还需当前会话的 `X-CSRF-Token`。业务写操作需要非空、最多 128 字节的可打印 ASCII `Idempotency-Key`（不含空格）。作用域为认证主体、HTTP method、资源路径。相同 key 和相同规范化请求复用已提交响应；不同内容冲突时返回 409。JSON 属性顺序不代表不同业务动作。

## REST 操作与权限

以下基础路由适用于原生 IPC 与默认回环 HTTP 模式（按列出的角色）；HTTPS 投影使用本文件 Phase 07 章节的独立路由。路径均相对 `/api/v1`。`local` 是经过当前用户 IPC 鉴权的主体，Web admin 不能通过请求字段、证书或回环地址获得该身份。外部程序执行保留额外的 local 限制。

| Method / path | SDK 方法 | 角色 | 状态码与说明 |
| --- | --- | --- | --- |
| GET `/health` | `health()` | admin/viewer/local | 200；实际存储健康及协议/程序版本 |
| GET `/capabilities` | `capabilities()` | admin/viewer/local | 200；`available/planned/unsupported` 与原因 |
| POST `/auth/setup` | `setup({token,password})` | 首次 Web 设置 | 200；一次性 token |
| POST `/auth/login` | `login({password,readOnly})` | Web | 200；降权会话可选 |
| GET `/auth/session` | `resumeSession()` | 已有会话，仅 Web | 200；读回角色、到期时间和 CSRF，`no-store`，不发或续签 Cookie |
| POST `/auth/logout` | `logout({})` | admin/viewer | 200；撤销会话 |
| GET `/settings` | `settings()` | admin/local | 200；全局设置 |
| PUT `/settings` | `updateSettings(body,key)` | admin/local | 200；持久化，revision 可选作并发校验 |
| GET `/instances`、`/instances/{id}` | `instances(query)`、`instance(id)` | admin/viewer/local | 200；登记信息及独立状态维度 |
| POST `/instances` | `registerInstance(body,key)` | admin/local | 201；仅登记元数据，绝不读取/修改项目文件或执行进程 |
| GET `/tasks`、`/tasks/{id}` | `tasks(query)`、`task(id)` | admin/viewer/local；实例任务仅 local | 200；实际持久化任务，Phase 03 实例任务对非 local 隐藏/拒绝 |
| POST `/tasks/probe` | `createProbe(body,key)` | admin/local + 显式测试模式 | 202；实际 SHA-256 无害任务；立即返回 taskId |
| POST `/tasks/{id}/cancel` | `cancelTask(id,{},key)` | admin/local | 200；取消请求或既有终态 |
| POST `/tasks/{id}/retry` | `retryTask(id,{},key)` | admin/local，另重查原动作权限 | 202；失败/中断/取消后创建新 attempt；仅 Probe 要求显式测试模式 |
| GET `/events` | `events(query)` | admin/viewer/local | 200；持久事件和扫描游标 |
| GET `/snapshot` | `snapshot()` | admin/viewer/local | 200；一致快照；viewer's settings 为 null |
| GET `/events/ws?after=...` | `openEventStream(after,handler)` | admin/viewer | 101；同源、认证 WebSocket |

Phase 01 设置对象的 `schemaVersion` 为 1；`revision` 递增。路径偏好仅更新数据库，不迁移任何文件。实例覆盖仅允许语言、主题、安装策略、运行环境模式及路径偏好。登记初始状态为 `desiredState=stopped`、`observedState=unknown`、`bridgeConnectivity=unavailable`，不能当作运行状态探测。实例 ID 和 task ID 是 32 位小写十六进制字符串。viewer 的实例 `overrides={}`、`effectiveSettings=null`，且无法读取全局设置。设置变更事件和临时服务日志/指标对 viewer 隐藏。

登记输入的 `name` 去除 Unicode White_Space 后不得为空，最多 120 UTF-8 字节；`framework` 非空且最多 64 字节；`projectPath` 非空且最多 4096 字节，三者均拒绝 Unicode 控制字符。项目路径按目标主机的绝对路径语法检查（Windows 盘符根路径或完整 UNC，Unix `/`），不套用下述根目录偏好的组件规范化规则，也不检查文件存在性。Schema 的字符长度、字节长度及主机路径检查是分别执行的约束。

`runtimeRoot/projectRoot/dataRoot` 在设置、设置更新及实例覆盖中统一引用 `RootPreference`。`null` 恢复默认值；相对路径锚定当前管理数据根，正反斜杠均作为分隔符。`runtimeRoot` 选择运行环境目录，`projectRoot` 选择默认实例目录，`dataRoot` 仅保存未来偏好，不重定向正在使用的数据库、日志、缓存或备份。当前 `projectPath` 也不会改变。拒绝 `.`/`..`、UNC/设备路径、内部重复分隔符、控制字符、`<>:"|?*`、保留设备名（如 `AUX`、`COM1.txt`）及每级末尾点/空格。有效示例为 `月见/运行环境`、`托管\实例`。

绝对路径由**拥有数据的目标主机**判定：Windows 要求明确盘符（如 `C:\月见数据`），Unix 使用根路径（如 `/var/tmp/tsukimi`）并拒绝 Windows 盘符。Schema 表达共同规则和两种原生绝对形式的并集，不声称这些路径在每个平台均可用。实际服务及开发 Mock 另执行目标平台判断和 **4096 UTF-8 字节**上限；JSON Schema 的 `maxLength` 仅按 Unicode 码点计数。保存只做词法校验，不创建、探测或授权外部目录，后续文件操作仍须重新检查链接与权限。

Probe 只能在服务显式启用 `--enable-test-tasks` 时创建或重试（构建需要 `dev-probes` feature）。真实计算范围限定 blocks 1–4096、delayMs 0–100 和 ASCII 资源锁标识；不接受命令或项目路径，不支持暂停。运行时、实例和项目变更是生产任务，不启用测试任务模式。框架/实例能力须按 capability 与原生验收判断，前端不得根据框架名猜测支持度。

统一非成功响应定义 `code/message/detail/retryable/suggestedActions/requestId`。请求 ID 同时由 Web 返回在 `X-Request-Id`；客户端根据 `ApiError.status` 和 `ApiError.body.code` 决策。transport 不自动重试或转向 Mock，也不跟随重定向。

## Phase 02 运行时与网络

以下路径仍相对 `/api/v1`，运行时、绑定和网络读写至少要求 admin/local，viewer 返回 403；**register 与 system/custom health 进一步要求 local**。所有 POST/PUT 需要精确 Origin、JSON、CSRF（Web）与幂等键；返回 `202 {taskId}` 只表示受理，不能当作已经安装或健康。

| Method / path | SDK 方法 | 响应与边界 |
| --- | --- | --- |
| GET `/runtimes/catalog` | `runtimeCatalog()` | `{items:RuntimeManifest[]}`；经过验证的 catalog，不接受客户端自报哈希 |
| GET `/runtimes/platform` | `runtimePlatform()` | `PlatformReport`；真实 OS/架构/ABI/libc、磁盘/权限、依赖候选与限制 |
| GET `/runtimes`、`/runtimes/{id}` | `runtimes(query)`、`runtime(id)` | 分页清单或单项；runtime ID 为 32hex，manifest ID 是不同的 slug |
| POST `/runtimes/plan` | `planRuntimes({manifestIds},key)` | `RuntimePlan`；1–16 个不重复 manifest ID，下载/展开估算、`requiredBytes`/`availableBytes`、目录、策略与警告；confirmed 可选，不执行安装 |
| POST `/runtimes/install` | `installRuntimes({manifestIds,confirmed:true},key)` | 202；空间预检通过后受理固定 provider 的下载、验证、健康与提交 |
| POST `/runtimes/import` | `importRuntime({manifestId,fileName,confirmed:true},key)` | 202；fileName 必须为该 manifest 的 `<sha256>.archive`，位于 owner 的 inbox |
| POST `/runtimes/register` | `registerRuntime(body,key)` | 仅 authenticated IPC local；HTTP admin 返回 403 `LOCAL_AUTHORIZATION_REQUIRED`。固定 provider、system/custom、原生绝对 executablePath、confirmed:true；202 只授权受限健康动作 |
| POST `/runtimes/{id}/health` | `checkRuntimeHealth(id,{confirmed:true},key)` | managed 允许 admin/local；system/custom 会重新执行外部文件，仅 local，HTTP admin 返回 403 `LOCAL_AUTHORIZATION_REQUIRED` |
| POST `/runtimes/{id}/repair` | `repairRuntime(id,{confirmed:true},key)` | 202；仅无保护引用的 managed 对象，新 generation 保留旧版 |
| POST `/runtimes/{id}/uninstall` | `uninstallRuntime(id,{confirmed:true},key)` | 202；引用保护，system/custom 仅移除登记、不删除外部程序或用户数据 |
| POST `/runtimes/{id}/export` | `exportRuntime(id,{confirmed:true},key)` | 202；仅 managed 可信缓存归档，许可检查后写 owner 的 exports，不导出凭证/数据库 |
| GET/PUT `/runtime-bindings` | `runtimeBindings()`、`updateRuntimeBindings(body,key)` | 全局绑定；PUT 替换显式 scope |
| GET/PUT `/instances/{id}/bindings` | `instanceRuntimeBindings(id)`、`updateInstanceRuntimeBindings(id,body,key)` | 实例显式绑定与全局继承；不启动项目 |
| GET/PUT `/network/settings` | `networkSettings()`、`updateNetworkSettings(body,key)` | `NetworkConfiguration`；分别保存 manager/runtime 策略 |
| POST `/network/probe` | `probeNetwork({source},key)` | 202；仅固定来源目标，实际结果留在 task.result |

`RuntimeManifest` 与 [runtime Serde DTO](../crates/runtime/src/types.rs) 同步：schema/version/provider、目标 OS/arch/ABI/最低要求、来源/镜像、归档布局/大小和数量界限、入口/环境/依赖、完整性证据、许可/安全审核与上游 revision。[独立 manifest Schema](../schemas/runtime-manifest.schema.json) 校验形状；它本身不验签，信任来自 runtime 对 catalog 的实际签名/水位/有效期检查。开发审核签名不等于生产发行身份；发布者签名缺失必须保留 null。provider 使用 `node/git/pnpm/redis_windows/valkey/browser/fonts/ffmpeg`；`redis_windows` 是指定 Windows 社区构建，FFmpeg 为可选能力。catalog 出现某目标不证明其原生平台已测试。

`Runtime` 含 `id/index/manifestId/provider/version/target/location/ownership/health/references/createdAt`。managed location 是 owner 根内的相对 generation，system/custom 是已授权的外部路径。health 为 null 时不能显示健康；库健康报告含 `healthy/provider/observedVersion/checks/warnings/checkedAt`。核心另检查真实引用与健康后才允许绑定，同 provider 每个 scope 只能有一项，最多 8 项；响应为 `{bindings,effectiveBindings}`，实例缺项继承全局，PUT 空数组恢复全局继承。引用中的 repair/uninstall 返回 `RUNTIME_IN_USE`，不是强制删除。

安装策略仍为 portable/hybrid/system，但显式 install 请求仅写 owner 的 managed 目录。system 策略产生警告并优先登记已检测的环境，不会因此安装系统包。当前托管安装只接受 `runtimeRoot=null` 或 `runtimes`；其他已保存偏好返回 **`CUSTOM_RUNTIME_ROOT_BLOCKED`**，不会静默忽略或写未经保护的外部目录。路径偏好本身的保存/解析能力与外部目录安装能力分别验收。

批量预检的 `requiredBytes` 累计每项的两份归档、manifest 的 `maxExpandedBytes` 和 64 MiB 健康检查空间；`availableBytes` 是预检期间托管卷的最小可用空间观测值，不会预留空间。若批量总量超出观测值，plan/install 返回 **422 `INSUFFICIENT_SPACE`**，不进入下载队列。

网络配置为 `{manager:NetworkSettings,runtime:NetworkSettings}`。每个 scope 含 `proxy:{mode,endpoint}`、`sourcePolicy` 和可选的 `sourceProxies/sourcePolicies/sourceOverrides` 字典；省略字典默认 `{}`。mode 是 `auto/system/manual/direct`；manual 必须提供 `{url,credentialId?}`，其他 mode 的 endpoint 只能是 null/省略。代理 URL 只允许 HTTP(S)/SOCKS5(h) origin，最多 2048 UTF-8 字节，禁止 userinfo、query、fragment、路径。credentialId 是单独秘密存储的引用，不是密码；不可用的凭证会真实失败，设置接口不提供密钥写入。runtime scope 独立保存子进程网络策略；当前配置保存不代表已经把策略注入框架进程，不改变全局 Git/npm/系统代理。

`sourceOverrides` 按来源分类保存最多 8 个 `{url,kind}`，kind 仅为 mirror/custom。url 必须是完整的 HTTPS 归档 URL，最多 8192 UTF-8 字节，不含 userinfo、query 或 fragment；不是模板、脚本或路径拼接规则。配置者不能声称 official 来源，不能改变 catalog 的可信摘要、大小或 TLS 要求；错误内容会在真实完整性检查失败。空数组清除该分类的覆盖源。Schema 限制字符数和词法形状；服务与开发 Mock 另解析 URL、检查端口及 UTF-8 字节。

来源分类为 `node/npm/github/git/browser/valkey/redis/addon/bridge/manager`，策略为 `officialFirst/mirrorFirst/auto/custom`，按 provider 来源和显式覆盖源排序，不能自报摘要或绕过 TLS。probe 请求**只**接受 `{source}`，不接收 URL、proxy override 或命令。节点与 registry 等目标由服务固定；`git` 当前使用 GitHub 公共目标。`bridge/manager` 因尚无授权发布源返回 **422 `SOURCE_NOT_CONFIGURED`**，没有虚构更新地址。实际 probe 报告含 `source/target/route/status/latencyMs/attempts`；打开端口不是成功。网络单 attempt 最多 3 次（含镜像/代理切换），点击任务重试才创建新 attempt；技术分类与诊断来自真实网络错误。

`runtime.register` capability 只有 local 返回 available，HTTP admin/viewer 返回 unsupported，原因 `requires_authenticated_current_user_ipc`。`runtime.systemInstall/customRoot/fonts/unixManaged`、`network.credentials`、`tasks.pause` 与 `dependencies.apply` 当前均为 unsupported，并各自返回实际原因。Schema 要求 planned/unsupported 必须带非空 reason。可见 inventory 不意味着可以执行其中的外部路径；capability 本身也不替代逐请求授权。

### 共享任务结果

[task.schema.json](../schemas/task.schema.json) 保留旧 Probe 的 `completed/total/unit=blocks`。新 kind 为 `runtime.install/import/health/repair/uninstall/export/register` 和 `network.probe`；新增可选 `stage/bytes/totalBytes/speedBytesPerSecond/etaSeconds`，未知值为 null/省略。下载百分比只能依据已知 `totalBytes`；不能从兼容字段 total、当前接收字节或阶段编号伪造百分比。阶段/当前归档切换可重新计数。状态变更仍通过事件和快照对账，任务 error 保留 `code/message` 并可含 `detail/retryable/diagnostics`。

| kind | 实际成功 result 形状 |
| --- | --- |
| `probe.sha256` | `{sha256}` |
| `runtime.install/import` | `{runtimeIds}`；已提交对象的 ID，取消时已完成项可保留并记录实际结果 |
| `runtime.register/health` | `{runtimeId,health}` |
| `runtime.repair` | `{runtimeId,previousRuntimeId,previousRetained:true}` |
| `runtime.uninstall` | `{runtimeId,removed:true}` |
| `runtime.export` | `{manifestId,relativePath,bytes,sha256,redistributionAllowed}` |
| `network.probe` | `NetworkProbeReport` |

Task.result 的 JSON 对象是按 kind 解释的已提交结果，不是任意 RPC。正常构建允许生产 Runtime/network 任务的失败/取消/中断重试；Probe 重试继续保持双开发门控。新增事件为 `runtime.updated/runtime.removed/runtime.bindings.updated/network.settings.updated`，沿用原 seq、事务与权限过滤。

重试按**当前请求主体与实际操作**重新授权，并在延后执行前复核；重试 registration 或 system/custom health 仍要求 authenticated IPC local。HTTP admin 不能通过重试由 local 创建的旧任务执行外部文件，返回 403 `LOCAL_AUTHORIZATION_REQUIRED`。managed health 仍可由 HTTP admin 发起。请求 `confirmed:true`、已存 taskId 或幂等记录都不授予 local 权限。

## Phase 03 实例、进程与文件

以下路径相对 `/api/v1`。**所有**新操作仅允许经过当前用户鉴权的 native IPC，OpenAPI 标记 `x-tsukimi-transport: native-ipc` 与 `x-tsukimi-roles: [local]`。HTTP admin 返回 403 `LOCAL_AUTHORIZATION_REQUIRED`，viewer 返回 403 `FORBIDDEN`；HTTP 会话、回环地址、`confirmed:true`、幂等键或 taskId 均不能获得 local 身份。新操作不使用 Web CSRF，但仍使用本地鉴权与 `Idempotency-Key`。`instance.*` 任务及结果/错误在非 local 任务列表和快照中隐藏；直接任务读取/取消/重试也重新检查 local。持久事件只承载最小状态/session/digest，不通过事件投影配置、日志正文或完整实例任务结果。

| Method / path | SDK 方法 | 状态码与说明 |
| --- | --- | --- |
| POST `/instances/inspect` | `inspectInstance(body,key)` | 202；`InspectInstanceInput`，只读检查，`name` 可省略或 null；不登记、不修改 |
| POST `/instances/import` | `importInstance(body,key)` | 202；`ImportInstanceInput` 必须给 `name`；canonical 身份登记，不重置 Git、不装依赖/Bridge |
| POST `/instances/plan` | `planInstance(body,key)` | 202；固定 `trss/miao`、显式 Git/Node/pnpm runtime、空目标与空间预检；task result 含真实 `planId/expiresAt/review` 或 blocker |
| POST `/instances/install` | `installInstance({planId,confirmed:true},key)` | 202；固定 checkout 及经同一计划确认的冻结依赖、Miao SQLite 补件、Bridge；`complete:false`，不覆盖已有目录或启动框架。 |
| POST `/instances/{id}/start` | `startInstance(id,{confirmed:true},key)` | 202；实际 owned start task；活跃/backoff/stopping 阻止重复启动 |
| POST `/instances/{id}/stop` | `stopInstance(id,{confirmed:true},key)` | 202；停止意图优先，先托管 bot 后私有数据库，不停止共享/外部 DB |
| POST `/instances/{id}/restart` | `restartInstance(id,{confirmed:true},key)` | 202；generation 校验的 owned stop/start，不从退出码单独推断框架重启 |
| POST `/instances/{id}/forget` | `forgetInstance(id,{confirmed:true},key)` | 202；仅移除非活跃登记与显式绑定，项目/数据库/备份不删除 |
| GET/PUT `/instances/{id}/configuration` | `instanceConfiguration(id)`、`updateInstanceConfiguration(id,body,key)` | 返回/保存 `InstanceConfiguration`；PUT 为 `{configuration,confirmed:true}`，用 revision CAS；活跃时拒绝 |
| GET `/instances/{id}/process` | `instanceProcess(id)` | `InstanceProcess`；PID+creationToken，仅当前 session 可接受终端操作 |
| GET `/instances/{id}/metrics` | `instanceMetrics(id)` | `InstanceMetrics`；真实 timestamped RSS/累积 CPU/进程身份；无 active session 返回 409 `SESSION_NOT_ACTIVE` |
| GET `/instances/{id}/logs?after=&limit=` | `instanceLogs(id,{after?,limit?})` | `InstanceLogPage`；limit 1–64，merged PTY text、log seq、retention gap，非 durable event cursor |
| POST `/instances/{id}/terminal/input` | `sendTerminalInput(id,body,key)` | `{sessionId,input:≤4096 UTF-8 bytes,confirmed:true}`；返回 `TerminalInputReceipt`，仅当前 owned PTY，不自动重试/回放输入 |
| POST `/instances/{id}/terminal/resize` | `resizeTerminal(id,body,key)` | `{sessionId,columns:20–500,rows:5–200,confirmed:true}`；返回 `{sessionId}` |
| POST `/instances/{id}/files/list` | `listInstanceFiles(id,body,key)` | `{path,confirmed:true}`，`.` 可列根，最多 128 项；隐藏/数据/配置/依赖项排除 |
| POST `/instances/{id}/files/read` | `readInstanceFile(id,body,key)` | `{path,confirmed:true}`；UTF-8 至多 8192 字节，返回内容与真实 `sha256` |
| POST `/instances/{id}/files/write` | `writeInstanceFile(id,body,key)` | `{path,confirmed:true,content,expectedSha256}`；仅已有安全文本文件，UTF-8 至多 8192 字节；返回 `{sha256}` |

`InspectInstanceInput` 为 `{projectPath,gitRuntimeId,confirmed:true,name?}`；`ImportInstanceInput` 同名但 `name` 必填。路径必须是目标主机原生绝对路径，服务同时执行 canonical/大小写/链接/重解析点检查；Schema 的路径匹配不能替代文件系统授权。

经 Phase 03 检查/新建的实例 `projectPath` 在非 local 的旧 `Instance` DTO 中投影为空字符串，其他字段保持原闭合契约；不能用列表读取绕过项目路径权限。

`InstancePlanInput` 为 `{name,framework:"trss"|"miao",projectPath,gitRuntimeId,nodeRuntimeId,pnpmRuntimeId,bridgeRequested,prepareDependencies?,prepareNativeAddons?,installBridge?,confirmed:true}`。只接受已登记且健康的 managed Git/Node/pnpm；省略准备选项保持仅检出。冻结准备仅限 Windows x64 本机 IPC 与 Node 24.14.1/pnpm 10.32.1，显示锁摘要和步骤，固定 npm 源并禁止生命周期脚本。不允许任意远程命令、自报下载摘要或脚本字段。

`prepareNativeAddons:true` 要求 Miao 且启用冻结依赖，确认固定 SQLite 归档后在 `result.nativeAddon` 返回补件和实际查询所得版本。`installBridge:true` 要求 `bridgeRequested:true`、冻结依赖及本机 listener；`result.bridgeConfiguration` 仅返回持久配置，不表示已连接。`bridgeRequested:true` 单独不授权安装，也可保留默认状态后显式使用 `configureInstanceBridge`。事件游标、任务状态机和 Bridge wire 未变。参见 [ADR 0013](decisions/0013-phase10-miao-sqlite.md) 和 [ADR 0014](decisions/0014-phase10-install-bridge.md)。

`InstanceConfiguration` 保持与 `crates/core/src/instance_types.rs` 同形：`revision/notes/icon/inheritEnvironment/environment/entrypoint/arguments/cwd/database/restart/logs/terminal/bridgeRequested`。自定义 `entrypoint` 必须是项目内 `.js/.mjs/.cjs`，没有 entrypoint 时 `arguments` 必须为空且 `cwd="."`。环境只作用于子进程，不接受 PATH/Node/Git/PM2 等搜索路径或凭证类键；托管运行时不是安全沙箱。数据库为 disabled/managed/external，host 仅 `127.0.0.1`；external 必须显式端口且不归 Tsukimi 停止。`bridgeRequested:true` 当前返回 422 `BRIDGE_NOT_AVAILABLE`。

`InstanceProcess` 保留旧 `observedState`/`desiredState` 词表，并扩展 `sessionId/generation/process/databaseProcess/databasePort/runtimeIds/startedAt/endedAt/exitCode/reason/restartAt`。`ProcessIdentity` 只暴露 `{pid,creationToken}`，没有按 PID 控制进程的 API；未知外部进程仅可识别/展示，不能凭 PID 重取 stdin/stdout 或误杀。`InstanceMetrics` 的 `complete=false`/`limitations` 表示平台观测不完整；CPU 占用率需由调用方按两个 sample 计算，不能把累积 `cpuTimeMs` 当百分比。

日志是合并 PTY 流，`seq` 单调但不保证连续。`limit` 最大 64，`gap=true` 表示 retention 已经移除了请求游标后的记录；应展示缺口并从返回 `cursor` 继续。`earliestSeq:null` 表示无保留记录。日志文本是第三方不可信输入，长度最多 2048 UTF-8 字节，可能带 ANSI；不是可回放的持久事件游标。SDK 不自动重连、不自动补日志，也不把尚未确认的输入重发。

文件操作只允许 relative 正斜杠路径，最多 64 个组件/2048 UTF-8 字节，拒绝 `.`/`..`、反斜杠、盘符、控制字符、保留设备名、链接/重解析点与敏感/依赖/数据目录。文件内容最多 8192 UTF-8 字节；写操作只允许已存在文件并比较 `expectedSha256`，不再对已有修改做 `git reset --hard` 或 `git clean`。任务和审计只记录 digest/session，不保存文件正文或终端输入。

终端输入返回独立 `TerminalInputReceipt {sessionId,deliveryState:"unknown"|"queued"|"not_sent",errorCode:string|null}`。先提交 unknown 回执和不含输入正文的审计，之后只尝试一次有界队列投递，再由第二事务记录 queued/not_sent；第二次持久化失败仍返回 unknown。同一幂等键只重放持久回执，不重新投递。queued 只说明队列接受，不表示 PTY 已写入或框架已执行；unknown 不应触发自动重发。resize 仍返回 `TerminalSession {sessionId}`。

任务 kind 包括 `instance.inspect/import/plan/install/start/stop/restart/forget/autoStart`；`autoStart` 由 daemon 恢复意图创建，手动 retry 被拒绝。对应结果保持 JSON object 的操作特定形状，不能用 `202` 或已落盘源码表示依赖/启动成功。`instance.install` 真实结果含 `complete:false,startStatus:"requires_review"`；`dependenciesStatus` 仅可报告实际完成的 `not_installed` 或 `installed_scripts_disabled`。完整 `instance.install` 和 `instance.frameworkStart` 保持 unsupported。系统自启服务、外部 stdio 接管和资源限制也由 capability 明确降级。私有数据库环境仅传入已明确审阅的自定义 entrypoint，尚未验证的固定框架启动不能绕过 blocked profile。

已开放的 capability ID 为 `instance.inspect/import/plan/checkout/configuration/lifecycle/logs/metrics/files`、`terminal.input/resize` 和 `owner.shutdown`；仅 local 返回 available，其他主体返回 unsupported 原因 `requires_authenticated_current_user_ipc`。`instance.checkout` 与完整 `instance.install=unsupported` 分别展示；Windows local 另有 `instance.managedDatabase=available`。`bridge.session` 依赖本地监听器；`accounts.login` 仍 unsupported。具体适配器和观察状态见 [Phase 04 验收](acceptance/phase-04.md)。

## 阶段 05：项目变更与配置

`GET /plugins/catalog` (`pluginCatalog()`) 提供已鉴权的内置审核目录。可按 `name`、`category` 和 `frameworks` 在客户端筛选。`checkoutAvailable` 表示可以审阅固定源码，不代表已安装、运行、可再发行或无风险。所有下列实例操作仅 `local`；所有 POST/PUT 需要 `Idempotency-Key`。下表路径相对 `/api/v1/instances/{id}`。

| 路径 | SDK | 行为 |
| --- | --- | --- |
| POST `/plugins/scan` | `scanPlugins(id,{confirmed:true},key)` | 202；用 `PluginInventory` 分开显示磁盘状态、候选、可空 Git 信息及真实 fresh 运行观察。Guoba SHA 不带正文 |
| POST `/plugins/plan`, `/plugins/apply` | `planPluginChange`, `applyPluginChange` | 202；计划带固定 commit 或快照，返回 `PluginChangePlan`。用户审阅 `review` 后 `{planId,confirmed:true}`，完成返回 `PluginChangeReceipt`；不可将磁盘成功显示为加载成功 |
| POST `/dependencies/plan`, `/dependencies/apply` | `planDependencies`, `applyDependencies` | 202；`mode:"offline"|"officialRegistry"`，只有独立插件传 `packagePath`。显示实际 scope、绑定、锁摘要、清单与脚本风险；审阅后提交 `planId`。完成返回 `DependencyInstallReceipt` |
| GET `/config/profile` | `frameworkConfigProfile(id)` | 固定框架字段、实际默认值与覆盖来源，敏感值不返回，不改默认文件。未审模块/字段的作用方式不猜测 |
| POST `/config/files/read`, `/preview`, `/history`（同前缀） | `readConfigDocument`, `previewConfigDocument`, `configDocumentHistory` | 各需 `confirmedSensitive:true`；读取精确文本与 SHA，预览语法/格式和 revision 不写入，历史不附备份正文 |
| POST `/config/files/write`, `/restore`（同前缀） | `writeConfigDocument`, `restoreConfigDocument` | 202；停止后，按原始摘要保存/恢复同一路径，先归档、后替换。请求内容不入持久任务正文；失联后读回确认，不能 task retry |
| GET/PUT `/config/guoba/grants`；POST `/config/guoba/{schema,read,validate,resolve,save}` | 见 [Guoba 表单、兼容矩阵和 SDK 示例](GUOBA_SCHEMA.md) | Grants 需停机，动态控制需正在运行的 fresh Bridge，save 返回 202，其它操作 200；不提供任意 RPC |

计划只属于该实例和资源，30 分钟到期；客户端应重新读取绑定及磁盘，如果已有变更须重新计划。`202` 不代表写入生效；查看 `task` 的终态、结果或错误，并按 `instance.pluginChanged`、`instance.dependenciesChanged`、`instance.configEdited`、`instance.guobaSaved` 刷新。本地任务和以上状态事件不向 Web 投影。已提交项目目录可能在任务中途取消或 owner 中断时仍存在，查看实际磁盘/收据；不得把取消等同于回滚。

离线 YAML/JSON/TOML 使用**文本 diff**，不将解析值再序列化。对确切已有路径授权读取；用户确认差异前，保留 BOM、CRLF、注释和未知字段。`allowFormatChange:true` 只允许用户显式改 BOM/换行，不跳过安全解析。下面的 `candidateText` 来自用户审核过的文本编辑器：

```ts
const target = { path: "config/config/bot.yaml", confirmedSensitive: true } as const;
const current = await client.readConfigDocument(instanceId, target, crypto.randomUUID());
const edit = { ...target, expectedSha256: current.sha256, content: candidateText, allowFormatChange: false };
const preview = await client.previewConfigDocument(instanceId, edit, crypto.randomUUID());
if (preview.changed && userConfirmed) {
  const { taskId } = await client.writeConfigDocument(instanceId, { confirmed: true, edit }, crypto.randomUUID());
  await followTask(taskId);
}
```

冲突时重新读取差异，不改用最后写入者获胜。文档正文可能包含敏感值；不写日志、不走 URL、仅内存持有。恢复需要用户确认同路径、当前摘要和实际历史 ID。`applied:false` 的归档只能说明未持久化变更收据，不证明当时没有发生文件替换。

## Phase 06 数据库监控备份与诊断

以下路径相对 `/api/v1/instances/{id}`，全部为当前用户 `local` IPC；Web admin 不可访问，同一 SDK 无传输降级。所有 POST/PUT 需 `Idempotency-Key`；读取及预览不会把数据库行、键值或预览令牌写入幂等表。先读取 `capabilities`，再根据实例归属和响应状态决定是否显示动作；`available` 不表示指定实例在线或通过平台兼容验证。

| 路径与方法 | SDK 方法 | 成功响应 / 限制 |
| --- | --- | --- |
| GET `/database/redis/status` | `instanceRedisStatus` | 200 脱敏 INFO；外部、停止或未知时按状态返回 `info:null` |
| POST `/database/redis/{scan,read}` | `scanInstanceRedis`、`readInstanceRedisKey` | 200；逻辑 DB 0–15，单页至多 16 项；字节用小写十六进制 |
| POST `/database/redis/{write-preview,write}` | `previewInstanceRedisWrite`、`applyInstanceRedisWrite` | 200；仅既有 ≤ 4096 字节的 String、预览并确认、返回收据 |
| POST `/database/sqlite/{scan,schema,query,export}` | `scanInstanceSqlite`、`instanceSqliteSchema`、`queryInstanceSqlite`、`exportInstanceSqlite` | 200；`confirmedSensitive:true`，受限普通表/索引及有界 CSV/JSON 页 |
| POST `/backups/sqlite/{list,create,preview,restore}` | `listInstanceSqliteBackups`、`createInstanceSqliteBackup`、`previewInstanceSqliteRestore`、`restoreInstanceSqliteBackup` | list/preview 200，create/restore 202；同实例 WAL 快照或停机空路径恢复 |
| POST `/database/leveldb/inspect` | `inspectLevelDb` | 200；仅检测 `data/` 内 `-leveldb` 目录的 `CURRENT` 和锁；未观察到锁不代表可读 |
| GET `/{resource-history,run-history}` | `instanceResourceHistory`、`instanceRunHistory` | 200；`after`/`limit`；资源可选 `resolution=raw\|hourly` |
| GET/POST `/schedules`、PUT `/schedules/{scheduleId}`、GET `/schedules/{scheduleId}/runs` | `instanceSchedules`、`createInstanceSchedule`、`updateInstanceSchedule`、`instanceScheduleRuns` | 创建 201，其他 200；修改须匹配 revision，列表按 `after`/`limit` |
| GET `/diagnostics`、GET `/diagnostics/export`、POST `/diagnostics/repair` | `instanceDiagnostics`、`exportInstanceDiagnostics`、`applyDiagnosticRepair` | 200；诊断检查、纯元数据报告、Windows 停机托管 Redis 端口修复 |

- **Redis。** 只连经 TCP owner 和创建身份复验的自有 Windows Redis。浏览键返回类型和十进制 `ttlMilliseconds`（`-1` 持久、`-2` 不存在）、`omittedEntries` 与 `nextCursor`。空页可能仍有游标；SCAN 不承诺并发写入时有一致顺序或无重复。String/Hash/List/Set/ZSet 支持受限读取；其他类型不提供通用命令。`RedisWriteChange` 为 `replaceString`（需 `valueHex`）或 `deleteString`（无替换值），不建新键。预览绑定实例会话、原值和绝对过期时间，有效 60 秒。提交传 `{change,token,expiresAt,confirmed:true}`；替换保留 TTL。`applied` 为已观察执行，`conflict` 表示未应用，`unknown` 需实际读回确认，不能自动重试。相同幂等键重取收据不重放；审计事件 `instance.redisWriteReserved` 的 `unknown` 表示领取时尚无结果。
- **SQLite。** 路径为相对项目根的 `data/db/…`，仅识别格式正确且在大小限制内的项目库；不混入管理器 SQLite。只读选择普通表，不提供任意 SQL、附加库、扩展或写入；超限可能截断/拒绝，CSV 对可能的公式前缀降权。快照在私有目录保存、具有清单和 SHA-256；行内仍可能包含凭证，不是脱敏或加密副本。`SqliteRestorePreview.revision` 绑定归档、目录身份、目标冲突状态和 owner 代次。目标或 sidecar 存在即拒绝写入。恢复失败须读回任务和目标、重新预览；`instance.sqliteRestore` 不允许通用 retry。
- **历史与调度。** 原始观测采用 30 秒窗口、保留 24 小时，UTC 小时聚合保留 30 天。聚合有有效样本计数，空值/过期不补零；RSS 加总可能重复计入共享页，账号持续观测不是进程 uptime。`restart`/`sqlite_backup` 复用同一实例任务锁，仅当原运行会话仍归属时定时重启；备份路径须敏感确认。间隔为 300–604800 秒，每日使用固定偏移（±840 分钟），无自动 DST/IANA。错过策略为 `skip` 或 `run_once`，忙时跳过，窗口不重复派发。更新/禁用不会撤回已派发操作，历史 30 天；未开放计划检查更新。
- **诊断。** `GET /diagnostics` 可返回 5 分钟内的修复预览；`/export` 不带计划、路径、PID、端口、账号、凭证或日志正文，请先检查再分享。唯一动作 `useAutomaticManagedDatabasePort` 复查配置 revision、项目身份和固定端口冲突，确认后将端口改为 `0`，不停止冲突进程、不改库或项目。网络未探测、无观测或证据不足时保留未知。

独立 [事件](../schemas/event.schema.json)、[资源历史](../schemas/resource-history.schema.json)、[调度回执](../schemas/schedule-runs.schema.json)、[诊断报告](../schemas/diagnostic-report.schema.json)、[SQLite 快照](../schemas/sqlite-backup-manifest.schema.json)及 [Redis 写入收据](../schemas/redis-write-receipt.schema.json) 均生成自 v1。真实 IPC 响应的严格 Schema 检验与开发 Mock 的声明测试分别计数；运行命令详见[阶段 06 验收](acceptance/phase-06.md)。

## Owner 正常退出

`GET /owner/state`（SDK `ownerState()`）返回 `{stopping:boolean}`；`POST /owner/shutdown`（SDK `shutdownOwner({confirmed:true},key)`）返回 **200 `{stopping:true}`**，不是 task。两者只接受当前用户 local IPC。HTTP admin 两者均返回 `LOCAL_AUTHORIZATION_REQUIRED`，viewer 的写操作遵循现有服务层 `forbidden`，viewer 的 state 读取返回 `LOCAL_AUTHORIZATION_REQUIRED`。

shutdown 只针对当前 owner，会正常停止托管实例和私有数据库、关闭存储并移除发现记录；共享/外部服务不因此归其控制。幂等状态只保留在该 owner 的内存，不得跨 daemon generation 自动重放。返回确认之前服务会保留连接完成发送；确认只表示开始停止。桌面先由受限 SecureRoot 读取 `serverPid/ownerGeneration`，通过 `request_for_owner` 将请求和轮询绑定该身份，等待 discovery 消失后，再使用 SecureRoot 读取同 generation 的 `owner.shutdown.result.json`。该私有收据为 `{serverPid,ownerGeneration,status:"succeeded"|"failed",errorCode:string|null}`，不含凭证；成功才退出，失败、缺失、格式错误或旧 generation 均保留 GUI 并报告未确认。一次断线或 discovery 删除不能证明停止成功。旧 discovery 缺 generation 仍兼容普通请求，但不能确认本次安全停止。

桌面右上角关闭默认隐藏到托盘；原生菜单明确区分“退出界面，保持后台”和“停止实例与后台并退出”。后一动作使用上述 API，收到确认后才等待 owner 退出；错误/超时保持 GUI 并报告停止未确认，不按 PID 或进程名强杀。托盘和窗口菜单共享同一 Rust handler；renderer 没有获得新的任意 shell、进程或凭证命令。

## 事件、分页与重连

[event.schema.json](../schemas/event.schema.json)、[stream.schema.json](../schemas/stream.schema.json)、[config.schema.json](../schemas/config.schema.json)、[runtime.schema.json](../schemas/runtime.schema.json)、[runtime-plan.schema.json](../schemas/runtime-plan.schema.json)、[platform.schema.json](../schemas/platform.schema.json)、[runtime-bindings.schema.json](../schemas/runtime-bindings.schema.json)、[network.schema.json](../schemas/network.schema.json)、[instance-configuration.schema.json](../schemas/instance-configuration.schema.json)、[instance-process.schema.json](../schemas/instance-process.schema.json)、[instance-metrics.schema.json](../schemas/instance-metrics.schema.json)、[instance-logs.schema.json](../schemas/instance-logs.schema.json) 可独立离线校验。内部 [Bridge Schema](../schemas/bridge.schema.json) 与 [Wire 契约](../crates/core/BRIDGE-WIRE.md) 描述实际认证、快照和有界回调；面向客户端的 [Guoba 表单](../schemas/guoba-form.schema.json) 不携带 Wire 凭证或任意指令。

列表使用 `after` 整数（缺省 0）及 `limit` 1–100（缺省 50）；返回 `{items,cursor,hasMore}`。Phase 01 的游标为 SQLite 整数高水位，客户端须将其视为 opaque 值使用；后续可升级为不透明 token。TS 接受的整数安全范围不超过 `Number.MAX_SAFE_INTEGER`。除上述登录时间为 Unix 秒外，DTO 的 `createdAt/updatedAt/timestamp` 均为 Unix 毫秒。运行时间 `uptimeMs` 为持续毫秒数而非时间戳。

持久事件具有 `seq,timestamp,type,hostId,instanceId,taskId,data`，seq 单调但不保证连续。所有非 local 主体均过滤 `instance.*` task 事件和已纳入 `instance_details` 的实例关联事件，WS replay 与持续读取也使用相同 core 过滤。分页 **始终** 使用响应的原始扫描 `cursor`，即使授权过滤导致本页 items 为空也要推进，`hasMore` 表示还有未扫描行。不能用最后可见事件的序号替换分页游标。超过当前高水位的游标返回 409 `RESYNC_REQUIRED`；01 暂无事件清理。快照最多 1000 个实例及 1000 个任务，超界失败而不是无声截断。

先 GET snapshot，再使用其 cursor 订阅；断线后从最后确认已应用的事件序号恢复，必要时通过 REST events 的扫描游标推进（隐藏事件不会推进浏览器看到的 seq）。WS `event` 帧是持久事件，`telemetry`/`log` 是有界即时数据，不能用于 durable cursor。收到 `resync`、Invalid v1 frame 关闭、游标不再匹配或重新认证时，应完整重新 GET snapshot。服务端可在 replay 超出有限窗口时结束旧连接，不将丢失数据伪造成连续事件。桌面 01 使用 REST 同一 DTO 的 IPC 请求轮询 events/snapshot；不声明已经提供 IPC push 订阅。

`instance.logTailLost` 是持久事件，`data` 仅含 `{sessionId}`；它表示停止流程未能确认最终日志尾部已完整持久化，客户端不得把现有日志当完整历史。unknown owner 保留租约时，配置和文件写入可返回 `OWNER_RECONCILIATION_REQUIRED`，需要先恢复所有权核查，不通过编辑配置绕过保护。

## 调用示例

正式 UI 由后续前端阶段使用这些接口。Web 同源登录后的最小调用（`password` 来自本次用户输入，不能硬编码或写日志；错误/连接中断应由 UI 实际处理）：

```ts
import { HttpTransport, TsukimiClient, openEventStream } from "@tsukimi/sdk";

const client = new TsukimiClient(new HttpTransport({ baseUrl: location.origin }));
await client.login({ password });
const health = await client.health();
const available = await client.capabilities();
const settings = await client.settings();
await client.updateSettings({ revision: settings.revision, onboardingComplete: true }, crypto.randomUUID());
const snapshot = await client.snapshot();
const socket = openEventStream(snapshot.cursor, receiveStreamFrame);
```

`receiveStreamFrame` 为消费方处理函数，应按上节维护并更新本地快照；`openEventStream` 负责构造只携带游标的同源连接、解析文本帧、在 resync/坏帧时关闭，**不自动接收之后的 snapshot 或重连**。在 Node 验收进程里 `HttpTransport` 允许显式传入准确 Origin/cookie/CSRF（只从 E2E 建立的临时会话传递），浏览器不会读取 HttpOnly cookie。

Phase 08 新增高层 `watchEvents(transport, target, options)`，使用真实快照/分页和有界轮询恢复，不自动切换 WSS；见 [事件接线](EVENTS.md)。`withRequestOptions(transport,{signal})` 可给生成客户端绑定 `AbortSignal`；`RequestAbortedError.dispatched` 不确定服务结果，不替代显式 `cancelTask`。详见 [错误](ERROR_CODES.md) 和 [前端交接](FRONTEND_HANDOFF.md)。

桌面共享 SDK，传入 Tauri 的 `invoke` 适配函数，先调用健康及 capability，例如 `new TsukimiClient(new DesktopTransport(invoke))`。UI 不知道 IPC 发现文件和秘密，壳层不将它们返回给 JavaScript。

## 生成、开发 Mock 和独立实测

使用实际验证的 Node `24.6.0`、pnpm `11.25.0` 和锁文件；从仓库根执行：

```text
pnpm install --frozen-lockfile --ignore-scripts
pnpm generate
pnpm contracts:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build
```

OpenAPI 结构由固定 `@seriousme/openapi-schema-validator@2.12.0` 的 OpenAPI 3.1 schema（官方规范快照，npm 包 MIT）离线校验；Ajv 2020 另编译全部 DTO 和 Bridge Schema，生成检查比较规范化换行后的源码摘要及完整输出。依赖版本和 npm 完整性摘要以 [pnpm-lock.yaml](../pnpm-lock.yaml) 为准。变更契约时不得只手改 SDK。

`contracts:check` 同时核对 37 份冻结文件，普通 `generate` 不更改冻结。仅后端负责人经兼容评审和真实复验后显式执行 `pnpm contracts:freeze`。`pnpm dev:mock <scenario>` 是明确开发入口，说明见 [交接](FRONTEND_HANDOFF.md#五分钟启动)。

`@tsukimi/mock` 仅接受显式开发/test mode、调用方提供的场景，校验已声明的路由、OpenAPI path parameter、分页、请求/响应 Schema 与幂等键。每个场景必须明确提供 reply 或 `{error:{status,body}}`，二者不可同时出现。Runtime/network/实例 IO 契约测试采用显式 `TASK_EXECUTOR_UNAVAILABLE` 错误，不生成安装成功、运行进程或下载进度。它不包含默认随机的登录/实例状态。生产 SDK、types、应用不得依赖或回退到 mock。测试中的 HTTP fixture 与实际 Rust 服务的测试是分别统计的。

Mock 的第三参数可显式选择 `{hostPlatform:"windows"}` 或 `{hostPlatform:"unix"}`，包括返回值在内的所有 `RootPreference` 会按该目标平台校验。省略时只允许相对路径和 `null`，不会根据运行测试的机器推测远端支持。示例：`createDevelopmentMock("test", scenarios, {hostPlatform:"windows"})`。这些是确定的契约场景；平台原生运行支持仍以真实 runner 证据为准。

实例登记请求也必须声明 Mock 的 `hostPlatform`，因为 `projectPath` 必须是目标主机的绝对路径；省略时拒绝登记请求。Mock 另校验密码及实例输入的 UTF-8 字节上限，避免多字节输入仅通过 JSON Schema 的 `maxLength`。首次设置至少 12 个 Unicode 码点；登录不增加最小长度限制，真实登录是否成功始终由服务器密码验证决定，显式 Mock 场景不执行认证。

`node tests/phase01/sdk-live.mjs` 必须由真实服务验证 harness 提供 `TSUKIMI_TEST_ORIGIN`、`TSUKIMI_TEST_COOKIE`、`TSUKIMI_TEST_CSRF` 三个环境变量；脚本只允许准确的本地 IPv4 回环 Origin、不输出凭证。它通过生成 SDK 实际访问健康、capabilities、设置、列表、实例/任务（有记录时）、事件与快照，使用 JSON Schema 校验响应并独立验证无会话被拒。完整进程测试入口：

```text
python -B tests/phase01/e2e.py --bin-dir target/debug --sdk-script tests/phase01/sdk-live.mjs
```

需事先构建带开发测试任务的 server、daemon、CLI 和 SDK。Windows x64 实际通过见本阶段验收；Linux、macOS、WebView 原生结果不由本测试推断。

Phase 02 可将同一 harness 的 `--sdk-script` 替换为 `tests/phase02/sdk-live.mjs`。它使用生成 SDK 校验真实 catalog、capabilities、platform、runtime 列表/详情、绑定、network 配置、计划、共享 Task，以及匿名/未确认/穿越/未发布来源拒绝；probeNetwork 只传 `{source}`，不安装软件、不执行已发布目标 probe，也不模拟结果。任意目标字段拒绝由契约测试和核心进程测试另外覆盖。实际安装与故障恢复由独立 runtime/network 和核心进程测试验收，不能用该脚本的只读响应代替。

开发 Mock 的 capability 仅来自显式 local/admin/viewer 场景，体现 register 的身份差异和上述 unsupported 原因；不会据此模拟注册、健康或重试成功。外部运行时权限拒绝使用明确的 403 错误场景；真实 IPC/HTTP 权限与任务重试隔离仍以核心进程测试为证据。

Phase 03 的 `tests/phase03/sdk-live.mjs <absolute-capture.json>` 由原生 `tests/phase03/e2e.py --sdk-script` 传入真实 configuration/process/logs 响应，执行独立 Schema、UTF-8 和游标核查；可扩展校验实际 metrics/file/terminal/task/capabilities 捕获，input 必须为 `TerminalInputReceipt`。**捕获验证不是 SDK 实时控制、GUI 关闭重开或正式框架运行证明。** `tests/phase03/sdk-http-live.mjs` 则使用真实 authenticated session 调用生成 SDK，检查 20 条新操作都对 HTTP admin 返回 `LOCAL_AUTHORIZATION_REQUIRED`。它读取最多前 80 个原始事件序号，使用实际 HTTP Upgrade 与 SDK stream decoder 验证 WS 过滤，并等待通过 SDK 发出的同值 locale 设置 marker，避免把无消息误判为过滤成功。可选真实 viewer 会话、私有 task/instance ID 继续核对直接拒绝与投影。两者命令和实际执行状态见 [Phase 03 SDK 证据](evidence/phase-03/sdk.md)；不把未运行脚本列作通过。

## Phase 07 远程 HTTPS 桌面与发行

可选 HTTPS 入口只提供以下路由、Web 认证及正式内嵌前端，不映射普通管理路由。`POST /auth/login` 可以指定 `username`；省略或传 `admin` 仍为原始管理员。命名账号只在 HTTPS 校验，`readOnly:true` 仅降权。命名账号的 `admin` 可读本机投影及列目录，授予空 `grants`；`operator`、`viewer` 必须逐实例授权，viewer 不得拥有 `files.list`。三种角色均无远程控制、写文件、写数据库、任务、插件、PTY 或 owner 权限。

| Method / path | SDK | 前置授权及语义 |
| --- | --- | --- |
| GET `/remote/host` | `remoteHost()` | HTTPS 会话；协商 `hostId`、协议、版本、角色、能力。该路由不要求请求 host ID |
| GET `/remote/snapshot`、`/remote/instances` | `remoteSnapshot()`、`remoteInstances()` | `instances.read`；同一事务取高水位及最多 256 个实例的允许字段，不返回本机路径、配置或任务 |
| GET `/remote/events` | `remoteEvents({after,limit})` | `events.read`；通常 1–100 原始行/页，只输出授权实例及允许类型、`taskId:null`、`data:{}`。空页照样推进游标 |
| GET `/remote/events/ws?hostId=…&after=…` | `openRemoteEventStream(hostId,after,handler)` | `events.read`；精确 Origin 和 WSS，query 只包括主机和位置；`RemoteStreamMessage` 仅有脱敏 `event` 或 `resync`。不接受控制动作 |
| POST `/remote/instances/{id}/files/list` | `listRemoteProjectDirectory(id,{path},key)` | 只针对该实例的 `files.list`，JSON、Origin、CSRF 及有界操作键；`.` 为远端项目根，最多 128 个名称/类型，只读，不保留该读操作键 |
| GET `/remote/accounts`、`/remote/audit` | `remoteAccounts()`、`remoteAudit(query)` | HTTPS owner 的本地原生 IPC `local`；列表无 verifier。审计页只返回固定动作和必要标识 |
| POST/PUT `/remote/accounts/{username}` | `createRemoteAccount`、`updateRemoteAccount` | 仅 HTTPS owner 的原生 IPC `local`，`confirmed:true`。POST 201 建立命名账号，PUT 200 查验 `revision` 后变更授权、启用状态或密码。成功键仅用一次；409 时先读取账号，不重发旧键 |

远程 REST 除 `/remote/host` 外要求 `X-Tsukimi-Host-Id`；HTTPS 回包也包含该头。`HttpTransport` 同源 `login → remoteHost → remoteSnapshot → remoteEvents`，自动绑定协商得到的身份，拒绝结果头/体不一致。HTTPS cookie 为 `__Host-tsukimi_<hostId>`（`Secure; HttpOnly; SameSite=Strict; Path=/`），无 Domain；同域不同端口仍须核验各自主机。会话只在内存，TTL 为 1 小时、重启即失效。账号 revision 变更会撤销已有读取和 WSS；注销只撤销本会话。不提供可存盘的管理令牌。401 后认证并重新取快照；`REMOTE_HOST_MISMATCH` 不自动接受新身份；`RESYNC_REQUIRED` 或流 `resync` 后重新取快照。原始数字游标没有主机含义，必须与其 `hostId` 和授权上下文配对。

桌面可使用 `new TsukimiClient(new DesktopRemoteTransport(invoke, name))` 读取已登记主机；连接端点、CA、期望身份由当前用户启动参数审阅，不可由 WebView 任意填写。`login()`、`probe()`、`disconnect()` 是传输专用方法；桌面以受限 HTTPS 轮询恢复，`poll({host,hostId,position})` 不接受跨主机或过时位置。此 transport 不支持远端文件列表或 WSS；不能弹本机选择器替代。实际交付和禁用项见[前端交接](FRONTEND_PHASE07.md)。

独立 OpenAPI/DTO/SDK/开发 Mock 操作表已经同步；Mock 不执行 TLS、登录、RBAC、路径访问或原生操作。原生 `tests/phase07/remote_owner.py` 启动两个真正 HTTPS owner，使用独立测试 CA，实际 WSS 和 Node SDK；其脱敏回包用 `tests/phase06/operations-results.mjs` 单独验证。部署受信证书、代理限制与本机手动发行方案见 [ADR 0009](decisions/0009-remote-and-distribution.md)。

## Phase 10-R3 本机迁移与桌面协调

仅 Windows x64 当前用户 IPC：`migrationTarget()` 返回本机目标身份并准备私有 inbox；`exportInstanceMigration()` 返回任务，结束后以 `instanceMigrationTicket()` 取得敏感票据；`importInstanceMigration()` 用 `reviewOnly:true` 预检或 `false` 提交；`activateInstanceMigration()` 复核持有的目标并允许下一次手工启动。使用新幂等键明确重试未提交的失败，不通过通用任务重试。不缓存、不审计票据明文，不在 Web 提供这些动作。任务格式 `MigrationReceipt`、拒绝原因、离线操作、源/目标保护见 [R3 报告](internal/phase10-r3-migration-update.md)。

桌面配对更新通过受限 `desktop_request` 的 `updateStatus`/`updateCheck`/`updateApply`/`updateCancel`，不走 HTTP SDK。新增可选 `shutdownOwner({confirmed:true,onlyIfIdle:true},key)`；在 writer 下检查繁忙和清理状态，允许停止时先阻止新任务。返回 `OWNER_UPDATE_BUSY` 不停止 owner 或实例；响应成功仍须检查同代际停机收据。原 `{confirmed:true}` 的停机动作、快照和签名 Server 的接口不变。R3 冻结为 37 份文件、262 DTO、133 操作；见 [ADR 0021](decisions/0021-phase10-r3-migration-desktop-update.md)。
