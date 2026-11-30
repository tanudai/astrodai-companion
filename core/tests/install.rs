//! Setup installers: fixed recipes from official sources, streamed, stoppable.
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use companion_core::install::{self, Recipe, Tool};

#[test]
fn every_tool_has_a_fixed_recipe_from_its_makers_address_on_both_systems() {
    for windows in [false, true] {
        for tool in [Tool::Claude, Tool::Codex, Tool::Obsidian] {
            let r = install::recipe(tool, windows);
            let all = format!("{} {}", r.program, r.args.join(" "));
            assert!(!r.shown.is_empty());
            let urls: Vec<&str> = all.split(|c: char| c.is_whitespace() || c == '"' || c == '\'').filter(|w| w.starts_with("https://")).collect();
            for u in &urls {
                let host = u.trim_start_matches("https://").split('/').next().unwrap();
                assert!(["claude.ai", "chatgpt.com", "api.github.com", "github.com"].contains(&host), "{tool:?} fetches from {host}");
            }
            if tool == Tool::Obsidian && !windows {
                assert!(all.contains("codesign --verify") && all.contains("spctl --assess"), "the download's signature is checked");
                assert!(all.contains("obsidianmd/obsidian-releases"));
                assert!(all.contains("TeamIdentifier=6JSW4SJWN9"), "signed by Obsidian (Dynalist Inc.), not just anyone");
            }
        }
    }
    assert_eq!(install::recipe(Tool::Obsidian, true).program, "winget");
    for windows in [false, true] {
        assert!(install::recipe(Tool::Codex, windows).env.contains(&("CODEX_NON_INTERACTIVE".to_string(), "1".to_string())), "never waits for a terminal answer");
    }
}

fn script(unix: &str, win: &str) -> Recipe {
    #[cfg(windows)]
    {
        let _ = unix;
        Recipe {
            program: "powershell".into(),
            args: vec!["-NoProfile".into(), "-Command".into(), win.into()],
            env: vec![("ASTRO_T".into(), "env-ok".into())],
            shown: win.into(),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = win;
        Recipe { program: "/bin/sh".into(), args: vec!["-c".into(), unix.into()], env: vec![("ASTRO_T".into(), "env-ok".into())], shown: unix.into() }
    }
}

#[test]
fn output_is_streamed_line_by_line_including_progress_bars_and_errors() {
    let mut seen = Vec::new();
    let r = script(
        "echo $ASTRO_T; echo one; printf 'ten%%\\rfifty%%\\r'; echo oops >&2; exit 0",
        "Write-Output $env:ASTRO_T; Write-Output 'one'; [Console]::Write(\"ten%`rfifty%`r\"); [Console]::Error.WriteLine('oops'); exit 0",
    );
    let out = install::run(&r, Arc::new(AtomicBool::new(false)), Duration::from_secs(10), |l| seen.push(l.to_string()));
    assert!(out.ok, "{out:?}");
    assert!(seen.contains(&"one".to_string()) && seen.contains(&"fifty%".to_string()) && seen.contains(&"oops".to_string()) && seen.contains(&"env-ok".to_string()), "{seen:?}");
}

#[test]
fn a_failed_install_keeps_its_exit_code_and_output() {
    let r = script("echo 'no network'; exit 7", "Write-Output 'no network'; exit 7");
    let out = install::run(&r, Arc::new(AtomicBool::new(false)), Duration::from_secs(10), |_| {});
    assert!(!out.ok);
    assert_eq!(out.exit_code, Some(7));
    assert_eq!(out.tail, ["no network"]);
    let missing = install::run(&Recipe { program: "/no/such/installer".into(), args: vec![], env: vec![], shown: String::new() }, Arc::new(AtomicBool::new(false)), Duration::from_secs(5), |_| {});
    assert!(missing.not_started && !missing.ok);
}

#[test]
fn stop_and_the_time_limit_end_the_installer_and_what_it_started() {
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); c.store(true, std::sync::atomic::Ordering::Relaxed); });
    let t = std::time::Instant::now();
    let r_cancel = script("sleep 30 & sleep 30", "Start-Process -NoNewWindow powershell -ArgumentList '-NoProfile','-Command','Start-Sleep 30'; Start-Sleep 30");
    let out = install::run(&r_cancel, cancel, Duration::from_secs(60), |_| {});
    assert!(out.cancelled && !out.ok, "{out:?}");
    assert!(t.elapsed() < Duration::from_secs(5), "took {:?}", t.elapsed());
    let r_timeout = script("sleep 30", "Start-Sleep 30");
    let out = install::run(&r_timeout, Arc::new(AtomicBool::new(false)), Duration::from_millis(300), |_| {});
    assert!(out.timed_out && !out.ok, "{out:?}");
}
