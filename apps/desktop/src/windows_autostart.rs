use std::{
    ffi::OsStr,
    io,
    os::windows::fs::MetadataExt,
    path::Path,
    ptr::{null, null_mut},
};

use serde_json::{Value, json};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, HWND},
    Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW,
    },
    UI::WindowsAndMessaging::{IDNO, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_YESNO, MessageBoxW},
};

use crate::{shell::ShellAction, windows_shell::DirectoryPin};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENTRY: &str = "Tsukimi.Manager";
const UNAVAILABLE: &str = "DESKTOP_AUTOSTART_UNAVAILABLE";

struct RunKey(HKEY);

impl Drop for RunKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn startup_command(path: &Path) -> Option<Vec<u16>> {
    let text = path.to_str()?;
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    if !Path::new(text).is_absolute()
        || text.starts_with(r"\\")
        || text.contains(['"', '\0', '%'])
        || text.chars().any(char::is_control)
    {
        return None;
    }
    let command = wide(&format!("\"{text}\""));
    (command.len() <= 260).then_some(command)
}

fn registered_command(launcher: Option<&Path>) -> Option<(DirectoryPin, Vec<u16>)> {
    let exe = match launcher {
        Some(path) => path.to_owned(),
        None => std::env::current_exe().ok()?,
    };
    let parent = exe.parent()?;
    let pin = DirectoryPin::open(parent).ok()?;
    if !exe
        .file_name()?
        .eq_ignore_ascii_case(OsStr::new(concat!(env!("CARGO_BIN_NAME"), ".exe")))
        || !matches!(std::fs::symlink_metadata(parent.join("tsukimi.portable")), Err(error) if error.kind() == io::ErrorKind::NotFound)
    {
        return None;
    }
    let file = std::fs::symlink_metadata(&exe).ok()?;
    if !file.is_file() || file.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return None;
    }
    Some((pin, startup_command(&exe)?))
}

pub(crate) fn supported(launcher: Option<&Path>) -> bool {
    registered_command(launcher).is_some()
}

fn status(expected: &[u16]) -> Result<&'static str, &'static str> {
    let mut key = null_mut();
    match unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
    } {
        ERROR_FILE_NOT_FOUND => Ok("off"),
        ERROR_SUCCESS => read_status(&RunKey(key), expected),
        _ => Err(UNAVAILABLE),
    }
}

fn read_status(key: &RunKey, expected: &[u16]) -> Result<&'static str, &'static str> {
    let mut found = [0u16; 260];
    let mut bytes = size_of_val(&found) as u32;
    let mut kind = 0;
    match unsafe {
        RegQueryValueExW(
            key.0,
            wide(ENTRY).as_ptr(),
            null(),
            &mut kind,
            found.as_mut_ptr().cast(),
            &mut bytes,
        )
    } {
        ERROR_FILE_NOT_FOUND => Ok("off"),
        ERROR_SUCCESS
            if kind == REG_SZ
                && bytes as usize == size_of_val(expected)
                && found.get(..expected.len()) == Some(expected) =>
        {
            Ok("configured")
        }
        ERROR_SUCCESS | ERROR_MORE_DATA => Ok("conflict"),
        _ => Err(UNAVAILABLE),
    }
}

fn confirm(parent: HWND, enabled: bool) -> Result<bool, &'static str> {
    let prompt = if enabled {
        "允许 Tsukimi 在当前用户下次登录 Windows 时自动打开吗？\nOpen Tsukimi automatically when this user signs in to Windows?"
    } else {
        "移除当前用户的 Tsukimi 自动启动项吗？\nRemove the Tsukimi startup entry for this Windows user?"
    };
    let answer = unsafe {
        MessageBoxW(
            parent,
            wide(prompt).as_ptr(),
            wide("Tsukimi").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        )
    };
    match answer {
        IDYES => Ok(true),
        IDNO => Ok(false),
        _ => Err(UNAVAILABLE),
    }
}

pub(crate) fn request(
    parent: HWND,
    action: ShellAction,
    launcher: Option<&Path>,
) -> Result<Value, &'static str> {
    let (_pin, command) = registered_command(launcher).ok_or("DESKTOP_AUTOSTART_UNSUPPORTED")?;
    let current = status(&command)?;
    let ShellAction::SetAutostart { enabled } = action else {
        return Ok(json!(current));
    };
    if current == "conflict" {
        return Err("DESKTOP_AUTOSTART_CONFLICT");
    }
    if enabled == (current == "configured") || !confirm(parent, enabled)? {
        return Ok(json!(current));
    }
    let mut key = null_mut();
    let result = unsafe {
        if enabled {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                null(),
                &mut key,
                null_mut(),
            )
        } else {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                0,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                &mut key,
            )
        }
    };
    if result != ERROR_SUCCESS {
        return Err(UNAVAILABLE);
    }
    let key = RunKey(key);
    if read_status(&key, &command)? != current {
        return Err("DESKTOP_AUTOSTART_CONFLICT");
    }
    let entry = wide(ENTRY);
    let result = unsafe {
        if enabled {
            RegSetValueExW(
                key.0,
                entry.as_ptr(),
                0,
                REG_SZ,
                command.as_ptr().cast(),
                size_of_val(command.as_slice()) as u32,
            )
        } else {
            RegDeleteValueW(key.0, entry.as_ptr())
        }
    };
    if result != ERROR_SUCCESS {
        return Err(UNAVAILABLE);
    }
    Ok(json!(read_status(&key, &command)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_unicode_executable_has_no_arguments_or_expansion() {
        let path = Path::new(r"\\?\D:\程序 目录\tsukimi-desktop.exe");
        assert_eq!(
            startup_command(path),
            Some(wide(r#""D:\程序 目录\tsukimi-desktop.exe""#))
        );
        for path in [
            r"C:\%windir%\wrong.exe",
            r"\\server\share\wrong.exe",
            "relative.exe",
        ] {
            assert!(startup_command(Path::new(path)).is_none());
        }
        assert!(
            startup_command(Path::new(&format!(
                "C:\\{}\\too-long.exe",
                "长".repeat(260)
            )))
            .is_none()
        );
    }
}
