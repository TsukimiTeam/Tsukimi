use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{Manager, WebviewWindow};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CloseBehavior {
    #[default]
    Tray,
    KeepDaemon,
    StopOwner,
}

#[derive(Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum ShellAction {
    Capabilities,
    StoragePaths,
    PickDirectory,
    PickFile,
    GetCloseBehavior,
    SetCloseBehavior {
        behavior: CloseBehavior,
    },
    GetAutostart,
    SetAutostart {
        enabled: bool,
    },
    UpdateStatus,
    UpdateCheck,
    UpdateCancel,
    UpdateApply {
        revision: String,
        confirmed: bool,
    },
    UpdateUiReady,
    #[cfg(windows)]
    Notify {
        notice: crate::windows_notifications::Notice,
    },
    OpenProject {
        instance_id: String,
    },
    OpenLogs,
}

#[tauri::command]
pub(crate) async fn desktop_request(
    window: WebviewWindow,
    action: ShellAction,
) -> Result<Value, &'static str> {
    if window.label() != "main" {
        return Err("LOCAL_WINDOW_NOT_AUTHORIZED");
    }
    if matches!(action, ShellAction::StoragePaths) {
        let state = window.state::<crate::DesktopState>();
        return Ok(storage_paths(&state.root));
    }
    if matches!(action, ShellAction::Capabilities) {
        #[cfg(windows)]
        let autostart = {
            let state = window.state::<crate::DesktopState>();
            state.default_startup_profile
                && crate::windows_autostart::supported(
                    state
                        .updater
                        .as_ref()
                        .map(crate::desktop_update::Updater::launcher),
                )
        };
        #[cfg(not(windows))]
        let autostart = false;
        return Ok(
            json!({"nativeDialogs":cfg!(windows),"openDirectories":cfg!(windows),"closePreferences":cfg!(windows),"autostart":autostart,"notifications":cfg!(windows),"storagePaths":true}),
        );
    }
    #[cfg(windows)]
    return native_action(window, action).await;
    #[cfg(not(windows))]
    {
        let _ = window.app_handle();
        let _ = match action {
            ShellAction::SetCloseBehavior { behavior } => Some(json!(behavior)),
            ShellAction::SetAutostart { enabled } => Some(json!(enabled)),
            ShellAction::OpenProject { instance_id } => Some(json!(instance_id)),
            ShellAction::UpdateApply {
                revision,
                confirmed,
            } => Some(json!([revision, confirmed])),
            _ => None,
        };
        Err("DESKTOP_SHELL_UNSUPPORTED")
    }
}

// Defaults use the actual startup directory, not saved preferences.
// Reading them does not create directories or migrate data.
fn storage_paths(root: &std::path::Path) -> Value {
    json!({
        "dataRoot": root,
        "runtimeRoot": root.join("runtimes"),
        "projectRoot": root.join("instances"),
    })
}

#[cfg(windows)]
async fn native_action(window: WebviewWindow, action: ShellAction) -> Result<Value, &'static str> {
    use std::{path::PathBuf, sync::atomic::Ordering};
    use tsukimi_local::LocalRequest;

    use crate::{DesktopState, windows_autostart, windows_shell};

    let state = window.state::<DesktopState>();
    match &action {
        ShellAction::UpdateUiReady => {
            if !state.update_probe {
                return Ok(Value::Null);
            }
            let response = tsukimi_local::request(&state.root, crate::desktop_update::health())
                .await
                .map_err(|_| "DESKTOP_UPDATE_PROBE_FAILED")?;
            if response.status != 200 {
                return Err("DESKTOP_UPDATE_PROBE_FAILED");
            }
            crate::desktop_update::probe_ready(&state.root, &response.body)?;
            window.app_handle().exit(0);
            return Ok(Value::Null);
        }
        ShellAction::UpdateStatus | ShellAction::UpdateCheck => {
            let updater = state
                .updater
                .as_ref()
                .ok_or("DESKTOP_UPDATE_CHANNEL_UNCONFIGURED")?;
            let result = if matches!(action, ShellAction::UpdateStatus) {
                updater.status()?
            } else {
                updater.check().await?
            };
            return serde_json::to_value(result).map_err(|_| "DESKTOP_UPDATE_STATUS_UNAVAILABLE");
        }
        ShellAction::UpdateCancel => {
            state
                .updater
                .as_ref()
                .ok_or("DESKTOP_UPDATE_CHANNEL_UNCONFIGURED")?
                .cancel()?;
            return Ok(Value::Null);
        }
        ShellAction::UpdateApply {
            revision,
            confirmed,
        } => {
            let updater = state
                .updater
                .as_ref()
                .ok_or("DESKTOP_UPDATE_CHANNEL_UNCONFIGURED")?;
            if state.stopping.swap(true, Ordering::AcqRel) {
                return Err("DESKTOP_UPDATE_BUSY");
            }
            if let Err(error) = updater.begin(revision, *confirmed) {
                state.stopping.store(false, Ordering::Release);
                return Err(error);
            }
            let _ = state.stop_item.set_enabled(false);
            let _ = state.quit_item.set_enabled(false);
            let application = window.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = application.state::<DesktopState>();
                if let Some(updater) = &state.updater
                    && updater.apply().await.is_ok()
                {
                    application.exit(0);
                } else {
                    crate::finish_stop_attempt(&application, None);
                }
            });
            return Ok(Value::Null);
        }
        _ => {}
    }
    let path = match &action {
        ShellAction::OpenProject { instance_id } => {
            if instance_id.len() != 32 || !instance_id.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return Err("DESKTOP_INVALID_INSTANCE");
            }
            let reply = tsukimi_local::request(
                &state.root,
                LocalRequest {
                    method: "GET".into(),
                    path: format!("/api/v1/instances/{instance_id}"),
                    body: None,
                    idempotency_key: None,
                },
            )
            .await
            .map_err(|_| "LOCAL_API_UNAVAILABLE")?;
            let path = reply
                .body
                .get("projectPath")
                .and_then(Value::as_str)
                .filter(|_| reply.status == 200)
                .ok_or("DESKTOP_PROJECT_UNAVAILABLE")?;
            Some(PathBuf::from(path))
        }
        ShellAction::OpenLogs => Some(state.root.join("logs")),
        _ => None,
    };
    let target = window.clone();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    window
        .run_on_main_thread(move || {
            let state = target.state::<DesktopState>();
            let response = (|| {
                let parent = target.hwnd().map_err(|_| "NATIVE_WINDOW_UNAVAILABLE")?;
                match action {
                    ShellAction::PickDirectory | ShellAction::PickFile => {
                        if state.picking.swap(true, Ordering::AcqRel) {
                            return Err("DESKTOP_PICKER_BUSY");
                        }
                        let result = windows_shell::pick_path(
                            parent.0,
                            matches!(action, ShellAction::PickDirectory),
                        );
                        state.picking.store(false, Ordering::Release);
                        result
                            .map(|path| json!(path))
                            .map_err(|_| "DESKTOP_PICKER_FAILED")
                    }
                    ShellAction::OpenProject { .. } | ShellAction::OpenLogs => {
                        windows_shell::open_data_directory(
                            parent.0,
                            &path.ok_or("DESKTOP_DIRECTORY_UNAVAILABLE")?,
                        )
                        .map_err(|_| "DESKTOP_DIRECTORY_UNAVAILABLE")?;
                        Ok(Value::Null)
                    }
                    ShellAction::GetCloseBehavior => Ok(json!(
                        *state
                            .close_behavior
                            .lock()
                            .map_err(|_| "DESKTOP_PREFERENCES_UNAVAILABLE")?
                    )),
                    ShellAction::SetCloseBehavior { behavior } => {
                        let mut preference = state
                            .close_behavior
                            .lock()
                            .map_err(|_| "DESKTOP_PREFERENCES_UNAVAILABLE")?;
                        windows_shell::save_close_behavior(&state.root, behavior)
                            .map_err(|_| "DESKTOP_PREFERENCES_UNAVAILABLE")?;
                        *preference = behavior;
                        Ok(json!(behavior))
                    }
                    ShellAction::GetAutostart | ShellAction::SetAutostart { .. } => {
                        if !state.default_startup_profile {
                            return Err("DESKTOP_AUTOSTART_UNSUPPORTED");
                        }
                        windows_autostart::request(
                            parent.0,
                            action,
                            state
                                .updater
                                .as_ref()
                                .map(crate::desktop_update::Updater::launcher),
                        )
                    }
                    ShellAction::Notify { notice } => {
                        crate::windows_notifications::Notifications::notify(&target, notice)
                            .map(|sent| json!(sent))
                            .map_err(|_| "DESKTOP_NOTIFY_FAILED")
                    }
                    ShellAction::Capabilities
                    | ShellAction::StoragePaths
                    | ShellAction::UpdateStatus
                    | ShellAction::UpdateCheck
                    | ShellAction::UpdateCancel
                    | ShellAction::UpdateApply { .. }
                    | ShellAction::UpdateUiReady => Err("DESKTOP_INVALID_OPERATION"),
                }
            })();
            let _ = sender.send(response);
        })
        .map_err(|_| "NATIVE_WINDOW_UNAVAILABLE")?;
    receiver.await.map_err(|_| "NATIVE_WINDOW_UNAVAILABLE")?
}
