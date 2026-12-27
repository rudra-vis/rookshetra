//! Layer check: reads each Cargo.toml and fails on a dependency the table in
//! `docs/ARCHITECTURE.md` forbids, then scans coach-core source for I/O.

use crate::walk;
use std::path::Path;

struct Rule {
    krate: &'static str,
    /// Dependencies the crate must not have.
    forbidden: &'static [&'static str],
    /// If set, the only dependencies the crate may have.
    only: Option<&'static [&'static str]>,
    /// Features of `coach-adapters` the crate must not turn on.
    forbidden_adapter_features: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule {
        krate: "coach-core",
        forbidden: &[],
        only: Some(&[
            "shakmaty",
            "pgn-reader",
            "serde",
            "sha2",
            "thiserror",
            "time",
        ]),
        forbidden_adapter_features: &[],
    },
    Rule {
        krate: "coach-api",
        forbidden: &[],
        only: Some(&["coach-core", "serde", "ts-rs"]),
        forbidden_adapter_features: &[],
    },
    Rule {
        krate: "coach-adapters",
        forbidden: &["axum", "tauri"],
        only: None,
        forbidden_adapter_features: &[],
    },
    Rule {
        krate: "coach-cli",
        forbidden: &["axum", "tauri"],
        only: None,
        forbidden_adapter_features: &[],
    },
    Rule {
        krate: "coach-desktop",
        forbidden: &["axum", "tower"],
        only: None,
        forbidden_adapter_features: &["postgres"],
    },
];

/// Text that must not appear in coach-core source (comments excluded).
const CORE_FORBIDDEN_SOURCE: &[&str] = &[
    "tokio",
    "reqwest",
    "sqlx",
    "std::process",
    "std::fs",
    "std::net",
    "SystemTime",
    "Instant::now",
    "::now_utc",
    "::now_local",
];

pub fn check(root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for rule in RULES {
        let manifest = root.join("crates").join(rule.krate).join("Cargo.toml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(doc) = text.parse::<toml::Table>() else {
            problems.push(format!("{}: Cargo.toml does not parse", rule.krate));
            continue;
        };
        for deps in dependency_tables(&doc) {
            for (alias, spec) in deps {
                // A renamed dependency (`web = { package = "axum" }`) is judged by its real name.
                let name = spec
                    .get("package")
                    .and_then(|p| p.as_str())
                    .unwrap_or(alias);
                if rule.forbidden.contains(&name) {
                    problems.push(format!(
                        "{} must not depend on {name} (docs/ARCHITECTURE.md)",
                        rule.krate
                    ));
                }
                if let Some(only) = rule.only
                    && !only.contains(&name)
                {
                    problems.push(format!(
                        "{} may only depend on {only:?}, found {name}",
                        rule.krate
                    ));
                }
                if name == "coach-adapters"
                    && let Some(features) = spec.get("features").and_then(|f| f.as_array())
                {
                    for f in features.iter().filter_map(|f| f.as_str()) {
                        if rule.forbidden_adapter_features.contains(&f) {
                            problems.push(format!(
                                "{} must not enable coach-adapters feature {f}",
                                rule.krate
                            ));
                        }
                    }
                }
            }
        }
    }
    problems.extend(scan_core_source(root));
    problems
}

/// `[dependencies]` and `[build-dependencies]`, plus the same tables under every `[target.*]`.
fn dependency_tables(doc: &toml::Table) -> Vec<&toml::Table> {
    let mut out = Vec::new();
    for section in ["dependencies", "build-dependencies"] {
        if let Some(t) = doc.get(section).and_then(|v| v.as_table()) {
            out.push(t);
        }
    }
    if let Some(targets) = doc.get("target").and_then(|v| v.as_table()) {
        for cfg in targets.values() {
            for section in ["dependencies", "build-dependencies"] {
                if let Some(t) = cfg.get(section).and_then(|v| v.as_table()) {
                    out.push(t);
                }
            }
        }
    }
    out
}

fn scan_core_source(root: &Path) -> Vec<String> {
    let src = root.join("crates/coach-core/src");
    let mut problems = Vec::new();
    for file in walk::files(&src, &[".rs"]) {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for bad in CORE_FORBIDDEN_SOURCE {
                if line.contains(bad) {
                    problems.push(format!(
                        "{}:{}: coach-core source uses `{bad}` (core does no I/O)",
                        file.strip_prefix(root).unwrap_or(&file).display(),
                        i + 1
                    ));
                }
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (p, c) in files {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, c).unwrap();
        }
        d
    }

    fn manifest(deps: &str) -> String {
        format!(
            "[package]\nname = \"x\"\n\n[dependencies]\n{deps}\n\n[dev-dependencies]\ntokio = \"1\"\n"
        )
    }

    #[test]
    fn s0_12_clean_tree_passes_and_dev_dependencies_are_ignored() {
        let d = tree(&[
            (
                "crates/coach-core/Cargo.toml",
                &manifest("serde = \"1\"\nthiserror = \"2\""),
            ),
            (
                "crates/coach-core/src/lib.rs",
                "// tokio is only mentioned in a comment\nfn f() {}\n",
            ),
        ]);
        assert_eq!(check(d.path()), Vec::<String>::new());
    }

    #[test]
    fn s0_12_forbidden_dependency_in_core_fails() {
        let d = tree(&[("crates/coach-core/Cargo.toml", &manifest("tokio = \"1\""))]);
        let p = check(d.path());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("coach-core may only depend on"), "{p:?}");
    }

    #[test]
    fn s0_12_dependency_outside_the_core_allow_list_fails() {
        let d = tree(&[("crates/coach-core/Cargo.toml", &manifest("rand = \"1\""))]);
        assert!(check(d.path())[0].contains("rand"));
    }

    #[test]
    fn s0_12_each_crate_forbidden_list_applies() {
        for (krate, dep) in [
            ("coach-adapters", "axum"),
            ("coach-cli", "tauri"),
            ("coach-desktop", "axum"),
            ("coach-desktop", "tower"),
        ] {
            let d = tree(&[(
                &format!("crates/{krate}/Cargo.toml"),
                &manifest(&format!("{dep} = \"1\"")),
            )]);
            let p = check(d.path());
            assert_eq!(p.len(), 1, "{krate} {dep}: {p:?}");
            assert!(
                p[0].contains(&format!("{krate} must not depend on {dep}")),
                "{p:?}"
            );
        }
    }

    #[test]
    fn s7_29_the_api_types_crate_stays_pure_data() {
        for dep in ["tauri", "axum", "tokio", "sqlx", "reqwest"] {
            let d = tree(&[(
                "crates/coach-api/Cargo.toml",
                &manifest(&format!("{dep} = \"1\"")),
            )]);
            let p = check(d.path());
            assert_eq!(p.len(), 1, "{dep}: {p:?}");
            assert!(p[0].contains("coach-api may only depend on"), "{p:?}");
        }
        let ok = tree(&[(
            "crates/coach-api/Cargo.toml",
            &manifest("coach-core = { path = \"../c\" }\nserde = \"1\"\nts-rs = \"11\""),
        )]);
        assert!(check(ok.path()).is_empty());
    }

    #[test]
    fn s0_12_adapter_features_are_checked() {
        let d = tree(&[(
            "crates/coach-desktop/Cargo.toml",
            &manifest(
                "coach-adapters = { path = \"../a\", features = [\"postgres\", \"sqlite\"] }",
            ),
        )]);
        let p = check(d.path());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("feature postgres"));
        let ok = tree(&[(
            "crates/coach-desktop/Cargo.toml",
            &manifest("coach-adapters = { path = \"../a\", features = [\"sqlite\"] }"),
        )]);
        assert!(check(ok.path()).is_empty());
    }

    #[test]
    fn s0_12_io_in_core_source_fails_with_file_and_line() {
        let d = tree(&[(
            "crates/coach-core/src/x.rs",
            "fn a() {}\nuse std::process::Command;\n",
        )]);
        let p = check(d.path());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].contains("x.rs:2") && p[0].contains("std::process"),
            "{p:?}"
        );
    }

    #[test]
    fn s0_12_every_forbidden_source_word_is_caught() {
        for word in CORE_FORBIDDEN_SOURCE {
            let d = tree(&[("crates/coach-core/src/x.rs", &format!("let _ = {word};\n"))]);
            assert_eq!(check(d.path()).len(), 1, "{word}");
        }
    }

    #[test]
    fn s0_12_renamed_and_target_specific_dependencies_are_caught() {
        let renamed = tree(&[(
            "crates/coach-cli/Cargo.toml",
            &manifest("web = { package = \"axum\", version = \"1\" }"),
        )]);
        let p = check(renamed.path());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("must not depend on axum"));
        let target = tree(&[(
            "crates/coach-cli/Cargo.toml",
            "[package]\nname=\"x\"\n[target.'cfg(unix)'.dependencies]\ntauri = \"2\"\n",
        )]);
        assert!(check(target.path())[0].contains("must not depend on tauri"));
    }

    #[test]
    fn s0_12_unparsable_manifest_is_reported() {
        let d = tree(&[("crates/coach-cli/Cargo.toml", "not = [toml")]);
        assert!(check(d.path())[0].contains("does not parse"));
    }
}
