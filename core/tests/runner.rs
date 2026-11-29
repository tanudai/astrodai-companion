//! The runner against small fake CLIs: it must finish, stop, and never hang (plan OV-A, S2-4).
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use companion_core::adapter::{Event, FailCode, Mode, Provider};
use companion_core::runner::{self, Ask};

fn bin(name: &str) -> String {
    let ext = if cfg!(windows) { "cmd" } else { "sh" };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/bin").join(format!("{name}.{ext}")).to_string_lossy().into()
}

fn ask<'a>(program: &'a str, timeout: u64, cancel: Arc<AtomicBool>, dir: &'a std::path::Path) -> Ask<'a> {
    Ask { provider: Provider::Claude, mode: Mode::Licensed, dir, prompt: "q", resume: None, timeout: Duration::from_secs(timeout), cancel, program: Some(program), codex_servers: &[], skills: false }
}

#[test]
fn a_normal_run_finishes_with_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let p = bin("fake-ok");
    let out = runner::run(ask(&p, 20, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(matches!(out.result, Event::Done { .. }), "{:?}", out.result);
    assert!(out.partial.is_none());
    assert!(out.session.is_some());
}

#[test]
fn a_hung_cli_times_out_quickly_and_keeps_the_partial_text() {
    let dir = tempfile::tempdir().unwrap();
    let p = bin("fake-hang");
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
    let p = bin("fake-hang");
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
    let p = bin("fake-orphan");
    let t = Instant::now();
    let out = runner::run(ask(&p, 20, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(t.elapsed() < Duration::from_secs(5), "took {:?}", t.elapsed());
    match out.result { Event::Done { text, .. } => assert_eq!(text, "Venus, then Saturn."), other => panic!("{other:?}") }
    // The leftover child was cleaned up with its group / Windows job.
    std::thread::sleep(Duration::from_millis(300));
    #[cfg(unix)]
    {
        let left = std::process::Command::new("pgrep").args(["-f", "sleep 61"]).output().unwrap();
        assert!(String::from_utf8_lossy(&left.stdout).trim().is_empty(), "leftover process still running");
    }
    #[cfg(windows)]
    {
        let left = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -like '*Start-Sleep -Seconds 61*' } | Select-Object -ExpandProperty ProcessId"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&left.stdout).trim().is_empty(), "leftover process still running: {}", String::from_utf8_lossy(&left.stdout));
    }
}

#[test]
fn a_missing_program_is_named_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let out = runner::run(ask("/nonexistent/claude", 5, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(matches!(out.result, Event::Failed { code: FailCode::NotInstalled, .. }));
}

#[test]
fn non_utf8_stdout_and_stderr_failures_are_handled_safely() {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    let prog = {
        let p = dir.path().join("bad-bytes.cmd");
        fs::write(&p, "@echo off\r\npowershell -NoProfile -Command \"[Console]::OpenStandardOutput().Write([byte[]]@(0xFF,0xFE,0x0A),0,3)\"\r\necho {\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"Recovered\",\"usage\":{}}\r\n").unwrap();
        p.to_string_lossy().into_owned()
    };
    #[cfg(unix)]
    let prog = {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.path().join("bad-bytes.sh");
        fs::write(&p, "#!/bin/sh\nprintf '\\377\\376\\n'\nprintf '%s\\n' '{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"Recovered\",\"usage\":{}}'\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    };
    let out = runner::run(ask(&prog, 10, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    match out.result {
        Event::Done { text, .. } => assert_eq!(text, "Recovered"),
        other => panic!("{other:?}"),
    }

    #[cfg(windows)]
    let err_prog = {
        let p = dir.path().join("err-limit.cmd");
        fs::write(&p, "@echo off\r\necho You've hit your usage limit. 1>&2\r\nexit /b 1\r\n").unwrap();
        p.to_string_lossy().into_owned()
    };
    #[cfg(unix)]
    let err_prog = {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.path().join("err-limit.sh");
        fs::write(&p, "#!/bin/sh\necho \"You've hit your usage limit.\" >&2\nexit 1\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    };
    let out = runner::run(ask(&err_prog, 10, Arc::new(AtomicBool::new(false)), dir.path()), |_| {});
    assert!(matches!(out.result, Event::Failed { code: FailCode::UsageLimit, .. }), "{:?}", out.result);
}

#[cfg(windows)]
#[test]
fn windows_cmd_wrapper_gets_full_multiline_prompt_via_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("echo-stdin.cmd");
    // Reads all of stdin and emits it inside a Claude JSON result line.
    fs::write(
        &p,
        "@echo off\r\npowershell -NoProfile -Command \"$in = [Console]::In.ReadToEnd(); $obj = @{ type='result'; subtype='success'; is_error=$false; result=$in; usage=@{} }; $obj | ConvertTo-Json -Compress\"\r\n",
    )
    .unwrap();
    let prog = p.to_string_lossy().into_owned();
    let multiline = "Today is 2026-11-29.\nQuestion: career & timing?";
    let out = runner::run(
        Ask { provider: Provider::Claude, mode: Mode::Licensed, dir: dir.path(), prompt: multiline, resume: None, timeout: Duration::from_secs(10), cancel: Arc::new(AtomicBool::new(false)), program: Some(&prog), codex_servers: &[], skills: false },
        |_| {},
    );
    match out.result {
        Event::Done { text, .. } => assert!(text.contains("Question: career & timing?"), "{text:?}"),
        other => panic!("{other:?}"),
    }
}
