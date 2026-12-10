# 04 · Yunzai 安装与已有项目导入

**给项目所有者。** 当前「安装」是一个有审核、有真实 Git 和依赖执行的**项目准备流程**，不是一键登录并运行机器人。Windows x64 可以显式准备两套框架的冻结依赖、Miao 的单项 SQLite 原生补件和 Bridge。审计期间工作区接入了可选的受审默认启动配置：安装仍返回 `complete:false`，未选时为 `requires_review`，选定并绑定私有数据库、浏览器后为 `configured_for_manual_start`；启动是后续独立动作，当前证据见 [05](05-Yunzai托管与生命周期.md)。导入只登记原路径和做只读检查，不复制项目、不安装依赖、不接管原进程。

## 按钮到后端的真实调用链

| 入口 | SDK / transport | 服务与执行 |
| --- | --- | --- |
| `apps/frontend/src/views/InstanceCreateView.vue::submitPlan` | `TsukimiClient.planInstance`；`POST /api/v1/instances/plan` | `core/instances.rs::mutate_instance` 创建 `instance.plan` 任务 → `execute_instance → plan_project`。 |
| 同页 `confirmCheckout` | `installInstance`；`POST /api/v1/instances/install`，planId + confirmed | `instance.install → install_project → execute_clone / execute_pinned_dependencies / install_miao_sqlite → register_inspected`。 |
| `InstanceImportView.vue::{runInspect,runImport}` | `inspectInstance / importInstance`；`POST /instances/{inspect,import}` | `inspect_or_import → ProjectRoot::open → inspect_project`；import 再写登记。 |
| Web 同页 `submitMetadataRegister` | `registerInstance`；`POST /instances` | 只是普通元数据登记，不执行上述本机项目准备，不表示框架经识别或健康。 |

生成方法定位：`packages/sdk/src/generated.ts:196`。所有读取实际项目、执行 Git/Node 的 `mutate_instance` 先 `authorize_local`，要求受鉴权的当前用户 IPC，Web admin/远端不是 local。Desktop 用 Tauri 命令转 IPC。独立 Server 可以通过其本机 IPC执行这些操作，但其 Web 页面不因此获得安装权限；没有完整安装命令的 CLI。`TasksView.vue` 与 `workspace.ts::followTask` 显示持久任务和阶段，不伪造完成进度。

## 固定框架、仓库、分支与提交

`crates/framework/src/types.rs:125::framework_info` 是选择依据，不是在线框架清单。

| 项目 | Miao-Yunzai / `miao` | TRSS-Yunzai / `trss` |
| --- | --- | --- |
| 源仓库 | `https://github.com/yoimiya-kokomi/Miao-Yunzai.git` | `https://github.com/TimeRainStarSky/Yunzai.git` |
| 描述性分支 | `master` | `main` |
| 真正检出的提交 | `de0971381cc168038e740559be28cf354acf6985` | `d94cb7f884b13206649b48701b1a9a5d47a2e2f4` |
| packageVersion / 许可标签 | `3.1.3` / GPL-3.0 | `3.1.3` / GPL-3.0 |
| 受审工具 | Node `24.14.1`，pnpm `10.32.1` | 相同 |
| 必需伴随插件 | `plugins/miao-plugin`：`https://github.com/yoimiya-kokomi/miao-plugin.git`，提交 `7eb13927ec6cc9b3d55516a61adfcd5de353656f` | 无 `required_plugins` |
| 冻结依赖锁 | `manifests/frameworks/candidates/miao-pnpm10-lock.yaml` | `manifests/frameworks/candidates/trss-pnpm10-lock.yaml` |
| 可选原生補件 | 固定 `sqlite3@6.0.1` 的 Windows x64 N-API v6 预编译件 | 没有对应通用补件 |

分支字段供说明，不是安装时拉当前分支。实际执行 `init + fetch exact commit + checkout --detach`，没有「默认追最新」行为、任意仓库、任意 tag 或用户选择 commit 的入口。源码提交 SHA-1、lock SHA-256、Bridge SHA-256 各自承担不同校验，不能互相代替。

## 逐阶段实际行为

1. **填写计划。** 用户输入名称、框架、绝对目标路径，选择健康的**托管** Git/Node/pnpm ID。前端并未自动以路径偏好生成并创建项目父目录。`InstancePlanInput::validate` 限定已支持 provider、合法 ID 和显式确认。缺环境就报错，不能由安装任务自动补齐 Node/Git/pnpm/Redis；需要先去运行环境页面安装和绑定。
2. **计划校验。** `instances.rs:825::install_context` 只接受 `managed_runtime`，解引用并复验安装树。`framework/install.rs:17::create_install_plan` 要求父目录已存在、目标连空目录也不存在，读取父目录身份/空间；执行真实工具版本检查。源码准备允许 Node 24.x、pnpm 10.32.1 或开发工具 11.25.0；**冻结依赖**要求精确 24.14.1 / 10.32.1 且原生 Windows x64。源空间底线 128 MiB；冻结阶段底线 2 GiB，不是最终全容量保证。
3. **保存计划。** `plan_project` 在 SQLite `instance_plans` 保存参数、审核结果和有效期，30 分钟（`instances.rs:25::INSTALL_PLAN_TTL_MS`）。`prepareDependencies`、`prepareNativeAddons`、`installBridge` 是显式选项；历史 `bridgeRequested` 不等于已经安装 Bridge。当前创建页另有默认关闭的 `managedLaunch`，启用后要求已装私有数据库和托管浏览器、准备冻结依赖，Miao 还要求原生补件；`InstancePlanInput::validate` 与 `review_managed_launch` 复核，而不是以 UI 勾选替代真实验证。
4. **确认执行。** `install_project` 重新核对 plan 有效期、父目录身份、工具版本、框架提交、lock 摘要、native/Bridge 审核内容。已完成且关联 instanceId 的 plan 重放返回 `alreadyApplied`，不会再覆盖。目标或版本变化报 `PLAN_CHANGED`。
5. **Git 检出。** `execute_clone` 创建新的目标和空 Git 元数据，写创建/框架/源码 checkpoint，再 fetch 固定提交。Miao 再建伴随插件子仓库。`FETCH_HEAD^{commit}` 和最终 HEAD 都必须等于 pin；不执行用户 Git hooks、submodule、credential helper、自动维护或 clone 后安装脚本。180 秒 Git 超时，输出上限 256 KiB，错误只返回安全分类和字节数。
6. **package / lock。** 当前固定上游缺少 pnpm lock / packageManager pin，月见使用审核过的自有锁，而非把上游声明当成已经可冻结。`pinned_lock` 校验内置锁摘要，创建 `pnpm-lock.yaml`；不覆盖用户现有锁。`execute_pinned_dependencies → execute_frozen_dependencies` 执行 pnpm 冻结安装，生命周期脚本始终禁用。独立 `execute_dependencies` 是生成候选锁的审核探针，不能当正式动态解依赖入口。
7. **原生依赖。** Miao 可选 `native_addon.rs:81::install_miao_sqlite` 在下载归档和解出单文件后分别验大小/哈希，核对冻结包的 name/version/repository；独立 Node 内存查询验证，再放到对应 package 的 `build/Release/node_sqlite3.node`。没有通用 node-gyp、Python、MSVC、gcc 或 Rust addon 工具链安装；其他需要构建/下载脚本的模块保持未完成。
8. **Redis/Valkey、浏览器与初始配置。** pnpm 设置 `PUPPETEER_SKIP_DOWNLOAD=true`，不自动取 Chromium。未选择 `managedLaunch` 的计划仍提示数据库/启动待处理；选择时 `review_managed_launch` 审阅 Redis/浏览器 ID 和版本，登记时写 `database.mode=managed` 及绑定。不是安装这些环境，也不把运行时 Redis 密码或浏览器路径写进上游 YAML；由启动时的受审 preload 接入。不会生成真实账号或自动安装 ICQQ/QQBot 等适配器。
9. **Bridge 可选注册。** 已有 listener、冻结依赖且用户勾选时，`review_install_bridge → register_inspected → configure_bridge(action=install)`登记受审 bundle/preload 和私有凭据。该步骤不会启动框架或验证会话，结果 `connected:false` 是正常的尚未连接，不是安装后健康。
10. **登记与结果。** 最终再次 `inspect_project`，识别框架类型，注册 canonical identity，绑定三个所选 runtime 及可选的私有 Redis、浏览器，写任务结果。`startStatus` 区分两种准备方式，`complete` 仍恒为 false。不会自动 start，不测试机器人账号在线，不把单项 SQLite 内存查询当全框架健康。

### 实际外部命令与环境

下表参数是**代码固定**的模板；`<...>` 仅代表运行时真实路径或上述 pin，不是仓库中的虚构地址。

| 用途 | 实际命令形态 |
| --- | --- |
| 初始化 | `<git> init --quiet --template=` |
| 固定 fetch | `<git> -c http.sslVerify=true -c fetch.fsckObjects=true fetch --quiet --no-tags --depth=1 --no-recurse-submodules <固定 HTTPS 仓库> <固定提交>` |
| fetch 复核 | `<git> rev-parse --verify FETCH_HEAD^{commit}` |
| checkout | `<git> checkout --quiet --detach <固定提交>` |
| 版本 | `<git> --version`；`<node> --version`；`<node> <pnpm.cjs> --version` |
| 正式冻结依赖准备 | `<node> <pnpm.cjs> install --frozen-lockfile --ignore-scripts --ignore-pnpmfile --store-dir <项目 .git 下私有 store>` |
| 独立候选锁试验 | `<node> <pnpm.cjs> install --lockfile-only --no-frozen-lockfile --ignore-scripts --ignore-pnpmfile --store-dir <私有 store>`；不是默认安装按钮路径。 |
| 单项 SQLite health | `<node> probe.cjs`，固定受审测试脚本，15 秒限时、独立 scratch、内存数据库。 |

`framework/git.rs::GitExecutable::run` 还固定 `credential.helper=`、`core.fsmonitor=false`、禁 hooks、NTFS/HFS 保护、`http.followRedirects=false`、`protocol.allow=never` / HTTPS allow、禁 submodule 和自动 gc；环境 `GIT_CONFIG_NOSYSTEM=1`、GLOBAL/SYSTEM 配置为 null device、`GIT_TERMINAL_PROMPT=0`、`GCM_INTERACTIVE=Never`。`tool_command` 清空环境，保留少量 OS/TEMP，禁止继承代理/用户 Git配置。`install.rs::dependency_command` 把 HOME/APPDATA/XDG/PNPM_HOME 指向项目 `.git` 中私有 home，固定 `npm_config_registry=https://registry.npmjs.org/`、`npm_config_strict_ssl=true`、fetch_retries=2、禁止包管理器自动切版本、`PUPPETEER_SKIP_DOWNLOAD=true`。**这条 Git/pnpm 路径不接管理器代理或镜像设置**，与通用资产下载器是两条实现，详见 [10](10-网络代理与镜像源.md)。

名称/目标路径、runtime ID、可选依赖/native/Bridge/启动准备由用户配置；仓库、提交、锁、npm registry 和脚本禁用不是用户随意改写的参数。没有 `npm install`、PM2 install、系统 Git clone launcher 或任意 shell 命令 API。

## 两框架安装时序图

```mermaid
sequenceDiagram
  actor U as 用户（本机）
  participant V as 创建页面 / SDK
  participant E as Engine 任务
  participant F as Miao provider
  participant N as Git / Node / pnpm
  U->>V: 选 miao、目标、三个托管环境和可选项
  V->>E: planInstance（确认）
  E->>F: 校验目标/版本/锁/native/Bridge
  F->>N: 真实 --version
  E-->>V: planId + 审核 + 30分钟期限
  U->>V: 确认 checkout
  V->>E: installInstance(planId)
  E->>F: 复核计划
  opt 显式 SQLite 原生补件
    E->>E: 下载并校验 TryGhost 固定归档
  end
  F->>N: init/fetch/detach Miao 固定提交
  F->>N: init/fetch/detach miao-plugin 固定提交
  opt 冻结依赖
    F->>N: pnpm frozen install，禁脚本/下载浏览器
  end
  opt 单项原生补件
    F->>N: 内存 SQLite ABI probe；保存单文件
  end
  E->>E: 只读 inspect + 登记 + bindings
  opt 显式 Bridge
    E->>E: 私有 preload bundle / token 配置
  end
  opt 显式受审默认启动准备
    E->>E: 写私有 Redis 和浏览器绑定，配置为手动启动
  end
  E-->>V: 任务成功但 complete=false；本任务不启动
```

```mermaid
sequenceDiagram
  actor U as 用户（本机）
  participant V as 创建页面 / SDK
  participant E as Engine 任务
  participant F as TRSS provider
  participant N as Git / Node / pnpm
  U->>V: 选 trss、目标、三个托管环境
  V->>E: planInstance
  E->>F: 版本、目标、固定锁和可选 Bridge 审核
  E-->>V: planId + 阶段与启动准备说明
  V->>E: 确认 installInstance
  E->>F: 重新校验审核内容
  F->>N: init/fetch/detach TRSS 固定提交
  opt 显式冻结依赖
    F->>N: pnpm frozen install；scripts disabled
  end
  E->>F: inspect_project，不执行 app.js
  E->>E: 注册 stopped 实例与 runtime bindings
  opt 显式 Bridge
    E->>E: 注册 preload，connected=false
  end
  opt 显式受审默认启动准备
    E->>E: 写私有 Redis 和浏览器绑定，配置为手动启动
  end
  E-->>V: complete=false，不执行 app.js start
```

## 失败、取消和已有目录

`execute_clone` 在失败后明确追加「new target retained for inspection；do not overwrite on retry」；冻结依赖失败也保留新源码及可能的 node_modules 部分结果。**取消不会自动递归删除新项目目录**，避免删掉并发写入或用户文件；不是安装完自动 rollback 到完全不存在。重试仍遇到 `TARGET_EXISTS`，需要人工审核后选新目标或另行处置自己的失败目录。本次审计不执行任何清理。清理 runtime staging 的行为不能套到 framework checkout。数据库登记通常在各阶段完成后才写；取消提交前会阻止注册，文件则可已存在。任务和 checkpoint 帮助调查，不是万能断点续装器。

原目录连空目录也拒绝覆盖；导入是处理已有项目的单独动作。安装不改写受审 app.js 或其他上游源码，但会新增受审 lock、`.git` checkpoint/private home/store 和可选原生 `.node`；Bridge 安装也有受控管理文件。启动适配通过内存模块替换配置、部分启动和重启行为，是实质性的运行时兼容补丁，维护成本独立于磁盘 Git dirty 状态，见 [05](05-Yunzai托管与生命周期.md) 和 [08](08-Bridge与机器人账号.md)。

## 跨平台与四个关键问题

| 问题 / 平台 | 审计结论 |
| --- | --- |
| 全无 Node/Git/pnpm/Redis 的 Windows x64 | 可以先分别下载并私有安装所需环境，再准备项目、显式启动；**不是单次点击自动补依赖，也没有同一干净机完整通过的证据**。WebView2/VC Runtime 也是桌面另需检查的依赖。 |
| Windows ARM64 | 默认资产 x64 会被原生目标检查拒绝，冻结依赖 gate 也拒绝；不可把 x64仿真当正式 ARM64 支持。 |
| macOS Intel / ARM64 | ProjectRoot/Unix工具执行有代码，但核心计划只接受托管 Git/Node，而这些无对应 catalog；冻结/native阶段明确拒绝。没有真实可用的完整流程。 |
| 无桌面的 Linux | Server 管理 UI 不要求 Node/GUI，但完整安装按钮受本机 IPC与缺 Unix runtime资产限制；不能自动取得 Valkey/浏览器动态库。当前不能宣称无桌面即全链可用。 |
| 不用系统包管理器 | 已交付的 Windows 私有归档/源码准备确实不用；Unix缺库和原生模块无通用解法，不能据此承诺全平台无需 apt/brew/编译环境。 |
| 原生模块缺编译环境 | 禁脚本并明确不提供通用构建；只对 Miao sqlite3 固定预编译件做单项处理，其余需独立受审支持，不静默安装编译器或降低安全设置。 |
| 新框架扩展 | 当前 `FrameworkProvider` 是闭合 `Trss/Miao`，需实现信息/识别/启动/loader/配置/DB/Bridge契约、加入清单和测试，更新 Schema/SDK/能力；并非填 URL 就自动兼容。 |

## 已有 Yunzai 导入：识别不是接管

`framework/inspect.rs:8::inspect_project` 用 `package.json.name` 等于 `trss-yunzai` 或 `miao-yunzai` 且有 app.js识别；列锁文件、plugins 普通目录/JS、config/config 与 default_config 文件、数据目录、固定 SQLite路径、Redis YAML文件名、puppeteer范围、Bridge文件。未知类型不给正式 import。它不会加载 YAML 中的凭据、执行插件或配置模块，也不自动解析现有 Node可执行路径。

| 所有者关心的问题 | 实际答案 |
| --- | --- |
| 自动 Git 操作？ | 有**只读 status**，不是 fetch/reset/checkout。`git.rs::inspect_git` 建独立 shadow Git元数据，禁止 include/filter/hooks/shared alternates，借原 objects算 status；不修改原 .git/index。需选托管 Git，前端候选未限制 ownership而后端限制，选外部 Git 会失败。 |
| 自动依赖、Bridge、配置？ | 不安装依赖、不安装 Bridge、不改账号/用户配置、不启动项目。只保存管理 SQLite 的 inspection和登记。 |
| 发现现有 Redis/Node？ | Redis只报告配置文件存在、`connectionState:not_probed`；浏览器 `not_probed`。全局环境候选需单独显式登记和绑定，不能当自动识别原实例环境。 |
| 识别现有插件？ | 列项目 plugins文件/目录；不证明加载成功，不自动形成市场来源/版本审核。 |
| 正在运行的外部 Yunzai？ | inspection中 `external_processes={state:not_probed,attachSupported:false}`。没有通用外部进程扫描/监控或 stdio接入。owner历史 PID只用于保守恢复判断，不是外部发现。 |
| CMD/PowerShell/PM2/systemd 进程接管？ | 不支持；不能附着到这些进程的终端、Job、PTY 或 systemd 生命周期。需要外部正常停止后由 owner 重启；既有目录若不满足固定 profile，只能按受审自定义入口另行配置，不能把导入本身当成默认启动授权。 |
| 导入前日志？ | 不拿到外部进程原 stdout/终端；可以在受限文件浏览器中读取允许的普通文件，但那不是历史实时终端接管。 |
| 移动/复制/原目录修改？ | 登记 canonical原路径，不移动、不复制。后续用户明确配置/文件/插件动作才可能写项目。身份变更或链接不受信时拒绝。 |
| 移除登记？ | `instances.rs:1143::forget_instance` 要实例非活动且无未结租约，标 forgotten、清实例绑定；`filesRemoved:false`。项目、数据库数据、备份留存；不是删除机器人。 |

## 测试与仍需的验证

`crates/framework/tests/native.rs::{reads_real_git_without_running_filter_or_includes,source_checkout,candidate_lock_trial,frozen_dependency_trial}` 都带 explicit ignored/原生依赖；`crates/core/tests/instance_contract.rs` 的 local权限、文件事务、取消、遗留租约、终端不重复断言是真实实现的契约测试，不是上游全功能验收。`tests/phase03/e2e.py` 的生产 IPC source-only路径和 `docs/INTEGRATION_TEST_REPORT.md` 索引的 `framework-prepare-fixed-d.log` 记录两固定源码、冻结依赖、Miao SQLite与Bridge准备通过，同时明确 `complete:false`，不启动。

下一项必要验证不是再证明 Git能下载：必须在专用新环境贯通**私有数据库与上游配置、浏览器和Puppeteer、正式默认入口、重启所有权、Bridge健康及授权账号**，并分别保留成功、失败和取消的目录/数据证据。当前已有自定义测试入口的 lifecycle通过，不能替代这条完整安装链。
