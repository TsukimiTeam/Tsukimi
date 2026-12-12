//! Local, explicitly selected runtimes for importing and launching existing projects.
use std::path::PathBuf;

use sqlx::{Row, SqliteConnection};
use tsukimi_runtime::{CancellationToken, ExternalFile, Installed, Provider};

use crate::{CoreError, Engine, Result, instances::managed_runtime};

#[derive(Clone)]
pub(crate) struct SelectedRuntime {
    pub id: String,
    pub version: String,
    managed: Option<Installed>,
    provider: Provider,
    path: PathBuf,
}

pub(crate) struct ResolvedRuntime {
    pub path: PathBuf,
    _held: Option<ExternalFile>,
}

impl SelectedRuntime {
    pub fn is_managed(&self) -> bool {
        self.managed.is_some()
    }
}

pub(crate) async fn selected_runtime(
    connection: &mut SqliteConnection,
    id: &str,
    provider: &str,
) -> Result<SelectedRuntime> {
    // Other actions retain their dedicated managed runtime requirements.
    let kind = match provider {
        "git" => Provider::Git,
        "node" => Provider::Node,
        "pnpm" => Provider::Pnpm,
        "browser" => Provider::Browser,
        _ => return Err(CoreError::invalid("Unsupported external launch provider")),
    };
    let row = sqlx::query(
        "SELECT ownership,version,location,health FROM runtime_inventory WHERE id=? AND provider=?",
    )
    .bind(id)
    .bind(provider)
    .fetch_optional(&mut *connection)
    .await?
    .ok_or_else(|| {
        CoreError::new(
            "RUNTIME_BINDING_REQUIRED",
            "Select a verified runtime of the requested provider",
            422,
        )
    })?;
    let managed = if row.get::<&str, _>("ownership") == "managed" {
        Some(managed_runtime(connection, id, provider).await?)
    } else {
        let healthy = row
            .get::<Option<String>, _>("health")
            .and_then(|value| serde_json::from_str::<serde_json::Value>(&value).ok())
            .is_some_and(|value| value["healthy"] == true && value["provider"] == provider);
        if !healthy {
            return Err(CoreError::new(
                "RUNTIME_NOT_HEALTHY",
                "Validate the selected runtime before using it",
                422,
            ));
        }
        None
    };
    Ok(SelectedRuntime {
        id: id.into(),
        version: row.get("version"),
        managed,
        provider: kind,
        path: PathBuf::from(row.get::<String, _>("location")),
    })
}

pub(crate) async fn bound_selected(
    connection: &mut SqliteConnection,
    id: &str,
    provider: &str,
    required: bool,
) -> Result<Option<SelectedRuntime>> {
    let runtime = sqlx::query_scalar::<_, String>("SELECT runtime_id FROM runtime_bindings WHERE provider=? AND scope IN (?, '') ORDER BY scope='' LIMIT 1")
        .bind(provider).bind(id).fetch_optional(&mut *connection).await?;
    match runtime {
        Some(runtime) => Ok(Some(
            selected_runtime(connection, &runtime, provider).await?,
        )),
        None if required => Err(CoreError::new(
            "RUNTIME_BINDING_REQUIRED",
            "Select a healthy Node runtime in the instance settings before starting",
            422,
        )),
        None => Ok(None),
    }
}

impl Engine {
    pub(crate) async fn resolve_selected(
        &self,
        runtime: SelectedRuntime,
        entry: &'static str,
        cancellation: CancellationToken,
    ) -> Result<ResolvedRuntime> {
        self.resolve_selected_with_node(runtime, entry, None, cancellation)
            .await
    }

    pub(crate) async fn resolve_selected_with_node(
        &self,
        runtime: SelectedRuntime,
        entry: &'static str,
        node_dependency: Option<&std::path::Path>,
        cancellation: CancellationToken,
    ) -> Result<ResolvedRuntime> {
        if let Some(installed) = runtime.managed {
            return Ok(ResolvedRuntime {
                path: self.resolve_managed(installed, entry, cancellation).await?,
                _held: None,
            });
        }
        let held = tsukimi_runtime::external_file(&runtime.path)?;
        let report = tsukimi_runtime::health_external(
            runtime.provider,
            &runtime.path,
            node_dependency,
            cancellation,
        )
        .await?;
        if !report.healthy || report.observed_version != runtime.version {
            return Err(CoreError::new(
                "RUNTIME_NOT_HEALTHY",
                "The external runtime changed; validate and register it again before use",
                422,
            ));
        }
        Ok(ResolvedRuntime {
            path: runtime.path,
            _held: Some(held),
        })
    }
}
