//! The real air fit's run (docs/design/m7-calibration-fit.md, "The real air fit's run, before
//! code"): the 40 training rows' handbook values, the prior's weight 1, once. It refuses to start
//! until the holder's selection is committed to, and writes no parameter file if anything about the
//! fit needs a review first.
use std::cell::RefCell;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

use super::optimizer::{Bounded, Fitted, Stop};
use super::rows::{Prediction, rows};
use super::runs::{Kept, at, fitted_run};
use super::{NAMES, PARAMETERS};

/// The SHA-256 the holder gave for the held-out selection (m7-calibration.md, the protocol's step
/// 3), as 64 lower-case hex digits. Antigravity's, of 25 December 2026 (bus `ce3aedb8`): 20 cells of
/// the 560 in m7-calibration-candidates.
pub(crate) const SELECTION: Option<&str> =
    Some("2fcb2e48c6753834323fc0d0ae9812ce40efd2abb51a7e481f476cc5de34a219");

/// What a run that may start goes by.
#[derive(Debug)]
struct Ready {
    title: String,
    commit: String,
    /// Where its evaluations are kept. Named for the commit, so other code's aren't carried on from.
    evaluations: PathBuf,
    parameter_file: PathBuf,
}

pub(crate) fn is_hex(text: &str, digits: usize) -> bool {
    text.len() == digits && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The plan's item 1: every reason not to start.
fn ready(
    selection: Option<&str>,
    commit: Option<OsString>,
    kept: Option<OsString>,
    checked_out: impl Fn(&str) -> Result<(), String>,
) -> Result<Ready, String> {
    let selection = selection.ok_or("the held-out selection's hash isn't committed yet (SELECTION)")?;
    if !is_hex(selection, 64) {
        return Err(format!("SELECTION isn't a SHA-256: {selection}"));
    }
    let commit = commit.and_then(|c| c.into_string().ok()).filter(|c| is_hex(c, 40));
    let commit = commit.ok_or("VFS_FIT_COMMIT isn't a commit's full hash")?;
    checked_out(&commit)?;
    let kept = kept.filter(|k| !k.is_empty()).ok_or("VFS_FIT_KEPT doesn't say where to keep the run")?;
    let named = |end: &str| {
        let mut path = kept.clone();
        path.push(format!("-{commit}-{end}"));
        PathBuf::from(path)
    };
    let parameter_file = named("air.json");
    if parameter_file.exists() {
        return Err(format!("it has run: {} is there", parameter_file.display()));
    }
    let title = format!(
        "the real air fit: the training rows' handbook values, the prior's weight 1; the held-out \
         selection's SHA-256 is {selection}"
    );
    Ok(Ready { title, evaluations: named("evaluations.txt"), commit, parameter_file })
}

/// What decides the fit's bits, from the repository's root: the crates, the strip profile compiled
/// in from the notes, the dependencies, the compiler and its flags.
const CODE: [&str; 6] = [
    "crates",
    "docs/design/m7-strip-profile.rs",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    ".cargo",
];

/// Whether the code checked out at `root` is `commit`'s, and the files `beside` it that a run reads.
pub(crate) fn checked_out(root: &Path, commit: &str, beside: &[&str]) -> Result<(), String> {
    let git = |args: &[&str], paths: &[&str]| {
        let mut git = Command::new("git");
        git.current_dir(root).args(args).args(paths).stderr(Stdio::null());
        git.status().map(|s| s.success()).map_err(|e| format!("git: {e}"))
    };
    if !git(&["diff", "--quiet", commit, "--"], &[&CODE[..], beside].concat())? {
        return Err(format!("the code here isn't {commit}'s"));
    }
    // A file that was never committed is no difference to `git diff`, and cargo can still build it.
    let listed = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "--others", "--exclude-standard", "--"])
        .args(CODE)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !listed.status.success() {
        return Err("git can't list the files that aren't committed".into());
    }
    if let Some(first) = String::from_utf8_lossy(&listed.stdout).lines().next() {
        return Err(format!("{first} isn't committed"));
    }
    for file in beside {
        if !git(&["cat-file", "-e", &format!("{commit}:{file}")], &[])? {
            return Err(format!("{commit} has no {file}"));
        }
    }
    Ok(())
}

/// The fit to the handbook's values, on the rows as `at` gives them.
fn real_fit(
    ready: &Ready,
    at: impl Fn(&[f64]) -> Result<Vec<Prediction>, String>,
) -> Result<(Fitted, String, String), String> {
    let observed: Vec<f64> = rows().iter().map(|r| r.observed).collect();
    fitted_run(&ready.title, &ready.commit, &observed, 1.0, at)
}

/// What sends a fit to review before its parameters can be frozen; `gate` is the one that its bounds
/// hold. A row that fails to fly is an error before this.
pub(crate) fn findings(f: &Fitted, bounds: &[Bounded], names: &[&str], gate: &str) -> Vec<String> {
    let mut found = vec![];
    if f.stop != Stop::SmallDecrease {
        found.push(format!("it stopped by {:?}, not at a small decrease", f.stop));
    }
    for ((p, b), name) in f.p.iter().zip(bounds).zip(names) {
        // So written, a NaN isn't inside.
        let inside = b.low < *p && *p < b.high;
        if !inside {
            found.push(format!("{name} ends at {p}, not inside {} to {}", b.low, b.high));
        }
    }
    let within = |p: &[f64]| p.iter().zip(bounds).all(|(x, b)| (b.low..=b.high).contains(x));
    let out = f.iterates.iter().filter(|i| !within(&i.p)).count();
    if out > 0 {
        found.push(format!("{gate}: {out} of {} iterates are outside a bound", f.iterates.len()));
    }
    found
}

/// Writes the parameter file, where there's none, unless there's a finding.
pub(crate) fn settle(found: &[String], text: &str, path: &Path) -> Result<(), String> {
    if !found.is_empty() {
        return Ok(());
    }
    std::fs::File::create_new(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[test]
#[ignore = "the real air fit: m7-calibration-fit.md; after the profile's second revision, by hand, in release, once"]
fn the_real_air_fit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let said = |name: &str| std::env::var_os(name);
    let ready = ready(SELECTION, said("VFS_FIT_COMMIT"), said("VFS_FIT_KEPT"), |commit| {
        checked_out(&root, commit, &[])
    })
    .unwrap_or_else(|why| panic!("the real air fit can't start: {why}"));
    let kept = RefCell::new(Kept::open(&ready.evaluations));
    let (fitted, text, file) = real_fit(&ready, |p| kept.borrow_mut().at(p, at))
        .unwrap_or_else(|why| panic!("a finding, and nothing to freeze: {why}"));
    let [before, now] = kept.borrow().counts;
    println!("{now} evaluations flown, {before} from the file\n{text}\n{file}");
    println!("the parameter file's SHA-256: {:x}", Sha256::digest(file.as_bytes()));
    let found = findings(&fitted, &PARAMETERS, &NAMES, "F7");
    settle(&found, &file, &ready.parameter_file).expect("the parameter file");
    assert!(found.is_empty(), "for review, and no parameter file is written: {found:#?}");
}

mod tests {
    use super::super::estimates;
    use super::super::optimizer::Iterate;
    use super::super::rows::Row;
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    /// An empty folder of this test's own.
    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("vfs-real-fit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a folder");
        path
    }

    /// Check RA1: each thing missing or wrong refuses the run, and with none it may start.
    #[test]
    fn it_refuses_to_start_early() {
        let folder = folder("ready");
        let prefix = folder.join("run").into_os_string();
        let with = |selection: Option<&str>, commit: Option<&str>, kept: Option<OsString>| {
            ready(selection, commit.map(OsString::from), kept, |_| Ok(()))
        };
        let refused = |r: Result<Ready, String>, why: &str| {
            let said = r.expect_err(why);
            assert!(said.contains(why), "{said}");
        };
        assert!(SELECTION.is_some_and(|hash| is_hex(hash, 64)), "the holder's");
        refused(with(None, Some(COMMIT), Some(prefix.clone())), "isn't committed yet");
        for bad in [&HASH[1..], &HASH.to_uppercase(), &HASH.replace('0', "g")] {
            refused(with(Some(bad), Some(COMMIT), Some(prefix.clone())), "isn't a SHA-256");
        }
        for bad in [None, Some("HEAD"), Some(&COMMIT[..8])] {
            refused(with(Some(HASH), bad, Some(prefix.clone())), "VFS_FIT_COMMIT");
        }
        let other = |c: &str| Err(format!("the code here isn't {c}'s"));
        refused(ready(Some(HASH), Some(COMMIT.into()), Some(prefix.clone()), other), "the code here isn't");
        for bad in [None, Some(OsString::new())] {
            refused(with(Some(HASH), Some(COMMIT), bad), "VFS_FIT_KEPT");
        }
        let starts = with(Some(HASH), Some(COMMIT), Some(prefix.clone())).expect("nothing is missing");
        assert_eq!(starts.evaluations, folder.join(format!("run-{COMMIT}-evaluations.txt")));
        assert!(starts.title.contains(HASH) && starts.commit == COMMIT);
        // Kept evaluations alone are a run cut short: it carries on. A parameter file is one that ended.
        std::fs::write(&starts.evaluations, "").unwrap();
        with(Some(HASH), Some(COMMIT), Some(prefix.clone())).expect("it carries on");
        std::fs::write(&starts.parameter_file, "").unwrap();
        refused(with(Some(HASH), Some(COMMIT), Some(prefix)), "it has run");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// RA1's check of the code: a commit's own code is its, whatever else has changed since, and
    /// changed code or an unknown commit isn't.
    #[test]
    fn the_code_checked_out_is_the_commit_s() {
        let root = folder("code");
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(&root)
                .args(["-c", "user.name=a test", "-c", "user.email=test@example.com"])
                .args(["-c", "commit.gpgsign=false", "-c", "core.hooksPath="])
                .args(args)
                .output()
                .expect("git");
            assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        for name in ["crates", "docs/design", ".cargo"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        let code = [
            "crates/a.rs",
            "docs/design/m7-strip-profile.rs",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/config.toml",
        ];
        for name in code.into_iter().chain(["docs/design/notes.md"]) {
            write(name, "one\n");
        }
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "one"]);
        let commit = git(&["rev-parse", "HEAD"]);
        write("docs/design/notes.md", "two\n");
        git(&["commit", "-q", "-a", "-m", "two"]);
        assert_eq!(checked_out(&root, &commit, &[]), Ok(()));
        for name in code {
            write(name, "two\n");
            assert!(checked_out(&root, &commit, &[]).is_err(), "{name}");
            write(name, "one\n");
        }
        assert_eq!(checked_out(&root, &commit, &[]), Ok(()));
        assert!(checked_out(&root, COMMIT, &[]).is_err());
        // Code that was never committed, and gone again.
        std::fs::create_dir_all(root.join("crates/x")).unwrap();
        write("crates/x/build.rs", "one\n");
        assert_eq!(checked_out(&root, &commit, &[]), Err("crates/x/build.rs isn't committed".into()));
        std::fs::remove_file(root.join("crates/x/build.rs")).unwrap();
        assert_eq!(checked_out(&root, &commit, &[]), Ok(()));
        // A file a run reads beside the code: as committed, changed, and one never committed.
        let notes = "docs/design/notes.md";
        let now = git(&["rev-parse", "HEAD"]);
        assert_eq!(checked_out(&root, &now, &[notes]), Ok(()));
        assert!(checked_out(&root, &commit, &[notes]).is_err());
        write("docs/design/new.md", "one\n");
        let why = checked_out(&root, &now, &["docs/design/new.md"]).unwrap_err();
        assert!(why.ends_with("has no docs/design/new.md"), "{why}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Check RA2: each finding, alone, is found and leaves no parameter file; without one the file is
    /// written, and never over another.
    #[test]
    fn a_finding_leaves_nothing_to_freeze() {
        let folder = folder("settle");
        let path = folder.join("air.json");
        let p = estimates().to_vec();
        let iterate = |p: &[f64]| Iterate { p: p.to_vec(), phi: Some(1.0), lambda: 1e-3, accepted: true };
        let good = Fitted {
            p: p.clone(),
            residuals: vec![],
            jacobian: vec![],
            data: 1.0,
            prior: vec![0.0; 9],
            stop: Stop::SmallDecrease,
            iterates: vec![iterate(&p)],
        };
        let mut bad = vec![];
        for stop in [Stop::Iterations, Stop::AllHeld] {
            bad.push((Fitted { stop, ..good.clone() }, "it stopped by"));
        }
        for (j, b) in PARAMETERS.iter().enumerate() {
            for end in [b.low, b.high, f64::NAN] {
                let mut p = p.clone();
                p[j] = end;
                bad.push((Fitted { p, ..good.clone() }, NAMES[j]));
            }
            for past in [b.low - 1e-9, b.high + 1e-9] {
                let mut p = p.clone();
                p[j] = past;
                let iterates = vec![iterate(&good.p), iterate(&p)];
                bad.push((Fitted { iterates, ..good.clone() }, "F7: 1 of 2 iterates"));
            }
        }
        let findings = |f: &Fitted| findings(f, &PARAMETERS, &NAMES, "F7");
        for (f, why) in bad {
            let found = findings(&f);
            settle(&found, "the file", &path).unwrap();
            assert!(found.len() == 1 && found[0].contains(why), "{why}: {found:?}");
            assert!(!path.exists(), "{why}");
        }
        assert_eq!(findings(&good), Vec::<String>::new());
        settle(&[], "the file", &path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "the file");
        assert!(settle(&[], "another", &path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "the file");
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Check RA3: on a made-up model, linear in the parameters, the run fits the handbook's values
    /// with the prior's weight 1. A row's residual is 2z − 1, z its parameter's distance from its
    /// estimate in σ's, so n rows and the prior put z at 2n / (4n + 1): not at the ½ the rows alone
    /// would, nor at the 0 the prior alone would.
    #[test]
    fn the_real_run_fits_the_handbook_with_its_prior() {
        let ready = ready(Some(HASH), Some(COMMIT.into()), Some("unused".into()), |_| Ok(())).unwrap();
        let rows = rows();
        let z = |p: &[f64], j: usize| (p[j] - PARAMETERS[j].estimate) / PARAMETERS[j].sigma;
        let made_up = |p: &[f64]| {
            let value =
                |(i, r): (usize, &Row)| r.observed + (2.0 * z(p, i % 9) - 1.0) * r.channel.u(r.observed);
            let all = rows.iter().enumerate().map(value);
            Ok(all.map(|value| Prediction { value, note: String::new() }).collect())
        };
        let (fitted, text, file) = real_fit(&ready, made_up).expect("the fit runs");
        assert_eq!(findings(&fitted, &PARAMETERS, &NAMES, "F7"), Vec::<String>::new());
        for (j, name) in NAMES.iter().enumerate() {
            // The static RPM's residual is 0 inside its range, so its row says nothing here.
            let says = |(i, r): &(usize, &Row)| i % 9 == j && !r.source.starts_with("section 2: static");
            let n = rows.iter().enumerate().filter(says).count() as f64;
            let want = 2.0 * n / (4.0 * n + 1.0);
            let got = z(&fitted.p, j);
            assert!((got - want).abs() < 1e-6, "{name}: {got} for {want}");
        }
        assert!(text.starts_with(&format!("{}\n", ready.title)));
        let file: serde_json::Value = serde_json::from_str(&file).expect("the parameter file reads");
        assert_eq!((&file["commit"], &file["run"]), (&COMMIT.into(), &ready.title.clone().into()));
    }
}
