//! Finds files under a root, skipping build output and vendored code.

use std::path::{Path, PathBuf};

/// Skipped at any depth.
const SKIP_ANYWHERE: &[&str] = &["target", "node_modules", ".git"];
/// Skipped only directly under the root, so a source folder with the same name is still scanned.
const SKIP_AT_ROOT: &[&str] = &["vendor", "dist", ".claude", "docs"];

/// Every file under `root` whose name ends with one of `suffixes`.
pub fn files(root: &Path, suffixes: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    visit(root, root, suffixes, &mut out);
    out.sort();
    out
}

fn visit(root: &Path, dir: &Path, suffixes: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        // Symlinks are not followed: a link loop would recurse forever.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let skip = SKIP_ANYWHERE.contains(&name.as_str())
                || name.starts_with("mutants.out")
                || (dir == root && SKIP_AT_ROOT.contains(&name.as_str()));
            if !skip {
                visit(root, &path, suffixes, out);
            }
        } else if suffixes.iter().any(|s| name.ends_with(s)) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_matching_files_and_skips_build_dirs() {
        let d = tempfile::tempdir().unwrap();
        for p in [
            "a.rs",
            "sub/b.rs",
            "target/c.rs",
            "node_modules/d.rs",
            "mutants.out.old/e.rs",
            "docs/f.rs",
            "sub/g.txt",
            "vendor/h.rs",
            "src/docs/i.rs",
            "src/vendor/j.rs",
        ] {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "").unwrap();
        }
        let got: Vec<String> = files(d.path(), &[".rs"])
            .iter()
            .map(|p| p.strip_prefix(d.path()).unwrap().display().to_string())
            .collect();
        assert_eq!(
            got,
            vec!["a.rs", "src/docs/i.rs", "src/vendor/j.rs", "sub/b.rs"]
        );
    }

    #[test]
    fn does_not_follow_symlink_loops() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("a")).unwrap();
        std::fs::write(d.path().join("a/x.rs"), "").unwrap();
        std::os::unix::fs::symlink(d.path(), d.path().join("a/loop")).unwrap();
        assert_eq!(files(d.path(), &[".rs"]).len(), 1);
    }
}
