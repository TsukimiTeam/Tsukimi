# API v1 错误与未知结果

`ApiErrorBody {code,message,detail,retryable,suggestedActions,requestId}` 定义错误响应。HTTP 也返回 `X-Request-Id`。界面展示脱敏的本地化提示和可复制的请求 ID，从 `detail` 读取已知原因用于显示文字。操作权限和重试依据契约字段。 [统一 Schema](../schemas/openapi.json)

| 实际 code / 类型 | 前端操作 |
| --- | --- |
| `unauthenticated` / 401 | 清理会话及敏感视图，主动重登，不自动重放写入。 |
| `csrf_denied`, `origin_denied`, `host_denied`, `invalid_header` | 恢复精确同源、当前内存 CSRF 和正确版本；不关闭 TLS、CSP 或来源检查。 |
| `forbidden`, `LOCAL_AUTHORIZATION_REQUIRED`, `REMOTE_SCOPE_REQUIRED`, `REMOTE_HTTPS_REQUIRED` | 权限/传输不可替代，按 [能力矩阵](GUI_CAPABILITIES.md) 降级。 |
| `incompatible_protocol`, `REMOTE_HOST_MISMATCH` | 停止当前 transport；重新核对版本、信任和主机，不接受同名替换。 |
| `RESYNC_REQUIRED`, `invalid_cursor`, `REMOTE_SNAPSHOT_LIMIT` | 游标失效时重取快照；超限收窄允许范围，不把部分结果视为全部。 |
| `invalid_json`, `invalid_content_type`, `VALIDATION_ERROR`, `body_limit` | 修正字段、类型、体积和确认；不记录正文。 |
| `auth_limit`, `stream_limit`, `storage_unavailable`, `body_timeout`, `TASK_QUEUE_FULL`, `SHUTTING_DOWN` | 展示限速/后台状态，读取用有限退避；可重试不等于自动重做变更。 |
| `SETTINGS_CONFLICT`, `REVISION_CONFLICT`, `FILE_CONFLICT`, `REMOTE_ACCOUNT_CHANGED` | 按 revision/SHA 重读并对比，不自动覆盖。 |
| `PLUGIN_MALICIOUS_BLOCKED`, `PLUGIN_IDENTITY_REQUIRED` | 本机通过 `findingId` 读取签名通报。前者已匹配具体目标，后者等待核实仓库归属。 |
| `PLUGIN_START_BLOCKED`, `PLUGIN_RESTORE_BLOCKED` | 在「插件防护」处理实例中仍可加载的风险项，或检查仍覆盖隔离文件的通报。 |
| `IDEMPOTENCY_CONFLICT`, `REMOTE_ACCOUNT_KEY_USED` | 不同内容不能沿用旧键；账号键一次性，先读回。未知写入不改键补发。 |
| `SESSION_NOT_ACTIVE`, `OWNER_RECONCILIATION_REQUIRED`, `OWNER_INTERRUPTED` | 重读实例/任务，unknown 保留租约，不用 PID 判断所有权。 |
| `UNSAFE_PATH`, `INSUFFICIENT_SPACE`, `BRIDGE_NOT_AVAILABLE` | 选择可验证路径/空间/组合，不绕过校验或删除用户数据。 |
| `RUNTIME_IO`, `NETWORK_ERROR`, `MARKET_SYNC_INCOMPLETE` | 对照本机文件系统、下载请求或逐类索引的已知失败原因，显示文件缺失、权限、连接失败、超时、HTTP 404 等具体提示。原因缺失或未知时保留错误码和通用提示。 |
| `NATIVE_ADDON_UNSUPPORTED`, `NATIVE_ADDON_PACKAGE_CHANGED`, `PLAN_CHANGED` | 重取计划；只在匹配的 Windows x64 固定 Miao 依赖中准备补件，不能覆盖实际项目来消除差异。 |
| `PROVIDER_TIMEOUT`, `FRAMEWORK_START_NOT_VERIFIED` | 分别检查固定健康命令与受审框架启动条件，不把运行时探测、依赖安装或进程创建显示为账号在线。 |
| `GUOBA_OFFLINE`, `GUOBA_UNSUPPORTED`, `GUOBA_SOURCE_CHANGED`, `GUOBA_UNAUTHORIZED` | 禁用动态提交，等待匹配 fresh session、重新审查 grant 或走离线入口。 |
| `GUOBA_CONFLICT`, `GUOBA_SAVE_UNCERTAIN`, `GUOBA_TIMEOUT` | 读取实际配置、重新建立 revision；不重放、不假定回滚。 |
| `REDIS_CURSOR_INVALID`, `REDIS_PREVIEW_STALE`, `REDIS_PREVIEW_USED`, `REDIS_KEY_CHANGED`, `REDIS_SESSION_CHANGED` | 重新读库/预览；`RedisWriteReceipt.outcome:"unknown"` 须实际读回，再决定。 |
| `SQLITE_BUSY`, `SQLITE_SENSITIVE_AUTHORIZATION_REQUIRED`, `SQLITE_RESTORE_TARGET_OCCUPIED`, `SQLITE_RESTORE_REVIEW_REQUIRED` | 等安全条件，重新确认敏感范围和空路径；不覆盖 DB 或 sidecar。 |
| `SQLITE_MAINTENANCE_COMMIT_UNCERTAIN`, `SQLITE_BACKUP_COMPENSATION_FAILED`, `SQLITE_RESTORE_COMPENSATION_FAILED` | 停止扩散操作，人工核对任务、文件与备份，不谎称回滚。 |

`RequestAbortedError {reason:"timeout"|"aborted",dispatched}` 是客户端停止等待，不是任务取消。`TransportError`、`DesktopRemoteError`、`EventSyncError` 是独立类型；若已派发，先读回。任务的 `task.error` 与 HTTP 错误不同，200 仍可能返回失败任务，202 仅受理。见 [交接](FRONTEND_HANDOFF.md) 与 [状态机](STATE_MACHINES.md)。未知 code 提供安全回退与请求 ID，不吞错误。

## 多源与执行策略

- `MARKET_SOURCE_CHANGED`、`PLUGIN_SOURCE_CHANGED` 提示重新读取来源并审阅计划。
- `PLUGIN_SOURCE_UNKNOWN` 表示保留版本的来源无法核验，需检查原快照与来源记录。
- `PLUGIN_MULTIPLE_INSTALLATIONS` 表示同一合并插件存在多个独立安装，按原安装身份逐一管理。
- `REGISTRY_IDENTITY_CONFLICT` 表示来源标识已由另一信任域绑定，接收事务拒绝覆盖。
- `ISOLATION_UNAVAILABLE` 表示安全执行后端尚不可用。界面显示能力原因，已选择的策略仍可读回。
