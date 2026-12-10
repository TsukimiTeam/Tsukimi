use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PnpmPackageMetadata {
    pub version: String,
    pub engines_node: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedProjectVersions {
    pub node: String,
    pub pnpm: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequirementCode {
    InputLimit,
    InvalidPackageJson,
    MissingPackageManagerPin,
    UnsupportedPackageManagerPin,
    UnsupportedRange,
    PnpmMetadataMissing,
    PnpmMetadataAmbiguous,
    PnpmEngineConflict,
    InvalidNodeCandidate,
    NodeEngineConflict,
    InvalidLockfileFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequirementDiagnostic {
    pub code: RequirementCode,
    pub field: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectVersionResolution {
    pub selected: Option<ResolvedProjectVersions>,
    pub lockfile_format: Option<String>,
    pub diagnostics: Vec<RequirementDiagnostic>,
}

#[derive(Deserialize)]
struct PackageDocument {
    #[serde(rename = "packageManager")]
    package_manager: Option<String>,
    engines: Option<PackageEngines>,
}

#[derive(Default, Deserialize)]
struct PackageEngines {
    node: Option<String>,
    pnpm: Option<String>,
}

impl ProjectVersionResolution {
    fn reject(&mut self, code: RequirementCode, field: &str, message: &str) {
        self.diagnostics.push(RequirementDiagnostic {
            code,
            field: field.into(),
            message: message.into(),
        });
    }
}

pub fn resolve_project_versions(
    package_json: &str,
    node_candidates: &[String],
    pnpm_metadata: &[PnpmPackageMetadata],
    lockfile_format: Option<&str>,
) -> ProjectVersionResolution {
    let mut result = ProjectVersionResolution {
        selected: None,
        lockfile_format: None,
        diagnostics: Vec::new(),
    };
    if package_json.len() > 1024 * 1024 || node_candidates.len() > 256 || pnpm_metadata.len() > 256
    {
        result.reject(
            RequirementCode::InputLimit,
            "input",
            "Requirement input exceeds its bounded size",
        );
        return result;
    }
    if let Some(format) = lockfile_format {
        if format.is_empty() || format.len() > 64 || format.chars().any(char::is_control) {
            result.reject(
                RequirementCode::InvalidLockfileFormat,
                "lockfileVersion",
                "Expected a bounded lockfile format identifier, not a pnpm version",
            );
            return result;
        }
        result.lockfile_format = Some(format.into());
    }
    let package = match serde_json::from_str::<PackageDocument>(package_json) {
        Ok(package) => package,
        Err(_) => {
            result.reject(
                RequirementCode::InvalidPackageJson,
                "package.json",
                "Package metadata must be valid JSON with string version requirements",
            );
            return result;
        }
    };
    let Some(pin) = package.package_manager else {
        result.reject(RequirementCode::MissingPackageManagerPin, "packageManager", "An exact pnpm packageManager pin is required; engines and lockfileVersion do not select it");
        return result;
    };
    let pinned = pin
        .strip_prefix("pnpm@")
        .filter(|version| version.len() <= 128)
        .and_then(|version| Version::parse(version).ok())
        .filter(|version| version.build.is_empty());
    let Some(pinned) = pinned else {
        result.reject(RequirementCode::UnsupportedPackageManagerPin, "packageManager", "Expected pnpm@ followed by an exact semantic version; ranges, tags, alternate managers and integrity suffixes need explicit support");
        return result;
    };
    let engines = package.engines.unwrap_or_default();
    let pnpm_range = parse_optional_range(engines.pnpm.as_deref(), "engines.pnpm", &mut result);
    let framework_range =
        parse_optional_range(engines.node.as_deref(), "engines.node", &mut result);
    if !result.diagnostics.is_empty() {
        return result;
    }
    if !matches_range(pnpm_range.as_deref(), &pinned) {
        result.reject(
            RequirementCode::PnpmEngineConflict,
            "engines.pnpm",
            "The exact packageManager pin conflicts with the project's pnpm engine requirement",
        );
        return result;
    }
    let matching: Vec<_> = pnpm_metadata
        .iter()
        .filter(|metadata| metadata.version == pinned.to_string())
        .collect();
    if matching.len() != 1 {
        let (code, message) = if matching.is_empty() {
            (
                RequirementCode::PnpmMetadataMissing,
                "Verified engines.node metadata for the exact pnpm pin is required",
            )
        } else {
            (
                RequirementCode::PnpmMetadataAmbiguous,
                "Multiple metadata records for the pnpm pin must be resolved before selection",
            )
        };
        result.reject(code, "pnpm.engines.node", message);
        return result;
    }
    let package_range = parse_optional_range(
        Some(&matching[0].engines_node),
        "pnpm.engines.node",
        &mut result,
    );
    if !result.diagnostics.is_empty() {
        return result;
    }
    let mut candidates = Vec::with_capacity(node_candidates.len());
    for candidate in node_candidates {
        let parsed = if candidate.len() <= 128 {
            Version::parse(candidate).ok()
        } else {
            None
        };
        let Some(parsed) = parsed else {
            result.reject(
                RequirementCode::InvalidNodeCandidate,
                "nodeCandidates",
                "Every verified Node candidate must have an exact semantic version",
            );
            return result;
        };
        if matches_range(framework_range.as_deref(), &parsed)
            && matches_range(package_range.as_deref(), &parsed)
        {
            candidates.push(parsed);
        }
    }
    let Some(node) = candidates.into_iter().max() else {
        result.reject(RequirementCode::NodeEngineConflict, "engines.node", "No verified Node candidate satisfies both the framework and the exact pnpm package's engines.node");
        return result;
    };
    result.selected = Some(ResolvedProjectVersions {
        node: node.to_string(),
        pnpm: pinned.to_string(),
    });
    result
}

fn matches_range(requirements: Option<&[VersionReq]>, version: &Version) -> bool {
    requirements.is_none_or(|alternatives| {
        alternatives
            .iter()
            .any(|requirement| requirement.matches(version))
    })
}

fn parse_optional_range(
    value: Option<&str>,
    field: &str,
    result: &mut ProjectVersionResolution,
) -> Option<Vec<VersionReq>> {
    let value = value?;
    match parse_range(value) {
        Some(parsed) => Some(parsed),
        None => {
            result.reject(RequirementCode::UnsupportedRange, field, "Unsupported or invalid npm semver syntax; supported forms are exact/partial versions, wildcards, comparators, caret/tilde and whitespace intersections joined by ||");
            None
        }
    }
}

fn parse_range(value: &str) -> Option<Vec<VersionReq>> {
    if value.is_empty()
        || value.len() > 512
        || value.contains(',')
        || value.split("||").count() > 16
    {
        return None;
    }
    value
        .split("||")
        .map(|alternative| {
            let mut normalized = Vec::new();
            for token in alternative.split_ascii_whitespace() {
                if normalized.len() >= 16 || token == "-" || token.starts_with('v') {
                    return None;
                }
                if Version::parse(token).is_ok() {
                    normalized.push(format!("={token}"));
                } else if token == "*" || token.eq_ignore_ascii_case("x") {
                    normalized.push("*".into());
                } else if token
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'*' | b'x' | b'X'))
                {
                    let mut token = token.replace(['x', 'X'], "*");
                    if !token.contains('*') && token.split('.').count() < 3 {
                        token.push_str(".*");
                    }
                    normalized.push(token);
                } else if token.starts_with(['^', '~', '>', '<', '=']) {
                    normalized.push(token.into());
                } else {
                    return None;
                }
            }
            if normalized.is_empty() {
                return None;
            }
            VersionReq::parse(&normalized.join(", ")).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata(version: &str, node: &str) -> PnpmPackageMetadata {
        PnpmPackageMetadata {
            version: version.into(),
            engines_node: node.into(),
        }
    }

    fn nodes(versions: &[&str]) -> Vec<String> {
        versions.iter().map(|version| (*version).into()).collect()
    }

    #[test]
    fn exact_pin_uses_its_own_node_requirement_and_preserves_lockfile_format() {
        let resolved = resolve_project_versions(
            r#"{"packageManager":"pnpm@11.25.0","engines":{"node":">=18 <25","pnpm":">=11 <12"}}"#,
            &nodes(&["18.12.0", "22.12.0", "22.13.0", "24.6.0", "25.0.0"]),
            &[
                metadata("10.32.1", ">=18.12"),
                metadata("11.25.0", ">=22.13"),
            ],
            Some("9.0"),
        );
        assert_eq!(
            resolved.selected,
            Some(ResolvedProjectVersions {
                node: "24.6.0".into(),
                pnpm: "11.25.0".into()
            })
        );
        assert_eq!(resolved.lockfile_format.as_deref(), Some("9.0"));
        assert!(resolved.diagnostics.is_empty());
        let older = resolve_project_versions(
            r#"{"packageManager":"pnpm@10.32.1"}"#,
            &nodes(&["18.12.0"]),
            &[metadata("10.32.1", ">=18.12")],
            Some("9.0"),
        );
        assert_eq!(older.selected.unwrap().pnpm, "10.32.1");
    }

    #[test]
    fn engine_conflicts_never_substitute_a_different_pnpm() {
        for (package, expected) in [
            (
                r#"{"packageManager":"pnpm@11.25.0","engines":{"pnpm":"^10"}}"#,
                RequirementCode::PnpmEngineConflict,
            ),
            (
                r#"{"packageManager":"pnpm@11.25.0","engines":{"node":">=18 <22"}}"#,
                RequirementCode::NodeEngineConflict,
            ),
            (
                r#"{"engines":{"pnpm":"11","node":">=22"}}"#,
                RequirementCode::MissingPackageManagerPin,
            ),
        ] {
            let resolved = resolve_project_versions(
                package,
                &nodes(&["18.12.0", "24.6.0"]),
                &[metadata("11.25.0", ">=22.13")],
                Some("9.0"),
            );
            assert!(resolved.selected.is_none());
            assert_eq!(resolved.diagnostics[0].code, expected);
        }
    }

    #[test]
    fn supported_ranges_follow_npm_exact_partial_union_and_prerelease_semantics() {
        for (range, accepted, rejected) in [
            ("24.6.0", "24.6.0", "24.6.1"),
            ("24.6", "24.6.9", "24.7.0"),
            ("18.x || >=22.13 <25", "24.6.0", "25.0.0"),
            ("~18.12.0 || ^22.13.0", "22.14.0", "23.0.0"),
            (">=22.13", "24.0.0", "24.0.0-rc.1"),
            (">=24.0.0-rc.1 <25", "24.0.0-rc.2", "24.1.0-rc.1"),
        ] {
            let parsed = parse_range(range).unwrap();
            assert!(
                matches_range(Some(&parsed), &Version::parse(accepted).unwrap()),
                "{range}"
            );
            assert!(
                !matches_range(Some(&parsed), &Version::parse(rejected).unwrap()),
                "{range}"
            );
        }
    }

    #[test]
    fn unsupported_syntax_returns_diagnostics() {
        for range in [
            "18 - 24",
            "latest",
            ">= 22",
            "workspace:*",
            ">=18, <25",
            "",
            "^18 ||",
            "(>=18)",
        ] {
            let package =
                serde_json::json!({"packageManager":"pnpm@11.25.0","engines":{"node":range}})
                    .to_string();
            let resolved = resolve_project_versions(
                &package,
                &nodes(&["24.6.0"]),
                &[metadata("11.25.0", ">=22.13")],
                None,
            );
            assert!(resolved.selected.is_none(), "{range}");
            assert_eq!(
                resolved.diagnostics[0].code,
                RequirementCode::UnsupportedRange
            );
        }
        for pin in [
            "pnpm@^11",
            "npm@11.25.0",
            "pnpm@11.25.0+sha512.abcdef",
            "pnpm@latest",
        ] {
            let package = serde_json::json!({"packageManager":pin}).to_string();
            let resolved = resolve_project_versions(&package, &[], &[], None);
            assert_eq!(
                resolved.diagnostics[0].code,
                RequirementCode::UnsupportedPackageManagerPin
            );
        }
    }

    #[test]
    fn verified_metadata_is_required_and_not_ambiguous() {
        let package = r#"{"packageManager":"pnpm@11.25.0"}"#;
        let missing = resolve_project_versions(
            package,
            &nodes(&["24.6.0"]),
            &[metadata("10.32.1", ">=18.12")],
            None,
        );
        assert_eq!(
            missing.diagnostics[0].code,
            RequirementCode::PnpmMetadataMissing
        );
        let ambiguous = resolve_project_versions(
            package,
            &nodes(&["24.6.0"]),
            &[metadata("11.25.0", ">=18"), metadata("11.25.0", ">=22.13")],
            None,
        );
        assert_eq!(
            ambiguous.diagnostics[0].code,
            RequirementCode::PnpmMetadataAmbiguous
        );
    }

    #[test]
    fn malformed_and_unbounded_input_fails_closed() {
        let package = r#"{"packageManager":"pnpm@11.25.0"}"#;
        for (document, candidates, lockfile, expected) in [
            (
                "not json",
                nodes(&[]),
                None,
                RequirementCode::InvalidPackageJson,
            ),
            (
                package,
                nodes(&["latest"]),
                None,
                RequirementCode::InvalidNodeCandidate,
            ),
            (
                package,
                nodes(&["24.6.0"]),
                Some(""),
                RequirementCode::InvalidLockfileFormat,
            ),
        ] {
            let resolved = resolve_project_versions(
                document,
                &candidates,
                &[metadata("11.25.0", ">=22.13")],
                lockfile,
            );
            assert_eq!(resolved.diagnostics[0].code, expected);
        }
        let oversized = resolve_project_versions(&" ".repeat(1024 * 1024 + 1), &[], &[], None);
        assert_eq!(oversized.diagnostics[0].code, RequirementCode::InputLimit);
    }

    #[test]
    fn resolution_leaves_inputs_environment_and_files_unchanged() {
        let workspace = tempfile::tempdir().unwrap();
        let lockfile = workspace.path().join("pnpm-lock.yaml");
        std::fs::write(&lockfile, "lockfileVersion: '9.0'\n").unwrap();
        let before = std::fs::read(&lockfile).unwrap();
        let path = std::env::var_os("PATH");
        let directory = std::env::current_dir().unwrap();
        let package =
            r#"{"packageManager":"pnpm@11.25.0","scripts":{"preinstall":"must-not-run"}}"#;
        let resolved = resolve_project_versions(
            package,
            &nodes(&["24.6.0"]),
            &[metadata("11.25.0", ">=22.13")],
            Some("9.0"),
        );
        assert!(resolved.selected.is_some());
        assert_eq!(std::fs::read(&lockfile).unwrap(), before);
        assert_eq!(std::fs::read_dir(workspace.path()).unwrap().count(), 1);
        assert_eq!(std::env::var_os("PATH"), path);
        assert_eq!(std::env::current_dir().unwrap(), directory);
    }
}
