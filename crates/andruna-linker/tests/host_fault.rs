//! A fault in host code that no handler takes: the loader's last-chance
//! filter reports where it happened and ends the process by the fault's
//! signal, instead of leaving it to Windows Error Reporting (which held a
//! crashing app for seconds and ended it with the raw exception code, with
//! nothing said about where).
//!
//! The child half runs in a copy of this test process (`HOST_FAULT_CHILD`):
//! it installs the loader's exception handlers, as every host process of
//! guest code does, and reads through a bad pointer from Rust code.

use std::process::Command;

const CHILD: &str = "ANDRUNA_TEST_HOST_FAULT_CHILD";

#[test]
fn host_fault_child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    andruna_linker::debug::install_handler();
    let p = std::hint::black_box(0x10usize) as *const u64;
    // SAFETY: none; the read faults on purpose (the page at 0x10 is never
    // mapped), which is what this child is for.
    let v = unsafe { p.read_volatile() };
    println!("not reached: {v}");
}

#[test]
fn a_host_fault_is_reported_and_ends_the_process_by_its_signal() {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["host_fault_child", "--exact", "--nocapture"])
        .env(CHILD, "1")
        .env_remove("ANDRUNA_NO_CRASH_REPORT")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("not reached"), "{stdout}");
    assert_eq!(
        out.status.code().map(|c| c as u32),
        Some(andruna_lx::signal::signal_exit_code(
            andruna_lx::linux::signal::SIGSEGV
        )),
        "{err}"
    );
    assert!(
        err.contains("[andruna-linker] host fault 0xc0000005"),
        "{err}"
    );
    assert!(err.contains("read from address 0x10"), "{err}");
    // The frame names the test executable and an offset in it.
    assert!(err.contains("#0 0x"), "{err}");
    assert!(err.contains("process terminated by signal 11"), "{err}");
}
