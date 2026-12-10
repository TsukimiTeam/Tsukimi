# Phase 10-R5 · 失败分析与风险

2026-12-10。原失败日志均保留；真实客体没有运行，不存在客体问题已修复并复验的结论。

| 问题 | 分类 / 实际处置 | 当前结果和证据 |
| --- | --- | --- |
| vmrun Tools/快照/IP 需要加密密码 | 凭据边界；不用明文参数，不读凭据管理器，提供独立本地官方交互步骤 | BLOCKED_CREDENTIAL；`vmware/discovery-2607dc4c2f214d05b8417da378fa21d3`；Tools与客体连接未验 |
| VMware 中文错误被系统码页错误解码 | 新测试工具缺陷；改为 UTF-8 优先、旧版 ANSI 回退 | 真实重查正确分类，新增回归；首轮误分类证据保留 |
| 迁移后的 node_modules 缺 Ajv 文件、MagicString 构造异常 | 宿主依赖布局；保留原树，按冻结锁无 lifecycle scripts 重装；自定义 store 与 pnpm 配置不一致的尝试也保留 | lint、typecheck、92 Node、31 Vue、正式 build 通过，未改锁或全局软件 |
| frontend receipt 拒绝旧哈希 chunk | 构建环境/流程；保留旧 dist，重新从空 dist 正式构建；新包装入口自动归档旧目录 | 正式发行构建通过；`release-build.log` 为旧失败，`release-build-clean.log` 为有效成功 |
| 清单拒绝 Cargo PE 的硬链接 | 正确安全拒绝；复制为单链接候选输入、复核摘要，不放宽校验 | `inventory-collect.log` 失败、`inventory-collect-detached.log` 成功；包内实际 PE 匹配 |
| 统一打包脚本把 PATH 中多个 Node 一起传入 | 新脚本缺陷；明确单个 Node，可指定 `-NodeExecutable` | 首轮 `build-224f62772f8f4c1d967f8f49c6267507` 保留；修复后 `build-1c3af1f7e54440dc872532e11701ecdf/build.json` 成功 |
| 本机 Git cmd/git.exe 的两个硬链接被拒绝 | 测试输入不满足安全前置；选择同一安装中实际单链接 bin/git.exe，未修改原文件 | 两项 Git 原生测试复跑 PASS；原 `UNSAFE_PATH` 日志保留 |
| 真实镜像缺 pin 测试没有进入预期分支 | **实际测试 FAIL，环境前置不符**；保留严格断言。两个远端 ls-remote 均可访问；宿主 DNS 把 github.com 解析为保留地址 `198.18.0.168`，生产公开路由校验拒绝第一次路由，自动回退成功但 history 不是缺 pin | `ignored-git-mirror.log`：预期 `1:mirror:GIT_REF_NOT_FOUND`，实际 `1:route:GIT_NETWORK_UNAVAILABLE`。需要合格公开 DNS 或明确批准的测试路由再测；不改防火墙/DNS/代理，不关闭目的地校验 |
| Registry 测试首次使用主仓库 cwd | 调用错误；依赖仓库相对插件目录未找到；修正到 Registry 根目录 | 5 tests PASS；`registry-tests.log` 与 `registry-tests-correct-cwd.log` 保留；未改 Registry 源码 |
| R4 NSIS 未生成历史状态 | 历史环境限制，本轮正常执行固定 NSIS 工具 | 已生成新 NSIS，且解包匹配；不是干净客体安装通过 |
| SBOM误收录未启用可选依赖 | 发行脚本缺陷；metadata给出跨feature的超集，改按实际同时构建roots与目标的cargo tree normal边确定闭包；重名来源歧义立即拒绝 | 2条回归通过；最新build-c9a300a8335e41dc88838b7750f6659f含458组件，chrono不在实际Windows图；旧497/506组件清单保留但已替代 |

## 本轮依赖公告

RustSec 克隆提交 `94bf588e60c2b4779286058de56a44d65725d6ec`，1630 条；本地编译 `cargo-audit 0.22.0`，两锁均 exit 1，未 ignore 公告。公开 npm OSV ZIP SHA-256 `8d2467394e6d63df7eeb3b8628de787cfdebb8d8a79ec81de840e7b3388114dd`，审阅 233,508 份；只下载公开库，在本地对照锁，不上传私有清单。

| 公告 / 组件 | 发行范围、可达性与风险 | 处置 / 剩余 |
| --- | --- | --- |
| RUSTSEC-2026-0620 / curve25519-dalek 4.1.3 | 主/桌面锁各 1 命中，验签代码进入制品；公告风险是 AVX-512 标量乘法，属于密码学正确性问题，无官方 CVSS | 实际候选用 stable 1.100.0 且显式 serial，受影响后端不启用；保留扫描命中，未来改构建须重审；升级修复线 >=5.1.0 需要配套兼容回归 |
| RUSTSEC-2026-0543 / chrono 0.4.45 | 桌面锁维护性告警；本轮 Windows 常规产物 SBOM 不含 chrono，不当作已证可利用漏洞 | 目标依赖图变化时重审，上游迁移到受维护方案；未删告警 |
| GHSA-mp7h-j8pr-w35w / CVE-2026-144409 / vue-i18n 11.4.26 | 进入正式 Vue；原型污染，CVSS 向量 AV:N/AC:L/PR:N/UI:N/S:U/C:L/I:L/A:L（高风险公告）；触发动态 merge 的 locale | 固定 zh-CN/en 资源，项目无三种受影响 merge 调用并有 lint 限制；本轮公告无已知 patched，未证当前利用路径但仍是发行门禁；不能把缓解写成修复 |
| Miao 冻结依赖 | 336 版本，56 公告匹配；不在管理器 ZIP 内，但运行框架时可进入真实调用；高风险条目不可因按需安装而豁免 | `npm-miao-reviewed.json` 保存逐项编号/版本/CVSS/修复线；axios/tar/form-data/html-minifier 等需逐调用复审、上游兼容更新。未擅改锁，未声称安全通过 |
| TRSS 冻结依赖 | 257 版本，3 匹配，涉及 html-minifier/uuid | 逐项在 `npm-trss-reviewed.json`，需上游兼容处置；当前未完成可达性闭环 |
| 独立 Registry | 5 锁版本、0 匹配、5 tests PASS | 仅本公告快照及其锁；不代表生产 Registry 已部署/获信任 |

管理器 SQLx 0.9.1 / libsqlite3-sys 0.39.1 内嵌 SQLite 3.54.1，本轮无原 SQLite/RSA 公告命中。Miao 原生 SQLite 补件的历史旧版本问题独立保留，不能由管理库升级消除。外部运行库的逐 native 组件漏洞、许可证和发布者签名闭环仍待完成。

许可清单已收集 246 份去重原文；缺原文/授权项包括 crc-catalog、selectors、webview2-com、webview2-com-sys、webview2-com-macros、yaml-rust2，另有 SQLite 公有领域材料与 MSVC 静态 CRT 授权核对。SBOM/NOTICE 的存在不是再发行授权。所有 PE/NSIS 的 Authenticode 为 NotSigned。

## 产品缺口与真实外部条件分开

工程缺口：Miao owner 命令 npm/PM2 fallback；安全执行后端未实现（策略保存并 fail closed）；字体 provider、systemInstall、运行库自定义根迁移、产品账号登录写适配、生产托管 AOF、LevelDB 数据面；外部依赖/原生补件与许可审核。不会标成“给了 VM 就自动完成”。

外部/人工条件：VM 官方加密认证、Tools、真实标准用户和基线；仅在缺失时另行批准测试账号/磁盘；真实测试机器人账号、生产签名条件；授权的客体自启动写入；macOS/Linux/ARM64 原生环境。未要求用户重复授权原提示已经允许的 Tsukimi 安装、卸载或隔离测试。

上游59条逐项版本、公告、官方风险向量与候选修复版见[完整登记](phase10-r5-dependency-findings.md)。
