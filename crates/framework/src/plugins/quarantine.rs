use super::*;

/// A single filesystem observation. Only independent directories and single scripts can move.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub path: String,
    pub repository: Option<String>,
    pub commit: Option<String>,
    pub sha256: Option<String>,
    unit: Option<String>,
    directory: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ticket {
    pub original: String,
    pub retained: String,
    project: String,
    identity: String,
    digest: String,
    directory: bool,
    commit: Option<String>,
    repository: Option<String>,
}

pub fn candidates(
    project: &ProjectRoot,
    files: bool,
    cancel: &CancellationToken,
) -> Result<Vec<Candidate>> {
    let mut out = Vec::new();
    let Some(loader) = open_directory(project, "plugins")? else {
        return Ok(out);
    };
    let mut remaining = MAX_PLUGIN_BYTES;
    for item in loader.list("", MAX_PLUGIN_ENTRIES)? {
        check_cancellation(cancel)?;
        let path = format!("plugins/{}", item.name);
        if item.kind == "directory" {
            let dir = project.subdirectory(&path)?;
            if let Ok((_, pin)) = read_head(&dir) {
                out.push(Candidate {
                    path: path.clone(),
                    repository: read_repository(&dir),
                    commit: Some(pin),
                    sha256: None,
                    unit: Some(path.clone()),
                    directory: true,
                });
            }
            if files {
                let entries = dir.list("", MAX_PLUGIN_ENTRIES)?;
                let single = entries.len() == 1
                    || entries.len() == 2
                        && entries
                            .iter()
                            .any(|e| e.name == ".tsukimi-javascript.json" && e.kind == "file");
                for file in entries
                    .iter()
                    .filter(|f| f.kind == "file" && f.name.to_ascii_lowercase().ends_with(".js"))
                {
                    push_script(
                        project,
                        format!("{path}/{}", file.name),
                        single.then(|| path.clone()),
                        true,
                        &mut remaining,
                        &mut out,
                    )?;
                }
            }
        } else if files && item.kind == "file" && item.name.to_ascii_lowercase().ends_with(".js") {
            push_script(
                project,
                path.clone(),
                Some(path),
                false,
                &mut remaining,
                &mut out,
            )?;
        }
        if out.len() > MAX_PLUGIN_ENTRIES {
            return Err(limit_error());
        }
    }
    project.ensure_current()?;
    Ok(out)
}

fn push_script(
    project: &ProjectRoot,
    path: String,
    unit: Option<String>,
    directory: bool,
    remaining: &mut u64,
    out: &mut Vec<Candidate>,
) -> Result<()> {
    let bytes = project.read_bytes(&path, (*remaining).min(MAX_FILE_BYTES))?;
    *remaining -= bytes.len() as u64;
    out.push(Candidate {
        path,
        repository: None,
        commit: None,
        sha256: Some(hex::encode(Sha256::digest(bytes))),
        unit,
        directory,
    });
    Ok(())
}

pub async fn prepare(
    project: &ProjectRoot,
    candidate: &Candidate,
    id: &str,
    git: Option<&GitExecutable>,
    cancel: &CancellationToken,
) -> Result<Option<Ticket>> {
    let Some(unit) = candidate.unit.as_ref() else {
        return Ok(None);
    };
    if !mutation_available() || !valid_hex(id, 64) {
        return Ok(None);
    }
    let retained = format!("{STORE}/quarantine/{id}");
    let (identity, digest) = if candidate.directory {
        let dir = project.subdirectory(unit)?;
        if let Some(pin) = candidate.commit.as_deref() {
            let Some(git) = git else { return Ok(None) };
            let status = crate::git::inspect_git_status(&dir, git, cancel, true).await?;
            if status.dirty || status.commit != pin || read_repository(&dir) != candidate.repository
            {
                return Ok(None);
            }
            if let Some(marker) = read_record::<Generation>(&dir, SOURCE_RECORD)?
                && (marker.identity != dir.identity()
                    || marker.commit != pin
                    || marker.clean_sha256 != scan_worktree(&dir, cancel)?)
            {
                return Ok(None);
            }
        } else {
            let name = candidate.path.rsplit('/').next().ok_or_else(changed)?;
            let files = dir.list("", MAX_PLUGIN_ENTRIES)?;
            if files
                .iter()
                .any(|e| e.kind != "file" || e.name != name && e.name != ".tsukimi-javascript.json")
            {
                return Ok(None);
            }
            let Some(hash) = candidate.sha256.as_deref() else {
                return Ok(None);
            };
            let _file = dir.hold_digest(name, hash)?;
            if files.iter().any(|e| e.name == ".tsukimi-javascript.json") {
                let marker: javascript::ScriptSource =
                    required_record(&dir, ".tsukimi-javascript.json")?;
                if marker.sha256 != hash || marker.filename != name {
                    return Ok(None);
                }
            }
        }
        (dir.identity().to_owned(), scan_worktree(&dir, cancel)?)
    } else {
        let hash = candidate.sha256.as_ref().ok_or_else(changed)?;
        let _file = project.hold_digest(unit, hash)?;
        (String::new(), hash.clone())
    };
    let store = ensure_store(project)?;
    open_or_create_directory(&store, "quarantine")?;
    Ok(Some(Ticket {
        project: project.identity().into(),
        original: unit.clone(),
        retained,
        identity,
        digest,
        directory: candidate.directory,
        commit: candidate.commit.clone(),
        repository: candidate.repository.clone(),
    }))
}

impl Ticket {
    fn verify(&self, project: &ProjectRoot, path: &str, cancel: &CancellationToken) -> Result<()> {
        if self.directory {
            let dir = project.subdirectory(path)?;
            if dir.identity() != self.identity
                || scan_worktree(&dir, cancel)? != self.digest
                || self.commit.as_ref().is_some_and(|pin| {
                    read_head(&dir).ok().as_ref().map(|h| &h.1) != Some(pin)
                        || read_repository(&dir) != self.repository
                })
            {
                return Err(changed());
            }
        } else {
            project.hold_digest(path, &self.digest)?;
        }
        Ok(())
    }

    pub fn landed(
        &self,
        project: &ProjectRoot,
        restore: bool,
        cancel: &CancellationToken,
    ) -> Result<bool> {
        if project.identity() != self.project {
            return Err(changed());
        }
        let destination = if restore {
            &self.original
        } else {
            &self.retained
        };
        let source = if restore {
            &self.retained
        } else {
            &self.original
        };
        if !path_absent(project, source)? || path_absent(project, destination)? {
            return Ok(false);
        }
        self.verify(project, destination, cancel)?;
        Ok(true)
    }

    /// Hash the same loader-visible scripts when reviewing a retained unit for restoration.
    pub fn retained_hashes(
        &self,
        project: &ProjectRoot,
        cancel: &CancellationToken,
    ) -> Result<Vec<String>> {
        self.verify(project, &self.retained, cancel)?;
        if !self.directory {
            return Ok(vec![self.digest.clone()]);
        }
        let dir = project.subdirectory(&self.retained)?;
        let mut remaining = MAX_PLUGIN_BYTES;
        let mut hashes = Vec::new();
        for entry in dir.list("", MAX_PLUGIN_ENTRIES)? {
            check_cancellation(cancel)?;
            if entry.kind == "file" && entry.name.to_ascii_lowercase().ends_with(".js") {
                let bytes = dir.read_bytes(&entry.name, remaining.min(MAX_FILE_BYTES))?;
                remaining -= bytes.len() as u64;
                hashes.push(hex::encode(Sha256::digest(bytes)));
            }
        }
        Ok(hashes)
    }

    /// Replays only the same move after an interruption. The destination is always exclusive.
    pub fn apply(
        &self,
        project: &ProjectRoot,
        restore: bool,
        cancel: &CancellationToken,
    ) -> Result<()> {
        project.ensure_current()?;
        if project.identity() != self.project
            || !self.original.starts_with("plugins/")
            || !self
                .retained
                .strip_prefix(".tsukimi-plugins/quarantine/")
                .is_some_and(|id| valid_hex(id, 64))
        {
            return Err(changed());
        }
        let (from, to) = if restore {
            (&self.retained, &self.original)
        } else {
            (&self.original, &self.retained)
        };
        if path_absent(project, from)? {
            return self.verify(project, to, cancel);
        }
        if !path_absent(project, to)? {
            return Err(occupied());
        }
        self.verify(project, from, cancel)?;
        check_cancellation(cancel)?;
        if self.directory {
            project.move_directory(from, &self.identity, project, to)?;
            return self.verify(project, to, cancel);
        }
        #[cfg(windows)]
        {
            project.move_verified_file(from, to, &self.digest)
        }
        #[cfg(not(windows))]
        {
            Err(FrameworkError::new(
                "PLUGIN_PLATFORM_UNVERIFIED",
                "Single file quarantine requires verified file moves",
            ))
        }
    }
}
