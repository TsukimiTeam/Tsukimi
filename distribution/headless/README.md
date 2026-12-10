# Linux Headless 试验分发

`tsukimi-server` 是独立服务器入口，内嵌正式 Vue；运行服务器自身不需要 Node、Tauri、GTK 或 WebKitGTK。机器人及插件仍需各自的已验证运行时，不包含在此试验包中。

## 构建和核对

在匹配架构的普通用户 Linux runner 构建 `x86_64-unknown-linux-gnu` 或 `aarch64-unknown-linux-gnu`。准备锁定的 Rust 工具链、Python 3.13、`readelf` 和 `ldd`；不使用 Docker 或 WSL 作为原生证据。从仓库根运行：

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm build
cargo build --locked --release -p tsukimi-server --no-default-features --features headless --target "$target"
binary="target/$target/release/tsukimi-server"
python -B -X utf8 tests/phase01/headless_deps.py --bin "$binary"
python -B -X utf8 tests/phase07/headless_smoke.py --server "$binary"
python -B -X utf8 scripts/package_headless.py --bin "$binary" --target "$target" --output "$new_output"
```

`$new_output` 应是由当前用户控制的尚不存在的目录。打包产生按版本、目标命名的 `.tar.gz`、SHA-256 和 `image-audit.json`。归档只含单一 ELF、用户级 unit 示例及使用与验签说明。SHA-256 用于检查字节完整性，不能代替签名或发行身份。`image-audit.json` 报告实际 ELF 机器类型、动态解释器、直接共享库和出现的最高 `GLIBC_*` 符号需求；只有在对应目标系统实跑后才声明支持，数值不等于跨发行版的兼容保证。

musl 的 x64/ARM64 原生 CI 检查独立于上述 GNU 试验打包。Rust 的 target 标准库不包含 `ring` 或 SQLx bundled SQLite 所需的目标 C 编译器和 libc。原生 runner 使用 `musl-gcc`，设置目标专属的 `CC_x86_64_unknown_linux_musl` / `CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER`（ARM64 替换为 `aarch64` / `AARCH64`），并使用 `headless_deps.py --target "$target" --bin "$binary"` 验证没有 ELF 解释器或共享库依赖，再运行独立冒烟。Windows 交叉编译亦须有对应的 C 编译器、汇编器、sysroot 和链接器；不使用 MSVC 代替 musl。此 CI 配方未执行前，不承诺 musl 可用或出包。

手动触发的 Headless CI 基础流程在匹配的原生 runner 上运行构建、CLI 验签测试、独立运行、依赖检查及打包。流水线输出是 **未签名的 CI 测试制品**；不会创建外部 release。Cargo 许可元数据清单不是审核过的 NOTICE 或 SBOM，不构成再发行授权。未配置生产签名身份、未审三方许可、未验证发行版基线时不要公开分发。

## 普通用户回环部署

先在私有数据目录独立运行，确认该根未被另一个 owner 使用：

```sh
./tsukimi-server --host 127.0.0.1 --port 17321 --data-dir "$HOME/.local/state/tsukimi"
```

浏览器在本机使用 `http://127.0.0.1:17321`；复制启动终端显示的一次性设置代码，在网页设置管理员密码（15 分钟有效、仅用一次）。已有管理员时不再显示代码；未完成设置而过期时重启服务生成新代码。后台服务或两个输出流都重定向时，代码仍从私有数据根的 `bootstrap.secret` 读取。保留数据目录的当前用户权限，不共享引导凭证，不使用匿名公网监听、外部路径预览或跳过证书验证。若后续获授权配置 HTTPS，使用 `--https-origin` 的精确规范 authority，并在私有数据根提供 `tls-chain.pem` 和 `tls-key.pem`；TLS 与远端权限另按当前安全文档验收。此示例始终保持回环。

随包的用户级 `tsukimi-server.service` 只是参考文件；它假定验证过的 ELF 由操作者置入 `~/.local/lib/tsukimi/`，并用 `StateDirectory` 创建当前用户状态根。仅在审阅后放置于 `~/.config/systemd/user/` 并自行决定是否用 `systemctl --user` 启停；不需要 root，不注册系统服务，不启用 linger，不自动安装依赖。普通用户前台运行仍是首选的冒烟方式。卸载二进制或 unit 不应删除状态根、实例或备份。

对于手动签名更新，按随包的 `manager-updates.md`（[仓库源文件](../manager-updates.md)）检查制品、当前安装版本和可信发布下限。安装、备份、停机与数据迁移是独立的显式步骤；不要把 unsigned 测试包当正式更新。
