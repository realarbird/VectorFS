//! Pure, versioned UI settings contract (`UiSettings`), single graphics-preset table, and safe
//! startup scenery-cache clearing (`docs/design/m8-ui-step2.md` §3.2, §3.6).
//!
//! `crates/vfs-ui` never imports `serde` or reads disk: `vfs-app` holds `UiSettings` and passes
//! plain values into `vfs-ui`. M8 Part 3 wires atomic file I/O and quarantine handling under
//! `Locations::config` onto this contract without changing any `vfs-ui` API.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use vfs_input::AxisMapping;
use vfs_ui::{GraphicsPreset, InitialAircraftState};

/// Current schema version for [`UiSettings`].
pub const UI_SETTINGS_SCHEMA_VERSION: u32 = 1;

/// App-owned top-level folder names written under the scenery cache root by `vfs-world` and
/// `vfs-app`. Startup cache clear deletes ONLY these entries and never touches `root` itself or
/// any foreign file/directory. (Will delegate to `vfs_world::cache::clear(root)` once landed.)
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

/// Graphics parameters for one named preset (single table so M8 Part 4 drops in M4-bench numbers
/// without touching `vfs-ui`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresetParams {
    pub render_scale: f32,
    pub sharpen: bool,
    pub reflections: bool,
}

/// Returns the preset table parameters for named presets (`None` for [`GraphicsPreset::Custom`]).
pub const fn preset_params(preset: GraphicsPreset) -> Option<PresetParams> {
    match preset.params() {
        Some((render_scale, sharpen, reflections)) => {
            Some(PresetParams { render_scale, sharpen, reflections })
        }
        None => None,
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
    #[serde(default)]
    pub clear_cache_on_next_launch: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        let balanced = preset_params(GraphicsPreset::Balanced).expect("Balanced preset params");
        Self {
            schema_version: UI_SETTINGS_SCHEMA_VERSION,
            first_run_completed: false,
            preset: PresetChoice::Balanced,
            render_scale: balanced.render_scale,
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

/// Outcome of a startup scenery-cache clear.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheClearReport {
    pub removed_entries: usize,
    pub freed_bytes: u64,
}

/// Returns the active scenery cache root configured for this process (`VFS_CACHE`, if set).
pub fn active_cache_root() -> Option<PathBuf> {
    std::env::var_os("VFS_CACHE").filter(|v| !v.is_empty()).map(PathBuf::from)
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

/// Checks whether `root` is a dangerous target (filesystem root or user home directory).
fn validate_cache_root_for_clear(root: &Path) -> Result<()> {
    if root.as_os_str().is_empty() {
        bail!("refusing to clear an empty scenery cache path");
    }
    let resolved = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if resolved.parent().is_none() || root.parent().is_none() {
        bail!("refusing to clear filesystem root {}", root.display());
    }
    for env_key in ["HOME", "USERPROFILE"] {
        if let Some(home_raw) = std::env::var_os(env_key).filter(|v| !v.is_empty()) {
            let home_path = PathBuf::from(home_raw);
            let home_resolved = std::fs::canonicalize(&home_path).unwrap_or(home_path);
            if resolved == home_resolved {
                bail!("refusing to clear user home directory {}", root.display());
            }
        }
    }
    Ok(())
}

/// Safely removes ONLY the explicit app-owned cache folders under `root` at startup before any
/// streaming cache (`World`, `Scenery`, `Terrain`, `SnowMaps`, `Metar`) opens files or `.lock`s.
///
/// Safety guarantees:
/// - Refuses filesystem roots (`/` or drive roots) and the user's home directory (`HOME` /
///   `USERPROFILE`).
/// - Never removes `root` itself.
/// - Never follows symlinks and never touches foreign files or directories inside `root`.
pub fn clear_scenery_cache_at_startup(root: &Path) -> Result<CacheClearReport> {
    validate_cache_root_for_clear(root)?;
    if !root.exists() {
        return Ok(CacheClearReport::default());
    }
    let mut report = CacheClearReport::default();
    for name in KNOWN_CACHE_SUBDIRS {
        let entry = root.join(name);
        let Ok(meta) = std::fs::symlink_metadata(&entry) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let bytes = dir_size_no_symlinks(&entry);
        if meta.is_dir() {
            std::fs::remove_dir_all(&entry)?;
        } else if meta.is_file() {
            std::fs::remove_file(&entry)?;
        } else {
            continue;
        }
        report.removed_entries += 1;
        report.freed_bytes += bytes;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let home_path = PathBuf::from(home);
            assert!(
                clear_scenery_cache_at_startup(&home_path).is_err(),
                "must refuse user home directory {}",
                home_path.display()
            );
        }

        // 3. Removes only known app-owned folders, preserving root + foreign file + foreign folder.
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
        assert_eq!(report.removed_entries, 3);
        assert!(report.freed_bytes > 0);

        // App-owned folders are gone.
        assert!(!dir.join("terrarium").exists());
        assert!(!dir.join("openfreemap").exists());
        assert!(!dir.join("metar").exists());

        // Root, foreign file, and foreign folder are intact.
        assert!(dir.is_dir(), "cache root itself must not be removed");
        assert_eq!(std::fs::read(&foreign_file).unwrap(), b"keep-me");
        assert_eq!(std::fs::read(foreign_dir.join("nested.dat")).unwrap(), b"keep-nested");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
