use std::{
    io::{self, IsTerminal, Write},
    path::Path,
};

/// Deliberately has no Debug/Serialize implementation and is consumed after display.
pub(super) struct SetupCode(String);

impl SetupCode {
    pub(super) fn new(token: String) -> Self {
        Self(token)
    }

    pub(super) fn announce(self, origin: &str, root: &Path) -> io::Result<()> {
        let stdout = io::stdout();
        let stderr = io::stderr();
        if stdout.is_terminal() {
            self.write(&mut stdout.lock(), true, origin, root)
        } else {
            self.write(&mut stderr.lock(), stderr.is_terminal(), origin, root)
        }
    }

    pub(super) fn write(
        self,
        output: &mut impl Write,
        terminal: bool,
        origin: &str,
        root: &Path,
    ) -> io::Result<()> {
        writeln!(
            output,
            "\nTsukimi（月见）Web 首次设置 / First-time Web setup"
        )?;
        writeln!(output, "打开 / Open: {origin}")?;
        if terminal {
            writeln!(output, "一次性代码 / One-time setup code: {}", self.0)?;
            writeln!(
                output,
                "在网页中输入此代码并设置管理员密码。15 分钟内有效，仅可使用一次。"
            )?;
            writeln!(
                output,
                "Enter this code in the Web setup form and choose an administrator password. Valid for 15 minutes, single use."
            )?;
            writeln!(
                output,
                "未完成设置时，重启服务会生成新代码。 / Restart to generate a new code if setup is still incomplete."
            )?;
        } else {
            writeln!(
                output,
                "输出已重定向，代码不会写入日志。 / Output is redirected; the code is not printed to logs."
            )?;
            writeln!(
                output,
                "请从交互式终端启动，或读取私有文件 / Start in an interactive terminal or read the private file: {}",
                root.join("bootstrap.secret").display()
            )?;
        }
        output.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirected_output_never_contains_the_code() {
        let mut output = Vec::new();
        SetupCode::new("isolated-fixture-code".into())
            .write(
                &mut output,
                false,
                "http://127.0.0.1:17321",
                Path::new("private-fixture"),
            )
            .unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(!text.contains("isolated-fixture-code"));
        assert!(text.contains("bootstrap.secret"));
        assert!(text.contains("interactive terminal"));
    }
}
