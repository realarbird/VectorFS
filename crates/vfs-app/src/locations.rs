//! Where the app's files are: the bundled data, the authored assets and the streamed data's
//! cache (docs/design/m8-locations.md).
//!
//! [`get`] resolves them once, from the executable's own path, the environment and the platform.
//! `VFS_ASSETS`, `VFS_ASSETS_OUT` and `VFS_CACHE` override every default. A checkout's result is
//! exactly what the app read before this module, with or without them.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The repository's `public/assets`, where a checkout's bundled data has always been.
const CHECKOUT_DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets");

/// The app's locations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locations {
    /// Bundled data: the geoid and the rest of `public/assets`.
    pub data: PathBuf,
    /// Authored assets: the trainer's exterior and cockpit, the kit, terrain detail materials.
    pub assets: Option<PathBuf>,
    /// Streamed data's disk cache.
    pub cache: Option<PathBuf>,
}

/// The platform whose folders the defaults use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// How the app is installed, from the executable's own path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    /// `<name>.app/Contents/MacOS/<exe>`, with the bundle's `Contents/Resources`.
    Bundle { app: PathBuf, resources: PathBuf },
    /// A `data` folder beside the executable, in `root`.
    Portable { root: PathBuf },
    /// Anything else: a build in a checkout of the repository.
    Checkout,
}

impl Install {
    /// The install `exe` sits in. `is_dir` answers for the filesystem.
    pub fn of(exe: &Path, is_dir: &dyn Fn(&Path) -> bool) -> Self {
        let Some(dir) = exe.parent() else { return Self::Checkout };
        if dir.file_name().is_some_and(|name| name == "MacOS")
            && let Some(contents) =
                dir.parent().filter(|c| c.file_name().is_some_and(|name| name == "Contents"))
            && let Some(app) = contents.parent().filter(|a| a.extension().is_some_and(|ext| ext == "app"))
        {
            return Self::Bundle { app: app.to_path_buf(), resources: contents.join("Resources") };
        }
        if is_dir(&dir.join("data")) {
            return Self::Portable { root: dir.to_path_buf() };
        }
        Self::Checkout
    }
}

/// The locations for `install`, with `env` the environment and `is_dir` the filesystem.
pub fn resolve(
    install: &Install,
    env: &dyn Fn(&str) -> Option<OsString>,
    is_dir: &dyn Fn(&Path) -> bool,
    platform: Platform,
) -> Locations {
    let present = |path: PathBuf| is_dir(&path).then_some(path);
    let (data, assets, cache) = match install {
        Install::Checkout => (PathBuf::from(CHECKOUT_DATA), None, None),
        Install::Bundle { app, resources } => (
            resources.join("data"),
            present(resources.join("assets")),
            platform_cache(env, platform).filter(|cache| !cache.starts_with(app)),
        ),
        Install::Portable { root } => {
            (root.join("data"), present(root.join("assets")), platform_cache(env, platform))
        }
    };
    let var = |name: &str| env(name).map(PathBuf::from);
    Locations {
        data: var("VFS_ASSETS").unwrap_or(data),
        assets: var("VFS_ASSETS_OUT").or(assets),
        cache: var("VFS_CACHE").or(cache),
    }
}

/// The platform's per-user cache folder, or none when its variables are missing.
fn platform_cache(env: &dyn Fn(&str) -> Option<OsString>, platform: Platform) -> Option<PathBuf> {
    let absolute = |name: &str| env(name).map(PathBuf::from).filter(|path| path.is_absolute());
    match platform {
        Platform::MacOs => absolute("HOME").map(|home| home.join("Library").join("Caches").join("VectorFS")),
        Platform::Windows => absolute("LOCALAPPDATA").map(|local| local.join("VectorFS").join("cache")),
        Platform::Linux => absolute("XDG_CACHE_HOME")
            .map(|cache| cache.join("vectorfs"))
            .or_else(|| absolute("HOME").map(|home| home.join(".cache").join("vectorfs"))),
    }
}

/// This run's locations, resolved on first use.
pub fn get() -> &'static Locations {
    static LOCATIONS: OnceLock<Locations> = OnceLock::new();
    LOCATIONS.get_or_init(|| {
        let is_dir = |path: &Path| path.is_dir();
        let install = std::env::current_exe().map_or(Install::Checkout, |exe| Install::of(&exe, &is_dir));
        let locations = resolve(&install, &|name| std::env::var_os(name), &is_dir, Platform::current());
        log::info!(
            "locations ({install:?}): data {}, assets {:?}, cache {:?}",
            locations.data.display(),
            locations.assets,
            locations.cache
        );
        locations
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    const BUNDLE_EXE: &str = "/Applications/VectorFS.app/Contents/MacOS/vectorfs";
    const RESOURCES: &str = "/Applications/VectorFS.app/Contents/Resources";
    const PORTABLE_EXE: &str = "/opt/VectorFS/vectorfs";

    struct World {
        env: BTreeMap<&'static str, &'static str>,
        dirs: BTreeSet<PathBuf>,
    }

    impl World {
        fn new(env: &[(&'static str, &'static str)], dirs: &[&str]) -> Self {
            Self { env: env.iter().copied().collect(), dirs: dirs.iter().map(PathBuf::from).collect() }
        }

        fn install(&self, exe: &str) -> Install {
            Install::of(Path::new(exe), &|path| self.dirs.contains(path))
        }

        fn resolve(&self, exe: &str, platform: Platform) -> Locations {
            resolve(
                &self.install(exe),
                &|name| self.env.get(name).map(OsString::from),
                &|path| self.dirs.contains(path),
                platform,
            )
        }
    }

    fn some(path: &str) -> Option<PathBuf> {
        Some(PathBuf::from(path))
    }

    const CHECKOUT_EXE: &str = "/home/u/VectorFS/target/debug/vectorfs";
    const OVERRIDES: [(&str, &str); 3] =
        [("VFS_ASSETS", "/a/data"), ("VFS_ASSETS_OUT", "/a/out"), ("VFS_CACHE", "/a/cache")];

    #[test]
    fn case_1_a_checkout_with_no_variables_is_as_before() {
        for platform in [Platform::MacOs, Platform::Windows, Platform::Linux] {
            let world = World::new(&[("HOME", "/h"), ("LOCALAPPDATA", "/l"), ("XDG_CACHE_HOME", "/x")], &[]);
            assert_eq!(world.install(CHECKOUT_EXE), Install::Checkout);
            assert_eq!(
                world.resolve(CHECKOUT_EXE, platform),
                Locations { data: PathBuf::from(CHECKOUT_DATA), assets: None, cache: None },
                "{platform:?}"
            );
        }
    }

    #[test]
    fn case_2_a_checkouts_variables_are_taken_exactly_alone_and_together() {
        let base = Locations { data: PathBuf::from(CHECKOUT_DATA), assets: None, cache: None };
        for (name, value) in OVERRIDES {
            let got = World::new(&[(name, value)], &[]).resolve(CHECKOUT_EXE, Platform::Linux);
            let mut want = base.clone();
            match name {
                "VFS_ASSETS" => want.data = PathBuf::from(value),
                "VFS_ASSETS_OUT" => want.assets = some(value),
                _ => want.cache = some(value),
            }
            assert_eq!(got, want, "{name} alone");
        }
        let got = World::new(&OVERRIDES, &[]).resolve(CHECKOUT_EXE, Platform::Linux);
        assert_eq!(
            got,
            Locations { data: "/a/data".into(), assets: some("/a/out"), cache: some("/a/cache") }
        );
    }

    #[test]
    fn case_3_a_macos_bundle_uses_its_resources_and_the_users_caches() {
        let assets = format!("{RESOURCES}/assets");
        let with_assets = World::new(&[("HOME", "/Users/u")], &[&assets]);
        assert_eq!(
            with_assets.install(BUNDLE_EXE),
            Install::Bundle { app: "/Applications/VectorFS.app".into(), resources: RESOURCES.into() }
        );
        assert_eq!(
            with_assets.resolve(BUNDLE_EXE, Platform::MacOs),
            Locations {
                data: format!("{RESOURCES}/data").into(),
                assets: Some(assets.into()),
                cache: some("/Users/u/Library/Caches/VectorFS"),
            }
        );
        let without_assets = World::new(&[("HOME", "/Users/u")], &[]);
        assert_eq!(without_assets.resolve(BUNDLE_EXE, Platform::MacOs).assets, None);
    }

    #[test]
    fn case_4_a_bundles_variables_win() {
        let assets = format!("{RESOURCES}/assets");
        let mut env = vec![("HOME", "/Users/u")];
        env.extend(OVERRIDES);
        let got = World::new(&env, &[&assets]).resolve(BUNDLE_EXE, Platform::MacOs);
        assert_eq!(
            got,
            Locations { data: "/a/data".into(), assets: some("/a/out"), cache: some("/a/cache") }
        );
    }

    #[test]
    fn case_5_a_portable_install_uses_its_folder_and_the_platforms_cache() {
        let dirs = ["/opt/VectorFS/data"];
        let windows = World::new(&[("LOCALAPPDATA", "/l")], &dirs);
        assert_eq!(windows.install(PORTABLE_EXE), Install::Portable { root: "/opt/VectorFS".into() });
        assert_eq!(
            windows.resolve(PORTABLE_EXE, Platform::Windows),
            Locations { data: "/opt/VectorFS/data".into(), assets: None, cache: some("/l/VectorFS/cache") }
        );
        let xdg = World::new(&[("XDG_CACHE_HOME", "/x"), ("HOME", "/h")], &dirs);
        assert_eq!(xdg.resolve(PORTABLE_EXE, Platform::Linux).cache, some("/x/vectorfs"));
        let home = World::new(&[("HOME", "/h")], &dirs);
        assert_eq!(home.resolve(PORTABLE_EXE, Platform::Linux).cache, some("/h/.cache/vectorfs"));
        let with_assets = World::new(&[("HOME", "/h")], &["/opt/VectorFS/data", "/opt/VectorFS/assets"]);
        assert_eq!(with_assets.resolve(PORTABLE_EXE, Platform::Linux).assets, some("/opt/VectorFS/assets"));
    }

    #[test]
    fn case_6_missing_platform_variables_leave_no_cache() {
        let portable = World::new(&[], &["/opt/VectorFS/data"]);
        let bundle = World::new(&[], &[]);
        for platform in [Platform::MacOs, Platform::Windows, Platform::Linux] {
            assert_eq!(portable.resolve(PORTABLE_EXE, platform).cache, None, "portable {platform:?}");
            assert_eq!(bundle.resolve(BUNDLE_EXE, platform).cache, None, "bundle {platform:?}");
        }
        // A relative XDG_CACHE_HOME is invalid by the XDG spec, so HOME's folder is used.
        let relative = World::new(&[("XDG_CACHE_HOME", "x"), ("HOME", "/h")], &["/opt/VectorFS/data"]);
        assert_eq!(relative.resolve(PORTABLE_EXE, Platform::Linux).cache, some("/h/.cache/vectorfs"));
    }

    #[test]
    fn case_7_near_misses_are_checkouts() {
        let world = World::new(&[("HOME", "/h")], &[]);
        for exe in [
            "/x/Foo.app/Other/MacOS/vectorfs",
            "/x/Foo/Contents/MacOS/vectorfs",
            "/x/MacOS/vectorfs",
            "/x/Foo.app/Contents/Resources/vectorfs",
            PORTABLE_EXE,
            "vectorfs",
        ] {
            assert_eq!(world.install(exe), Install::Checkout, "{exe}");
        }
    }

    #[test]
    fn case_8_a_bundles_default_cache_is_never_inside_the_app() {
        let world = World::new(&[("HOME", "/Applications/VectorFS.app/Contents")], &[]);
        assert_eq!(world.resolve(BUNDLE_EXE, Platform::MacOs).cache, None);
        // An override is the user's choice, and stays exact (gate 2).
        let inside = "/Applications/VectorFS.app/Contents/cache";
        let world = World::new(&[("VFS_CACHE", inside)], &[]);
        assert_eq!(world.resolve(BUNDLE_EXE, Platform::MacOs).cache, some(inside));
    }
}
