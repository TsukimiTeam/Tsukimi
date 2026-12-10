use std::{
    io,
    mem::size_of,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Deserialize;
use tauri::{Manager, WebviewWindow};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Shell::{
            NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIIF_RESPECT_QUIET_TIME, NIM_ADD,
            NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{IDI_APPLICATION, LoadIconW},
    },
};

const NOTIFICATION_ID: u32 = 0x5453;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Notice {
    Test,
    TaskFailed,
    InstanceFailed,
}

#[derive(Default)]
pub(crate) struct Notifications {
    last: Mutex<Option<Instant>>,
}

impl Notifications {
    pub(crate) fn notify(window: &WebviewWindow, notice: Notice) -> io::Result<bool> {
        let handle = window.hwnd().map_err(io::Error::other)?;
        let sent = window
            .state::<crate::DesktopState>()
            .notifications
            .send(handle.0, notice)?;
        if sent {
            let window = window.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(12)).await;
                let target = window.clone();
                let _ = window.run_on_main_thread(move || {
                    if let Ok(handle) = target.hwnd()
                        && target
                            .state::<crate::DesktopState>()
                            .notifications
                            .last
                            .lock()
                            .is_ok_and(|last| {
                                last.is_some_and(|sent| sent.elapsed() >= Duration::from_secs(12))
                            })
                    {
                        Self::remove(handle.0);
                    }
                });
            });
        }
        Ok(sent)
    }

    fn send(&self, window: HWND, notice: Notice) -> io::Result<bool> {
        let mut last = self
            .last
            .lock()
            .map_err(|_| io::Error::other("Notification state is unavailable"))?;
        if last.is_some_and(|sent| sent.elapsed() < Duration::from_secs(15)) {
            return Ok(false);
        }
        let body = match notice {
            Notice::Test => "月见通知已启用 · Tsukimi notifications are enabled",
            Notice::TaskFailed => {
                "任务未完成，请查看任务列表 · A task failed. Open Tasks for details."
            }
            Notice::InstanceFailed => "实例需要处理，请查看实例状态 · An instance needs attention.",
        };
        let mut data = notification_data(window);
        unsafe {
            data.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        }
        if data.hIcon.is_null() {
            return Err(io::Error::last_os_error());
        }
        data.uFlags = NIF_ICON | NIF_TIP;
        write_text(&mut data.szTip, "Tsukimi（月见）");
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        write_text(&mut data.szInfoTitle, "Tsukimi（月见）");
        write_text(&mut data.szInfo, body);
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } == 0 {
            if added != 0 {
                Self::remove(window);
            }
            return Err(io::Error::other("Windows did not accept the notification"));
        }
        *last = Some(Instant::now());
        Ok(true)
    }

    pub(crate) fn remove(window: HWND) {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &notification_data(window)) };
    }
}

fn notification_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: NOTIFICATION_ID,
        ..NOTIFYICONDATAW::default()
    }
}

fn write_text<const LENGTH: usize>(target: &mut [u16; LENGTH], text: &str) {
    for (slot, unit) in target.iter_mut().take(LENGTH - 1).zip(text.encode_utf16()) {
        *slot = unit;
    }
}
