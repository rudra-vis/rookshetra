//! Repo checks run by `make check`. Usage: `cargo xtask <check> [--root <dir>]`.

mod layer;
mod stubs;
mod types;
mod walk;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(check) = args.next() else {
        eprintln!("usage: cargo xtask <layer-check|stub-scan|types|types-check> [--root <dir>]");
        return ExitCode::from(2);
    };
    let root = match (args.next().as_deref(), args.next()) {
        (Some("--root"), Some(dir)) => PathBuf::from(dir),
        (None, _) => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."),
        _ => {
            eprintln!("expected `--root <dir>` or nothing");
            return ExitCode::from(2);
        }
    };
    let problems = match check.as_str() {
        "layer-check" => layer::check(&root),
        "stub-scan" => stubs::check(&root),
        "types-check" => types::check(&root),
        "types" => match types::generate(&root) {
            Ok(()) => Vec::new(),
            Err(e) => vec![e],
        },
        other => {
            eprintln!("unknown check {other:?}");
            return ExitCode::from(2);
        }
    };
    if problems.is_empty() {
        println!("{check}: ok");
        ExitCode::SUCCESS
    } else {
        for p in &problems {
            eprintln!("{check}: {p}");
        }
        eprintln!("{check}: {} problem(s)", problems.len());
        ExitCode::FAILURE
    }
}
