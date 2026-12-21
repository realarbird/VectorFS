//! Clearing the scenery caches under the cache root: UI step 2's Clear scenery cache, which runs at
//! the next launch, before any stream opens the caches.
//!
//! Each cache owns a folder under the root:
//! - terrarium/ (the elevation tiles);
//! - worldcover/v200/ (the land cover);
//! - snow/ims1km/ (the day's snow maps);
//! - metar/ (the METAR reports);
//! - openfreemap/v1/ (the vector tiles).
//!
//! The first three are removed whole. METAR and the vector tiles remove only their own files, by
//! their own ownership checks. Everything else in the root stays.

use crate::{error::WorldError, landcover, metar, snow, stream, vector};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The folders whose whole contents are a cache's own.
const WHOLE: [&str; 3] = [stream::TERRARIUM_DIR, landcover::CACHE_DIR, snow::CACHE_DIR];

/// Removes the scenery caches' own files under `root` and leaves everything else.
///
/// Call it before any stream opens the caches. The Terrarium, land cover and snow map budgets
/// count bytes in the process, so a clear beside a live stream leaves them counting files that are
/// gone. The vector cache's request journal goes too, and with it the hour's count.
///
/// - It refuses a filesystem root and the user's home.
/// - A root that doesn't exist has nothing to clear.
/// - A symlink at a cache's folder is removed without being followed.
/// - A symlink on the way to a cache's folder (`worldcover` or `snow`, say) fails that cache's
///   part, and nothing is removed through it.
/// - A part that fails doesn't stop the others. The error names each part that failed.
pub fn clear(root: &Path) -> Result<(), WorldError> {
    let home = home_folder(std::env::var_os("HOME"), std::env::var_os("USERPROFILE"));
    clear_with_home(root, home.as_deref())
}

/// The home folder `clear` refuses: `HOME`, or `USERPROFILE` where `HOME` is unset or empty (an
/// empty `HOME` under Git Bash on Windows mustn't hide the real one).
fn home_folder(home: Option<std::ffi::OsString>, profile: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let set = |v: Option<std::ffi::OsString>| v.filter(|v| !v.is_empty());
    set(home).or_else(|| set(profile)).map(PathBuf::from)
}

fn clear_with_home(root: &Path, home: Option<&Path>) -> Result<(), WorldError> {
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let is_home = home.and_then(|h| h.canonicalize().ok()).is_some_and(|h| h == root);
    if root.parent().is_none() || is_home {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing to clear {}: a filesystem root or the home folder", root.display()),
        )
        .into());
    }
    let mut failed = Vec::new();
    for folder in WHOLE {
        if let Err(e) = clear_whole(&root, folder) {
            failed.push(format!("{folder}: {e}"));
        }
    }
    // worldcover/ and snow/, once their only cache folder is gone.
    for folder in WHOLE {
        if let Some((parent, _)) = folder.split_once('/') {
            let _ = fs::remove_dir(root.join(parent));
        }
    }
    if let Err(e) = clear_by_owner(&root, metar::CACHE_DIR, |dir| {
        metar::MetarCache::new(dir).and_then(|mut c| c.clear()).map_err(|e| e.to_string())
    }) {
        failed.push(format!("{}: {e}", metar::CACHE_DIR));
    }
    if let Err(e) = clear_by_owner(&root, vector::CACHE_DIR, |dir| {
        vector::clear_cache(dir).map(|_| ()).map_err(|e| e.to_string())
    }) {
        failed.push(format!("{}: {e}", vector::CACHE_DIR));
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(format!("scenery cache not fully cleared: {}", failed.join("; "))).into())
    }
}

/// What is at a cache's folder, found without following a symlink on the way.
enum Found {
    Nothing,
    Link(PathBuf),
    Folder(PathBuf),
}

fn find(root: &Path, folder: &str) -> io::Result<Found> {
    let mut path = root.to_path_buf();
    let parts: Vec<_> = folder.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Found::Nothing),
            Err(e) => return Err(e),
        };
        let last = i + 1 == parts.len();
        if metadata.file_type().is_symlink() {
            if last {
                return Ok(Found::Link(path));
            }
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} is a symlink, not followed", path.display()),
            ));
        }
        if !metadata.is_dir() {
            // A file where a cache's folder would be isn't the cache's.
            return Ok(Found::Nothing);
        }
    }
    Ok(Found::Folder(path))
}

fn remove_link(path: &Path) -> io::Result<()> {
    // A Windows symlink to a folder is removed as a folder; the link goes, not its target.
    fs::remove_file(path).or_else(|e| fs::remove_dir(path).map_err(|_| e))
}

fn clear_whole(root: &Path, folder: &str) -> io::Result<()> {
    match find(root, folder)? {
        Found::Nothing => Ok(()),
        Found::Link(path) => remove_link(&path),
        // remove_dir_all removes symlinks inside without following them.
        Found::Folder(path) => fs::remove_dir_all(path),
    }
}

fn clear_by_owner(
    root: &Path,
    folder: &str,
    clear: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    match find(root, folder).map_err(|e| e.to_string())? {
        Found::Nothing => Ok(()),
        Found::Link(path) => remove_link(&path).map_err(|e| e.to_string()),
        Found::Folder(path) => clear(&path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vfs-cache-clear-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// A root holding every cache's entries and foreign files and folders beside and inside them.
    fn filled(name: &str) -> (PathBuf, Vec<PathBuf>, Vec<PathBuf>) {
        let root = scratch(name);
        let v = root.join(vector::CACHE_DIR);
        let owned = vec![
            root.join("terrarium/12/650/1508.png"),
            root.join("worldcover/v200/N42W111.tif.part"),
            root.join("snow/ims1km/2026/347.bin"),
            root.join("metar/KJAC.json"),
            root.join("metar/KBOS.partial"),
            v.join(HASH).join("14/3050/5975.vft"),
            v.join(HASH).join("14/3050/5976.1234-7.partial"),
            v.join("generation.json"),
            v.join("generation.4321-2.partial"),
            v.join(format!("region-{HASH}.ledger")),
            v.join("requests.journal"),
            v.join("requests.4321-3.partial"),
        ];
        let foreign = vec![
            root.join("keep.txt"),
            root.join("mine/notes.txt"),
            root.join("worldcover/other.txt"),
            root.join("snow/readme.txt"),
            root.join("metar/keep.txt"),
            root.join("metar/not-a-station.json"),
            v.join("foreign.txt"),
            v.join("region-nothex.ledger"),
            v.join(HASH).join("14/3050/notes.txt"),
        ];
        for p in owned.iter().chain(&foreign) {
            write(p);
        }
        (root, owned, foreign)
    }

    #[test]
    fn every_owned_entry_goes_and_every_foreign_one_stays() {
        let (root, owned, foreign) = filled("owned");
        clear_with_home(&root, None).unwrap();
        for p in &owned {
            assert!(!p.exists(), "{} survived", p.display());
        }
        for p in &foreign {
            assert!(p.exists(), "{} was removed", p.display());
        }
        assert!(!root.join("terrarium").exists());
        assert!(!root.join("worldcover/v200").exists() && root.join("worldcover").exists());
        // A second clear has nothing left to do.
        clear_with_home(&root, None).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn emptied_parents_and_tile_folders_go() {
        let root = scratch("parents");
        write(&root.join("worldcover/v200/a.tif"));
        write(&root.join("snow/ims1km/b.bin"));
        write(&root.join(vector::CACHE_DIR).join(HASH).join("10/190/373.vft"));
        // A tile folder holding only a partial goes too.
        write(&root.join(vector::CACHE_DIR).join(HASH).join("14/3051/5976.1234-7.partial"));
        clear_with_home(&root, None).unwrap();
        assert!(!root.join("worldcover").exists() && !root.join("snow").exists());
        assert!(!root.join(vector::CACHE_DIR).join(HASH).exists());
        // The vector cache's lock file stays: another process may hold it.
        assert!(root.join(vector::CACHE_DIR).join(".lock").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_empty_home_falls_back_to_the_profile() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        assert_eq!(home_folder(os("/h"), os("C:\\Users\\u")), Some(PathBuf::from("/h")));
        assert_eq!(home_folder(os(""), os("C:\\Users\\u")), Some(PathBuf::from("C:\\Users\\u")));
        assert_eq!(home_folder(None, os("C:\\Users\\u")), Some(PathBuf::from("C:\\Users\\u")));
        assert_eq!(home_folder(os(""), os("")), None);
        assert_eq!(home_folder(None, None), None);
    }

    #[test]
    fn a_missing_root_has_nothing_to_clear() {
        let root = scratch("missing").join("absent");
        clear_with_home(&root, None).unwrap();
        assert!(!root.exists());
    }

    #[test]
    fn a_filesystem_root_or_the_home_folder_is_refused() {
        let top = Path::new(if cfg!(windows) { "C:\\" } else { "/" });
        assert!(clear_with_home(top, None).is_err());
        let home = scratch("home");
        write(&home.join("terrarium/1/0/0.png"));
        // The home given another way round still matches once both are canonical.
        let other = home.join("terrarium").join("..");
        assert!(clear_with_home(&other, Some(&home)).is_err());
        assert!(home.join("terrarium/1/0/0.png").exists());
        fs::remove_dir_all(&home).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_cache_folder_is_removed_without_being_followed() {
        use std::os::unix::fs::symlink;
        let root = scratch("link-root");
        let elsewhere = scratch("link-target");
        write(&elsewhere.join("precious/1.png"));
        write(&elsewhere.join("2.png"));
        symlink(elsewhere.join("precious"), root.join("terrarium")).unwrap();
        fs::create_dir_all(root.join("openfreemap")).unwrap();
        symlink(&elsewhere, root.join(vector::CACHE_DIR)).unwrap();
        symlink(&elsewhere, root.join(metar::CACHE_DIR)).unwrap();
        clear_with_home(&root, None).unwrap();
        for link in ["terrarium", vector::CACHE_DIR, metar::CACHE_DIR] {
            assert!(fs::symlink_metadata(root.join(link)).is_err(), "{link} link stayed");
        }
        assert!(elsewhere.join("precious/1.png").exists() && elsewhere.join("2.png").exists());
        fs::remove_dir_all(&root).unwrap();
        fs::remove_dir_all(&elsewhere).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_on_the_way_fails_that_part_and_follows_nothing() {
        use std::os::unix::fs::symlink;
        let root = scratch("way-root");
        let elsewhere = scratch("way-target");
        write(&elsewhere.join("v200/a.tif"));
        symlink(&elsewhere, root.join("worldcover")).unwrap();
        write(&root.join("terrarium/1/0/0.png"));
        let e = clear_with_home(&root, None).unwrap_err().to_string();
        assert!(e.contains(landcover::CACHE_DIR), "{e}");
        assert!(elsewhere.join("v200/a.tif").exists());
        // The other parts still ran.
        assert!(!root.join("terrarium").exists());
        fs::remove_dir_all(&root).unwrap();
        fs::remove_dir_all(&elsewhere).unwrap();
    }
}
