//! Settings kept between launches (docs/design/m8-settings.md).
//!
//! [`Store::open`] reads `<config>/settings.json` once per launch. It never fails the launch:
//! a file it can't read is set aside as `settings.json.bad-<UTC time>`, and a notice names it.
//! [`Store::changed`] saves a changed value, at most once a second, and [`Store::quit`] saves
//! the last one. Each save writes a temporary file and renames it over the old one, so a crash
//! leaves the old file whole.
//!
//! The store is generic, so it doesn't depend on what the settings are. The settings implement
//! [`Stored`].

// Step 2 wires it to the UI's settings once UI step 2 lands (docs/design/m8-settings.md).
#![cfg_attr(not(test), allow(dead_code))]

use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// The file's name in the config folder.
pub const FILE: &str = "settings.json";

/// Changes closer together than this are saved once.
const COALESCE: Duration = Duration::from_secs(1);

/// The most `-2`, `-3`, … tried after a quarantine name that's taken.
const MAX_SET_ASIDE: u32 = 100;

/// A temporary file last changed at least this long ago is a crashed run's, and a save removes
/// it. A newer one may be a second instance's save in progress, so it's left.
const STALE_TEMPORARY: Duration = Duration::from_secs(600);

/// Settings the store keeps. Their serialized form is a JSON object whose first field is
/// `schema_version`, equal to [`Stored::VERSION`] in the value being saved.
pub trait Stored: Serialize + DeserializeOwned + PartialEq + Clone + Default {
    /// This build's schema version, from 1.
    const VERSION: u32;
    /// Whether every value is one the app can use. Checked on every read and every save.
    fn validate(&self) -> Result<(), String>;
    /// One step up: a version `from` file's JSON (`from` < `VERSION`) as version `from + 1`,
    /// `schema_version` included.
    fn migrate(from: u32, value: serde_json::Value) -> Result<serde_json::Value, String>;
}

/// What [`Store::open`] read, and the notice for the UI's banner, if any.
#[derive(Debug, PartialEq)]
pub struct Opened<T> {
    pub settings: T,
    pub notice: Option<String>,
}

/// Why a file wasn't read.
#[derive(Debug, PartialEq)]
enum Unreadable {
    /// Anything wrong with it, with the reason for the log.
    Bad(String),
    /// Written by a newer build.
    Newer(u64),
}

/// The settings' file, and what was last saved there.
#[derive(Debug)]
pub struct Store<T> {
    /// The file, or `None` when nothing is saved: no config folder, or a file that couldn't be
    /// set aside.
    file: Option<PathBuf>,
    /// The value the file holds, as far as this run knows.
    saved: T,
    /// When the last save was tried.
    tried: Option<Instant>,
    /// Whether a failed save's notice was given.
    failed: bool,
    #[cfg(test)]
    fault: Option<Fault>,
}

/// A failure the tests inject: a save fails after writing its temporary file, before the
/// rename.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fault;

impl<T: Stored> Store<T> {
    /// Reads the settings in `config`, once per launch. `now` names a set-aside file.
    pub fn open(config: Option<&Path>, now: SystemTime) -> (Self, Opened<T>) {
        Self::open_with(config, now, set_aside)
    }

    /// [`Store::open`], setting an unreadable file aside with `set_aside`.
    fn open_with(
        config: Option<&Path>,
        now: SystemTime,
        set_aside: impl Fn(&Path, SystemTime) -> io::Result<String>,
    ) -> (Self, Opened<T>) {
        let store = |file: Option<PathBuf>, saved: &T| Self {
            file,
            saved: saved.clone(),
            tried: None,
            failed: false,
            #[cfg(test)]
            fault: None,
        };
        let Some(config) = config else {
            let settings = T::default();
            return (store(None, &settings), Opened { settings, notice: None });
        };
        let file = config.join(FILE);
        let unreadable = match read::<T>(&file) {
            Ok(Some(settings)) => return (store(Some(file), &settings), Opened { settings, notice: None }),
            Ok(None) => {
                let settings = T::default();
                return (store(Some(file), &settings), Opened { settings, notice: None });
            }
            Err(unreadable) => unreadable,
        };
        let settings = T::default();
        match set_aside(&file, now) {
            Ok(name) => {
                let notice = match unreadable {
                    Unreadable::Bad(reason) => {
                        log::warn!("settings: {} unreadable ({reason}); set aside as {name}", file.display());
                        format!("Previous settings file was unreadable and saved as {name}.")
                    }
                    Unreadable::Newer(version) => {
                        log::warn!(
                            "settings: {} is version {version}, newer than {}; set aside as {name}",
                            file.display(),
                            T::VERSION
                        );
                        format!("Settings from a newer VectorFS were set aside as {name}.")
                    }
                };
                (store(Some(file), &settings), Opened { settings, notice: Some(notice) })
            }
            Err(error) => {
                log::warn!(
                    "settings: {} unreadable ({unreadable:?}) and not set aside ({error}); not saving",
                    file.display()
                );
                let notice =
                    "Settings couldn't be read or set aside; they won't be saved this session.".to_owned();
                (store(None, &settings), Opened { settings, notice: Some(notice) })
            }
        }
    }

    /// The settings may have changed this frame. A changed value is saved, at most once a
    /// second; a change inside that second is saved by a later call, or by [`Store::quit`].
    /// Returns a notice the first time a save fails.
    pub fn changed(&mut self, value: &T, now: Instant) -> Option<String> {
        if self.file.is_none() || *value == self.saved {
            return None;
        }
        if self.tried.is_some_and(|tried| now.saturating_duration_since(tried) < COALESCE) {
            return None;
        }
        self.tried = Some(now);
        self.save(value)
    }

    /// The app is quitting: saves the value if it isn't what the file holds.
    pub fn quit(&mut self, value: &T) -> Option<String> {
        if self.file.is_none() || *value == self.saved {
            return None;
        }
        self.save(value)
    }

    fn save(&mut self, value: &T) -> Option<String> {
        let file = self.file.as_ref()?;
        match self.write(file, value) {
            Ok(()) => {
                self.saved = value.clone();
                None
            }
            Err(error) => {
                log::warn!("settings: couldn't save {}: {error}", file.display());
                (!std::mem::replace(&mut self.failed, true))
                    .then(|| format!("Settings couldn't be saved: {error}."))
            }
        }
    }

    fn write(&self, file: &Path, value: &T) -> io::Result<()> {
        let text = to_text(value).map_err(io::Error::other)?;
        let dir = file.parent().ok_or_else(|| io::Error::other("no folder"))?;
        fs::create_dir_all(dir)?;
        let temporary = dir.join(format!("{FILE}.tmp-{}", std::process::id()));
        let written = (|| {
            let mut out = fs::File::create(&temporary)?;
            out.write_all(text.as_bytes())?;
            out.sync_all()?;
            #[cfg(test)]
            if self.fault == Some(Fault) {
                return Err(io::Error::other("injected"));
            }
            fs::rename(&temporary, file)
        })();
        if let Err(error) = written {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        #[cfg(unix)]
        fs::File::open(dir)?.sync_all()?;
        // A crashed run's temporary files: those last changed STALE_TEMPORARY ago or more. A file
        // whose time can't be read, or is in the future, is left.
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let temporary =
                    entry.file_name().to_str().is_some_and(|name| name.starts_with(&format!("{FILE}.tmp-")));
                let age = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                if temporary && age.is_some_and(|age| age >= STALE_TEMPORARY) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Ok(())
    }
}

/// The file's text for `value`: pretty JSON and a newline, `schema_version` first.
fn to_text<T: Stored>(value: &T) -> Result<String, String> {
    value.validate().map_err(|reason| format!("not valid: {reason}"))?;
    let mut text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    let head = format!("{{\n  \"schema_version\": {},", T::VERSION);
    if !text.starts_with(&head) {
        return Err(format!("not version {}'s object with schema_version first", T::VERSION));
    }
    text.push('\n');
    Ok(text)
}

/// The settings in `file`: `None` when there's no file, else exactly version `T::VERSION`'s
/// shape after any migrations, and valid.
fn read<T: Stored>(file: &Path) -> Result<Option<T>, Unreadable> {
    let bad = |reason: String| Unreadable::Bad(reason);
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(bad(error.to_string())),
    };
    let text = String::from_utf8(bytes).map_err(|_| bad("not UTF-8".into()))?;
    let mut value: serde_json::Value = serde_json::from_str(&text).map_err(|error| bad(error.to_string()))?;
    let version = |value: &serde_json::Value| value.get("schema_version").and_then(serde_json::Value::as_u64);
    let mut at = version(&value).filter(|&v| v >= 1).ok_or_else(|| bad("no schema_version from 1".into()))?;
    if at > u64::from(T::VERSION) {
        return Err(Unreadable::Newer(at));
    }
    while at < u64::from(T::VERSION) {
        value =
            T::migrate(at as u32, value).map_err(|reason| bad(format!("migrating from {at}: {reason}")))?;
        at += 1;
        if version(&value) != Some(at) {
            return Err(bad(format!("the migration to {at} didn't set schema_version")));
        }
    }
    let settings: T = serde_json::from_value(value.clone()).map_err(|error| bad(error.to_string()))?;
    // Exactly the shape: what this value writes reads back as the file did, so no field is
    // missing, unknown or rounded.
    let again: serde_json::Value = serde_json::to_string(&settings)
        .and_then(|text| serde_json::from_str(&text))
        .map_err(|error| bad(error.to_string()))?;
    if again != value {
        return Err(bad(format!("not exactly version {}'s fields", T::VERSION)));
    }
    settings.validate().map_err(|reason| bad(format!("not valid: {reason}")))?;
    Ok(Some(settings))
}

/// Renames `file` in its folder to `settings.json.bad-YYYYMMDD-HHMMSS`, UTC, with `-2`, `-3`, …
/// when that's taken. Returns the new name.
fn set_aside(file: &Path, now: SystemTime) -> io::Result<String> {
    let dir = file.parent().ok_or_else(|| io::Error::other("no folder"))?;
    let stamp = chrono::DateTime::<chrono::Utc>::from(now).format("%Y%m%d-%H%M%S");
    for n in 1..=MAX_SET_ASIDE {
        let name = if n == 1 { format!("{FILE}.bad-{stamp}") } else { format!("{FILE}.bad-{stamp}-{n}") };
        let to = dir.join(&name);
        if fs::symlink_metadata(&to).is_ok() {
            continue;
        }
        fs::rename(file, &to)?;
        return Ok(name);
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "every set-aside name is taken"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    /// A small stand-in for the UI's settings, at version 2. Version 1 had no airport.
    #[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
    struct Prefs {
        schema_version: u32,
        scale: f32,
        muted: bool,
        airport: String,
    }

    impl Default for Prefs {
        fn default() -> Self {
            Self { schema_version: 2, scale: 1.0, muted: false, airport: "KJAC".into() }
        }
    }

    impl Stored for Prefs {
        const VERSION: u32 = 2;
        fn validate(&self) -> Result<(), String> {
            if !(self.scale.is_finite() && (0.5..=2.0).contains(&self.scale)) {
                return Err(format!("scale {}", self.scale));
            }
            if self.airport.is_empty() {
                return Err("no airport".into());
            }
            Ok(())
        }
        fn migrate(from: u32, mut value: serde_json::Value) -> Result<serde_json::Value, String> {
            match from {
                1 => {
                    let object = value.as_object_mut().ok_or("not an object")?;
                    object.insert("schema_version".into(), 2.into());
                    object.insert("airport".into(), "KJAC".into());
                    Ok(value)
                }
                _ => Err(format!("no migration from {from}")),
            }
        }
    }

    /// Version 1's file, as that build wrote it.
    const VERSION_1: &str = "{\n  \"schema_version\": 1,\n  \"scale\": 0.85,\n  \"muted\": true\n}\n";

    /// A fresh, empty folder under the system's temporary folder, removed when dropped.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("vfs-settings-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn file(&self) -> PathBuf {
            self.0.join(FILE)
        }
        /// Every name in the folder, sorted.
        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// 13 December 2026, 20:15:00 UTC.
    fn when() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_797_192_900)
    }

    fn open(folder: &Folder) -> (Store<Prefs>, Opened<Prefs>) {
        Store::open(Some(&folder.0), when())
    }

    fn changed() -> Prefs {
        Prefs { scale: 0.75, muted: true, airport: "KBOS".into(), ..Prefs::default() }
    }

    #[test]
    fn the_stamp_is_utc() {
        assert_eq!(
            chrono::DateTime::<chrono::Utc>::from(when()).format("%Y%m%d-%H%M%S").to_string(),
            "20261213-201500"
        );
    }

    /// Gate 2: the defaults saved and read back are equal, the same value writes the same bytes,
    /// and version 1's file reads through its migration.
    #[test]
    fn gate_2_round_trip_stability_and_version_1() {
        let folder = Folder::new("round-trip");
        let (mut store, opened) = open(&folder);
        assert_eq!(opened, Opened { settings: Prefs::default(), notice: None }, "no file: the defaults");
        assert!(folder.names().is_empty(), "reading writes nothing");
        assert_eq!(store.quit(&changed()), None);
        let first = fs::read(folder.file()).unwrap();
        assert!(first.starts_with(b"{\n  \"schema_version\": 2,"));
        assert!(first.ends_with(b"}\n"));
        let (mut again, opened) = open(&folder);
        assert_eq!(opened, Opened { settings: changed(), notice: None });
        // The same value doesn't write; written anew, it's the same bytes.
        assert_eq!(again.quit(&changed()), None);
        let mut other = Store::<Prefs>::open(Some(&folder.0), when()).0;
        other.saved = Prefs::default();
        assert_eq!(other.quit(&changed()), None);
        assert_eq!(fs::read(folder.file()).unwrap(), first);
        // The defaults, through the file.
        let (mut store2, _) = open(&folder);
        store2.quit(&Prefs::default());
        assert_eq!(open(&folder).1.settings, Prefs::default());
        drop(store);

        let folder = Folder::new("version-1");
        fs::write(folder.file(), VERSION_1).unwrap();
        let (_, opened) = open(&folder);
        assert_eq!(
            opened,
            Opened { settings: Prefs { scale: 0.85, muted: true, ..Prefs::default() }, notice: None }
        );
        assert_eq!(
            fs::read_to_string(folder.file()).unwrap(),
            VERSION_1,
            "migrated in memory, not rewritten"
        );
    }

    /// Gate 3: every unreadable file is set aside with its bytes, the defaults come back, and the
    /// notice names it.
    #[test]
    fn gate_3_unreadable_files_are_set_aside_whole() {
        let good = to_text(&changed()).unwrap();
        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            ("empty", Vec::new(), "unreadable"),
            ("not UTF-8", b"{\"schema_version\": 2, \"airport\": \"\xff\"}".to_vec(), "unreadable"),
            ("truncated", good.as_bytes()[..good.len() / 2].to_vec(), "unreadable"),
            ("wrong type", good.replace("\"muted\": true", "\"muted\": \"yes\"").into_bytes(), "unreadable"),
            (
                "unknown field",
                good.replace("\"muted\": true", "\"muted\": true,\n  \"volume\": 3").into_bytes(),
                "unreadable",
            ),
            ("missing field", good.replace("\"muted\": true,\n", "").into_bytes(), "unreadable"),
            ("invalid", good.replace("0.75", "7.5").into_bytes(), "unreadable"),
            ("rounded", good.replace("0.75", "0.7500000001").into_bytes(), "unreadable"),
            ("newer", good.replace("\"schema_version\": 2", "\"schema_version\": 3").into_bytes(), "newer"),
            (
                "version zero",
                good.replace("\"schema_version\": 2", "\"schema_version\": 0").into_bytes(),
                "unreadable",
            ),
            (
                "version text",
                good.replace("\"schema_version\": 2", "\"schema_version\": \"2\"").into_bytes(),
                "unreadable",
            ),
            ("not an object", b"[2]".to_vec(), "unreadable"),
        ];
        assert_eq!(open_bytes("sanity", good.as_bytes()).1.notice, None, "the good file reads");
        for (what, bytes, kind) in cases {
            let (folder, opened) = open_bytes(what, &bytes);
            assert_eq!(opened.settings, Prefs::default(), "{what}");
            let name = "settings.json.bad-20261213-201500";
            let notice = opened.notice.unwrap_or_else(|| panic!("{what}: no notice"));
            assert!(notice.contains(name), "{what}: {notice}");
            assert_eq!(notice.contains("newer"), kind == "newer", "{what}: {notice}");
            assert_eq!(folder.names(), [name], "{what}");
            assert_eq!(fs::read(folder.0.join(name)).unwrap(), bytes, "{what}: its bytes");
        }

        // A folder in the file's place.
        let folder = Folder::new("folder");
        fs::create_dir(folder.file()).unwrap();
        fs::write(folder.file().join("inside"), "x").unwrap();
        let (_, opened) = open(&folder);
        assert!(opened.notice.unwrap().contains("settings.json.bad-20261213-201500"));
        assert_eq!(fs::read(folder.0.join("settings.json.bad-20261213-201500/inside")).unwrap(), b"x");

        // Two in the same second get distinct names.
        let folder = Folder::new("twice");
        for n in ["", "-2", "-3"] {
            fs::write(folder.file(), "nonsense").unwrap();
            let notice = open(&folder).1.notice.unwrap();
            assert!(notice.contains(&format!("settings.json.bad-20261213-201500{n}.")), "{notice}");
        }
        assert_eq!(folder.names().len(), 3);
    }

    fn open_bytes(what: &str, bytes: &[u8]) -> (Folder, Opened<Prefs>) {
        let folder = Folder::new(&what.replace(' ', "-"));
        fs::write(folder.file(), bytes).unwrap();
        let (_, opened) = open(&folder);
        (folder, opened)
    }

    /// Gate 4: a file that can't be set aside is never overwritten.
    #[test]
    fn gate_4_a_failed_set_aside_turns_saving_off() {
        let folder = Folder::new("set-aside-fails");
        fs::write(folder.file(), "nonsense").unwrap();
        let (mut store, opened) =
            Store::<Prefs>::open_with(Some(&folder.0), when(), |_, _| Err(io::Error::other("injected")));
        assert_eq!(opened.settings, Prefs::default());
        assert_eq!(
            opened.notice.as_deref(),
            Some("Settings couldn't be read or set aside; they won't be saved this session.")
        );
        let start = Instant::now();
        assert_eq!(store.changed(&changed(), start), None);
        assert_eq!(store.changed(&changed(), start + Duration::from_secs(5)), None);
        assert_eq!(store.quit(&changed()), None);
        assert_eq!(folder.names(), [FILE]);
        assert_eq!(fs::read(folder.file()).unwrap(), b"nonsense");
    }

    /// Gate 5: a save that fails before its rename leaves the old file whole; a crashed run's
    /// temporary file is ignored, and the next save removes it once it's STALE_TEMPORARY old. A
    /// newer one, as a second instance's save in progress, is left.
    #[test]
    fn gate_5_saves_are_atomic() {
        let folder = Folder::new("atomic");
        let (mut store, _) = open(&folder);
        store.quit(&changed());
        let before = fs::read(folder.file()).unwrap();
        let (mut failing, _) = open(&folder);
        failing.fault = Some(Fault);
        let notice = failing.quit(&Prefs::default()).unwrap();
        assert!(notice.starts_with("Settings couldn't be saved: "), "{notice}");
        assert_eq!(failing.quit(&Prefs { muted: false, ..changed() }), None, "the notice is given once");
        assert_eq!(fs::read(folder.file()).unwrap(), before);
        assert_eq!(folder.names(), [FILE], "no temporary file is left");

        let stale = folder.0.join(format!("{FILE}.tmp-999999"));
        fs::write(&stale, "{ half").unwrap();
        let changed_at = |path: &Path, ago: Duration| {
            let when = SystemTime::now() - ago;
            fs::File::options().write(true).open(path).unwrap().set_modified(when).unwrap();
        };
        changed_at(&stale, STALE_TEMPORARY + Duration::from_secs(5));
        let in_progress = folder.0.join(format!("{FILE}.tmp-999998"));
        fs::write(&in_progress, "{ ha").unwrap();
        changed_at(&in_progress, STALE_TEMPORARY - Duration::from_secs(60));
        let (mut store, opened) = open(&folder);
        assert_eq!(opened, Opened { settings: changed(), notice: None }, "the stale file is ignored");
        store.quit(&Prefs::default());
        let in_progress_name = format!("{FILE}.tmp-999998");
        assert_eq!(
            folder.names(),
            [FILE, in_progress_name.as_str()],
            "the stale file is removed by the next save, and the newer one left"
        );
        assert_eq!(fs::read(&in_progress).unwrap(), b"{ ha");
        assert_eq!(open(&folder).1.settings, Prefs::default());
    }

    /// Gate 6: without a config folder nothing is written anywhere.
    #[test]
    fn gate_6_no_folder_writes_nothing() {
        let folder = Folder::new("no-folder");
        let (mut store, opened) = Store::<Prefs>::open(None, when());
        assert_eq!(opened, Opened { settings: Prefs::default(), notice: None });
        let start = Instant::now();
        assert_eq!(store.changed(&changed(), start), None);
        assert_eq!(store.changed(&Prefs::default(), start + Duration::from_secs(2)), None);
        assert_eq!(store.quit(&changed()), None);
        assert!(folder.names().is_empty());
        // A config folder that doesn't exist yet is made by the first save, not by reading.
        let missing = folder.0.join("config");
        let (mut store, _) = Store::<Prefs>::open(Some(&missing), when());
        assert!(!missing.exists());
        store.quit(&changed());
        assert_eq!(Store::<Prefs>::open(Some(&missing), when()).1.settings, changed());
    }

    /// Gate 7: changes within a second are saved once, a later change saves again, and quitting
    /// saves the last.
    #[test]
    fn gate_7_saves_are_coalesced() {
        let folder = Folder::new("coalesce");
        let (mut store, _) = open(&folder);
        let read = || open(&folder).1.settings;
        let start = Instant::now();
        let a = Prefs { scale: 0.6, ..Prefs::default() };
        let b = Prefs { scale: 0.7, ..Prefs::default() };
        let c = Prefs { scale: 0.8, ..Prefs::default() };
        store.changed(&Prefs::default(), start);
        assert!(folder.names().is_empty(), "no change, no write");
        store.changed(&a, start);
        assert_eq!(read(), a);
        store.changed(&b, start + Duration::from_millis(500));
        assert_eq!(read(), a, "within the second");
        store.changed(&b, start + Duration::from_millis(999));
        assert_eq!(read(), a);
        store.changed(&b, start + Duration::from_millis(1_000));
        assert_eq!(read(), b, "a second on");
        store.changed(&c, start + Duration::from_millis(1_100));
        assert_eq!(read(), b);
        store.quit(&c);
        assert_eq!(read(), c, "quitting saves the last");
    }

    /// A value that isn't valid isn't written, so the next launch doesn't set its file aside.
    #[test]
    fn an_invalid_value_isnt_saved() {
        let folder = Folder::new("invalid");
        let (mut store, _) = open(&folder);
        store.quit(&changed());
        let notice = store.quit(&Prefs { scale: f32::NAN, ..Prefs::default() }).unwrap();
        assert!(notice.contains("not valid"), "{notice}");
        assert_eq!(open(&folder).1, Opened { settings: changed(), notice: None });
        assert_eq!(
            to_text(&Prefs { schema_version: 1, ..Prefs::default() }),
            Err("not version 2's object with schema_version first".into())
        );
    }
}
