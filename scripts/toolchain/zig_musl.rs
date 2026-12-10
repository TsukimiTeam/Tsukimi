use std::{env, io, path::Path, process::Command};

fn main() -> io::Result<()> {
    let program = env::current_exe()?;
    let zig = env::var_os("TSUKIMI_MUSL_ZIG")
        .filter(|path| Path::new(path).is_absolute())
        .ok_or_else(|| io::Error::other("Select the pinned Zig executable"))?;
    let mut command = Command::new(zig);
    match program.file_name().and_then(|name| name.to_str()) {
        Some("zig-musl-cc.exe") => command.args(["cc", "-target", "x86_64-linux-musl"]),
        Some("zig-musl-ar.exe") => command.arg("ar"),
        _ => return Err(io::Error::other("Unexpected tool invocation")),
    };
    command.args(
        env::args_os()
            .skip(1)
            .filter(|flag| flag != "--target=x86_64-unknown-linux-musl"),
    );
    std::process::exit(command.status()?.code().unwrap_or(1));
}
