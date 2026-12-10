# Phase 04 验收回填：Bridge 与账号适配器

状态：**partial（Windows x64）**。本报告在 Phase 05 前置复核时按既有记录和实际复跑回填，未将账号登录、默认框架安装、其他 OS 或未运行测试升级为通过。

| 核查 | 实际证据 | 边界 |
| --- | --- | --- |
| 生产部署与管理 API | [原 Phase 04 E2E](../evidence/phase-04/production-bridge-second.log) 与 [Phase 05 当前产物回归](../evidence/phase-05/phase04-api-regression.log) 均 exit 0：真实固定 runtime 安装，Bridge staging/回执、幂等、Web 拒绝、项目字节不变、撤销、无 Bridge 的数据库和日志、重开历史，5 个真实契约响应 | 生命周期这一条使用标明的被管理进程 fixture；不以之证明完整框架冷启动 |
| 上游运行 | [两框架原生复跑](../evidence/phase-05/phase04-upstream-nonce-recheck.log) 1 passed：固定 TRSS、Miao 与私有 Redis，预载认证重连、真实指标及两份原生 loader；TRSS 上游真实重启/停机意图和新受管进程会话；Miao ready 未观测为 `None` | 无平台账号登录；Miao 重启接管、默认安装/启动与其他版本仍未验证 |
| 传输与账号状态 | [Rust 主线套件](../evidence/phase-05/workspace-tests-first.log) 的 Bridge transport 12/12：会话/凭证拒绝、缺快照过期、请求关联/仅 loopback、重连对账、限速、挑战限收件人及过期 | 联网真实账号和挑战发起未验证；受控 broker fixture 不等同于登录；断连或过期均不能保留“在线”假象 |

实际接口和支持范围见 [Bridge Wire](../../crates/core/BRIDGE-WIRE.md)、[固定适配器](../../manifests/adapters/phase04.json) 与 [Bridge SDK/源码集成](../../packages/manager-bridge/CONTRACT.md)。旧握手与当前 nonce 扩展在 Phase 05 阶段契约中区分。

复现：在仓库根用 `cargo test --locked --offline -p tsukimi-core --test bridge_transport`；用 `python -B -X utf8 tests/phase04/e2e.py --cache <verified-runtime-archives> --projects <verified-source-cache> --node <pinned-node>` 跑生产 API。实际两框架需已验证的 Node/Redis 和候选冻结依赖，见 [原生集成准备](../evidence/phase-04/plugin-integration.md) 与 `crates/core/tests/bridge_upstream.rs` 的显式 ignored 入口。前置条件不满足时保留 `unknown/unsupported`，不使用用户项目或账号绕过。
