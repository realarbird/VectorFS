//! Where the app's files are: the bundled data, the authored assets and the streamed data's
//! cache (docs/design/m8-locations.md).
//!
//! [`get`] resolves them once, from the executable's own path, the environment and the platform.
//! `VFS_ASSETS`, `VFS_ASSETS_OUT`, `VFS_CACHE` and `VFS_CONFIG` override every default. A
//! checkout's result is exactly what the app read before this module, with or without them.
//! The config folder, where settings are kept, is docs/design/m8-settings.md's.

use std::ffi::{OsStr, OsString};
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
    /// Settings kept between launches (docs/design/m8-settings.md): none in a checkout.
    pub config: Option<PathBuf>,
}

impl Locations {
    /// The seed's folder, `data/seed`, when it exists (m8-offline-seed.md): elevation and land
    /// cover for a first flight with no network, read on a cache miss. A checkout has none.
    pub fn seed(&self) -> Option<PathBuf> {
        let seed = self.data.join(vfs_world::seed::SEED_DIR);
        seed.is_dir().then_some(seed)
    }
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
    let (data, assets, cache, config) = match install {
        Install::Checkout => (PathBuf::from(CHECKOUT_DATA), None, None, None),
        Install::Bundle { app, resources } => (
            resources.join("data"),
            present(resources.join("assets")),
            platform_cache(env, platform).filter(|cache| !cache.starts_with(app)),
            platform_config(env, platform).filter(|config| !config.starts_with(app)),
        ),
        Install::Portable { root } => (
            root.join("data"),
            present(root.join("assets")),
            platform_cache(env, platform),
            platform_config(env, platform),
        ),
    };
    let var = |name: &str| env(name).map(PathBuf::from);
    Locations {
        data: var("VFS_ASSETS").unwrap_or(data),
        assets: var("VFS_ASSETS_OUT").or(assets),
        cache: var("VFS_CACHE").or(cache),
        config: var("VFS_CONFIG").or(config),
    }
}

/// The platform's per-user cache folder, or none when its variables are missing or relative.
fn platform_cache(env: &dyn Fn(&str) -> Option<OsString>, platform: Platform) -> Option<PathBuf> {
    let absolute = |name: &str| env(name).filter(|value| absolute_on(value, platform)).map(PathBuf::from);
    match platform {
        Platform::MacOs => absolute("HOME").map(|home| home.join("Library").join("Caches").join("VectorFS")),
        Platform::Windows => absolute("LOCALAPPDATA").map(|local| local.join("VectorFS").join("cache")),
        Platform::Linux => absolute("XDG_CACHE_HOME")
            .map(|cache| cache.join("vectorfs"))
            .or_else(|| absolute("HOME").map(|home| home.join(".cache").join("vectorfs"))),
    }
}

/// The platform's per-user settings folder, or none when its variables are missing or relative.
/// On Windows it's the local folder beside the cache's, not the roaming one: the controls'
/// calibration names this machine's devices.
fn platform_config(env: &dyn Fn(&str) -> Option<OsString>, platform: Platform) -> Option<PathBuf> {
    let absolute = |name: &str| env(name).filter(|value| absolute_on(value, platform)).map(PathBuf::from);
    match platform {
        Platform::MacOs => {
            absolute("HOME").map(|home| home.join("Library").join("Application Support").join("VectorFS"))
        }
        Platform::Windows => absolute("LOCALAPPDATA").map(|local| local.join("VectorFS").join("config")),
        Platform::Linux => absolute("XDG_CONFIG_HOME")
            .map(|config| config.join("vectorfs"))
            .or_else(|| absolute("HOME").map(|home| home.join(".config").join("vectorfs"))),
    }
}

/// Whether `path` is absolute on `platform`, judged from its text alone. On the platform itself
/// this is what `Path::is_absolute` answers. Judging by text means every platform's rule holds on
/// every host, so the tests resolve each platform's folders the same way wherever they run.
/// - macOS and Linux: a leading `/`.
/// - Windows: a drive letter, `:` and a separator (`C:\…`), or two leading separators (a UNC or
///   verbatim path, `\\server\share`, `\\?\C:\…`). `\x` (rooted on the current drive) and `C:x`
///   (relative to the drive's current folder) aren't absolute.
fn absolute_on(path: &OsStr, platform: Platform) -> bool {
    let bytes = path.as_encoded_bytes();
    let separator = |b: &u8| *b == b'\\' || *b == b'/';
    match platform {
        Platform::MacOs | Platform::Linux => bytes.first() == Some(&b'/'),
        Platform::Windows => match bytes {
            [drive, b':', next, ..] if drive.is_ascii_alphabetic() => separator(next),
            [first, second, ..] => separator(first) && separator(second),
            _ => false,
        },
    }
}

/// The install this run's executable sits in, worked out on first use.
pub fn install() -> &'static Install {
    static INSTALL: OnceLock<Install> = OnceLock::new();
    INSTALL.get_or_init(|| {
        std::env::current_exe().map_or(Install::Checkout, |exe| Install::of(&exe, &|path| path.is_dir()))
    })
}

/// This run's locations, resolved on first use.
pub fn get() -> &'static Locations {
    static LOCATIONS: OnceLock<Locations> = OnceLock::new();
    LOCATIONS.get_or_init(|| {
        let is_dir = |path: &Path| path.is_dir();
        let install = install();
        let locations = resolve(install, &|name| std::env::var_os(name), &is_dir, Platform::current());
        let seed =
            locations.seed().map_or_else(|| "no seed".to_owned(), |seed| format!("seed {}", seed.display()));
        log::info!(
            "locations ({install:?}): data {}, {seed}, assets {:?}, cache {:?}, config {:?}",
            locations.data.display(),
            locations.assets,
            locations.cache,
            locations.config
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
                Locations { data: PathBuf::from(CHECKOUT_DATA), assets: None, cache: None, config: None },
                "{platform:?}"
            );
        }
    }

    #[test]
    fn case_2_a_checkouts_variables_are_taken_exactly_alone_and_together() {
        let base = Locations { data: PathBuf::from(CHECKOUT_DATA), assets: None, cache: None, config: None };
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
            Locations {
                data: "/a/data".into(),
                assets: some("/a/out"),
                cache: some("/a/cache"),
                config: None
            }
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
                config: some("/Users/u/Library/Application Support/VectorFS"),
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
            Locations {
                data: "/a/data".into(),
                assets: some("/a/out"),
                cache: some("/a/cache"),
                config: some("/Users/u/Library/Application Support/VectorFS"),
            }
        );
    }

    #[test]
    fn case_5_a_portable_install_uses_its_folder_and_the_platforms_cache() {
        let dirs = ["/opt/VectorFS/data"];
        // A real Windows folder, absolute on Windows whatever system runs the test.
        let local = r"C:\Users\u\AppData\Local";
        let windows = World::new(&[("LOCALAPPDATA", local)], &dirs);
        assert_eq!(windows.install(PORTABLE_EXE), Install::Portable { root: "/opt/VectorFS".into() });
        assert_eq!(
            windows.resolve(PORTABLE_EXE, Platform::Windows),
            Locations {
                data: "/opt/VectorFS/data".into(),
                assets: None,
                cache: Some(PathBuf::from(local).join("VectorFS").join("cache")),
                config: Some(PathBuf::from(local).join("VectorFS").join("config")),
            }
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
        // A LOCALAPPDATA that isn't absolute on Windows, relative or rooted without a drive, is
        // no folder to write to.
        for local in [r"AppData\Local", r"\l", "/l", r"C:l"] {
            let world = World::new(&[("LOCALAPPDATA", local)], &["/opt/VectorFS/data"]);
            assert_eq!(world.resolve(PORTABLE_EXE, Platform::Windows).cache, None, "{local}");
        }
        // Nor a relative HOME on macOS.
        assert_eq!(World::new(&[("HOME", "h")], &[]).resolve(BUNDLE_EXE, Platform::MacOs).cache, None);
    }

    /// Each platform's absoluteness is judged by its own rule on every host.
    #[test]
    fn absoluteness_follows_the_platform_not_the_host() {
        let cases: [(&str, bool, bool); 12] = [
            // (path, absolute on Windows, absolute on macOS and Linux)
            (r"C:\Users\u", true, false),
            ("c:/Users/u", true, false),
            (r"\\server\share", true, false),
            (r"\\?\C:\Users\u", true, false),
            ("//server/share", true, true),
            (r"\l", false, false),
            ("/l", false, true),
            ("C:l", false, false),
            (r"AppData\Local", false, false),
            ("/Users/u", false, true),
            ("x", false, false),
            ("", false, false),
        ];
        for (path, windows, unix) in cases {
            let path = OsStr::new(path);
            assert_eq!(absolute_on(path, Platform::Windows), windows, "{path:?} on Windows");
            assert_eq!(absolute_on(path, Platform::MacOs), unix, "{path:?} on macOS");
            assert_eq!(absolute_on(path, Platform::Linux), unix, "{path:?} on Linux");
        }
        // On the platform running the test, the rule is the standard library's.
        for (path, windows, unix) in cases {
            let host = if cfg!(windows) { windows } else { unix };
            assert_eq!(Path::new(path).is_absolute(), host, "{path:?} on this host");
        }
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

    /// Settings' folder (docs/design/m8-settings.md, gate 1): each platform's, `VFS_CONFIG` over
    /// it in a checkout too, none in a checkout without it or from a missing or relative
    /// variable, and never inside a bundle.
    #[test]
    fn case_9_the_config_folder() {
        let portable = ["/opt/VectorFS/data"];
        let local = r"C:\Users\u\AppData\Local";
        type Env = [(&'static str, &'static str)];
        let cases: [(&Env, Platform, Option<PathBuf>); 9] = [
            (&[("HOME", "/Users/u")], Platform::MacOs, some("/Users/u/Library/Application Support/VectorFS")),
            (
                &[("LOCALAPPDATA", local), ("APPDATA", r"C:\Users\u\AppData\Roaming")],
                Platform::Windows,
                Some(PathBuf::from(local).join("VectorFS").join("config")),
            ),
            (&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")], Platform::Linux, some("/x/vectorfs")),
            (&[("HOME", "/h")], Platform::Linux, some("/h/.config/vectorfs")),
            (&[("XDG_CONFIG_HOME", "x"), ("HOME", "/h")], Platform::Linux, some("/h/.config/vectorfs")),
            (&[], Platform::Linux, None),
            (&[("HOME", "h")], Platform::MacOs, None),
            (&[("LOCALAPPDATA", r"AppData\Local")], Platform::Windows, None),
            (&[("APPDATA", r"C:\Users\u\AppData\Roaming")], Platform::Windows, None),
        ];
        for (env, platform, want) in cases {
            let world = World::new(env, &portable);
            assert_eq!(world.resolve(PORTABLE_EXE, platform).config, want, "portable {platform:?} {env:?}");
            let world = World::new(env, &[]);
            if platform == Platform::MacOs {
                assert_eq!(world.resolve(BUNDLE_EXE, platform).config, want, "bundle {env:?}");
            }
            assert_eq!(world.resolve(CHECKOUT_EXE, platform).config, None, "checkout {platform:?} {env:?}");
        }
        // VFS_CONFIG wins everywhere, a checkout included, and stays exact.
        for exe in [CHECKOUT_EXE, BUNDLE_EXE, PORTABLE_EXE] {
            let world = World::new(&[("HOME", "/h"), ("VFS_CONFIG", "/c")], &portable);
            assert_eq!(world.resolve(exe, Platform::MacOs).config, some("/c"), "{exe}");
        }
        // A bundle's default is never inside the app; an override is the user's choice.
        let world = World::new(&[("HOME", "/Applications/VectorFS.app/Contents")], &[]);
        assert_eq!(world.resolve(BUNDLE_EXE, Platform::MacOs).config, None);
        let inside = "/Applications/VectorFS.app/Contents/config";
        let world = World::new(&[("VFS_CONFIG", inside)], &[]);
        assert_eq!(world.resolve(BUNDLE_EXE, Platform::MacOs).config, some(inside));
        // Never inside the cache, on any platform's defaults.
        for (env, platform) in [
            (&[("HOME", "/h")][..], Platform::MacOs),
            (&[("LOCALAPPDATA", local)][..], Platform::Windows),
            (&[("HOME", "/h")][..], Platform::Linux),
        ] {
            let got = World::new(env, &portable).resolve(PORTABLE_EXE, platform);
            let (cache, config) = (got.cache.unwrap(), got.config.unwrap());
            assert!(
                !config.starts_with(&cache) && !cache.starts_with(&config),
                "{platform:?}: {config:?} {cache:?}"
            );
        }
    }
}
