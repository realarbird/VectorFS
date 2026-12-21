//! The packaged app's log file (docs/design/m8-app-log.md). macOS discards the standard error of
//! an app opened from Finder, so in a bundle or portable folder each launch also writes its log
//! to a file of its own beside the crash reports. A checkout logs to standard error only, as
//! before.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::locations::Install;

/// Launch logs beyond this many are deleted, oldest first.
const KEPT: usize = 10;

/// The most one launch writes to its file.
pub const LIMIT: u64 = 32 * 1024 * 1024;

/// The line written once in place of the record that would pass the limit.
const FINAL_LINE: &[u8] = b"log: 32 MiB reached; later lines go to standard error only\n";

/// The folder this install's launch logs go in: none in a checkout, else the crash reports'.
pub fn dir_for(install: &Install, crash_dir: Option<PathBuf>) -> Option<PathBuf> {
    match install {
        Install::Checkout => None,
        Install::Bundle { .. } | Install::Portable { .. } => crash_dir,
    }
}

/// Opens this launch's own file in `dir`, never over another, then prunes the older launches'.
/// Names start with the time, so they sort chronologically; the process id and a counter keep
/// simultaneous launches apart.
pub fn open(
    dir: &Path,
    now: chrono::DateTime<chrono::Utc>,
    pid: u32,
) -> io::Result<(std::fs::File, PathBuf)> {
    std::fs::create_dir_all(dir)?;
    let stamp = now.format("%Y%m%d-%H%M%S");
    for attempt in 0..1_000u32 {
        let name = if attempt == 0 {
            format!("vectorfs-{stamp}-{pid}.log")
        } else {
            format!("vectorfs-{stamp}-{pid}-{attempt}.log")
        };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                // A failed prune costs disk space, never the log.
                let _ = prune(dir, &path);
                return Ok((file, path));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "a thousand launch logs this second"))
}

/// Keeps the newest [`KEPT`] launch logs, `current` always among them. Other files are left.
fn prune(dir: &Path, current: &Path) -> io::Result<()> {
    let mut logs: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("vectorfs-") && n.ends_with(".log"))
        })
        .filter(|path| path != current)
        .collect();
    // Names sort by time.
    logs.sort();
    let excess = logs.len().saturating_sub(KEPT - 1);
    for old in &logs[..excess] {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// Sends each record to standard error (`first`) and to the launch's file (`second`), up to
/// `limit` bytes in the file. The logger writes a record in one call, so a record goes to the
/// file whole or not at all. Errors from either side are ignored: a failed write to one never
/// stops the other, and logging never fails the app.
pub struct Tee<A, B> {
    first: A,
    second: Option<B>,
    written: u64,
    limit: u64,
}

impl<A: Write, B: Write> Tee<A, B> {
    pub fn new(first: A, second: B, limit: u64) -> Self {
        Self { first, second: Some(second), written: 0, limit }
    }
}

impl<A: Write, B: Write> Write for Tee<A, B> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = self.first.write_all(buf);
        if let Some(file) = &mut self.second {
            if self.written + buf.len() as u64 > self.limit {
                let _ = file.write_all(FINAL_LINE);
                let _ = file.flush();
                self.second = None;
            } else {
                let _ = file.write_all(buf);
                self.written += buf.len() as u64;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = self.first.flush();
        if let Some(file) = &mut self.second {
            let _ = file.flush();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vectorfs-log-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn at(seconds: i64) -> chrono::DateTime<chrono::Utc> {
        // 16 December 2026, 05:46:40 UTC: newer than the test's December 1 files.
        chrono::DateTime::from_timestamp(1_797_400_000 + seconds, 0).expect("a time")
    }

    /// Gate 1: a checkout gets no file; a bundle and a portable folder get the crash folder.
    #[test]
    fn only_a_packaged_install_writes_a_file() {
        let crash = Some(PathBuf::from("/home/pilot/Library/Logs/VectorFS"));
        assert_eq!(dir_for(&Install::Checkout, crash.clone()), None);
        let bundle = Install::Bundle {
            app: PathBuf::from("/Applications/VectorFS.app"),
            resources: PathBuf::from("/Applications/VectorFS.app/Contents/Resources"),
        };
        assert_eq!(dir_for(&bundle, crash.clone()), crash);
        let portable = Install::Portable { root: PathBuf::from("/opt/vectorfs") };
        assert_eq!(dir_for(&portable, crash.clone()), crash);
        // No HOME means no crash folder, and so no file.
        assert_eq!(dir_for(&portable, None), None);
    }

    /// Gate 2: 1,000 records reach both sinks, byte for byte the same, in order.
    #[test]
    fn both_sinks_get_every_record() {
        let dir = scratch("tee");
        let (file, path) = open(&dir, at(0), 7).expect("opens");
        let mut tee = Tee::new(Vec::new(), file, LIMIT);
        let mut expected = Vec::new();
        for n in 0..1_000 {
            let record = format!("[2026-12-16T04:00:00Z INFO  vectorfs] record {n}\n");
            // As env_logger writes a record: one write_all, then a flush.
            tee.write_all(record.as_bytes()).expect("writes");
            tee.flush().expect("flushes");
            expected.extend_from_slice(record.as_bytes());
        }
        assert_eq!(tee.first, expected);
        assert_eq!(std::fs::read(&path).expect("reads"), expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gate 3: the newest 10 launch logs remain, the new one among them; crash reports and other
    /// files are untouched.
    #[test]
    fn pruning_keeps_the_newest_ten_and_nothing_else_is_touched() {
        let dir = scratch("prune");
        std::fs::create_dir_all(&dir).expect("dir");
        for n in 0..12 {
            std::fs::write(dir.join(format!("vectorfs-20261201-0000{n:02}-42.log")), "old").expect("old log");
        }
        for n in 0..3 {
            std::fs::write(dir.join(format!("crash-20261201-000000.000-42-00{n}-main.txt")), "crash")
                .expect("crash");
        }
        std::fs::write(dir.join("notes.txt"), "keep").expect("other");
        let (_, path) = open(&dir, at(0), 7).expect("opens");
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .expect("lists")
            .map(|e| e.expect("entry").file_name().into_string().expect("utf-8"))
            .collect();
        names.sort();
        let logs: Vec<&String> = names.iter().filter(|n| n.starts_with("vectorfs-")).collect();
        assert_eq!(logs.len(), KEPT, "{names:?}");
        assert!(logs.iter().any(|n| dir.join(n) == path), "the new log is kept: {names:?}");
        // The three oldest went.
        for n in 0..3 {
            assert!(!names.contains(&format!("vectorfs-20261201-0000{n:02}-42.log")), "{names:?}");
        }
        assert_eq!(names.iter().filter(|n| n.starts_with("crash-")).count(), 3);
        assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).expect("other"), "keep");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gate 4: the file stops at or under the limit plus the one final line, which is there
    /// exactly once; standard error still has every record.
    #[test]
    fn the_file_stops_at_its_limit() {
        let dir = scratch("bound");
        let (file, path) = open(&dir, at(0), 7).expect("opens");
        let limit = 4 * 1024;
        let mut tee = Tee::new(Vec::new(), file, limit);
        let mut all = Vec::new();
        for n in 0..1_000 {
            let record = format!("record {n} with some padding to fill the file faster\n");
            tee.write_all(record.as_bytes()).expect("writes");
            tee.flush().expect("flushes");
            all.extend_from_slice(record.as_bytes());
        }
        assert_eq!(tee.first, all);
        let kept = std::fs::read(&path).expect("reads");
        assert!(kept.len() as u64 <= limit + FINAL_LINE.len() as u64, "{} bytes", kept.len());
        assert!(kept.ends_with(FINAL_LINE));
        let text = String::from_utf8(kept.clone()).expect("utf-8");
        assert_eq!(text.matches("log: 32 MiB reached").count(), 1);
        // What came before the final line is the records' start, whole records only.
        let body = &kept[..kept.len() - FINAL_LINE.len()];
        assert_eq!(body, &all[..body.len()]);
        assert!(body.ends_with(b"\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gate 5: a folder that can't be made gives the reason, and no file.
    #[test]
    fn a_folder_that_cannot_be_made_is_an_error_not_a_panic() {
        let dir = scratch("blocked");
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("a-file");
        std::fs::write(&file, "x").expect("file");
        let under = file.join("logs");
        assert!(open(&under, at(0), 7).is_err());
        assert!(!under.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gate 6: two launches in the same second with the same process id get two files.
    #[test]
    fn simultaneous_launches_get_their_own_files() {
        let dir = scratch("collide");
        let (mut first, first_path) = open(&dir, at(0), 7).expect("first");
        let (mut second, second_path) = open(&dir, at(0), 7).expect("second");
        assert_ne!(first_path, second_path);
        first.write_all(b"first launch").expect("first write");
        second.write_all(b"second launch").expect("second write");
        assert_eq!(std::fs::read_to_string(&first_path).expect("first"), "first launch");
        assert_eq!(std::fs::read_to_string(&second_path).expect("second"), "second launch");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
