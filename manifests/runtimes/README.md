# 受信 runtime 清单与发行边界

`catalog.json` 是原始 payload 的 Ed25519 签名封装，`trust.json` 是编译进入 runtime crate 的审核公钥及有效渠道、sequence、时间范围。`reviewed-manifests.json` 是同一 payload 的可读审核记录。生产安装只读已验签 catalog，不信任可读副本或镜像自报摘要。

当前渠道为 `development-reviewed`。2026-12-08 逐份重新验证了 Node、MinGit、pnpm、redis-windows、Chrome for Testing 的真实归档；私钥在审核进程内存中产生后销毁，没有生产签名身份。每份归档的来源、大小、摘要证据、上游 revision、许可与安全审核状态均在 manifest 中。Node OpenPGP 发布者签名验证、逐 DLL/第三方组件再发行审核尚未完成；所有归档 `redistributionAllowed=false`。个人离线备份授权不能代替公开再发行许可。

本地审核脚本 `tests/phase02/runtime_catalog_review.py` 会重新校验固定样本并重写开发信任文件；它是显式的审核操作，不能作为下载后自动签名或 CI 自动续期机制。改变清单必须人工复核版本、来源与许可；轮换通过新的经审阅应用版本引入公钥，限制 key 的渠道、sequence 和有效期。SQLite 保存曾接受的最高 sequence，过期或降级时拒绝新安装。

`tests/phase02/fetch-assets.mjs <专用绝对缓存目录>` 先验证签名、渠道、有效期与 sequence，再通过正常 HTTPS 获取真实归档，核对大小、SHA-256 及适用的 SHA-512 SRI。已有缓存也逐字节复验。脚本只用于原生验收准备，不替代生产 Rust 下载器；失败会保留独立 partial 供诊断，不自动删除其他文件或关闭 TLS。

辅助脚本拒绝祖先 symlink/junction，通过已打开只读文件句柄复核身份、链接数、大小及摘要；但 JavaScript 层不持有生产目录防替换句柄，必须使用当前用户控制且无并发写入者的专用测试目录。现存五份缓存的句柄复验已通过，没有重新下载或改动内容。手动 CI 在 checkout 后移除其指定旧截图，准备未成功时不会上传仓库已有图；截图不是归档再发行。

[原生 Windows CI](../../.github/workflows/phase-02.yml) 仅手动调度，下载后运行生产 provider、健康/离线/回滚测试与真实 API/SDK E2E，只上传截图，不捆绑、推送或发布归档。其他平台仍运行基础 CI 的单元/集成检查；Linux glibc/musl Git HTTPS helper/CA/模板/SSH 与 Valkey、自维护 macOS 构建、签名/许可/NOTICE/SBOM 流水线尚未具备原生证据，状态为 blocked。不能使用假包或从 Windows 测试推断支持，也没有创建外部 Tsukimi-Runtimes 仓库。
