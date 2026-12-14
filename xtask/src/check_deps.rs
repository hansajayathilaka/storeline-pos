//! Dependency-direction check (architecture rule "adapter → app → domain").
//!
//! Reads `cargo metadata`, filters to normal + build dependencies, and enforces
//! the table in `docs/04-plan/backend-m0-m2-plan.md` §2.

use anyhow::{Result, bail};
use std::collections::BTreeSet;

/// A simplified package graph, decoupled from `cargo_metadata` so the rules can
/// be unit-tested against a fake graph.
#[derive(Debug, Clone)]
pub struct Graph {
    pub packages: Vec<CrateInfo>,
}

#[derive(Debug, Clone)]
pub struct CrateInfo {
    pub name: String,
    pub deps: Vec<DepInfo>,
}

#[derive(Debug, Clone)]
pub struct DepInfo {
    pub name: String,
    pub is_workspace: bool,
}

/// A dependency-direction violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub package: String,
    pub dependency: String,
    pub reason: String,
}

struct CrateRule {
    name: &'static str,
    allowed_workspace: Option<&'static [&'static str]>,
    allowed_external: Option<&'static [&'static str]>,
    forbidden: &'static [&'static str],
}

const fn rule(
    name: &'static str,
    allowed_workspace: Option<&'static [&'static str]>,
    allowed_external: Option<&'static [&'static str]>,
    forbidden: &'static [&'static str],
) -> CrateRule {
    CrateRule {
        name,
        allowed_workspace,
        allowed_external,
        forbidden,
    }
}

/// Backend plan §2 dependency table.
const RULES: &[CrateRule] = &[
    rule(
        "sl-domain",
        Some(&[]),
        Some(&["thiserror", "time", "rust_decimal"]),
        &[],
    ),
    rule(
        "sl-contract",
        Some(&[]),
        Some(&["serde", "serde_json", "ts-rs", "uuid", "time"]),
        &[],
    ),
    rule(
        "sl-app",
        Some(&["sl-domain", "sl-contract"]),
        None,
        &["rusqlite", "axum", "tokio", "tauri", "hyper", "tower"],
    ),
    rule(
        "sl-infra-sqlite",
        Some(&["sl-app", "sl-domain", "sl-contract", "sl-infra-backup"]),
        None,
        &["axum", "tokio", "tauri"],
    ),
    rule(
        "sl-infra-print",
        Some(&["sl-app", "sl-domain", "sl-contract"]),
        None,
        &["axum", "tokio", "tauri"],
    ),
    rule(
        "sl-infra-backup",
        Some(&["sl-app", "sl-domain", "sl-contract"]),
        None,
        &["axum", "tokio", "tauri"],
    ),
    rule(
        "sl-adapter-http",
        Some(&["sl-app", "sl-contract"]),
        None,
        &["sl-infra", "tauri", "rusqlite"],
    ),
    rule(
        "sl-adapter-tauri",
        Some(&["sl-app", "sl-contract"]),
        None,
        &["sl-infra", "axum", "rusqlite"],
    ),
    // Composition roots may depend on anything; sl-server must never depend on tauri.
    rule("sl-server", None, None, &["tauri"]),
    rule("sl-cli", None, None, &[]),
    rule("sl-testkit", None, None, &[]),
];

/// Enforce the dependency rules against a graph. `sl-testkit` is dev-only and may
/// not be a normal/build dependency of any shipped (`sl-*`) crate.
pub fn check_graph(graph: &Graph) -> Vec<Violation> {
    let mut violations = Vec::new();

    for pkg in &graph.packages {
        // Dev-only rule applies to every shipped crate, not just those with a rule.
        for dep in &pkg.deps {
            if dep.name == "sl-testkit" && pkg.name.starts_with("sl-") && pkg.name != "sl-testkit" {
                violations.push(Violation {
                    package: pkg.name.clone(),
                    dependency: dep.name.clone(),
                    reason: "sl-testkit is dev-only and must not be a normal dependency"
                        .to_string(),
                });
            }
        }

        let Some(rule) = RULES.iter().find(|r| r.name == pkg.name) else {
            continue;
        };

        for dep in &pkg.deps {
            if dep.name == "sl-testkit" {
                continue; // already reported above where applicable
            }
            if rule.forbidden.iter().any(|f| dep.name.starts_with(f)) {
                violations.push(Violation {
                    package: pkg.name.clone(),
                    dependency: dep.name.clone(),
                    reason: format!("forbidden dependency (matches `{:#?}`)", rule.forbidden),
                });
                continue;
            }
            if dep.is_workspace {
                if let Some(allowed) = rule.allowed_workspace
                    && !allowed.contains(&dep.name.as_str())
                {
                    violations.push(Violation {
                        package: pkg.name.clone(),
                        dependency: dep.name.clone(),
                        reason: "not an allowed workspace dependency".to_string(),
                    });
                }
            } else if let Some(allowed) = rule.allowed_external
                && !allowed.contains(&dep.name.as_str())
            {
                violations.push(Violation {
                    package: pkg.name.clone(),
                    dependency: dep.name.clone(),
                    reason: "not on the external allow-list".to_string(),
                });
            }
        }
    }

    violations
}

/// Load workspace metadata (members only, but with their dependency edges).
pub fn load_metadata() -> Result<cargo_metadata::Metadata> {
    let mut cmd = cargo_metadata::MetadataCommand::new();
    cmd.no_deps();
    Ok(cmd.exec()?)
}

/// Convert `cargo_metadata` into the simplified `Graph`.
pub fn graph_from_metadata(metadata: &cargo_metadata::Metadata) -> Graph {
    let member_names: BTreeSet<String> = metadata
        .workspace_members
        .iter()
        .filter_map(|id| metadata.packages.iter().find(|p| p.id == *id))
        .map(|p| p.name.to_string())
        .collect();

    let packages = metadata
        .packages
        .iter()
        .map(|p| CrateInfo {
            name: p.name.to_string(),
            deps: p
                .dependencies
                .iter()
                .filter(|d| {
                    matches!(
                        d.kind,
                        cargo_metadata::DependencyKind::Normal
                            | cargo_metadata::DependencyKind::Build
                    )
                })
                .map(|d| DepInfo {
                    name: d.name.clone(),
                    is_workspace: member_names.contains(&d.name),
                })
                .collect(),
        })
        .collect();

    Graph { packages }
}

/// CLI entry point: load real metadata, check, and fail on any violation.
pub fn run() -> Result<()> {
    let metadata = load_metadata()?;
    let graph = graph_from_metadata(&metadata);
    let violations = check_graph(&graph);

    if violations.is_empty() {
        println!("check-deps: ok ({} packages)", graph.packages.len());
        Ok(())
    } else {
        for v in &violations {
            eprintln!("  {} -> {} : {}", v.package, v.dependency, v.reason);
        }
        bail!("check-deps: {} dependency violation(s)", violations.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crate_info(name: &str, deps: &[(&str, bool)]) -> CrateInfo {
        CrateInfo {
            name: name.to_string(),
            deps: deps
                .iter()
                .map(|(n, w)| DepInfo {
                    name: (*n).to_string(),
                    is_workspace: *w,
                })
                .collect(),
        }
    }

    fn graph(packages: Vec<CrateInfo>) -> Graph {
        Graph { packages }
    }

    #[test]
    fn check_deps_valid_domain_app_edge() {
        let g = graph(vec![
            crate_info("sl-domain", &[]),
            crate_info(
                "sl-app",
                &[
                    ("sl-domain", true),
                    ("sl-contract", true),
                    ("thiserror", false),
                ],
            ),
        ]);
        assert_eq!(check_graph(&g), vec![]);
    }

    #[test]
    fn check_deps_domain_rejects_rusqlite() {
        let g = graph(vec![crate_info("sl-domain", &[("rusqlite", false)])]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].package, "sl-domain");
        assert_eq!(v[0].dependency, "rusqlite");
    }

    #[test]
    fn check_deps_domain_rejects_workspace_dep() {
        let g = graph(vec![crate_info("sl-domain", &[("sl-app", true)])]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].dependency, "sl-app");
    }

    #[test]
    fn check_deps_app_rejects_forbidden_external() {
        for dep in ["rusqlite", "axum", "tokio", "tauri", "tower-http"] {
            let g = graph(vec![crate_info("sl-app", &[(dep, false)])]);
            let v = check_graph(&g);
            assert_eq!(v.len(), 1, "expected violation for {dep}");
            assert_eq!(v[0].package, "sl-app");
        }
    }

    #[test]
    fn check_deps_adapter_rejects_infra() {
        let g = graph(vec![crate_info(
            "sl-adapter-http",
            &[("sl-infra-sqlite", true)],
        )]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
        assert!(v[0].reason.contains("forbidden"));
    }

    #[test]
    fn check_deps_server_rejects_tauri() {
        let g = graph(vec![crate_info("sl-server", &[("tauri", false)])]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn check_deps_sqlite_to_backup_is_allowed() {
        let g = graph(vec![
            crate_info("sl-infra-sqlite", &[("sl-infra-backup", true)]),
            crate_info("sl-infra-backup", &[]),
        ]);
        assert_eq!(check_graph(&g), vec![]);
    }

    #[test]
    fn check_deps_infra_to_infra_forbidden_except_sqlite_backup() {
        let g = graph(vec![crate_info(
            "sl-infra-print",
            &[("sl-infra-sqlite", true)],
        )]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn check_deps_testkit_is_dev_only() {
        let g = graph(vec![crate_info("sl-app", &[("sl-testkit", true)])]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
        assert!(v[0].reason.contains("dev-only"));
    }
}
