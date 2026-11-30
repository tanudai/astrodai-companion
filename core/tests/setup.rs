//! Every error a user can hit after installing, and the help route for each.
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use companion_core::adapter::{FailCode, Provider};
use companion_core::chartfile::FileError;
use companion_core::setup::{self, Code, Diagnostics, ALL};

#[test]
fn every_error_has_plain_words_a_fix_and_its_own_help_page() {
    let mut anchors = HashSet::new();
    for &c in ALL {
        let t = c.text();
        assert!(t.what.ends_with('.') && t.why.ends_with('.') && t.fix.ends_with('.'), "{c:?}");
        assert!(t.fix.len() > 20, "{c:?} needs a real fix");
        assert!(anchors.insert(c.anchor()), "duplicate anchor {}", c.anchor());
        assert!(c.help_url().starts_with("https://astrodai.com/help/companion#"));
        // Same plain-words rules as the site: no dashes, no blame, no jargon codes in the sentence.
        for s in [t.what, t.why, t.fix] {
            assert!(!s.contains('—') && !s.contains('–'), "{c:?}: {s}");
            assert!(!s.to_lowercase().contains("error code"), "{c:?}");
        }
    }
    assert_eq!(anchors.len(), ALL.len());
}

#[test]
fn every_runtime_failure_maps_to_a_catalogue_entry() {
    let pairs = [
        (FailCode::NotInstalled, Code::AiNotInstalled),
        (FailCode::NotLoggedIn, Code::AiNotLoggedIn),
        (FailCode::UsageLimit, Code::AiUsageLimit),
        (FailCode::Cancelled, Code::AiStopped),
        (FailCode::TimedOut, Code::AiTimedOut),
        (FailCode::Refused, Code::AiFailed),
        (FailCode::Other, Code::AiFailed),
    ];
    for (f, c) in pairs {
        assert_eq!(setup::from_fail(f), c);
    }
    assert_eq!(setup::from_file(&FileError::NotAnAstrodaiFile), Code::FileNotAstrodai);
    assert_eq!(setup::from_file(&FileError::UnsupportedFormat(2)), Code::FileNewerFormat);
    assert_eq!(setup::from_file(&FileError::NoDataBlock), Code::FileNoData);
    assert_eq!(setup::from_io(&std::io::Error::from(std::io::ErrorKind::StorageFull)), Code::DiskFull);
    assert_eq!(setup::from_io(&std::io::Error::from(std::io::ErrorKind::PermissionDenied)), Code::WorkspaceNotWritable);
}

// ---------- connecting the AI ----------

#[test]
fn versions_parse_from_both_tools() {
    assert_eq!(setup::parse_version("2.1.331 (Claude Code)"), Some((2, 1, 331)));
    assert_eq!(setup::parse_version("codex-cli 0.167.0"), Some((0, 167, 0)));
    assert_eq!(setup::parse_version("codex-cli 0.153.4"), Some((0, 153, 4)));
    assert_eq!(setup::parse_version("garbage"), None);
    assert!(setup::version_ok(Provider::Claude, (2, 1, 331)));
    assert!(setup::version_ok(Provider::Codex, (0, 153, 4)));
    assert!(!setup::version_ok(Provider::Claude, (1, 9, 0)));
    assert!(!setup::version_ok(Provider::Codex, (0, 99, 0)));
}

#[test]
fn login_status_is_read_without_spending_the_users_allowance() {
    assert_eq!(setup::login_status_args(Provider::Claude), ["auth", "status"]);
    assert_eq!(setup::login_status_args(Provider::Codex), ["login", "status"]);
    // Recorded on this Mac, 25 Nov 2026 (personal fields removed).
    assert!(setup::parse_login(Provider::Claude, include_str!("fixtures/claude-auth-in.json")));
    assert!(setup::parse_login(Provider::Claude, &format!("Warning: something\n{}", include_str!("fixtures/claude-auth-in.json"))));
    assert!(setup::parse_login(Provider::Codex, include_str!("fixtures/codex-login-in.txt")));
    assert!(!setup::parse_login(Provider::Claude, r#"{"loggedIn": false}"#));
    assert!(!setup::parse_login(Provider::Claude, "Error: something went wrong"));
    assert!(!setup::parse_login(Provider::Codex, "Not logged in"));
}

#[test]
fn the_ai_check_names_each_way_it_can_fail_in_order() {
    let p = Path::new("/x/claude");
    let ok_login = r#"{"loggedIn": true}"#;
    assert_eq!(setup::check_ai(Provider::Claude, None, false, None, None), Err(Code::AiNotInstalled));
    assert_eq!(setup::check_ai(Provider::Claude, None, true, None, None), Err(Code::AiNotFoundByApp));
    assert_eq!(setup::check_ai(Provider::Claude, Some(p), false, Some("1.0.0 (Claude Code)"), Some(ok_login)), Err(Code::AiTooOld));
    assert_eq!(setup::check_ai(Provider::Claude, Some(p), false, None, Some(ok_login)), Err(Code::AiTooOld));
    assert_eq!(setup::check_ai(Provider::Claude, Some(p), false, Some("2.1.331 (Claude Code)"), Some(r#"{"loggedIn": false}"#)), Err(Code::AiNotLoggedIn));
    assert_eq!(setup::check_ai(Provider::Claude, Some(p), false, Some("2.1.331 (Claude Code)"), None), Err(Code::AiNotLoggedIn));
    assert_eq!(setup::check_ai(Provider::Claude, Some(p), false, Some("2.1.331 (Claude Code)"), Some(ok_login)), Ok(()));
    assert_eq!(setup::check_ai(Provider::Codex, Some(p), false, Some("codex-cli 0.167.0"), Some("Logged in using ChatGPT")), Ok(()));
}

#[test]
fn finds_the_ai_outside_path_like_a_dock_launched_app_must() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    // A Dock-launched app gets only the system PATH.
    assert_eq!(setup::find(Provider::Claude, "/usr/bin:/bin", home.path(), false), None);
    fs::write(bin.join("claude"), "#!/bin/sh\n").unwrap();
    assert_eq!(setup::find(Provider::Claude, "/usr/bin:/bin", home.path(), false), Some(bin.join("claude")));

    // PATH wins over the known folders (tested with the host OS separator so drive colons don't split).
    let other = home.path().join("custom");
    fs::create_dir_all(&other).unwrap();
    if cfg!(windows) {
        fs::write(other.join("codex.exe"), "").unwrap();
        let quoted_path = format!("\"{}\"", other.to_string_lossy());
        assert_eq!(setup::find(Provider::Codex, &quoted_path, home.path(), true), Some(other.join("codex.exe")));
    } else {
        fs::write(other.join("codex"), "").unwrap();
        assert_eq!(setup::find(Provider::Codex, &other.to_string_lossy(), home.path(), false), Some(other.join("codex")));
    }

    // Windows names: npm .cmd and OpenAI Codex Desktop standalone .exe.
    let win_npm = home.path().join("AppData\\Roaming\\npm");
    fs::create_dir_all(&win_npm).unwrap();
    fs::write(win_npm.join("codex.cmd"), "").unwrap();
    assert_eq!(setup::find(Provider::Codex, "", home.path(), true), Some(win_npm.join("codex.cmd")));

    let win_codex = home.path().join("AppData\\Local\\Programs\\OpenAI\\Codex\\bin");
    fs::create_dir_all(&win_codex).unwrap();
    fs::write(win_codex.join("codex.exe"), "").unwrap();
    assert_eq!(setup::find(Provider::Codex, "", home.path(), true), Some(win_codex.join("codex.exe")));
}

// ---------- Obsidian ----------

#[test]
fn obsidian_check_covers_not_installed_and_not_yet_opened() {
    let vault = Path::new("/Users/someone/Documents/Astrodai/vault");
    let json = r#"{"vaults":{"a1":{"path":"/Users/someone/Notes","ts":1},"b2":{"path":"/Users/someone/Documents/Astrodai/vault/","ts":2,"open":true}}}"#;
    assert_eq!(setup::check_obsidian(false, Some(json), vault), Err(Code::ObsidianNotInstalled));
    assert_eq!(setup::check_obsidian(true, None, vault), Err(Code::ObsidianVaultNotOpened));
    assert_eq!(setup::check_obsidian(true, Some(r#"{"vaults":{}}"#), vault), Err(Code::ObsidianVaultNotOpened));
    assert_eq!(setup::check_obsidian(true, Some("not json"), vault), Err(Code::ObsidianVaultNotOpened));
    assert_eq!(setup::check_obsidian(true, Some(json), vault), Ok(()));
    assert_eq!(setup::obsidian_open_url(Path::new("/Users/a b/vault")), "obsidian://open?path=%2FUsers%2Fa%20b%2Fvault");
    assert!(setup::obsidian_config(Path::new("/h"), false).ends_with("Library/Application Support/obsidian/obsidian.json"));

    // Windows path normalization (slashes, case, \\?\ prefix).
    let win_json = r#"{"vaults":{"v1":{"path":"C:\\Users\\TanuS\\Documents\\Astrodai\\c_1\\vault\\","ts":1}}}"#;
    assert!(setup::vault_registered(win_json, Path::new(r"\\?\c:\users\tanus\documents\astrodai\c_1\vault")));
    assert!(setup::obsidian_app_paths(Path::new(r"C:\Users\TanuS"), true).iter().any(|p| p.to_string_lossy().ends_with("Obsidian.exe")));
}

// ---------- help from Claude or ChatGPT ----------

fn diag() -> Diagnostics {
    Diagnostics { app_version: "1.0.0".into(), os: "macOS 27".into(), step: "connect AI".into(), claude: Some("2.1.331".into()), codex: None, obsidian_installed: Some(false) }
}

#[test]
fn help_prompt_carries_the_problem_fix_and_safe_facts_only() {
    for &c in ALL {
        let p = setup::help_prompt(c, &diag());
        assert!(p.contains(c.text().what) && p.contains(c.text().fix) && p.contains(&c.help_url()), "{c:?}");
        assert!(p.contains("Codex not found") && p.contains("Obsidian not installed"));
        assert!(p.contains("Don't ask me for passwords, payment details or birth details."));
    }
}

#[test]
fn help_links_open_claude_and_chatgpt_with_the_prompt_filled_in() {
    let p = setup::help_prompt(Code::AiNotLoggedIn, &diag());
    let links = setup::help_links(&p);
    assert!(links.claude.starts_with("https://claude.ai/new?q=I%27m%20setting%20up"));
    assert!(links.chatgpt.starts_with("https://chatgpt.com/?q=I%27m%20setting%20up"));
    for l in [&links.claude, &links.chatgpt] {
        assert!(!l.contains(' ') && !l.contains('\n') && !l.contains('"'), "{l}");
        assert!(l.len() < 8000, "fits a browser URL");
    }
}

#[test]
fn the_working_ai_can_help_fix_the_other_without_tools() {
    let (prog, args) = setup::cli_help(Provider::Codex, "help");
    assert_eq!(prog, "codex");
    assert!(args.windows(2).any(|w| w == ["-s", "read-only"]));
    let (prog, args) = setup::cli_help(Provider::Claude, "help");
    assert_eq!(prog, "claude");
    assert!(args.windows(2).any(|w| w == ["--tools", ""]));
    assert!(args.iter().any(|a| a == "--strict-mcp-config"));
    assert!(!args.iter().any(|a| a.contains("current folder")), "no chart-file rule for setup help");
}

#[test]
fn every_fix_sentence_names_a_button_that_exists() {
    use companion_core::setup::Action;
    for &c in ALL {
        let fix = c.text().fix;
        let named = match c.action() {
            Some(Action::LogIn) => "Log in",
            Some(Action::Update) => "Update",
            Some(Action::Install) => "Install",
            Some(Action::GetObsidian) => "Install",
            Some(Action::OpenInObsidian) => "Open in Obsidian",
            None => "",
        };
        if !named.is_empty() { assert!(fix.contains(&format!("Press {named}")), "{c:?}: {fix}"); }
        // A fix may only tell the user to press a button the app shows on that problem.
        if let Some(i) = fix.find("Press ") {
            let rest = &fix[i + 6..];
            assert!(!named.is_empty() && rest.starts_with(named), "{c:?} names a button it does not have: {fix}");
        }
    }
}

#[test]
fn fix_buttons_run_the_tools_own_commands() {
    use companion_core::setup::{fix_args, install_page, Action};
    assert_eq!(fix_args(Provider::Claude, Action::LogIn), Some(&["auth", "login"][..]));
    assert_eq!(fix_args(Provider::Codex, Action::LogIn), Some(&["login"][..]));
    assert_eq!(fix_args(Provider::Claude, Action::Update), Some(&["update"][..]));
    assert_eq!(fix_args(Provider::Codex, Action::Update), Some(&["update"][..]));
    assert_eq!(fix_args(Provider::Codex, Action::Install), None);
    assert!(install_page(Provider::Claude).starts_with("https://docs.claude.com/"));
    assert!(install_page(Provider::Codex).starts_with("https://developers.openai.com/"));
}

#[test]
fn plan_limit_shows_only_the_reset_time() {
    assert_eq!(setup::reset_hint("You've hit your 5-hour limit · resets 10:10pm (Asia/Calcutta)").as_deref(), Some("resets 10:10pm (Asia/Calcutta)"));
    assert_eq!(setup::reset_hint("You've hit your usage limit."), None);
    assert!(setup::reset_hint(&format!("resets {}", "x".repeat(500))).unwrap().len() <= 60);
}

#[test]
fn codex_server_names_come_from_its_own_list() {
    let json = r#"[{"name":"context7","enabled":true,"transport":{"type":"stdio","command":"npx"}},{"name":"vercel","enabled":true,"transport":{"type":"streamable_http","url":"https://x"}}]"#;
    let s = setup::codex_mcp_names(json);
    assert_eq!(s.iter().map(|x| (x.name.as_str(), x.http)).collect::<Vec<_>>(), [("context7", false), ("vercel", true)]);
    assert!(setup::codex_mcp_names("Error: bootstrap").is_empty());
}

#[test]
fn a_hanging_check_command_gives_up_in_time() {
    let ext = if cfg!(windows) { "cmd" } else { "sh" };
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/bin");
    let t = std::time::Instant::now();
    assert_eq!(setup::probe(&dir.join(format!("fake-hang.{ext}")), &[], std::time::Duration::from_secs(1)), None);
    assert!(t.elapsed() < std::time::Duration::from_secs(4), "took {:?}", t.elapsed());
    let ok = setup::probe(&dir.join(format!("fake-ok.{ext}")), &[], std::time::Duration::from_secs(10)).unwrap();
    assert!(ok.contains("\"type\":\"result\""));
    assert_eq!(setup::probe(std::path::Path::new("/nonexistent/x"), &[], std::time::Duration::from_secs(1)), None);
}

#[test]
fn detected_vaults_lists_obsidian_vaults_sorted() {
    let json = r#"{"vaults":{"b":{"path":"/Users/a/Notes","open":true},"a":{"path":"/Users/a/Astrodai/Vault"}}}"#;
    let v = setup::detected_vaults(json);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].name, "Notes");
    assert_eq!(v[0].open, true);
    assert_eq!(v[1].name, "Vault");
    assert_eq!(v[1].open, false);
    assert!(setup::detected_vaults("not json").is_empty());
}
