//! Dependency-direction check (architecture rule "adapter → app → domain").
//!
//! Reads `cargo metadata`, builds the full resolved graph of normal + build
//! dependencies, and enforces the table in `docs/04-plan/backend-m0-m2-plan.md` §2.
//! Forbidden dependencies are checked *transitively* (e.g. a crate that pulls
//! `serde` into `sl-domain` through a default feature is rejected).

use anyhow::{Result, bail};
use std::collections::{BTreeMap, BTreeSet};

/// A simplified package graph, decoupled from `cargo_metadata` so the rules can
/// be unit-tested against a fake graph.
#[derive(Debug, Clone)]
pub struct Graph {
    pub packages: Vec<CrateInfo>,
}

#[derive(Debug, Clone)]
pub struct CrateInfo {
    pub name: String,
    /// Whether this crate is a workspace member (only members are checked).
    pub is_workspace: bool,
    /// Direct normal + build dependencies (allow-list checks).
    pub deps: Vec<DepInfo>,
    /// Full transitive closure of normal + build dependencies (forbidden checks).
    pub transitive_deps: Vec<DepInfo>,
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

/// Backend plan §2 dependency table. `forbidden` is checked transitively.
const RULES: &[CrateRule] = &[
    rule(
        "sl-domain",
        Some(&[]),
        Some(&["thiserror", "time"]),
        &[
            "serde", "tauri", "rusqlite", "axum", "tokio", "hyper", "tower",
        ],
    ),
    rule(
        "sl-contract",
        Some(&[]),
        Some(&["serde", "serde_json", "ts-rs", "uuid", "time"]),
        &["tauri", "rusqlite", "axum", "tokio", "hyper", "tower"],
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
    // The Tauri command layer: tauri (core only, no wry) and the app/contract, never infra.
    rule(
        "sl-adapter-tauri",
        Some(&["sl-app", "sl-contract"]),
        None,
        &["sl-infra", "sl-host", "axum", "rusqlite"],
    ),
    // Shared start-up composition (data folder, logging, wiring, the pending-restore
    // step and the backup scheduler). Used by both hosts, so it must stay free of tauri:
    // sl-server depends on it and must not reach tauri.
    rule(
        "sl-host",
        Some(&[
            "sl-app",
            "sl-contract",
            "sl-infra-backup",
            "sl-infra-print",
            "sl-infra-sqlite",
        ]),
        None,
        &["tauri", "axum"],
    ),
    // Composition roots may depend on anything; sl-server must never depend on tauri.
    rule("sl-server", None, None, &["tauri"]),
    rule("storeline-desktop", None, None, &[]),
    rule("sl-cli", None, None, &[]),
    rule("sl-testkit", None, None, &[]),
    rule("xtask", None, None, &[]),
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
            if pkg.is_workspace {
                violations.push(Violation {
                    package: pkg.name.clone(),
                    dependency: String::new(),
                    reason: "workspace crate has no dependency rule".to_string(),
                });
            }
            continue;
        };

        // Forbidden deps are checked over the full transitive closure.
        for dep in &pkg.transitive_deps {
            if rule.forbidden.iter().any(|f| dep.name.starts_with(f)) {
                violations.push(Violation {
                    package: pkg.name.clone(),
                    dependency: dep.name.clone(),
                    reason: format!("forbidden dependency (matches `{:#?}`)", rule.forbidden),
                });
            }
        }

        // Allow-list is checked on direct deps only; forbidden deps are already
        // reported above.
        for dep in &pkg.deps {
            if dep.name == "sl-testkit" {
                continue;
            }
            if rule.forbidden.iter().any(|f| dep.name.starts_with(f)) {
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

/// Load workspace metadata with full resolution (so transitive dependencies are
/// visible). `--no-deps` is *not* used.
pub fn load_metadata() -> Result<cargo_metadata::Metadata> {
    let cmd = cargo_metadata::MetadataCommand::new();
    Ok(cmd.exec()?)
}

/// Compute the transitive closure of `root` over normal + build dependency edges.
fn transitive_closure(direct: &BTreeMap<String, Vec<DepInfo>>, root: &str) -> Vec<DepInfo> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut result: Vec<DepInfo> = Vec::new();
    let mut stack: Vec<String> = vec![root.to_string()];

    while let Some(cur) = stack.pop() {
        if !seen.insert(cur.clone()) {
            continue;
        }
        let Some(deps) = direct.get(&cur) else {
            continue;
        };
        for d in deps {
            if seen.insert(d.name.clone()) {
                result.push(d.clone());
                stack.push(d.name.clone());
            }
        }
    }

    result
}

/// Convert `cargo_metadata` into the simplified `Graph` (workspace members only,
/// with both their direct and transitive dependencies).
pub fn graph_from_metadata(metadata: &cargo_metadata::Metadata) -> Graph {
    let member_names: BTreeSet<String> = metadata
        .workspace_members
        .iter()
        .filter_map(|id| metadata.packages.iter().find(|p| p.id == *id))
        .map(|p| p.name.to_string())
        .collect();

    // name → direct normal + build deps, for every resolved package.
    let mut direct: BTreeMap<String, Vec<DepInfo>> = BTreeMap::new();
    for p in &metadata.packages {
        let deps: Vec<DepInfo> = p
            .dependencies
            .iter()
            .filter(|d| {
                matches!(
                    d.kind,
                    cargo_metadata::DependencyKind::Normal | cargo_metadata::DependencyKind::Build
                )
            })
            .map(|d| DepInfo {
                name: d.name.clone(),
                is_workspace: member_names.contains(&d.name),
            })
            .collect();
        direct.insert(p.name.to_string(), deps);
    }

    let packages = member_names
        .iter()
        .map(|name| CrateInfo {
            name: name.clone(),
            is_workspace: true,
            deps: direct.get(name).cloned().unwrap_or_default(),
            transitive_deps: transitive_closure(&direct, name),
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
        let deps: Vec<DepInfo> = deps
            .iter()
            .map(|(n, w)| DepInfo {
                name: (*n).to_string(),
                is_workspace: *w,
            })
            .collect();
        CrateInfo {
            name: name.to_string(),
            is_workspace: true,
            deps: deps.clone(),
            transitive_deps: deps,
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

    #[test]
    fn check_deps_forbidden_transitive_dep_is_caught() {
        // sl-domain directly depends only on `time` (allowed), but `time`
        // transitively pulls `serde`, which is forbidden for sl-domain.
        let g = graph(vec![CrateInfo {
            name: "sl-domain".to_string(),
            is_workspace: true,
            deps: vec![DepInfo {
                name: "time".to_string(),
                is_workspace: false,
            }],
            transitive_deps: vec![
                DepInfo {
                    name: "time".to_string(),
                    is_workspace: false,
                },
                DepInfo {
                    name: "serde".to_string(),
                    is_workspace: false,
                },
            ],
        }]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].dependency, "serde");
        assert!(v[0].reason.contains("forbidden"));
    }

    #[test]
    fn check_deps_workspace_crate_without_rule_fails() {
        let g = graph(vec![CrateInfo {
            name: "sl-future-crate".to_string(),
            is_workspace: true,
            deps: vec![],
            transitive_deps: vec![],
        }]);
        let v = check_graph(&g);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].package, "sl-future-crate");
        assert!(v[0].reason.contains("no dependency rule"));
    }

    #[test]
    fn check_deps_non_workspace_crate_without_rule_is_skipped() {
        let g = graph(vec![CrateInfo {
            name: "some-external".to_string(),
            is_workspace: false,
            deps: vec![],
            transitive_deps: vec![],
        }]);
        assert_eq!(check_graph(&g), vec![]);
    }
}
