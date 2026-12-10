# 08 · Bridge、机器人账号与适配器

**给项目所有者。** Bridge是加载到Yunzai的Node进程内的可选观察模块，不是机器人账号协议客户端，也不是第二个后台服务。它能取得框架ready、插件loader、Redis连接和Node内存等运行时数据；账号功能目前只做到有限**观察**，没有月见内的登录、二维码、验证码、下线或重连操作。基础进程管理不依赖Bridge。

## 源码、构建、安装方式

`packages/manager-bridge/src/{index,guoba}.ts` → TypeScript dist → `packages/manager-bridge/build.mjs` 将Guoba helper内联到 `artifact/index.js`，只保留Node内置模块依赖；`--check`逐字节核对artifact与当前TS构建。`core/bridge_manager.rs` 用 `include_bytes!`嵌入artifact和 `framework-pins.json`，部署版本为0.1.0，bundle摘要来自实际字节计算，不依赖远端更新地址。

**正式安装默认是preload，不复制一个插件目录。** `configure_bridge(action=install)` 将source/pins记SQLite `bridge_artifacts`，`runtime/bridge_artifact.rs::BridgeArtifact::prepare` 在 `<数据根>/bridge/artifacts/<sha256>.mjs` 保存并重新核对字节，保持文件/目录句柄。启动时 `core/bridge_manager.rs:87::prepare_bridge` 在Node参数最前面插 `--import <固定data-URL包装>`，由包装捕获可选import失败，避免Bridge故障自动阻止已经独立授权的基础启动。

另一种**测试过的上游loader方式**是在 `plugins/<工程前缀>manager-bridge/index.js`放artifact，由两实际loader加载默认class。该方式由 `core/tests/bridge_upstream.rs` 独立测试；不能把它当正式安装器当前的落盘目录。`inspect_project`另查历史路径 `plugins/<工程前缀>bridge/index.js`，其 `file_present_unverified`不能检测正式preload安装状态，也不证明已连接；正式状态应看 `GET /instances/<id>/bridge`。这是文件探测命名与部署路径不一致的限制。

安装/enable/rollback/monitoring必须停机、无未结runtime lease，匹配revision并确认；disable/revoke可及时禁用会话，uninstall仅清该实例关联和启用位，保留共享artifact和历史，不全局删其他实例的文件。当前只有一个内置版本，previousSha字段/rollback机制存在，不等于已有在线Bridge更新源。

### 参数、身份与初始化

`prepare_bridge` 只接受Node24.14.1，核对固定framework commit及app.js/bot.js/loader.js、Miao config实现的文件摘要（`verify_bridge_project`、`packages/manager-bridge/framework-pins.json`）。用户修改这些关键文件会降级，而不是忽略pin。给每次owner启动的实例session分配随机token、instanceId、sessionId和连接generation，环境只注入该进程：

| 参数 | 用途 |
| --- | --- |
| `TSUKIMI_BRIDGE_URL` | `ws://127.0.0.1:<随机端口>/bridge`，不是公网或Server的通用WS地址。 |
| `TSUKIMI_BRIDGE_TOKEN` | session随机共享秘密，32字节，以hex传入；报告不包含实际值。 |
| `TSUKIMI_BRIDGE_INSTANCE_ID / SESSION_ID` | 绑定管理实例与此次进程会话，不能靠PID猜身份。 |
| `TSUKIMI_BRIDGE_FRAMEWORK / FRAMEWORK_ROOT` | trss/miao与已核对绝对项目路径。 |
| `TSUKIMI_BRIDGE_ADVANCED_MONITORING` | 启用Node CPU/heap/event-loop采样；偏好改动按新启动生效。 |
| `TSUKIMI_BRIDGE_GUOBA_GRANTS` | 精确support文件摘要和敏感写授权，不是任意RPC配置。 |

Node `index.ts::options`读取token/grants后立即删除这两个环境键，token Buffer在stop时fill(0)。这只能减少传播，不是OS密钥库或恶意插件隔离；同进程代码仍属于同一信任域。`activate`等global Bot和plugin基类出现，再import真实loader及Miao config；默认class init可提前触发启动，没有要求用户手写Bridge YAML。

## Node与Rust通信契约

`core/bridge.rs:330::Bridge::start` 监听IPv4回环随机端口，只有 `/bridge`升级。`upgrade`要求精确单Host、无query、无Origin/Cookie/Authorization/Forwarded等浏览器或代理头，因此浏览器不是直接Bridge客户端。消息为严格serde JSON文本，最大64KiB，禁止binary/未知字段/未知方法；入站最多30帧/秒，写1秒限时；活动reservation最多24、保留128、内存notice每实例256条。

```mermaid
sequenceDiagram
  participant E as Rust owner / Bridge
  participant N as Node Bridge
  E->>E: reserve(instanceId,sessionId)，随机token和代际
  E->>N: 进程参数和私有环境
  N->>E: 回环WebSocket（无Origin）
  E->>N: challenge（每连接随机）
  N->>E: hello v1、runtimeId、caps、clientNonce、HMAC proof
  E->>E: 精确身份、代际、秘密、caps和单连接核验
  E->>N: welcome v1、capabilities、服务器HMAC proof
  N->>N: timingSafeEqual互认证；开始观察
  E->>N: snapshot.get(requestId)
  N->>E: response(seq,snapshot)
  loop 每2秒Node快照 / 每5秒RustPing
    N->>E: snapshot(seq递增)
    E->>N: WebSocket Ping
  end
  alt seq缺口 / snapshot过期
    E->>E: fresh=false，stale
    E->>N: 请求权威完整快照重新同步
  else 断线
    N->>E: 退避重连并重新握手；同runtimeId保序
  end
```

`authenticate`核验v1 HMAC-SHA256，其签名输入包含challenge、instance/session/runtime、排序caps和client nonce；server proof用独立域前缀，防旧welcome重放，Guoba协商强制nonce。内置Node始终发nonce。允许caps只有 `runtime.snapshot/accounts.observe/runtime.lifecycle/accounts.challenge/guoba.config`；这不是可调用任意Node函数的RPC系统。

Rust要求3秒鉴权、5秒snapshot响应，snapshot10秒变旧、15秒无消息断开；Node连接/握手5秒窗口，重连 `min(30秒,500ms×2^attempt)+0..249ms抖动`。Node每2秒发送snapshot，Rust每5秒Ping；Pong只证明transport活，不把旧snapshot变fresh。seq最多JS安全整数，回退拒绝；同runtime重連延续seq，新runtimeId清旧快照/观察时刻并记runtime_replaced。普通增量缺口请求完整snapshot，不能把漏掉的事件当未发生。

```mermaid
stateDiagram-v2
  [*] --> connecting: reserve
  connecting --> ready: v1双向认证及完整snapshot
  connecting --> incompatible: 已认证但协议版本不符
  ready --> stale: 断线 / 过期 / 序号缺口
  stale --> connecting: 退避重連与新挑战
  connecting --> ready: 权威snapshot
  ready --> revoked: stop / disable / owner关闭
  stale --> revoked: revoke
  revoked --> connecting: 新session独立reserve
```

注意 `BridgeState::Ready` 表示快照可用，snapshot.ready可仍为false或null；不能用transport ready推断机器人在线。

## 数据是如何观察出来的

| 数据 | Node真实观察点 | Rust / UI处理与限制 |
| --- | --- | --- |
| 框架ready | TRSS `Bot.stat.online===2`；Miao `skip_login`之外的isOnline，skip_login=true返回null。 | 无账号TRSS也可能ready，属于框架初始化，不是QQ在线证明。 |
| 插件加载 | loader.priority中的合法key、pluginCountMap；最多128条。 | priority观察为loaded；仅countMap出现为unknown。wire有failed枚举，但当前Node并不完整生成插件失败原因。 |
| Redis连接 | global redis.isReady / isOpen。 | Bridge连接观察不代替Rust受控Redis的认证PING/持久化或上游实际DB健康。 |
| Node内存/CPU | `process.memoryUsage()`、`process.cpuUsage()`、`process.uptime()`、`monitorEventLoopDelay`。 | advancedMonitoring关闭时metrics=null；heap不是OS RSS，event loop均值20ms分辨率采样，非完整profiler。 |
| 账号 | TRSS Bot.bots按受审adapter/client公开结构；Miao仅skip_login=false真实uin/isOnline。 | 最大64账号，合法ID/昵称/HTTPS头像过滤，不读凭据、不拼假QQ头像或在线时长。 |
| 正常重启/停机意图 | 仅TRSS协商runtime.lifecycle后订阅Bot的exit事件，将restart/exit映射固定event。 | `lifecycle.rs::finish_session`仅采纳同session/runtime、近期10秒内意图；不是无条件按exit0重启。新启动bootstrap的另一意图通道见 [05](05-Yunzai托管与生命周期.md)。 |

`bridge_manager.rs::poll_bridge`周期把notice及账号变化保存 `bridge_history`，每实例最多1000条，再更新对应最新process session的bridge_connectivity；同session不匹配不能污染新会话。完整Node快照主要在内存，资源采样另进 `resource_samples`；不会把所有高频帧无限写库。

## ICQQ、OneBot及其他适配器支持

`manifests/adapters/phase04.json` 是生产读取的受审清单（`read_bridge`），不是插件市场源。当前只有下表四条，来源及commit写在清单中；不包括未来所有QQ/微信/Telegram/Discord适配器。

| Adapter | 来源/安装类型 | 配置 | 账号发现与在线观察 | 登录/扫码/验证/下线/重连 |
| --- | --- | --- | --- | --- |
| TRSS `qq:onebot_v11` | 框架内 `plugins/adapter/OneBotv11.js` | external，真正OneBot端拥有登录配置 | websocket readyState=1且login_info.user_id与key匹配；否则connecting/unknown | 全部unsupported；不管理外部OneBot进程。 |
| TRSS `qq:icqq` | `https://github.com/TimeRainStarSky/Yunzai-ICQQ-Plugin`，`27e1e430beb8157b81db007347ed278e4d63e920`；可选上游插件 | unsupported，签名/凭据配置不暴露 | sdk.isOnline存在时观察；没有client bootstrap | 全部unsupported；无受许可的自动安装。 |
| TRSS `qq:qqbot` | `https://github.com/TimeRainStarSky/Yunzai-QQBot-Plugin`，`8aafca2d1db32d97271503b0c1d3265d99312f2e` | unsupported | 公开id/name与sdk.ws状态可观察；webhook健康不统一 | 全部unsupported；市场因许可门禁不可安装。 |
| Miao `qq:icqq` | 内置lib/bot.js，另依赖真实npm ICQQ | 只读skip_login Schema | skip_login=false才观察真实uin和isOnline；placeholder不是账号 | 全部unsupported；没有读写登录配置API。 |

`InstanceAccountsView.vue` 从 `instanceBridge`快照展示账号、来源/新鲜度、可切换ID掩码；`InstanceAdaptersView.vue`显示adapter清单与unsupported原因，没有假登录/扫码按钮。核心虽有 `grant_login_challenge/ChallengeRecipient` 与QR/slider/device的封闭metadata类型，内置Node**不协商accounts.challenge、不发实际扫码信息**，没有前端登录动作。测试helper或Schema不能算真实账号功能。

**账号在线时长。** Node现有account函数始终 `onlineSince:null`；Rust记录accountsObservedSince是开始观察到该账号的时间，不一定从首次在线开始，不能算真实登录时间。断开时status/history是过期观察值，必须显示fresh=false；历史页记录变化而非完整精准上线/下线账本。没有授权真实账号回归，因此账号实际在线生命周期、验证码/二维码、ICQQ签名服务兼容都未验收。

## 断开、降级、更新和安全边界

Bridge断开不自动停基础Node，也不补造账号/heap值；配置回调不可用时Guoba报offline/uncertain，停机文本编辑仍可用。可选import或pin失败记 `lastErrorCode` 并独立启动基础已授权进程；这与默认框架启动/DB接入门禁不同，不能绕过那些门禁。owner关闭撤销reservation、清token与待请求，旧凭据不能给新session继续用。

取消或网络故障后的Guoba保存结果不确定，不自动重播。Bridge只执行固定snapshot/Guoba方法；第三方支持回调仍能以Node当前用户权限做副作用，**不是沙盒**。内存token清零不证明没有副本/OS进程读权限；当前用户插件可影响同进程Bridge和观测可信度。配置与secret分离保存降低泄露，却不抵抗恶意同用户代码。

## 证据与实际验证范围

`core/tests/bridge_transport.rs` 验真实WebSocket鉴权、协议/序号/撤销/旧welcome/坏帧、stale和授权challenge边界；部分peer是明确fixture。`tests/phase04/bridge-fixture.test.mjs` 验Node协议。`core/tests/bridge_upstream.rs::actual_upstream_bridge` 为显式ignored原生测试：真实两固定框架、私有Redis、preload和loader两方式、真实RSS/heap、重連保runtimeId、TRSS stdin重启/停机意图。独立harness自己reserve新session/spawn replacement，**不是默认Engine安装/启动全链**，也不是账号登录。

历史记录 `docs/evidence/phase-05/phase04-upstream-nonce-recheck.log` 与 `docs/INTEGRATION_TEST_REPORT.md` 的 `bridge-upstream.log` 支持上述子集。Miao readiness=null、accounts为空、没有账号登录均明确留存；不能把测试里的fake账号对象/挑战metadata当正式登录实现。所有其他平台、真实账号、恶意插件负载、长期连接/高实例量仍需专门原生验证。
