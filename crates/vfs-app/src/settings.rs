//! Pure, versioned UI settings contract (`UiSettings`) and safe startup scenery-cache clearing
//! (`docs/design/m8-ui-step2.md` §3.2, §3.6). Presets live in `presets.rs`.
//!
//! `crates/vfs-ui` never imports `serde` or reads disk: `vfs-app` holds `UiSettings` and passes
//! plain values into `vfs-ui`. M8 Part 3 wires atomic file I/O and quarantine handling under
//! `Locations::config` onto this contract without changing any `vfs-ui` API.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use vfs_input::AxisMapping;
use vfs_ui::{GraphicsPreset, InitialAircraftState};

/// Current schema version for [`UiSettings`].
pub const UI_SETTINGS_SCHEMA_VERSION: u32 = 1;

/// App-owned top-level folder names measured under the scenery cache root for the UI disk-usage
/// summary. Clearing delegates directly to [`vfs_world::cache::clear`].
pub const KNOWN_CACHE_SUBDIRS: [&str; 5] = ["terrarium", "openfreemap", "worldcover", "snow", "metar"];

/// Serializable graphics preset matching [`GraphicsPreset`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetChoice {
    Performance,
    #[default]
    Balanced,
    Quality,
    Custom,
}

impl From<GraphicsPreset> for PresetChoice {
    fn from(value: GraphicsPreset) -> Self {
        match value {
            GraphicsPreset::Performance => Self::Performance,
            GraphicsPreset::Balanced => Self::Balanced,
            GraphicsPreset::Quality => Self::Quality,
            GraphicsPreset::Custom => Self::Custom,
        }
    }
}

impl From<PresetChoice> for GraphicsPreset {
    fn from(value: PresetChoice) -> Self {
        match value {
            PresetChoice::Performance => Self::Performance,
            PresetChoice::Balanced => Self::Balanced,
            PresetChoice::Quality => Self::Quality,
            PresetChoice::Custom => Self::Custom,
        }
    }
}

/// Serializable initial flight state matching [`InitialAircraftState`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartState {
    RampColdAndDark,
    RunwayReady,
    #[default]
    FinalApproach,
}

impl From<InitialAircraftState> for StartState {
    fn from(value: InitialAircraftState) -> Self {
        match value {
            InitialAircraftState::RampColdAndDark => Self::RampColdAndDark,
            InitialAircraftState::RunwayReady => Self::RunwayReady,
            InitialAircraftState::FinalApproach => Self::FinalApproach,
        }
    }
}

impl From<StartState> for InitialAircraftState {
    fn from(value: StartState) -> Self {
        match value {
            StartState::RampColdAndDark => Self::RampColdAndDark,
            StartState::RunwayReady => Self::RunwayReady,
            StartState::FinalApproach => Self::FinalApproach,
        }
    }
}

/// Serializable mirror of the complete [`AxisMapping`] contract (all axis indices, deadzone,
/// response curve, and throttle mode).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxisMappingSettings {
    pub roll: usize,
    pub pitch: usize,
    pub yaw: usize,
    pub throttle: usize,
    pub deadzone: f64,
    pub curve: f64,
    pub absolute_throttle: bool,
}

impl Default for AxisMappingSettings {
    fn default() -> Self {
        Self::from(AxisMapping::default())
    }
}

impl From<AxisMapping> for AxisMappingSettings {
    fn from(m: AxisMapping) -> Self {
        let checked = m.checked();
        Self {
            roll: checked.roll,
            pitch: checked.pitch,
            yaw: checked.yaw,
            throttle: checked.throttle,
            deadzone: checked.deadzone,
            curve: checked.curve,
            absolute_throttle: checked.absolute_throttle,
        }
    }
}

impl AxisMappingSettings {
    /// Converts back into a validated [`AxisMapping`].
    pub fn into_checked(self) -> AxisMapping {
        AxisMapping {
            roll: self.roll,
            pitch: self.pitch,
            yaw: self.yaw,
            throttle: self.throttle,
            deadzone: self.deadzone,
            curve: self.curve,
            absolute_throttle: self.absolute_throttle,
        }
        .checked()
    }
}

/// Versioned UI & pilot settings persisted by M8 Part 3 (kept in memory in Step 2 with clean
/// load/save hooks).
///
/// Explicitly omits CLI-only flags (`dev_mode`), unimplemented locale/unit knobs, and window size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiSettings {
    pub schema_version: u32,
    pub first_run_completed: bool,
    pub preset: PresetChoice,
    pub render_scale: f32,
    pub sharpen: bool,
    pub reflections: bool,
    pub audio_muted: bool,
    pub axis_mapping: AxisMappingSettings,
    pub last_airport: String,
    pub last_runway: String,
    pub last_start_state: StartState,
    /// Scheduled from the Hangar Graphics/Cache sheet and executed at the start of the next launch
    /// before `World`/`Scenery`/`Terrain`/`SnowMaps` open cache streams.
    pub clear_cache_on_next_launch: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        let balanced = crate::presets::values(crate::presets::Preset::Balanced);
        let render_scale = match balanced.render {
            crate::presets::RenderSize::Scale(s) => s,
            crate::presets::RenderSize::Height(_) => 1.0,
        };
        Self {
            schema_version: UI_SETTINGS_SCHEMA_VERSION,
            first_run_completed: false,
            preset: PresetChoice::Balanced,
            render_scale,
            sharpen: balanced.sharpen,
            reflections: balanced.reflections,
            audio_muted: false,
            axis_mapping: AxisMappingSettings::default(),
            last_airport: "KJAC".to_owned(),
            last_runway: "19".to_owned(),
            last_start_state: StartState::FinalApproach,
            clear_cache_on_next_launch: false,
        }
    }
}

impl crate::settings_store::Stored for UiSettings {
    const VERSION: u32 = UI_SETTINGS_SCHEMA_VERSION;

    /// What the file may hold (m8-settings.md, "The file"): this version's number, a render scale
    /// on the Graphics sheet's range, a calibration inside the ranges the controls allow, and a
    /// last flight with an airport and a runway.
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != Self::VERSION {
            return Err(format!(
                "schema_version {} in version {}'s settings",
                self.schema_version,
                Self::VERSION
            ));
        }
        let scales = vfs_ui::RENDER_SCALES;
        let (low, high) = (scales[0], scales[scales.len() - 1]);
        if !(self.render_scale.is_finite() && (low..=high).contains(&self.render_scale)) {
            return Err(format!("render scale {} outside {low} to {high}", self.render_scale));
        }
        // The controls clamp the dead zone and curve. A value the clamp changes isn't one they
        // set, and neither NaN nor infinity survives the comparison.
        if AxisMappingSettings::from(self.axis_mapping.into_checked()) != self.axis_mapping {
            return Err(format!("axis mapping outside the controls' ranges: {:?}", self.axis_mapping));
        }
        if self.last_airport.trim().is_empty() {
            return Err("no last airport".into());
        }
        if self.last_runway.trim().is_empty() {
            return Err("no last runway".into());
        }
        Ok(())
    }

    /// Version 1 is the first, so nothing comes before it.
    fn migrate(from: u32, _: serde_json::Value) -> Result<serde_json::Value, String> {
        Err(format!("no version {from} before version 1"))
    }
}

impl UiSettings {
    /// The graphics as [`crate::presets::startup`] takes them: a named preset, whose values come
    /// from the table, or Custom with the values kept here (m8-presets.md).
    pub fn saved_graphics(&self) -> crate::presets::Saved {
        crate::presets::Saved {
            preset: crate::ui::graphics_preset_to_table(self.preset.into()),
            values: crate::presets::Graphics {
                render: crate::presets::RenderSize::Scale(self.render_scale),
                sharpen: self.sharpen,
                reflections: self.reflections,
            },
        }
    }
}

/// Outcome of a startup scenery-cache clear.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheClearReport {
    pub freed_bytes: u64,
}

/// Returns total disk usage in bytes across only the known app-owned cache subdirectories under
/// `root`, without following symlinks.
pub fn known_cache_size_bytes(root: &Path) -> u64 {
    KNOWN_CACHE_SUBDIRS.iter().map(|name| dir_size_no_symlinks(&root.join(name))).sum()
}

fn dir_size_no_symlinks(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|e| dir_size_no_symlinks(&e.path())).sum()
}

/// Safely removes ONLY `vfs-world`'s own cache entries under `root` at startup before any
/// streaming cache (`World`, `Scenery`, `Terrain`, `SnowMaps`, `Metar`) opens files or `.lock`s.
///
/// Delegates directly to [`vfs_world::cache::clear`] so there is a single source of truth for
/// ownership checks, symlink refusal, and home/root guards.
pub fn clear_scenery_cache_at_startup(root: &Path) -> Result<CacheClearReport> {
    let before = known_cache_size_bytes(root);
    vfs_world::cache::clear(root)?;
    let after = known_cache_size_bytes(root);
    Ok(CacheClearReport { freed_bytes: before.saturating_sub(after) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_store::{FILE, Opened, Store, Stored};
    use std::{fs, path::PathBuf, time::SystemTime};

    /// m8-settings.md, gate 10: version 1's file, as this build writes it.
    const VERSION_1: &str = include_str!("../fixtures/ui-settings-v1.json");

    /// What `VERSION_1` holds.
    fn version_1() -> UiSettings {
        UiSettings {
            schema_version: 1,
            first_run_completed: true,
            preset: PresetChoice::Custom,
            render_scale: 0.75,
            sharpen: false,
            reflections: true,
            audio_muted: true,
            axis_mapping: AxisMappingSettings {
                roll: 2,
                pitch: 0,
                yaw: 3,
                throttle: 1,
                deadzone: 0.1,
                curve: 1.8,
                absolute_throttle: true,
            },
            last_airport: "KBOS".into(),
            last_runway: "22R".into(),
            last_start_state: StartState::RunwayReady,
            clear_cache_on_next_launch: false,
        }
    }

    /// A fresh, empty folder under the system's temporary folder, removed when dropped.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("vfs-ui-settings-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn file(&self) -> PathBuf {
            self.0.join(FILE)
        }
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

    /// Gate 10: version 1's fixture reads back whole, the full axis mapping included, and this
    /// build writes the same value as the fixture's bytes.
    #[test]
    fn gate_10_version_1_reads_back_with_the_full_axis_mapping() {
        let folder = Folder::new("v1");
        fs::write(folder.file(), VERSION_1).unwrap();
        let (_store, opened) = Store::<UiSettings>::open(Some(&folder.0), SystemTime::UNIX_EPOCH);
        assert_eq!(opened, Opened { settings: version_1(), notice: None });
        assert_eq!(
            opened.settings.axis_mapping.into_checked(),
            AxisMapping {
                roll: 2,
                pitch: 0,
                yaw: 3,
                throttle: 1,
                deadzone: 0.1,
                curve: 1.8,
                absolute_throttle: true
            }
        );
        let written = Folder::new("v1-written");
        let (mut store, _) = Store::<UiSettings>::open(Some(&written.0), SystemTime::UNIX_EPOCH);
        assert_eq!(store.quit(&version_1()), None);
        assert_eq!(fs::read_to_string(written.file()).unwrap(), VERSION_1);
    }

    /// Gate 10: `validate` rejects each value the app never sets; a file holding one is set
    /// aside with its bytes, and a value holding one isn't written.
    #[test]
    fn gate_10_validate_rejects_what_the_app_never_sets() {
        assert_eq!(UiSettings::default().validate(), Ok(()));
        assert_eq!(version_1().validate(), Ok(()));
        let base = UiSettings::default;
        let axis = |deadzone: f64, curve: f64| UiSettings {
            axis_mapping: AxisMappingSettings { deadzone, curve, ..AxisMappingSettings::default() },
            ..base()
        };
        let cases = [
            ("another version", UiSettings { schema_version: 2, ..base() }),
            ("a scale below the sheet's", UiSettings { render_scale: 0.4, ..base() }),
            ("a scale above it", UiSettings { render_scale: 1.25, ..base() }),
            ("a scale that isn't a number", UiSettings { render_scale: f32::NAN, ..base() }),
            ("an infinite scale", UiSettings { render_scale: f32::INFINITY, ..base() }),
            ("a dead zone past the controls'", axis(0.5, 1.35)),
            ("a negative dead zone", axis(-0.1, 1.35)),
            ("a curve past the controls'", axis(0.06, 3.5)),
            ("a curve below them", axis(0.06, 0.4)),
            ("a curve that isn't a number", axis(0.06, f64::NAN)),
            ("an infinite curve", axis(0.06, f64::INFINITY)),
            ("no last airport", UiSettings { last_airport: String::new(), ..base() }),
            ("a blank last airport", UiSettings { last_airport: "  ".into(), ..base() }),
            ("no last runway", UiSettings { last_runway: String::new(), ..base() }),
        ];
        for (what, settings) in &cases {
            assert!(settings.validate().is_err(), "{what}");
        }

        let folder = Folder::new("invalid");
        let bytes = VERSION_1.replace("\"render_scale\": 0.75", "\"render_scale\": 1.5");
        assert_ne!(bytes, VERSION_1);
        fs::write(folder.file(), &bytes).unwrap();
        let (_store, opened) = Store::<UiSettings>::open(Some(&folder.0), SystemTime::UNIX_EPOCH);
        assert_eq!(opened.settings, UiSettings::default());
        let notice = opened.notice.expect("a notice");
        let names = folder.names();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].starts_with("settings.json.bad-") && notice.contains(&names[0]), "{notice}");
        assert_eq!(fs::read_to_string(folder.0.join(&names[0])).unwrap(), bytes, "set aside whole");

        let empty = Folder::new("not-written");
        let (mut store, _) = Store::<UiSettings>::open(Some(&empty.0), SystemTime::UNIX_EPOCH);
        let mut notices = 0;
        for (what, settings) in &cases {
            notices += usize::from(store.quit(settings).is_some());
            assert!(empty.names().is_empty(), "{what} isn't written");
        }
        assert_eq!(notices, 1, "a failed save's notice comes once a run");
    }

    #[test]
    fn gate_8_2_2_ui_settings_round_trips_full_axis_mapping_via_serde() {
        let custom_mapping = AxisMapping {
            roll: 2,
            pitch: 3,
            yaw: 0,
            throttle: 1,
            deadzone: 0.14,
            curve: 2.15,
            absolute_throttle: true,
        };
        let settings = UiSettings {
            schema_version: UI_SETTINGS_SCHEMA_VERSION,
            first_run_completed: true,
            preset: PresetChoice::Custom,
            render_scale: 0.75,
            sharpen: false,
            reflections: false,
            audio_muted: true,
            axis_mapping: AxisMappingSettings::from(custom_mapping),
            last_airport: "KBOS".to_owned(),
            last_runway: "04L".to_owned(),
            last_start_state: StartState::RampColdAndDark,
            clear_cache_on_next_launch: true,
        };

        let json = serde_json::to_string_pretty(&settings).expect("serialize UiSettings");
        let parsed: UiSettings = serde_json::from_str(&json).expect("deserialize UiSettings");
        assert_eq!(parsed, settings);
        assert_eq!(parsed.axis_mapping.into_checked(), custom_mapping.checked());
    }

    #[test]
    fn gate_8_2_2_clear_scenery_cache_preserves_foreign_files_dirs_and_refuses_home_or_root() {
        // 1. Refuses filesystem root.
        let root_path = if cfg!(windows) { Path::new("C:\\") } else { Path::new("/") };
        assert!(clear_scenery_cache_at_startup(root_path).is_err(), "must refuse filesystem root");

        // 2. Refuses HOME / USERPROFILE when set.
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            let home_path = std::path::PathBuf::from(home);
            assert!(
                clear_scenery_cache_at_startup(&home_path).is_err(),
                "must refuse user home directory {}",
                home_path.display()
            );
        }

        // 3. Removes only vfs-world-owned cache files, preserving root + foreign file + foreign folder.
        let unique =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_nanos();
        let dir = std::env::temp_dir().join(format!("vfs-step2-cache-test-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(dir.join("terrarium/10/1")).unwrap();
        std::fs::write(dir.join("terrarium/10/1/2"), b"dem-tile-bytes").unwrap();
        std::fs::create_dir_all(dir.join("openfreemap/v1")).unwrap();
        std::fs::write(dir.join("openfreemap/v1/generation.json"), b"{}").unwrap();
        std::fs::create_dir_all(dir.join("metar")).unwrap();
        std::fs::write(dir.join("metar/KJAC.json"), b"{}").unwrap();

        // Foreign file and foreign directory placed in the cache root MUST survive untouched.
        let foreign_file = dir.join("user-notes.txt");
        let foreign_dir = dir.join("my-custom-folder");
        std::fs::write(&foreign_file, b"keep-me").unwrap();
        std::fs::create_dir_all(&foreign_dir).unwrap();
        std::fs::write(foreign_dir.join("nested.dat"), b"keep-nested").unwrap();

        assert!(known_cache_size_bytes(&dir) > 0);
        let report = clear_scenery_cache_at_startup(&dir).expect("safe cache clear");
        assert!(report.freed_bytes > 0);

        // Owned cache entries are gone.
        assert!(!dir.join("terrarium").exists());
        assert!(!dir.join("openfreemap/v1/generation.json").exists());
        assert!(!dir.join("metar/KJAC.json").exists());

        // Root, foreign file, and foreign folder are intact.
        assert!(dir.is_dir(), "cache root itself must not be removed");
        assert_eq!(std::fs::read(&foreign_file).unwrap(), b"keep-me");
        assert_eq!(std::fs::read(foreign_dir.join("nested.dat")).unwrap(), b"keep-nested");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
