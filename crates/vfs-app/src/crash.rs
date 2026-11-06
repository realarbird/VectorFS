//! Crash reports. Every panic, on any thread, writes a report before it unwinds, and the
//! simulation thread's panic stops the flight with its message instead of freezing the window.
//!
//! Reports stay on this machine: `~/Library/Logs/VectorFS` on macOS, `%LOCALAPPDATA%\VectorFS\logs`
//! on Windows. They hold the version, OS, thread, message, location and backtrace, nothing else.

use std::any::Any;
use std::io;
use std::path::{Path, PathBuf};

/// Reports beyond this many are deleted, oldest first.
const KEPT: usize = 20;

pub fn install() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let location = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
        let text = report(
            thread.name().unwrap_or("unnamed"),
            &message(info.payload()),
            location.as_deref(),
            &std::backtrace::Backtrace::force_capture().to_string(),
        );
        match dir().map(|dir| write(&dir, thread.name().unwrap_or("unnamed"), &text)) {
            Some(Ok(path)) => eprintln!("crash report written to {}", path.display()),
            Some(Err(error)) => eprintln!("could not write a crash report: {error}"),
            None => eprintln!("no place for crash reports: HOME is not set"),
        }
        default(info);
    }));
}

/// A panic payload as text.
pub fn message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "a panic with no message".to_owned()
    }
}

fn report(thread: &str, message: &str, location: Option<&str>, backtrace: &str) -> String {
    format!(
        "VectorFS {} crash report\ntime: {}\nos: {} {}\nthread: {thread}\nmessage: {message}\nat: {}\n\n{backtrace}\n",
        env!("CARGO_PKG_VERSION"),
        now().format("%Y-%m-%d %H:%M:%S UTC"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        location.unwrap_or("unknown"),
    )
}

fn now() -> chrono::DateTime<chrono::Utc> {
    std::time::SystemTime::now().into()
}

/// Where reports go on this platform.
pub fn dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("VectorFS").join("logs"))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Logs/VectorFS"))
    } else {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state/vectorfs"))
    }
}

/// Writes one report into `dir` and prunes old ones.
fn write(dir: &Path, thread: &str, text: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let thread: String =
        thread.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let stamp = now().format("%Y%m%d-%H%M%S%.3f");
    let path = dir.join(format!("crash-{stamp}-{thread}.txt"));
    std::fs::write(&path, text)?;
    prune(dir)?;
    Ok(path)
}

fn prune(dir: &Path) -> io::Result<()> {
    let mut reports: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("crash-") && n.ends_with(".txt"))
        })
        .collect();
    // Names sort by time.
    reports.sort();
    let excess = reports.len().saturating_sub(KEPT);
    for old in &reports[..excess] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vectorfs-crash-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_report_names_the_thread_message_and_place() {
        let text = report("vectorfs-sim", "attitude went non-finite", Some("flight.rs:10:5"), "0: frame");
        assert!(text.contains("thread: vectorfs-sim"));
        assert!(text.contains("message: attitude went non-finite"));
        assert!(text.contains("at: flight.rs:10:5"));
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn reports_are_written_and_only_the_newest_are_kept() {
        let dir = scratch("prune");
        for i in 0..(KEPT + 5) {
            std::fs::create_dir_all(&dir).expect("dir");
            std::fs::write(dir.join(format!("crash-20260101-0000{i:02}.000-old.txt")), "old").expect("old");
        }
        std::fs::write(dir.join("notes.txt"), "keep me").expect("other");
        let path = write(&dir, "vectorfs sim/1", "new").expect("write");
        assert!(
            path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("-vectorfs_sim_1.txt"))
        );
        let names: Vec<String> = std::fs::read_dir(&dir)
            .expect("read")
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        assert_eq!(names.iter().filter(|n| n.starts_with("crash-")).count(), KEPT);
        assert!(names.contains(&"notes.txt".to_owned()));
        assert!(path.exists(), "the newest report survives pruning");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn panic_payloads_read_as_text() {
        let caught = std::panic::catch_unwind(|| panic!("boom {}", 7)).expect_err("panics");
        assert_eq!(message(caught.as_ref()), "boom 7");
        let caught = std::panic::catch_unwind(|| std::panic::panic_any(42u8)).expect_err("panics");
        assert_eq!(message(caught.as_ref()), "a panic with no message");
    }
}
