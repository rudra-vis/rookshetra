use std::process::Command;

/// What git says, or `None` without git or outside a clone.
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .ok()?;
    let said = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !said.is_empty()).then_some(said)
}

fn main() {
    // Step 10bo: the commit a release is built from, for Settings. Two builds of one version looked the same, so an old one
    // was taken for the new one. Not in a test build: every commit would compile it again.
    if std::env::var("PROFILE").is_ok_and(|p| p == "release") {
        if let Some(name) = git(&["log", "-1", "--date=format:%d %b %Y", "--format=%h of %cd"]) {
            println!(
                "cargo:rustc-env=COACH_BUILD={}",
                name.replace(" of 0", " of ")
            );
        }
        // git writes this file on every commit and checkout, and the name is then made again
        if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
            println!("cargo:rerun-if-changed={log}");
        }
    }
    tauri_build::build();
}
