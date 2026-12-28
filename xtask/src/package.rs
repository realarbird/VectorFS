//! `cargo xtask package`: the release binary laid out as an app the user can try, with its data,
//! authored assets and licenses (docs/design/m8-package.md), and the seed in its data
//! (docs/design/m8-offline-seed.md).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::root;

/// The name macOS knows the app by: the note's proposal, until the user picks another.
const BUNDLE_IDENTIFIER: &str = "io.github.realarbird.vectorfs";
/// The first macOS on Apple silicon.
const MINIMUM_MACOS: &str = "11.0";
/// Bundled data the app opens, from the repository, by its path there. Each lands in `data/`.
const DATA: [&str; 1] = ["public/assets/geoid-egm96-15.pgm"];
/// The authored files the app opens, by their path in the authored assets folder, where they
/// land in `assets/`. `kjac_papi4.glb` is left out: `layout.toml` never places it.
const ASSETS: [&str; 12] = [
    "airports/KJAC/kit/kjac_fbo_hangar.glb",
    "airports/KJAC/kit/kjac_fuel_farm.glb",
    "airports/KJAC/kit/kjac_t_hangars.glb",
    "airports/KJAC/kit/kjac_taxiway_signs.glb",
    "airports/KJAC/kit/kjac_terminal.glb",
    "airports/KJAC/kit/kjac_tower_arff.glb",
    "airports/KJAC/kit/kjac_windsock.glb",
    "airports/common/kit/common_beacon_tower.glb",
    "airports/common/kit/common_windsock.glb",
    "terrain/detail.ktx2",
    "trainer180/trainer180_cockpit.glb",
    "trainer180/trainer180_exterior.glb",
];
/// The manifests of the archives the authored files are restored from, in the storage folder's
/// `manifests/`.
const MANIFESTS: [&str; 2] = ["assets.json", "shared-models.json"];
/// The one authored file the release's archives don't hold: `vfs-bake` makes it.
const DETAIL: &str = "terrain/detail.ktx2";
/// License texts from the repository, and their names in `licenses/`.
const LICENSES: [(&str, &str); 9] = [
    ("LICENSE", "LICENSE"),
    ("NOTICE.md", "NOTICE.md"),
    ("crates/vfs-ui/fonts/B612-OFL.txt", "B612-OFL.txt"),
    ("crates/vfs-ui/fonts/Barlow-OFL.txt", "Barlow-OFL.txt"),
    ("crates/vfs-world/data/pavement/KJAC/LICENSE.txt", "KJAC-pavement-LICENSE.txt"),
    ("public/assets/geoid-NOTICE.txt", "geoid-NOTICE.txt"),
    ("public/assets/airports-NOTICE.txt", "airports-NOTICE.txt"),
    ("crates/vfs-core/src/fdlibm/LICENSE-V8", "fdlibm-LICENSE-V8"),
    ("crates/vfs-core/src/fdlibm/LICENSE-RUST-MIT", "fdlibm-LICENSE-RUST-MIT"),
];
const ICON: &str = "assets-src/app/icon.icns";
const MANIFEST: &str = "PACKAGE-MANIFEST.json";
const THIRD_PARTY: &str = "THIRD-PARTY.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
}

impl Platform {
    fn host() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "macos" => Ok(Self::MacOs),
            "windows" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            _ => Err(format!("unknown platform {name}: macos, windows or linux")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::MacOs => "macos",
            Self::Windows => "windows",
            Self::Linux => "linux",
        }
    }

    /// The target a foreign platform's tree names its crates for. The host's comes from rustc.
    fn foreign_target(self) -> &'static str {
        match self {
            Self::MacOs => "aarch64-apple-darwin",
            Self::Windows => "x86_64-pc-windows-msvc",
            Self::Linux => "x86_64-unknown-linux-gnu",
        }
    }
}

/// Where each part of a platform's tree goes, relative to `out`.
#[derive(Debug, PartialEq, Eq)]
struct Layout {
    /// The folder the user copies: `VectorFS.app` or `VectorFS`.
    root: PathBuf,
    exe: PathBuf,
    data: PathBuf,
    assets: PathBuf,
    licenses: PathBuf,
    manifest: PathBuf,
    /// macOS only: `Info.plist` and the icon.
    plist: Option<PathBuf>,
    icon: Option<PathBuf>,
}

impl Layout {
    fn of(platform: Platform) -> Self {
        match platform {
            Platform::MacOs => {
                let root = PathBuf::from("VectorFS.app");
                let contents = root.join("Contents");
                let resources = contents.join("Resources");
                Self {
                    exe: contents.join("MacOS").join("vectorfs"),
                    data: resources.join("data"),
                    assets: resources.join("assets"),
                    licenses: resources.join("licenses"),
                    manifest: resources.join(MANIFEST),
                    plist: Some(contents.join("Info.plist")),
                    icon: Some(resources.join("VectorFS.icns")),
                    root,
                }
            }
            Platform::Windows | Platform::Linux => {
                let root = PathBuf::from("VectorFS");
                let exe = if platform == Platform::Windows { "vectorfs.exe" } else { "vectorfs" };
                Self {
                    exe: root.join(exe),
                    data: root.join("data"),
                    assets: root.join("assets"),
                    licenses: root.join("licenses"),
                    manifest: root.join(MANIFEST),
                    plist: None,
                    icon: None,
                    root,
                }
            }
        }
    }
}

/// What a file in the tree is made from.
#[derive(Debug)]
enum Origin {
    File(PathBuf),
    Text(String),
    Bytes(Vec<u8>),
}

/// One file of the tree: where it goes (relative to `out`), what it's made from, and the source
/// `PACKAGE-MANIFEST.json` names.
#[derive(Debug)]
struct Item {
    dest: PathBuf,
    origin: Origin,
    source: String,
}

/// Every file of `platform`'s tree but its manifest.
fn plan(platform: Platform, repo: &Path, assets: &Path, exe: &Path, third_party: String) -> Vec<Item> {
    let layout = Layout::of(platform);
    let file =
        |dest: PathBuf, from: PathBuf, source: String| Item { dest, origin: Origin::File(from), source };
    let mut items = vec![file(layout.exe.clone(), exe.to_path_buf(), "build: vectorfs, release".to_owned())];
    for path in DATA {
        let name = Path::new(path).file_name().expect("a data file has a name");
        items.push(file(layout.data.join(name), repo.join(path), format!("repository: {path}")));
    }
    for path in ASSETS {
        items.push(file(layout.assets.join(path), assets.join(path), format!("authored assets: {path}")));
    }
    for (path, name) in LICENSES {
        items.push(file(layout.licenses.join(name), repo.join(path), format!("repository: {path}")));
    }
    items.push(Item {
        dest: layout.licenses.join(THIRD_PARTY),
        origin: Origin::Text(third_party),
        source: "generated: cargo metadata".to_owned(),
    });
    if let (Some(plist), Some(icon)) = (layout.plist, layout.icon) {
        let version = env!("CARGO_PKG_VERSION");
        items.push(Item {
            dest: plist,
            origin: Origin::Text(info_plist(version)),
            source: "generated: Info.plist".to_owned(),
        });
        items.push(file(icon, repo.join(ICON), format!("repository: {ICON}")));
    }
    items
}

/// The seed's files, each by its path under the seed, in the tree's `data/seed/`.
fn seed_items(platform: Platform, files: Vec<(String, Vec<u8>, String)>) -> Vec<Item> {
    let seed = Layout::of(platform).data.join(vfs_world::seed::SEED_DIR);
    files
        .into_iter()
        .map(|(path, bytes, source)| Item { dest: seed.join(path), origin: Origin::Bytes(bytes), source })
        .collect()
}

/// The bundle's `Info.plist`.
fn info_plist(version: &str) -> String {
    let strings = [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", "VectorFS"),
        ("CFBundleExecutable", "vectorfs"),
        ("CFBundleIconFile", "VectorFS"),
        ("CFBundleIdentifier", BUNDLE_IDENTIFIER),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", "VectorFS"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("LSMinimumSystemVersion", MINIMUM_MACOS),
    ];
    let mut plist = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    for (key, value) in strings {
        plist.push_str(&format!("\t<key>{key}</key>\n\t<string>{value}</string>\n"));
    }
    plist.push_str("\t<key>NSHighResolutionCapable</key>\n\t<true/>\n</dict>\n</plist>\n");
    plist
}

/// Writes `items` under `out`, replacing the tree that was there, and then its manifest.
fn write(platform: Platform, out: &Path, items: &[Item]) -> Result<(), String> {
    let layout = Layout::of(platform);
    let root = out.join(&layout.root);
    if root.exists() {
        fs::remove_dir_all(&root).map_err(|e| format!("can't clear {}: {e}", root.display()))?;
    }
    let mut files = Vec::new();
    for item in items {
        let dest = out.join(&item.dest);
        fs::create_dir_all(dest.parent().expect("every item is inside the tree"))
            .map_err(|e| format!("can't make {}: {e}", dest.display()))?;
        let bytes = match &item.origin {
            Origin::File(from) => {
                fs::read(from).map_err(|e| format!("can't read {}: {e}", from.display()))?
            }
            Origin::Text(text) => text.clone().into_bytes(),
            Origin::Bytes(bytes) => bytes.clone(),
        };
        fs::write(&dest, &bytes).map_err(|e| format!("can't write {}: {e}", dest.display()))?;
        if item.dest == layout.exe {
            executable(&dest)?;
        }
        let path = item.dest.strip_prefix(&layout.root).expect("every item is inside the root");
        files.push(json!({
            "path": slashed(path),
            "bytes": bytes.len(),
            "sha256": sha256(&bytes),
            "source": item.source,
        }));
    }
    let manifest = json!({
        "platform": platform.name(),
        "version": env!("CARGO_PKG_VERSION"),
        "files": files,
    });
    let text = serde_json::to_string_pretty(&manifest).expect("a manifest is JSON") + "\n";
    fs::write(out.join(&layout.manifest), text).map_err(|e| format!("can't write the manifest: {e}"))
}

#[cfg(unix)]
fn executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("can't make {} executable: {e}", path.display()))
}

#[cfg(not(unix))]
fn executable(_: &Path) -> Result<(), String> {
    Ok(())
}

fn slashed(path: &Path) -> String {
    path.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// `cargo xtask package [--out DIR] [--platform macos|windows|linux --stand-in BINARY]
/// [--seed-from DIR]`. The seed's files come from `--seed-from`, a folder in the seed's layout such
/// as a warm cache root, where it has them, and are fetched otherwise.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut out = None;
    let mut platform = None;
    let mut stand_in = None;
    let mut seed_from = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().cloned().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(value()?)),
            "--platform" => platform = Some(Platform::parse(&value()?)?),
            "--stand-in" => stand_in = Some(PathBuf::from(value()?)),
            "--seed-from" => seed_from = Some(PathBuf::from(value()?)),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    let repo = root();
    let host = Platform::host();
    let platform = platform.unwrap_or(host);
    let out = out.unwrap_or_else(|| repo.join("target").join("package"));
    let assets = std::env::var_os("VFS_ASSETS_OUT")
        .map(PathBuf::from)
        .ok_or("VFS_ASSETS_OUT isn't set: source scripts/env.sh, which points it at the authored assets")?;
    let storage = std::env::var_os("VFS_STORAGE_ROOT")
        .map(PathBuf::from)
        .or_else(|| assets.parent().map(Path::to_path_buf))
        .ok_or("the authored assets folder has no parent")?;

    check_assets(&repo, &assets, &storage)?;
    let seed = crate::seed::package_files(&repo, seed_from.as_deref())?;
    let exe = match stand_in {
        Some(exe) => exe,
        None if platform == host => build(&repo)?,
        None => return Err(format!("a {} tree needs --stand-in BINARY on this host", platform.name())),
    };
    let target = if platform == host { host_target()? } else { platform.foreign_target().to_owned() };
    let third_party = third_party(&repo, &target)?;
    let mut items = plan(platform, &repo, &assets, &exe, third_party);
    items.extend(seed_items(platform, seed));
    write(platform, &out, &items)?;
    let tree = out.join(Layout::of(platform).root);
    if platform == host {
        finish(platform, &out, &tree)?;
    }
    eprintln!("packaged {} ({} files): {}", platform.name(), items.len() + 1, tree.display());
    Ok(())
}

/// Checks each authored model against the archives' manifests, and bakes `detail.ktx2` if it's
/// missing.
fn check_assets(repo: &Path, assets: &Path, storage: &Path) -> Result<(), String> {
    let restore = "scripts/cloud/restore.py --only assets restores the authored assets and their manifests";
    let mut records: Vec<Value> = Vec::new();
    for name in MANIFESTS {
        let path = storage.join("manifests").join(name);
        let manifest = fs::read_to_string(&path)
            .map_err(|e| format!("can't read {}: {e}. {restore}", path.display()))?;
        records.extend(
            serde_json::from_str::<Vec<Value>>(&manifest).map_err(|e| format!("{}: {e}", path.display()))?,
        );
    }
    let prefix = assets
        .strip_prefix(storage)
        .map_err(|_| format!("{} isn't inside {}", assets.display(), storage.display()))?;
    for path in ASSETS.iter().filter(|path| **path != DETAIL) {
        let archived = slashed(&prefix.join(path));
        let record = records
            .iter()
            .find(|r| r["path"] == archived.as_str())
            .ok_or_else(|| format!("the archives' manifests don't list {archived}. {restore}"))?;
        let bytes = fs::read(assets.join(path)).map_err(|e| format!("can't read {path}: {e}. {restore}"))?;
        if record["sha256"] != sha256(&bytes).as_str() || record["bytes"] != bytes.len() {
            return Err(format!("{path} differs from its archive's manifest. {restore}"));
        }
    }
    if !assets.join(DETAIL).is_file() {
        bake_detail(repo, assets)?;
    }
    Ok(())
}

/// The terrain README's two pinned steps: fetch the CC0 sets, then bake them.
fn bake_detail(repo: &Path, assets: &Path) -> Result<(), String> {
    let sources = assets.join("sources").join("ambientcg");
    eprintln!("{DETAIL} is missing: fetching its pinned sets and baking it");
    let fetch = Command::new("python3")
        .arg("-I")
        .arg(repo.join("assets-src/terrain/fetch_detail.py"))
        .arg(&sources)
        .status()
        .map_err(|e| format!("can't run python3: {e}"))?;
    if !fetch.success() {
        return Err("fetch_detail.py failed".to_owned());
    }
    let config = repo.join("assets-src/terrain/detail.toml");
    let (config, sources, detail) =
        (config.to_string_lossy(), sources.to_string_lossy(), assets.join(DETAIL));
    let detail = detail.to_string_lossy();
    crate::cargo(&[
        "run",
        "--locked",
        "--release",
        "-p",
        "vfs-bake",
        "--",
        "detail",
        "--config",
        &config,
        "--sources",
        &sources,
        &detail,
    ])
}

/// Builds the release binary and returns its path.
fn build(repo: &Path) -> Result<PathBuf, String> {
    crate::cargo(&["build", "--release", "--locked", "-p", "vfs-app"])?;
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| repo.join("target"), PathBuf::from);
    let exe = target.join("release").join(format!("vectorfs{}", std::env::consts::EXE_SUFFIX));
    if exe.is_file() { Ok(exe) } else { Err(format!("the build left no {}", exe.display())) }
}

fn host_target() -> Result<String, String> {
    let output = Command::new("rustc").arg("-vV").output().map_err(|e| format!("can't run rustc: {e}"))?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("host: ").map(str::to_owned))
        .ok_or_else(|| "rustc -vV names no host".to_owned())
}

/// The host's last steps: signing the bundle ad hoc on macOS, zipping on Windows.
fn finish(platform: Platform, out: &Path, tree: &Path) -> Result<(), String> {
    let (program, args): (&str, Vec<String>) = match platform {
        Platform::MacOs => {
            ("codesign", vec!["--force".into(), "--deep".into(), "--sign".into(), "-".into(), path(tree)])
        }
        Platform::Windows => (
            "tar",
            vec![
                "-a".into(),
                "-c".into(),
                "-f".into(),
                path(&out.join("VectorFS-windows.zip")),
                "-C".into(),
                path(out),
                "VectorFS".into(),
            ],
        ),
        Platform::Linux => return Ok(()),
    };
    let status =
        Command::new(program).args(&args).status().map_err(|e| format!("can't run {program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program} failed")) }
}

fn path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `THIRD-PARTY.txt`: every crate linked into `vfs-app`'s binary for `target`, with its license
/// expression, and each license text once, after the crates that ship it.
fn third_party(repo: &Path, target: &str) -> Result<String, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--locked", "--filter-platform", target])
        .current_dir(repo)
        .output()
        .map_err(|e| format!("can't run cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata failed: {}", String::from_utf8_lossy(&output.stderr)));
    }
    let metadata: Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let crates = linked_crates(&metadata)?;
    let mut list = String::new();
    let mut texts: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    let mut without = Vec::new();
    let mut fonts = String::new();
    for package in &crates {
        let name = format!(
            "{} {}",
            package["name"].as_str().unwrap_or("?"),
            package["version"].as_str().unwrap_or("?")
        );
        let license = package["license"].as_str().unwrap_or("(no license expression)");
        list.push_str(&format!("{name}  {license}\n"));
        let files = license_files(package);
        if files.is_empty() {
            without.push(format!("{name} ({license})"));
        }
        for (file, text) in files {
            texts
                .entry(sha256(text.as_bytes()))
                .or_insert_with(|| (text, Vec::new()))
                .1
                .push(format!("{name}: {file}"));
        }
        let dir = package["manifest_path"].as_str().and_then(|m| Path::new(m).parent());
        for font in dir.map(crate_fonts).unwrap_or_default() {
            fonts.push_str(&format!("- {name}: {font}\n"));
            let data = fs::read(dir.unwrap_or(Path::new("")).join(&font)).unwrap_or_default();
            for (label, text) in font_notices(&data) {
                fonts.push_str(&format!("    {label}: {text}\n"));
            }
        }
    }
    let mut out = format!(
        "Third-party Rust crates linked into VectorFS's vectorfs binary for {target}, from cargo metadata\n\
         and Cargo.lock: {} crates.\n\n{list}\n",
        crates.len()
    );
    out.push_str("Crates that ship no license file, named by their license expression alone:\n");
    for name in &without {
        out.push_str(&format!("- {name}\n"));
    }
    if !fonts.is_empty() {
        out.push_str(
            "\nFonts the crates ship outside their tests and examples, any of which the binary may compile\n\
             in, with the notices each font's own name table carries:\n",
        );
        out.push_str(&fonts);
        if fonts.contains("Open Font License") {
            out.push_str(
                "The SIL Open Font License 1.1's text, for the fonts above under it whose crate ships no\n\
                 copy, is in B612-OFL.txt beside this file: the license's body is the same for every font.\n",
            );
        }
    }
    out.push_str("\nEach license text follows once, after the crates that ship it.\n");
    for (text, names) in texts.values() {
        out.push_str(&format!("\n==== {}\n\n{}\n", names.join(", "), text.trim_end()));
    }
    Ok(out)
}

/// The packages reachable from `vfs-app` by normal dependencies, without proc-macro crates and
/// workspace members, sorted by name and version.
fn linked_crates(metadata: &Value) -> Result<Vec<&Value>, String> {
    let packages: BTreeMap<&str, &Value> = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata lists no packages")?
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let members: BTreeSet<&str> =
        metadata["workspace_members"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let nodes: BTreeMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .ok_or("cargo metadata has no resolve graph")?
        .iter()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();
    let app = members
        .iter()
        .copied()
        .find(|id| packages.get(id).is_some_and(|p| p["name"] == "vfs-app"))
        .ok_or("the workspace has no vfs-app")?;
    let proc_macro = |p: &Value| {
        p["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|t| t["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "proc-macro")))
    };
    let mut seen = BTreeSet::from([app]);
    let mut queue = VecDeque::from([app]);
    while let Some(id) = queue.pop_front() {
        let deps = nodes.get(id).and_then(|n| n["deps"].as_array()).into_iter().flatten();
        for dep in deps {
            let normal = dep["dep_kinds"].as_array().into_iter().flatten().any(|k| k["kind"].is_null());
            let Some(pkg) = dep["pkg"].as_str() else { continue };
            if normal && !seen.contains(pkg) && packages.get(pkg).is_some_and(|p| !proc_macro(p)) {
                seen.insert(pkg);
                queue.push_back(pkg);
            }
        }
    }
    let mut crates: Vec<&Value> =
        seen.iter().filter(|id| !members.contains(*id)).filter_map(|id| packages.get(id).copied()).collect();
    crates.sort_by_key(|p| {
        (
            p["name"].as_str().unwrap_or_default().to_owned(),
            p["version"].as_str().unwrap_or_default().to_owned(),
        )
    });
    Ok(crates)
}

/// A package's license files: its `license-file`, and each top-level file named `LICENSE*`,
/// `LICENCE*`, `COPYING*` or `NOTICE*`, with their text.
fn license_files(package: &Value) -> Vec<(String, String)> {
    let Some(dir) = package["manifest_path"].as_str().and_then(|m| Path::new(m).parent()) else {
        return Vec::new();
    };
    let mut names = BTreeSet::new();
    if let Some(file) = package["license_file"].as_str() {
        names.insert(file.to_owned());
    }
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let upper = name.to_uppercase();
        let licensed = ["LICENSE", "LICENCE", "COPYING", "NOTICE"].iter().any(|p| upper.starts_with(p));
        if licensed && entry.path().is_file() {
            names.insert(name);
        }
    }
    // A font's license text sits beside it, under the font's own name (egui's fonts/ folder).
    let fonts = crate_fonts(dir);
    for folder in fonts.iter().filter_map(|font| Path::new(font).parent()).collect::<BTreeSet<_>>() {
        for entry in fs::read_dir(dir.join(folder)).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")) && path.is_file() {
                names.insert(folder.join(entry.file_name()).to_string_lossy().into_owned());
            }
        }
    }
    names
        .into_iter()
        .filter_map(|name| {
            Some((name.clone(), String::from_utf8_lossy(&fs::read(dir.join(&name)).ok()?).into_owned()))
        })
        .collect()
}

/// The font files a crate ships outside its tests, examples and benches, as paths relative to
/// its folder, sorted. A crate can compile one in (`include_bytes!`), so each is named in
/// THIRD-PARTY.txt with the notices its own name table carries.
fn crate_fonts(dir: &Path) -> Vec<String> {
    let mut fonts = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(rel) = pending.pop() {
        for entry in fs::read_dir(dir.join(&rel)).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if path.is_dir() {
                if !["tests", "examples", "benches", "target", ".git"].contains(&name.as_str()) {
                    pending.push(rel.join(&name));
                }
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
            {
                fonts.push(rel.join(&name).to_string_lossy().into_owned());
            }
        }
    }
    fonts.sort();
    fonts
}

/// A font's copyright (name ID 0), license (13) and license URL (14) from its `name` table,
/// in the Windows English record if there is one, else the Macintosh Roman one.
fn font_notices(data: &[u8]) -> Vec<(&'static str, String)> {
    let u16_at = |o: usize| data.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let u32_at = |o: usize| data.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let Some(tables) = u16_at(4) else { return Vec::new() };
    let Some(name) = (0..tables).map(|i| 12 + 16 * i).find(|&r| data.get(r..r + 4) == Some(b"name")) else {
        return Vec::new();
    };
    let Some(table) = u32_at(name + 8) else { return Vec::new() };
    let (Some(count), Some(strings)) = (u16_at(table + 2), u16_at(table + 4)) else { return Vec::new() };
    let record = |id: usize, windows: bool| {
        (0..count).map(|i| table + 6 + 12 * i).find_map(|r| {
            let (platform, encoding, language) = (u16_at(r)?, u16_at(r + 2)?, u16_at(r + 4)?);
            let wanted = if windows {
                platform == 3 && encoding == 1 && language == 0x409
            } else {
                platform == 1 && encoding == 0 && language == 0
            };
            if !wanted || u16_at(r + 6)? != id {
                return None;
            }
            let start = table + strings + u16_at(r + 10)?;
            let bytes = data.get(start..start + u16_at(r + 8)?)?;
            Some(if windows {
                let units: Vec<u16> =
                    bytes.as_chunks::<2>().0.iter().map(|&b| u16::from_be_bytes(b)).collect();
                String::from_utf16_lossy(&units)
            } else {
                bytes.iter().map(|&b| b as char).collect()
            })
        })
    };
    [(0, "copyright"), (13, "license"), (14, "license URL")]
        .into_iter()
        .filter_map(|(id, label)| {
            let text = record(id, true).or_else(|| record(id, false))?;
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            (!text.is_empty()).then_some((label, text))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository and an assets folder holding a small stand-in for every file the plan reads.
    fn sources(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let (repo, assets) = (dir.join("repo"), dir.join("assets"));
        let all = DATA.iter().chain(LICENSES.iter().map(|(path, _)| path)).chain([&ICON]);
        for path in all {
            let file = repo.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, format!("repo {path}")).unwrap();
        }
        for path in ASSETS {
            let file = assets.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, format!("asset {path}")).unwrap();
        }
        let exe = dir.join("stand-in");
        fs::write(&exe, "a binary").unwrap();
        (repo, assets, exe)
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-package-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Every file under `dir`, relative to it, with `/` between components.
    fn tree(dir: &Path) -> Vec<String> {
        let mut files = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(at) = stack.pop() {
            for entry in fs::read_dir(&at).unwrap().flatten() {
                if entry.path().is_dir() {
                    stack.push(entry.path());
                } else {
                    files.push(slashed(entry.path().strip_prefix(dir).unwrap()));
                }
            }
        }
        files.sort();
        files
    }

    /// The frozen tree (docs/design/m8-package.md), under `resources`, the folder holding
    /// `data`, `assets` and `licenses`.
    fn frozen(resources: &str) -> Vec<String> {
        let mut files = vec![format!("{resources}data/geoid-egm96-15.pgm")];
        files.extend(ASSETS.iter().map(|path| format!("{resources}assets/{path}")));
        files.extend(
            [
                "LICENSE",
                "NOTICE.md",
                "B612-OFL.txt",
                "Barlow-OFL.txt",
                "KJAC-pavement-LICENSE.txt",
                "geoid-NOTICE.txt",
                "airports-NOTICE.txt",
                "fdlibm-LICENSE-V8",
                "fdlibm-LICENSE-RUST-MIT",
                "THIRD-PARTY.txt",
            ]
            .iter()
            .map(|name| format!("{resources}licenses/{name}")),
        );
        files.push(format!("{resources}PACKAGE-MANIFEST.json"));
        files
    }

    /// Gate S4 of m8-shared-models-in-the-release.md: a model that's missing, changed or in no manifest
    /// stops the packing, whichever archive it's from.
    #[test]
    fn each_model_is_checked_against_the_archive_it_came_in() {
        let dir = scratch("manifests");
        let (repo, _, _) = sources(&dir);
        let (assets, manifests) = (dir.join("assets"), dir.join("manifests"));
        fs::create_dir_all(&manifests).unwrap();
        let shared = |path: &str| path.starts_with("airports/common/");
        let record = |path: &str| {
            let bytes = fs::read(assets.join(path)).unwrap();
            serde_json::json!({ "path": format!("assets/{path}"), "bytes": bytes.len(), "sha256": sha256(&bytes) })
        };
        let list = |of: &dyn Fn(&str) -> bool| {
            let records = ASSETS.iter().filter(|path| **path != DETAIL && of(path)).map(|path| record(path));
            Value::Array(records.collect()).to_string()
        };
        fs::write(manifests.join("assets.json"), list(&|path| !shared(path))).unwrap();
        fs::write(manifests.join("shared-models.json"), list(&shared)).unwrap();
        let check = || check_assets(&repo, &assets, &dir);
        check().unwrap();
        for path in ["airports/common/kit/common_windsock.glb", "trainer180/trainer180_exterior.glb"] {
            let (file, was) = (assets.join(path), fs::read(assets.join(path)).unwrap());
            fs::write(&file, "changed").unwrap();
            assert!(check().unwrap_err().contains(path));
            // Of the same length too, which only its hash tells.
            let mut other = was.clone();
            other[0] ^= 1;
            fs::write(&file, other).unwrap();
            assert!(check().unwrap_err().contains(path));
            fs::remove_file(&file).unwrap();
            assert!(check().unwrap_err().contains(path));
            fs::write(&file, was).unwrap();
            check().unwrap();
        }
        fs::write(manifests.join("shared-models.json"), "[]").unwrap();
        assert!(check().unwrap_err().contains("common_beacon_tower.glb"));
        fs::remove_file(manifests.join("shared-models.json")).unwrap();
        assert!(check().unwrap_err().contains("restore.py"));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Every model the app may place at an airport is packed.
    #[test]
    fn the_models_airports_are_given_are_all_packed() {
        for icao in ["KJAC", "KBOS", "KLGA", "BIBD"] {
            let airport = vfs_world::airports::find_airport(icao).unwrap();
            let layout = vfs_airport::layout_for(icao).unwrap().unwrap_or_else(|| {
                vfs_airport::procedural_kit(&airport, None, vfs_airport::Near::default(), true)
            });
            assert!(!layout.structures.is_empty(), "{icao}");
            for structure in &layout.structures {
                let path =
                    vfs_airport::resolve_kit_glb_path(Path::new(""), icao, &structure.kit_glb).unwrap();
                assert!(ASSETS.contains(&slashed(&path).as_str()), "{icao}: {}", path.display());
            }
        }
    }

    #[test]
    fn gate_1_each_platforms_tree_is_the_frozen_list() {
        let cases = [
            (
                Platform::MacOs,
                "VectorFS.app",
                "Contents/Resources/",
                vec!["Contents/Info.plist", "Contents/MacOS/vectorfs", "Contents/Resources/VectorFS.icns"],
            ),
            (Platform::Windows, "VectorFS", "", vec!["vectorfs.exe"]),
            (Platform::Linux, "VectorFS", "", vec!["vectorfs"]),
        ];
        for (platform, root, resources, extra) in cases {
            let dir = scratch(platform.name());
            let (repo, assets, exe) = sources(&dir);
            let out = dir.join("out");
            write(platform, &out, &plan(platform, &repo, &assets, &exe, "crates".to_owned())).unwrap();
            let mut want = frozen(resources);
            want.extend(extra.iter().map(|path| path.to_string()));
            want.sort();
            assert_eq!(tree(&out.join(root)), want, "{platform:?}");
            assert_eq!(
                tree(&out),
                want.iter().map(|path| format!("{root}/{path}")).collect::<Vec<_>>(),
                "{platform:?}: nothing outside the root"
            );
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// m8-offline-seed.md: the tree's file list gains the seed's files, from the manifest, under
    /// `data/seed/` at their paths there, each listed with its size, hash and source.
    #[test]
    fn the_seed_lands_in_the_data_folder_at_its_paths() {
        let seed = || {
            vec![
                ("terrarium/14/3/5".to_owned(), b"a tile".to_vec(), "seed KJAC: tile".to_owned()),
                (
                    "worldcover/v200/N42W111/blocks/7".to_owned(),
                    b"a block".to_vec(),
                    "seed KJAC: block".to_owned(),
                ),
            ]
        };
        for (platform, root, resources) in
            [(Platform::MacOs, "VectorFS.app", "Contents/Resources/"), (Platform::Linux, "VectorFS", "")]
        {
            let dir = scratch(&format!("seed-{}", platform.name()));
            let (repo, assets, exe) = sources(&dir);
            let out = dir.join("out");
            let mut items = plan(platform, &repo, &assets, &exe, "crates".to_owned());
            items.extend(seed_items(platform, seed()));
            write(platform, &out, &items).unwrap();
            let files = tree(&out.join(root));
            for (path, bytes, _) in seed() {
                let at = format!("{resources}data/seed/{path}");
                assert!(files.contains(&at), "{platform:?}: {at}");
                assert_eq!(fs::read(out.join(root).join(&at)).unwrap(), bytes);
            }
            assert_eq!(
                files.len(),
                frozen(resources).len() + seed().len() + if resources.is_empty() { 1 } else { 3 }
            );
            let manifest: Value = serde_json::from_slice(
                &fs::read(out.join(root).join(format!("{resources}PACKAGE-MANIFEST.json"))).unwrap(),
            )
            .unwrap();
            let listed = manifest["files"].as_array().unwrap();
            let block = listed.iter().find(|f| f["path"].as_str().unwrap().ends_with("blocks/7")).unwrap();
            assert_eq!(block["source"], "seed KJAC: block");
            assert_eq!(block["sha256"], sha256(b"a block").as_str());
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn gate_1_the_manifest_matches_every_file() {
        let dir = scratch("manifest");
        let (repo, assets, exe) = sources(&dir);
        let out = dir.join("out");
        write(Platform::MacOs, &out, &plan(Platform::MacOs, &repo, &assets, &exe, "crates".to_owned()))
            .unwrap();
        let root = out.join("VectorFS.app");
        let manifest: Value =
            serde_json::from_slice(&fs::read(root.join("Contents/Resources/PACKAGE-MANIFEST.json")).unwrap())
                .unwrap();
        let files = manifest["files"].as_array().unwrap();
        let listed: Vec<String> = files.iter().map(|f| f["path"].as_str().unwrap().to_owned()).collect();
        let mut everything = tree(&root);
        everything.retain(|path| path != "Contents/Resources/PACKAGE-MANIFEST.json");
        let mut sorted = listed.clone();
        sorted.sort();
        assert_eq!(sorted, everything, "the manifest lists every file but itself");
        for file in files {
            let bytes = fs::read(root.join(file["path"].as_str().unwrap())).unwrap();
            assert_eq!(file["sha256"], sha256(&bytes).as_str(), "{}", file["path"]);
            assert_eq!(file["bytes"], bytes.len(), "{}", file["path"]);
        }
        assert_eq!(manifest["platform"], "macos");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gate_1_the_plist_holds_the_frozen_keys() {
        let plist = info_plist("0.2.0");
        for (key, value) in [
            ("CFBundleExecutable", "vectorfs"),
            ("CFBundlePackageType", "APPL"),
            ("CFBundleIdentifier", BUNDLE_IDENTIFIER),
            ("CFBundleShortVersionString", "0.2.0"),
            ("LSMinimumSystemVersion", "11.0"),
        ] {
            assert!(plist.contains(&format!("<key>{key}</key>\n\t<string>{value}</string>")), "{key}");
        }
        assert!(plist.contains("<key>NSHighResolutionCapable</key>\n\t<true/>"));
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.2.0", "the plist's version is the workspace's");
    }

    #[test]
    fn the_command_line_names_its_platforms() {
        assert_eq!(Platform::parse("macos"), Ok(Platform::MacOs));
        assert_eq!(Platform::parse("windows"), Ok(Platform::Windows));
        assert_eq!(Platform::parse("linux"), Ok(Platform::Linux));
        assert!(Platform::parse("ios").is_err());
    }

    /// A font with one table, `name`: a Windows English copyright and a Macintosh license.
    #[test]
    fn a_fonts_notices_come_from_its_name_table() {
        let copyright: Vec<u8> =
            "Copyright  2024 Someone".encode_utf16().flat_map(u16::to_be_bytes).collect();
        let license = b"Open Font License".to_vec();
        let be = |v: usize| (v as u16).to_be_bytes();
        let mut font = Vec::new();
        font.extend([0, 1, 0, 0]);
        font.extend(be(1));
        font.extend([0; 6]);
        font.extend(b"name");
        font.extend([0; 4]);
        font.extend(28u32.to_be_bytes());
        font.extend([0; 4]);
        font.extend(be(0));
        font.extend(be(2));
        font.extend(be(6 + 12 * 2));
        for (platform, encoding, language, id, length, offset) in
            [(3, 1, 0x409, 0, copyright.len(), 0), (1, 0, 0, 13, license.len(), copyright.len())]
        {
            for field in [platform, encoding, language, id, length, offset] {
                font.extend(be(field));
            }
        }
        font.extend(&copyright);
        font.extend(&license);
        assert_eq!(
            font_notices(&font),
            vec![
                ("copyright", "Copyright 2024 Someone".to_owned()),
                ("license", "Open Font License".to_owned())
            ]
        );
        assert_eq!(font_notices(b"not a font"), Vec::new());
    }
}
