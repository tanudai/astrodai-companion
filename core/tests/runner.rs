//! The runner against small fake CLIs: it must finish, stop, and never hang (plan OV-A, S2-4).
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use companion_core::adapter::{Event, FailCode, Mode, Provider};
use companion_core::runner::{self, Ask};

fn bin(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/bin").join(name).to_string_lossy().into()
}

fn ask<'a>(program: &'a str, timeout: u64, cancel: Arc<AtomicBool>, dir: &'a std::path::Path) -> Ask<'a> {
    Ask { provider: Provider::Claude, mode: Mode::Licensed, dir, prompt: "q", resume: None, timeout: Duration::from_secs(timeout), cancel, program: Some(program), codex_servers: &[], skills: false }
}

#[test]
fn a_normal_run_finishes_with_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let p = bin("fake-ok.sh");
    let out = runner::run(ask(&p, 20, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(matches!(out.result, Event::Done { .. }));
    assert!(out.partial.is_none());
    assert!(out.session.is_some());
}

#[test]
fn a_hung_cli_times_out_quickly_and_keeps_the_partial_text() {
    let dir = tempfile::tempdir().unwrap();
    let p = bin("fake-hang.sh");
    let t = Instant::now();
    let out = runner::run(ask(&p, 2, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(t.elapsed() < Duration::from_secs(6), "took {:?}", t.elapsed());
    assert!(out.timed_out);
    assert!(matches!(out.result, Event::Failed { code: FailCode::TimedOut, .. }));
    assert_eq!(out.partial.as_deref(), Some("In short: you are in a Venus period"));
}

#[test]
fn stop_ends_the_run_and_keeps_the_partial_text() {
    let dir = tempfile::tempdir().unwrap();
    let p = bin("fake-hang.sh");
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(800)); c.store(true, Ordering::Relaxed); });
    let t = Instant::now();
    let out = runner::run(ask(&p, 30, cancel, dir.path()), |_| {});
    assert!(t.elapsed() < Duration::from_secs(5), "took {:?}", t.elapsed());
    assert!(out.cancelled);
    assert!(matches!(out.result, Event::Failed { code: FailCode::Cancelled, .. }));
    assert!(out.partial.is_some());
}

#[test]
fn a_leftover_child_holding_output_does_not_hold_up_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let p = bin("fake-orphan.sh");
    let t = Instant::now();
    let out = runner::run(ask(&p, 20, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(t.elapsed() < Duration::from_secs(5), "took {:?}", t.elapsed());
    match out.result { Event::Done { text, .. } => assert_eq!(text, "Venus, then Saturn."), other => panic!("{other:?}") }
    // The leftover child was cleaned up with its group.
    std::thread::sleep(Duration::from_millis(300));
    let left = std::process::Command::new("pgrep").args(["-f", "sleep 61"]).output().unwrap();
    assert!(String::from_utf8_lossy(&left.stdout).trim().is_empty(), "leftover process still running");
}

#[test]
fn a_missing_program_is_named_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let out = runner::run(ask("/nonexistent/claude", 5, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(matches!(out.result, Event::Failed { code: FailCode::NotInstalled, .. }));
}
