# Phase 10-R5 · 干净 Windows 基线

**NOT_TESTED。** 没有收到客体证据。`Clean-Windows` 只是 VMSD 中的名称；不能恢复或声明它已经满足干净系统要求。

| 待核查 | 当前状态 / 判据 |
| --- | --- |
| Windows / 架构 / Build | 未取得；需客体 WMI 实际值，不能用 VMX 类型替代 |
| TsukimiTester | 存在性、SID、组和登录桌面未知；本地配置中的用户名只是预期，不是已创建账户 |
| 标准用户 | 必须无 Administrators SID 且未提升；管理员的过滤令牌不算标准账户 |
| 开发依赖 | Node/Git/npm/pnpm/Redis/Valkey/Python/Rust/Cargo/VS/Build Tools 均未知；检查 PATH、卸载清单及便携软件目录 |
| 系统运行库 | Tools、WebView2、Edge/Chrome/Chromium、VC Runtime 实际版本待采集；Tools 引入的 VC Runtime 单独注明 |
| 原有数据 | 必须无 Tsukimi 安装、管理库、受管环境和 Yunzai 实例；不通过删系统组件制造干净基线 |
| 磁盘 | 系统盘与非系统盘容量、可用空间、盘符待采集；两 VMDK 不证明有 D 盘 |
| 网络与安全 | IP/网关、代理有无、防火墙、Defender；Secure Boot 若无法由普通用户读取则人工记录，禁止降低安全设置 |
| 通信组件 | 记录 Tools/任何经授权通道的版本、安装时点、权限；不预装开发工具补齐产品依赖 |
| 快照来源 | 创建时间、关机状态、上述环境文件摘要、所有者确认和 VM UUID 缺一不可 |

运行 `host.py prepare` 生成新的纯基线包，按[操作指南](phase10-r5-automation-guide.md)核验 ZIP 摘要，在客体执行 `run.ps1 -Suite Baseline`。采集脚本只使用系统 PowerShell/CIM/注册表读取，不运行 Win32_Product，不安装依赖。PATH 与卸载清单不能证明任意目录都不存在便携软件，仍需所有者检查。输出始终 `cleanBaselineConfirmed:false`，不自动认证干净快照。

若尚无标准测试账户，先说明创建范围并向所有者取得单独授权；本轮没有创建账户或把用户加入管理员组。若无 D 盘，先在系统盘继续可做项目，另行授权新盘，不能自动添加磁盘。

所有者核验后在 Git 忽略目录写 `baseline.local.json`，字段见工具 README。记录对应环境文件 SHA-256、快照名称/创建时间、Tools 前后差异、用户与权限、盘符、网络及通信组件。不能预填确认布尔值。已存在原始快照应保留；如果需要新基线，正常关机后建立新的有辨识度名称，不覆盖或删除旧快照。

每次恢复前先回传本轮证据，通过 `import-evidence` 校验，再生成 `restore-plan`，人工确认客体没有新增未导出证据后执行指定快照恢复。恢复后重新运行 Baseline 并比对。当前没有执行此往返，也没有建立任何新的快照。
