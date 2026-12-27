//! Stub scan: unfinished-work markers in non-test source.

use crate::walk;
use serde::Deserialize;
use std::path::Path;

const RUST_BANNED: &[(&str, bool)] = &[
    // (text, case-insensitive)
    ("todo!", false),
    ("unimplemented!", false),
    ("dbg!", false),
    ("TODO", false),
    ("FIXME", false),
    ("XXX", false),
    ("HACK", false),
    ("placeholder", true),
    ("lorem", true),
    ("#[allow(dead_code)]", false),
];
const UI_BANNED: &[&str] = &["@ts-ignore", "eslint-disable", ".only(", ".skip("];

#[derive(Deserialize, Default)]
struct AllowFile {
    #[serde(default)]
    allow: Vec<Allow>,
}

#[derive(Deserialize)]
struct Allow {
    path: String,
    contains: String,
    reason: String,
}

pub fn check(root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let allow: AllowFile = match std::fs::read_to_string(root.join("xtask/allow.toml")) {
        Err(_) => AllowFile::default(), // no allowlist file is fine
        Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
            problems.push(format!("xtask/allow.toml does not parse: {e}"));
            AllowFile::default()
        }),
    };
    for a in &allow.allow {
        if a.reason.trim().is_empty() {
            problems.push(format!(
                "xtask/allow.toml: entry for {} has no reason",
                a.path
            ));
        }
    }
    let allowed = |path: &str, line: &str| {
        allow
            .allow
            .iter()
            .any(|a| a.path == path && line.contains(&a.contains) && !a.reason.trim().is_empty())
    };

    for file in walk::files(root, &[".rs"]) {
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .display()
            .to_string();
        if rel.starts_with("xtask") {
            continue; // the checks themselves have to name the banned words
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let in_tests_dir = rel.contains("/tests/");
        let mut in_test_module = false;
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            // By convention the test module is the last item in a file. Only a
            // `#[cfg(test)]` that directly precedes a `mod` starts the test region;
            // on a helper fn or `use` it does not hide the code below it.
            if line.trim() == "#[cfg(test)]"
                && lines
                    .get(i + 1)
                    .is_some_and(|next| next.trim_start().starts_with("mod "))
            {
                in_test_module = true;
            }
            let loc = format!("{rel}:{}", i + 1);
            // An #[ignore] needs a reason everywhere, tests included.
            if line.contains("#[ignore]") && !allowed(&rel, line) {
                problems.push(format!("{loc}: #[ignore] without a reason string"));
            }
            if in_tests_dir || in_test_module {
                continue;
            }
            for (bad, nocase) in RUST_BANNED {
                let hit = if *nocase {
                    line.to_lowercase().contains(bad)
                } else {
                    line.contains(bad)
                };
                if hit && !allowed(&rel, line) {
                    problems.push(format!("{loc}: `{bad}` in non-test source"));
                }
            }
        }
    }

    let ui = root.join("ui");
    for file in walk::files(&ui, &[".ts", ".tsx", ".js", ".jsx"]) {
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .display()
            .to_string();
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            for bad in UI_BANNED {
                if line.contains(bad) && !allowed(&rel, line) {
                    problems.push(format!("{rel}:{}: `{bad}` in ui source", i + 1));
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

    #[test]
    fn s0_13_each_banned_rust_marker_fails() {
        for (bad, _) in RUST_BANNED {
            let d = tree(&[("crates/a/src/lib.rs", &format!("fn f() {{ {bad} }}\n"))]);
            let p = check(d.path());
            assert!(p.iter().any(|m| m.contains(bad)), "{bad}: {p:?}");
        }
    }

    #[test]
    fn s0_13_case_insensitive_words() {
        let d = tree(&[(
            "crates/a/src/lib.rs",
            "let s = \"Lorem ipsum\";\nlet t = \"PlaceHolder\";\n",
        )]);
        assert_eq!(check(d.path()).len(), 2);
    }

    #[test]
    fn s0_13_clean_source_and_test_code_pass() {
        let d = tree(&[
            (
                "crates/a/src/lib.rs",
                "fn f() {}\n#[cfg(test)]\nmod tests { fn t() { todo!(); } }\n",
            ),
            ("crates/a/tests/it.rs", "fn t() { dbg!(1); }\n"),
        ]);
        assert!(check(d.path()).is_empty());
    }

    #[test]
    fn s0_13_ignore_needs_a_reason_even_in_tests() {
        let d = tree(&[(
            "crates/a/tests/it.rs",
            "#[ignore]\nfn a() {}\n#[ignore = \"live: needs network\"]\nfn b() {}\n",
        )]);
        let p = check(d.path());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].contains("it.rs:1"));
    }

    #[test]
    fn s0_13_cfg_test_on_a_helper_does_not_hide_later_code() {
        let d = tree(&[(
            "crates/a/src/lib.rs",
            "#[cfg(test)]\nfn helper() {}\nfn real() { todo!() }\n",
        )]);
        assert_eq!(check(d.path()).len(), 1);
    }

    #[test]
    fn s0_13_unparsable_allowlist_is_reported() {
        let d = tree(&[("xtask/allow.toml", "[[allow]\nnope")]);
        assert!(check(d.path())[0].contains("allow.toml does not parse"));
    }

    #[test]
    fn s0_13_xtask_source_is_exempt() {
        let d = tree(&[("xtask/src/x.rs", "const A: &str = \"todo!\";\n")]);
        assert!(check(d.path()).is_empty());
    }

    #[test]
    fn s0_13_ui_markers_fail() {
        for bad in UI_BANNED {
            let d = tree(&[("ui/src/a.ts", &format!("// {bad}\n"))]);
            assert_eq!(check(d.path()).len(), 1, "{bad}");
        }
        let node = tree(&[("ui/node_modules/x/a.ts", "// @ts-ignore\n")]);
        assert!(check(node.path()).is_empty());
    }

    #[test]
    fn s0_13_allowlist_needs_a_reason() {
        let src = ("crates/a/src/lib.rs", "// TODO write this later\n");
        let ok = tree(&[
            src,
            (
                "xtask/allow.toml",
                "[[allow]]\npath = \"crates/a/src/lib.rs\"\ncontains = \"write this later\"\nreason = \"tracked in B-1\"\n",
            ),
        ]);
        assert!(check(ok.path()).is_empty());
        let no_reason = tree(&[
            src,
            (
                "xtask/allow.toml",
                "[[allow]]\npath = \"crates/a/src/lib.rs\"\ncontains = \"write this later\"\nreason = \" \"\n",
            ),
        ]);
        let p = check(no_reason.path());
        assert!(p.iter().any(|m| m.contains("has no reason")), "{p:?}");
        assert!(
            p.iter().any(|m| m.contains("TODO")),
            "an entry without a reason does not exempt anything: {p:?}"
        );
    }
}
