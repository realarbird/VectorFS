//! Repository tasks. `cargo xtask verify` runs every check CI runs, in the same order, and
//! `cargo xtask package` lays out the app for the user to try (`package.rs`), and
//! `cargo xtask seed` writes an airport's seed manifest (`seed.rs`), `cargo xtask airports`
//! makes the airport database (`airports.rs`), `cargo xtask stations` the radio stations'
//! (`stations.rs`), and `cargo xtask windsocks` the windsocks' (`windsocks.rs`).

mod airports;
mod dry_ground;
mod package;
mod seed;
mod stations;
mod windsocks;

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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result =
        match args.first().map(String::as_str) {
            Some("verify") => verify(),
            Some("scan") => scan(),
            Some("package") => package::run(&args[1..]),
            Some("seed") => seed::run(&args[1..]),
            Some("airports") => airports::run(&args[1..]),
            Some("stations") => stations::run(&args[1..]),
            Some("dry-ground") => dry_ground::run(&args[1..]),
            Some("windsocks") => windsocks::run(&args[1..]),
            _ => Err("usage: cargo xtask <verify|scan|package|seed|airports|stations|dry-ground|windsocks>"
                .to_owned()),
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
            let check_ui_hex = is_vfs_ui_non_token_source(&path);
            for (index, line) in text.lines().enumerate() {
                if let Some(rule) = violation(line) {
                    failures.push(format!("{}:{} {rule}: {}", path.display(), index + 1, line.trim()));
                }
                if check_ui_hex && has_hex_color_literal(line) {
                    failures.push(format!(
                        "{}:{} hex color literal outside crates/vfs-ui/src/tokens.rs: {}",
                        path.display(),
                        index + 1,
                        line.trim()
                    ));
                }
            }
        }
    }
}

fn is_vfs_ui_non_token_source(path: &Path) -> bool {
    let mut in_vfs_ui = false;
    for component in path.components() {
        if component.as_os_str() == "vfs-ui" {
            in_vfs_ui = true;
            break;
        }
    }
    if !in_vfs_ui {
        return false;
    }
    let is_code = path.extension().is_some_and(|ext| ext == "rs" || ext == "wgsl");
    let is_tokens = path.file_name().is_some_and(|name| name == "tokens.rs");
    is_code && !is_tokens
}

fn has_hex_color_literal(line: &str) -> bool {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'#' {
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let next = bytes.get(i + 1).copied();
            if next != Some(b'[')
                && next != Some(b'!')
                && !prev.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                let mut hex_len = 0;
                while i + 1 + hex_len < len && bytes[i + 1 + hex_len].is_ascii_hexdigit() {
                    hex_len += 1;
                }
                let after = bytes.get(i + 1 + hex_len).copied();
                let word_boundary = !after.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
                if word_boundary && matches!(hex_len, 3 | 4 | 6 | 8) {
                    return true;
                }
            }
        } else if bytes[i] == b'0' && matches!(bytes.get(i + 1).copied(), Some(b'x' | b'X')) {
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            if !prev.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
                let mut j = i + 2;
                let mut hex_digits = 0;
                while j < len && (bytes[j].is_ascii_hexdigit() || bytes[j] == b'_') {
                    if bytes[j].is_ascii_hexdigit() {
                        hex_digits += 1;
                    }
                    j += 1;
                }
                let after = bytes.get(j).copied();
                let word_boundary = !after.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
                if word_boundary && matches!(hex_digits, 6 | 8) {
                    return true;
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    false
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

/// The workspace being checked. `cargo run` names the manifest at run time; the path compiled in
/// is only a fallback, because checkouts that share a target directory share this binary, and
/// it would check whichever checkout built it last.
fn root() -> PathBuf {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
    manifest.parent().map(Path::to_path_buf).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{has_hex_color_literal, is_vfs_ui_non_token_source};

    #[test]
    fn detects_hex_color_literals() {
        assert!(has_hex_color_literal("let paper = \"#f2efe6\";"));
        assert!(has_hex_color_literal("let ink = 0x14181b;"));
        assert!(has_hex_color_literal("let rgba = 0x14_18_1B_FF;"));
        assert!(has_hex_color_literal("let short = \"#fff\";"));
        assert!(!has_hex_color_literal("#[derive(Debug, Clone)]"));
        assert!(!has_hex_color_literal("const NARROW_NBSP: char = '\\u{202F}';"));
        assert!(!has_hex_color_literal("let mask = 0xFF;"));
    }

    #[test]
    fn enforces_only_on_non_token_vfs_ui_sources() {
        assert!(is_vfs_ui_non_token_source(Path::new("crates/vfs-ui/src/lib.rs")));
        assert!(is_vfs_ui_non_token_source(Path::new("crates/vfs-ui/src/pause_menu.rs")));
        assert!(!is_vfs_ui_non_token_source(Path::new("crates/vfs-ui/src/tokens.rs")));
        assert!(!is_vfs_ui_non_token_source(Path::new("crates/vfs-render/src/renderer.rs")));
    }
}
