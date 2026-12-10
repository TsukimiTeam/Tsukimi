use crate::{Coordinate, Mode, Registry, RegistryPlugin, hex_id};
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Proof {
    pub repository_id: Option<String>,
    pub owner_id: Option<String>,
    pub pin: Option<String>,
    pub branch: Option<String>,
    pub tag: bool,
    pub path: Option<String>,
    pub sha256: Option<String>,
    pub proven_ancestors: Vec<String>,
    pub proven_descendants: Vec<String>,
    pub relayed_file: bool,
    pub fresh: bool,
    pub dirty: bool,
    pub remote_member: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub state: &'static str,
    pub mode: Option<Mode>,
    pub record_id: Option<String>,
}
impl Decision {
    pub fn state(state: &'static str) -> Self {
        Self {
            state,
            mode: None,
            record_id: None,
        }
    }
}
pub fn evaluate(manifest: &Registry, target: &Coordinate, proof: &Proof, now: i64) -> Decision {
    let Some(entry) = entry_for(manifest, target, proof) else {
        return Decision::state("unverified");
    };
    let Some(source) = entry.source_for(target) else {
        return Decision::state("unverified");
    };
    if source
        .coordinate(entry.javascript)
        .is_none_or(|origin| !origin.same_host(target))
    {
        return Decision::state("unverified");
    }
    let records: Vec<_> = manifest
        .records
        .iter()
        .filter(|record| {
            record.plugin == entry.id
                && record.source_id.as_deref().unwrap_or("primary") == source.id
                && !manifest.records.iter().any(|new| {
                    new.plugin == entry.id
                        && new.supersedes.contains(&record.id)
                        && new.granted_at <= now
                })
        })
        .collect();
    let relevant: Vec<_> = manifest
        .revocations
        .iter()
        .filter(|rev| {
            rev.plugin == entry.id
                && rev.source_id.as_deref().unwrap_or("primary") == source.id
                && rev
                    .branch
                    .as_ref()
                    .is_none_or(|branch| proof.branch.as_ref().is_none_or(|value| value == branch))
                && rev
                    .commit
                    .as_ref()
                    .is_none_or(|pin| proof.pin.as_ref().is_none_or(|value| value == pin))
                && rev
                    .path
                    .as_ref()
                    .is_none_or(|path| target.path.as_ref() == Some(path))
        })
        .collect();
    if !relevant.is_empty()
        && !records
            .iter()
            .any(|record| relevant.iter().all(|rev| record.restores.contains(&rev.id)))
    {
        return Decision::state("revoked");
    }
    if manifest.expires_at <= now {
        return Decision::state("expired");
    }
    if records.is_empty() {
        return Decision::state("unverified");
    }
    if proof.dirty || !proof.fresh {
        return Decision::state("unknown");
    }
    if proof.branch.is_none()
        && records
            .iter()
            .any(|record| !record.scope.excluded_branches.is_empty())
    {
        return Decision::state("unknown");
    }
    let mut state = "outdated";
    let mut selected = None;
    for record in records {
        let scope = &record.scope;
        if proof
            .pin
            .as_ref()
            .is_some_and(|pin| scope.excluded_commits.contains(pin))
            || proof
                .branch
                .as_ref()
                .is_some_and(|branch| scope.excluded_branches.contains(branch))
            || target
                .path
                .as_ref()
                .is_some_and(|path| scope.excluded_files.contains(path))
        {
            return Decision::state("revoked");
        }
        if proof.relayed_file && record.mode != Mode::FileHash {
            state = "unknown";
            continue;
        }
        if !relevant.iter().all(|rev| record.restores.contains(&rev.id)) {
            continue;
        }
        if record.expires_at.is_some_and(|expiry| expiry <= now) {
            state = "expired";
            continue;
        }
        if proof.path != target.path {
            state = "unknown";
            continue;
        }
        if record.mode != Mode::FileHash
            && (proof.owner_id.as_ref() != Some(&scope.owner_id)
                || proof.repository_id.as_ref() != Some(&scope.repository_id)
                || proof.pin.is_none())
        {
            state = "unknown";
            continue;
        }
        if !scope.excluded_branches.is_empty() && proof.branch.is_none() {
            state = "unknown";
            continue;
        }
        let listed = proof
            .pin
            .as_ref()
            .is_some_and(|pin| scope.commits.contains(pin));
        let temporal = listed
            || scope.future
            || scope.existing
                && scope.anchors.values().any(|anchor| {
                    proof.pin.as_ref() == Some(anchor) || proof.proven_descendants.contains(anchor)
                });
        let matches = match record.mode {
            Mode::FileHash => proof
                .sha256
                .as_ref()
                .is_some_and(|hash| scope.sha256.as_ref() == Some(hash)),
            Mode::Commit => listed,
            Mode::Repository => {
                temporal
                    && proof.remote_member
                    && (proof.branch.as_ref().is_some_and(|branch| {
                        scope.all_branches || scope.branches.contains(branch)
                    }) || proof.tag && scope.tags
                        || listed && scope.all_branches)
            }
            Mode::Branch => {
                temporal
                    && proof.remote_member
                    && proof.branch.as_ref().is_some_and(|branch| {
                        scope.branches.contains(branch)
                            && scope.anchors.get(branch).is_some_and(|anchor| {
                                Some(anchor) == proof.pin.as_ref()
                                    || proof.proven_ancestors.contains(anchor)
                            })
                    })
            }
        };
        if matches {
            selected = Some(Decision {
                state: "verified",
                mode: Some(record.mode),
                record_id: Some(record.id.clone()),
            })
        }
    }
    selected.unwrap_or_else(|| {
        Decision::state(if relevant.is_empty() {
            state
        } else {
            "revoked"
        })
    })
}

pub fn entry_for<'a>(
    manifest: &'a Registry,
    target: &Coordinate,
    proof: &Proof,
) -> Option<&'a RegistryPlugin> {
    manifest.plugins.iter().find(|entry| {
        entry.all_sources().iter().any(|source| {
            if !source.matches(target, entry.javascript) {
                return false;
            }
            let Some(original) = source.coordinate(entry.javascript) else {
                return false;
            };
            if original.reference.is_none() || original.reference == target.reference {
                return true;
            }
            if original.repository != target.repository
                || original.path != target.path
                || !target
                    .reference
                    .as_deref()
                    .is_some_and(|reference| hex_id(reference, 40))
                || proof.pin != target.reference
            {
                return false;
            }
            original.reference.as_ref() == proof.branch.as_ref() && proof.remote_member
                || manifest.records.iter().any(|record| {
                    record.plugin == entry.id
                        && record.source_id.as_deref().unwrap_or("primary") == source.id
                        && record.mode == Mode::FileHash
                        && record.scope.sha256 == proof.sha256
                })
        })
    })
}
