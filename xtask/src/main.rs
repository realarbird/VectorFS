//! Repository tasks. `cargo xtask verify` runs every check CI runs, in the same order.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Directories whose sources must stay free of unfinished-work markers. xtask itself is excluded,
/// since it has to spell the markers out.
const SCAN_ROOTS: [&str; 2] = ["crates", "tools"];
const SCAN_EXTENSIONS: [&str; 3] = ["rs", "wgsl", "toml"];
const MARKERS: [&str; 5] = ["TODO", "FIXME", "HACK", "XXX", "STUB"];
const STUB_WORDING: [&str; 5] =
    ["not implemented", "placeholder telemetry", "mock data", "mocked data", "simplified stub"];

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    let result = match task.as_deref() {
        Some("verify") => verify(),
        Some("scan") => scan(),
        _ => Err("usage: cargo xtask <verify|scan>".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn verify() -> Result<(), String> {
    cargo(&["fmt", "--all", "--check"])?;
    scan()?;
    cargo(&["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"])?;
    cargo(&["test", "--workspace", "--locked"])
}

fn cargo(args: &[&str]) -> Result<(), String> {
    let program = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    eprintln!("cargo {}", args.join(" "));
    let status = Command::new(program).args(args).current_dir(root()).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("cargo {} failed", args.join(" "))) }
}

fn scan() -> Result<(), String> {
    let mut failures = Vec::new();
    for dir in SCAN_ROOTS {
        walk(&root().join(dir), &mut failures);
    }
    if failures.is_empty() {
        return Ok(());
    }
    Err(format!("Banned patterns found:\n{}", failures.join("\n")))
}

fn walk(dir: &Path, failures: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, failures);
        } else if path.extension().is_some_and(|ext| SCAN_EXTENSIONS.iter().any(|allowed| ext == *allowed))
            && let Ok(text) = fs::read_to_string(&path)
        {
            for (index, line) in text.lines().enumerate() {
                if let Some(rule) = violation(line) {
                    failures.push(format!("{}:{} {rule}: {}", path.display(), index + 1, line.trim()));
                }
            }
        }
    }
}

fn violation(line: &str) -> Option<&'static str> {
    if line.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| MARKERS.contains(&word)) {
        return Some("unfinished-work marker");
    }
    let lower = line.to_lowercase();
    if STUB_WORDING.iter().any(|phrase| lower.contains(phrase)) {
        return Some("stub wording");
    }
    if line.chars().any(is_emoji) {
        return Some("emoji");
    }
    None
}

fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0xFE0F)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_path_buf).unwrap_or_default()
}
