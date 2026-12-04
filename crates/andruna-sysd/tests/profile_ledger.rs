//! The profile ledger (ADR 0162) against real AppContainer profiles: a
//! test process that is killed after it created a profile leaves it
//! behind, and the next reconcile or test sweep deletes it.
//!
//! The child is this test binary again, running the ignored test
//! `child_installs_and_waits` with `ANDRUNA_LEDGER_CHILD_ROOT` set: it
//! installs a package as the package manager does (profile, ledger entry,
//! record) and waits to be killed.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use andruna_sysd::Layout;
use andruna_sysd::appcontainer::ledger::{self, Ledger};
use andruna_sysd::appcontainer::{self, Salt};
use andruna_sysd::apps::store::{InstalledPackage, Launchable, RecordStore};

const CHILD_ROOT: &str = "ANDRUNA_LEDGER_CHILD_ROOT";
const CHILD_PACKAGE: &str = "ANDRUNA_LEDGER_CHILD_PACKAGE";

/// The profile's folder, which Windows creates with the profile.
fn profile_folder(profile: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("Packages")
        .join(profile)
}

#[test]
#[ignore = "run by the tests below as a child process"]
fn child_installs_and_waits() {
    let (Some(root), Some(package)) = (
        std::env::var_os(CHILD_ROOT),
        std::env::var(CHILD_PACKAGE).ok(),
    ) else {
        return;
    };
    let layout = Layout::new(PathBuf::from(root));
    let salt = Salt::generate().unwrap();
    let sb = appcontainer::install(&layout, &package, &salt).unwrap();
    RecordStore::write(
        &layout,
        &InstalledPackage {
            name: package.clone(),
            salt,
            launch: Launchable::Framework,
            mode: "jit".into(),
            permissions: vec![],
            uid: None,
        },
    )
    .unwrap();
    println!("READY {}", sb.profile);
    std::thread::sleep(Duration::from_secs(120));
}

/// Starts the child on `root`, waits until it installed `package`, kills
/// it, and returns the profile name.
fn install_in_killed_child(root: &Path, package: &str) -> String {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "child_installs_and_waits",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ROOT, root)
        .env(CHILD_PACKAGE, package)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let profile = BufReader::new(stdout)
        .lines()
        .map_while(Result::ok)
        .find_map(|l| l.split_once("READY ").map(|(_, p)| p.trim().to_string()));
    child.kill().unwrap();
    child.wait().unwrap();
    profile.expect("the child did not install the package")
}

#[test]
fn a_killed_test_processs_profile_is_swept_by_the_next_run() {
    let package = format!("org.andruna.test.ledger.sweep.p{}", std::process::id());
    // A test base of its own, so the sweep sees only the child's directory.
    let scratch = ledger::test_data_dir("ledger-sweep");
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let (pid_dir, profile) = start_child_with_marked_dir(&scratch, &package);
    assert!(
        profile_folder(&profile).is_dir(),
        "{profile} was not created"
    );
    let user = Ledger::user().unwrap();
    assert!(user.contains(&profile));

    let r = ledger::sweep_test_data_dirs(&scratch, &user, &mut ledger::delete_profile);
    assert!(
        r.deleted.iter().any(|(e, _)| e.profile == profile),
        "not swept: {r:?}"
    );
    assert!(r.failed.is_empty(), "{r:?}");
    assert!(!pid_dir.exists(), "the dead test's directory stays");
    assert!(!profile_folder(&profile).exists(), "{profile} stays");
    assert!(!user.contains(&profile));
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Starts a child whose data directory is in a marked directory named
/// after the child (`<pid>-<start>` under `scratch`), kills it once it
/// installed, and returns the marked directory and the profile.
fn start_child_with_marked_dir(scratch: &Path, package: &str) -> (PathBuf, String) {
    // The child's pid is known only once it runs; it waits on stdin for
    // its root before it installs.
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "child_reads_root_and_installs",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_PACKAGE, package)
        .env(CHILD_ROOT, "stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = child_start_tag(child.id());
    let pid_dir = scratch.join(format!("{}-{start}", child.id()));
    std::fs::create_dir_all(&pid_dir).unwrap();
    std::fs::write(pid_dir.join(ledger::TEST_MARKER), "").unwrap();
    let root = pid_dir.join("data");
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{}", root.display()).unwrap();
    }
    let stdout = child.stdout.take().unwrap();
    let profile = BufReader::new(stdout)
        .lines()
        .map_while(Result::ok)
        .find_map(|l| l.split_once("READY ").map(|(_, p)| p.trim().to_string()));
    child.kill().unwrap();
    child.wait().unwrap();
    (
        pid_dir,
        profile.expect("the child did not install the package"),
    )
}

/// The start tag of a running process as test directories name it
/// (seconds since 1601, hexadecimal).
fn child_start_tag(pid: u32) -> String {
    let t = appcontainer::process_start_time(pid)
        .unwrap()
        .expect("the child runs");
    format!("{:x}", t / 10_000_000)
}

#[test]
#[ignore = "run by the tests above as a child process"]
fn child_reads_root_and_installs() {
    if std::env::var(CHILD_ROOT).as_deref() != Ok("stdin") {
        return;
    }
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    // SAFETY: single-threaded at this point of the child (the harness runs
    // one test, and nothing else reads the environment concurrently).
    unsafe { std::env::set_var(CHILD_ROOT, line.trim()) };
    child_installs_and_waits();
}

#[test]
fn a_deleted_data_directorys_profile_is_reconciled() {
    let package = format!("org.andruna.test.ledger.gone.p{}", std::process::id());
    let root = ledger::test_data_dir("ledger-gone");
    let _ = std::fs::remove_dir_all(&root);
    let profile = install_in_killed_child(&root, &package);
    assert!(
        profile_folder(&profile).is_dir(),
        "{profile} was not created"
    );
    let user = Ledger::user().unwrap();
    assert!(user.contains(&profile));
    assert!(Ledger::local(&root).contains(&profile));

    // The data directory still exists with the package installed: kept.
    let only_this = |e: &ledger::Entry| e.profile == profile;
    let r = ledger::reconcile(
        &user,
        None,
        ledger::GRACE,
        &only_this,
        &mut ledger::delete_profile,
    );
    assert_eq!((r.deleted.len(), r.kept), (0, 1), "{r:?}");
    assert!(profile_folder(&profile).is_dir());

    // The data directory is deleted (a test directory, `out\`, the user's
    // data): the next reconcile deletes the profile.
    std::fs::remove_dir_all(&root).unwrap();
    let r = ledger::reconcile(
        &user,
        None,
        ledger::GRACE,
        &only_this,
        &mut ledger::delete_profile,
    );
    assert_eq!(r.deleted.len(), 1, "{r:?}");
    assert_eq!(r.deleted[0].1, ledger::Delete::DataDirGone);
    assert!(!profile_folder(&profile).exists(), "{profile} stays");
    assert!(!user.contains(&profile));
}

#[test]
fn the_uninstaller_command_removes_every_profile_of_a_data_directory() {
    let root = ledger::test_data_dir("ledger-remove");
    let _ = std::fs::remove_dir_all(&root);
    let layout = Layout::new(root.clone());
    let user = Ledger::user().unwrap();
    let pkg = |i: u32| format!("org.andruna.test.ledger.rm{i}.p{}", std::process::id());
    let install = |package: &str| {
        let salt = Salt::generate().unwrap();
        let profile = appcontainer::install(&layout, package, &salt)
            .unwrap()
            .profile;
        (salt, profile)
    };
    let record = |package: &str, salt: Salt| {
        RecordStore::write(
            &layout,
            &InstalledPackage {
                name: package.to_string(),
                salt,
                launch: Launchable::Framework,
                mode: "jit".into(),
                permissions: vec![],
                uid: None,
            },
        )
        .unwrap();
    };
    // Recorded in the ledgers.
    let (_, in_ledger) = install(&pkg(0));
    // Installed before ledgers existed: its record names it, no ledger does.
    let (salt, pre_ledger) = install(&pkg(1));
    Ledger::local(&root).remove(&pre_ledger).unwrap();
    user.remove(&pre_ledger).unwrap();
    record(&pkg(1), salt);
    // In no ledger and no record: never touched.
    let (_, stray) = install(&pkg(2));
    Ledger::local(&root).remove(&stray).unwrap();
    user.remove(&stray).unwrap();

    let exe = PathBuf::from(env!("CARGO_BIN_EXE_andruna-sysd"));
    let out = Command::new(&exe)
        .args(["--remove-profiles", "--root"])
        .arg(&root)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("2 deleted"), "{text}");
    for p in [&in_ledger, &pre_ledger] {
        assert!(!profile_folder(p).exists(), "{p} stays: {text}");
        assert!(!user.contains(p));
    }
    assert!(
        profile_folder(&stray).is_dir(),
        "a profile in no ledger was deleted"
    );
    ledger::delete_profile(&stray).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
