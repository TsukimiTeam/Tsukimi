# 管理器手动签名验证与 Windows Server 试验激活

`tsukimi verify-manager-update` 验证本地候选制品，不连接网络，不解压、不启动、不重签或替换二进制，也不写安装目录、管理数据或信任状态。成功输出 `status: verified`、`installed: false` 及已核对的制品元数据。CLI 没有内置生产公钥；本仓库没有生产签名身份或自动更新发布权限。

在当前用户专属的隔离目录准备候选文件。`$managerKey` 是经独立可信渠道确认的 **管理器发布签名** Ed25519 公钥（32 字节、小写十六进制），不能使用候选包附送的公钥、runtime catalog key、Bridge 凭证或框架提交身份。`$installedVersion` 取自已安装的相同组件；`$knownFloor` 取自独立可信记录中的已接受最高版本，若尚无该记录则省略整个 `--floor-version` 参数。不要从候选清单读取版本基线。

```sh
tsukimi verify-manager-update --bundle-dir "$bundle" --manager-key "$managerKey" \
  --component server --channel stable --installed-version "$installedVersion" --floor-version "$knownFloor"
```

`$bundle` 是无符号链接或重解析点的绝对目录。CLI 不接受从清单指定另一个目录，拒绝非普通文件、链接文件及非便携文件名。验证只覆盖读取时的字节；验证后保管好原候选，若复制或来源改变须重新核验，不能信任随后出现于同名路径的文件。

## 签名输入

同一目录存放 `tsukimi-manager-update.json`、`tsukimi-manager-update.sig` 和制品。清单最多 8192 字节。Ed25519 签名覆盖准确字节 `tsukimi:manager-update:v1`、一个 NUL 字节、再拼接原始 UTF-8 JSON；不重排、不重新格式化、不转换换行。签名文件是 64 字节签名的小写十六进制，可选一个尾部 LF 或 CRLF。所有字段必填，不接受其他字段：

| 字段 | 约束 |
| --- | --- |
| `format` | `tsukimi.manager-update.v1` |
| `component`、`channel` | `server` 或 `desktop`；显式选择 `stable` 或 `beta`，与调用一致 |
| `version` | 无 build metadata 的 SemVer；stable 不含 prerelease，beta 使用 `-beta.N` |
| `target` | 与验证器构建目标一致的 x64/ARM64 Rust triple；包含 GNU/musl/MSVC ABI 边界，不做异机安装判断 |
| `issuedAt`、`expiresAt` | Unix 秒；签发不得在将来、到期即拒绝、最长有效期 31 天 |
| `artifact` | 恰含 `name`、`bytes`、`sha256`；制品为 1–1 GiB，SHA-256 小写十六进制，文件名与组件、版本及目标一致 |

文件名采用 `tsukimi-{component}-{version}-{target}` 前缀，允许无扩展的原生制品或匹配的便携后缀。签名密钥选择由操作者按组件和渠道独立可信地完成。候选必须严格高于验证器内置组件版本、可信的已安装版本以及可选的已接受下限；相等也拒绝。这是手动本地策略，无自动渠道水位、密钥轮换或在线撤销权威服务。CI 试验签名仅由测试的短生命周期密钥生成，不可信地代替发行签名。

## 更新与回退边界

授权更新前确认桌面、daemon 和 server 的协议/数据 schema 兼容性，检查任务和实例并取得停机确认。用当前 owner 支持的一致备份策略备份管理库与所需实例数据并验读，不复制活动 SQLite 的单个主库。仅在独立 staging 验签并试跑，保留旧 binary 和经验证的旧状态备份。迁移后不能直接让旧 binary 打开新 schema；恢复旧 binary 需配套可读的旧状态副本。Phase 07 不自动执行以上动作，不承诺停机零影响、未授权回退或失败后自动恢复。

## Windows Server 本地激活

Phase 10 的 `apply-server-update` 只接受原生 Windows Server 单 PE 签名制品，使用与上述校验器相同的密钥、版本条件和 SHA-256。操作员显式指定独立的当前用户私有 `--install-root`。将经同一句柄校验的字节复制到新代际，复验后在独立回环端口、全新私有数据根启动候选，核对 IPC 所有者、真实健康版本和正常停机收据。任何探活失败保留原来的活动版本和业务数据，候选程序撤回；独立诊断根保留供检查。成功时原子切换 `active.json`，不自动停止、替换或启动正在运行的服务。

```powershell
tsukimi apply-server-update --install-root $InstallRoot --bundle-dir $Bundle `
  --manager-key $PublicKey --component server --channel stable --installed-version $InstalledVersion
tsukimi run-updated-server --install-root $InstallRoot --data-dir $SeparatePrivateDataRoot --port 17321
```

`run-updated-server` 从实际激活收据重验 PE 字节，并以显式数据根启动；需先停已有 owner。此 **Server** 流程不接管系统服务或安装器、无自动渠道/下载，不属于桌面更新。候选失败触发的是激活前回退；已激活程序真实写入新版业务库后，不自动用旧程序开启新库。

## Windows x64 Desktop 稳定渠道（R3）

桌面构建须由发布维护者分别提供 `TSUKIMI_DESKTOP_UPDATE_FEED`（编译时固定的 HTTPS 目录，带末尾 `/`）和 `TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY`（受信 Ed25519 公钥，32 字节小写 hex）。代码不预置未授权的正式地址或公钥。任一缺失时渠道关闭；不使用发布包随附的公钥。它不是 CLI 的单制品签名格式，也不信任 Registry、runtime 或 Server 密钥。`update-test-channel` 是排除生产 trust 的独立测试编译选项，严禁交付为正式安装器。

渠道地址下分别放 `installed/` 和 `portable/`。每个目录含 `manifest.json`（最多 8192 B）与 `manifest.sig`（Ed25519 小写 hex，可有单个 LF/CRLF）；签名输入为 `tsukimi:desktop-update:v1`、NUL、原始 JSON 字节。稳定版本目录 `<version>/` 内仅下载 `tsukimi-desktop.exe` 和 `tsukimi-daemon.exe`；不允许元数据指定其他 URL、路径或命令。快照与激活不经由该服务器。

| 字段 | 约束 |
| --- | --- |
| `format` / `channel` | `tsukimi.desktop-update.v1` / `stable` |
| `target` / `flavor` | `x86_64-pc-windows-msvc` / `installed` 或 `portable`，须匹配本机形态 |
| `version` | 稳定 SemVer，不允许 prerelease/build metadata；应用时严格大于运行版本及活动收据水位 |
| `issuedAt` / `expiresAt` | Unix 秒；下载时及激活前处于有效期内，最长 31 天；已激活版本启动仍验签，但不因发行清单自然过期关停 |
| `protocolVersion` / `schemaVersion` | 协议 `1`；候选 Daemon 在隔离副本实际报告目标管理库 schema |
| `desktop` / `daemon` | 每份精确给出 `bytes`（2 字节至 128 MiB）、`sha256`（小写 hex）；另外必须能原生启动 |

可用范围为已支持更新的成对基座。用户在正式桌面检查、确认应用；当前没有无人值守的定期检查、静默升级或已部署的生产渠道。隔离试验不运行 NSIS 安装器，不代表 Windows 安装生命周期已验。参见 [R3 流程及证据](../docs/internal/phase10-r3-migration-update.md)。
