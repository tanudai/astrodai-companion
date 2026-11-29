use std::fs;

use companion_core::adapter::{self, Event, FailCode, Mode, Parser, Provider};
use companion_core::chartfile::{self, FileError, FileId};
use companion_core::{saver, workspace};

fn srv(name: &str, http: bool) -> adapter::McpServer { adapter::McpServer { name: name.into(), http } }

const SAMPLE: &str = include_str!("fixtures/sample.md");

fn events(provider: Provider, fixture: &str) -> Vec<Event> {
    let mut p = Parser::new();
    fixture.lines().flat_map(|l| p.parse_line(provider, l)).collect()
}

// ---------- chart file ----------

#[test]
fn id_line_reads_format_and_chart() {
    let with = SAMPLE.replacen('\n', "\nastrodai file format 1 · chart c_6789fb743fb1d7ba\n", 1);
    assert_eq!(chartfile::file_id(&with).unwrap(), FileId { format: 1, chart_id: Some("c_6789fb743fb1d7ba".into()), key: None });
    // Files from an order carry the companion key on the same line.
    let keyed = SAMPLE.replacen('\n', "\nastrodai file format 1 · chart c_6789fb743fb1d7ba · key ABCDE-01234-56789-FGHJK-MNPQRS\n", 1);
    let id = chartfile::file_id(&keyed).unwrap();
    assert_eq!((id.chart_id.as_deref(), id.key.as_deref()), (Some("c_6789fb743fb1d7ba"), Some("ABCDE0123456789FGHJKMNPQRS")));
    let mangled = SAMPLE.replacen('\n', "\nastrodai file format 1 · chart c_6789fb743fb1d7ba · key not-a-key\n", 1);
    assert_eq!(chartfile::file_id(&mangled).unwrap().key, None);
    let sample = SAMPLE.replacen('\n', "\nastrodai file format 1 · chart sample\n", 1);
    assert_eq!(chartfile::file_id(&sample).unwrap().chart_id, None);
    // Files made before the id line existed are format 1 with no id.
    assert_eq!(chartfile::file_id(SAMPLE).unwrap(), FileId { format: 1, chart_id: None, key: None });
}

#[test]
fn newer_format_and_foreign_files_are_refused() {
    let newer = SAMPLE.replacen('\n', "\nastrodai file format 2 · chart c_6789fb743fb1d7ba\n", 1);
    assert_eq!(chartfile::file_id(&newer), Err(FileError::UnsupportedFormat(2)));
    assert_eq!(chartfile::file_id("# Some notes\n"), Err(FileError::NotAnAstrodaiFile));
}

#[test]
fn split_rejoins_to_the_original_byte_for_byte() {
    let split = chartfile::split(SAMPLE).unwrap();
    assert_eq!(split.join(), SAMPLE);
    let names: Vec<&str> = split.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.first(), Some(&"Birth details"));
    assert!(names.contains(&"Dasha systems"));
    assert!(names.iter().any(|n| n.starts_with("Vimsottari")));
    assert_eq!(split.sections.len(), 13);
    // The head keeps the instructions, legend, computed layer and rules, and no data rows.
    assert!(split.head.contains("%IX|<<0>>"));
    assert!(split.head.contains("## Rules for working things out"));
    assert!(!split.head.contains("VIM|MD:"));
    // Every section starts on its group line.
    for s in &split.sections {
        assert!(s.text.starts_with('#') && !s.text.starts_with("##"), "{}", s.file);
    }
}

#[test]
fn a_file_without_data_groups_is_refused() {
    assert_eq!(chartfile::split("# astrodai — x\n\nno data\n").unwrap_err(), FileError::NoDataBlock);
}

// ---------- adapters (recorded T2 outputs) ----------

#[test]
fn claude_recording_ends_in_the_answer_with_usage_and_cost() {
    let ev = events(Provider::Claude, include_str!("fixtures/claude-ok.jsonl"));
    match adapter::finish(&ev) {
        Event::Done { text, usage } => {
            assert!(text.contains("Venus") && text.contains("Saturn") && text.contains("2027-11-03"));
            assert!(usage.cached_input_tokens > 100_000);
            assert!(usage.cost_usd.unwrap() > 0.0);
        }
        other => panic!("{other:?}"),
    }
    assert!(ev.iter().any(|e| matches!(e, Event::Session(_))));
}

#[test]
fn claude_resume_recording_is_a_normal_answer() {
    assert!(matches!(adapter::finish(&events(Provider::Claude, include_str!("fixtures/claude-resume.jsonl"))), Event::Done { .. }));
}

#[test]
fn codex_answer_is_the_last_message_not_the_progress_note() {
    let ev = events(Provider::Codex, include_str!("fixtures/codex-ok.jsonl"));
    match adapter::finish(&ev) {
        Event::Done { text, usage } => {
            assert!(text.starts_with("On 2026-11-25"), "{text}");
            assert!(!text.contains("Checking chart periods"));
            assert!(usage.input_tokens > 0 && usage.cost_usd.is_none());
        }
        other => panic!("{other:?}"),
    }
    assert!(ev.iter().any(|e| matches!(e, Event::Progress(t) if t.starts_with("Checking"))));
}

#[test]
fn a_user_plugin_error_item_is_a_warning_not_a_failure() {
    let ev = events(Provider::Codex, include_str!("fixtures/codex-plugin-warning.jsonl"));
    assert!(ev.iter().any(|e| matches!(e, Event::Warning(_))));
    assert!(matches!(adapter::finish(&ev), Event::Done { .. }));
}

#[test]
fn cut_off_runs_unknown_events_and_failures_are_named() {
    // No result line at all: the CLI died or was cancelled.
    let cut: String = include_str!("fixtures/claude-ok.jsonl").lines().filter(|l| !l.contains("\"type\":\"result\"")).collect::<Vec<_>>().join("\n");
    assert!(matches!(adapter::finish(&events(Provider::Claude, &cut)), Event::Failed { code: FailCode::Other, .. }));
    let mut p = Parser::new();
    assert!(matches!(p.parse_line(Provider::Claude, r#"{"type":"brand_new_thing"}"#)[..], [Event::Warning(_)]));
    assert!(matches!(p.parse_line(Provider::Claude, "plain text"), ref v if matches!(v[..], [Event::Warning(_)])));
    let fail = p.parse_line(Provider::Claude, r#"{"type":"result","subtype":"success","is_error":true,"result":"Please run /login. Invalid API key"}"#);
    assert!(matches!(fail[..], [Event::Failed { code: FailCode::NotLoggedIn, .. }]));
    // Recorded live, 25 Nov 2026: a Claude plan limit arrives as an error result.
    let plan = p.parse_line(Provider::Claude, r#"{"type":"result","subtype":"success","is_error":true,"result":"You've hit your 5-hour limit · resets 10:10pm (Asia/Calcutta)"}"#);
    assert!(matches!(plan[..], [Event::Failed { code: FailCode::UsageLimit, .. }]));
    let mut c = Parser::new();
    let limit = c.parse_line(Provider::Codex, r#"{"type":"turn.failed","error":{"message":"You've hit your usage limit."}}"#);
    assert!(matches!(limit[..], [Event::Failed { code: FailCode::UsageLimit, .. }]));
    assert!(matches!(c.parse_line(Provider::Codex, r#"{"type":"turn.completed","usage":{}}"#)[..], [Event::Failed { .. }]));
}

#[test]
fn commands_are_read_only_and_free_mode_uses_a_per_run_mcp_config() {
    let (prog, args) = adapter::command(Provider::Claude, Mode::Licensed, "q", None, &[], false);
    assert_eq!(prog, "claude");
    assert!(args.windows(2).any(|w| w == ["--output-format", "stream-json"]));
    assert!(!args.iter().any(|a| a.starts_with("Write") || a.starts_with("Edit") || a == "Bash"));
    assert!(!args.iter().any(|a| a == "--mcp-config"));
    for flag in ["--strict-mcp-config", "--disable-slash-commands"] { assert!(args.iter().any(|a| a == flag), "{flag}"); }
    assert!(args.windows(2).any(|w| w == ["--setting-sources", "project"]));
    assert!(args.windows(2).any(|w| w == ["--tools", "Read,Grep,Glob"]));
    assert!(!args.iter().any(|a| a == "--bare"), "bare mode never reads the subscription login");
    // A message naming an installed skill: user settings on (so skills load), the Skill tool allowed,
    // still read-only tools and strict MCP.
    let (_, sk) = adapter::command(Provider::Claude, Mode::Licensed, "/humanizer x", None, &[], true);
    assert!(sk.windows(2).any(|w| w == ["--setting-sources", "user,project"]));
    assert!(!sk.iter().any(|a| a == "--disable-slash-commands"));
    assert!(sk.iter().any(|a| a == "Skill") && sk.windows(2).any(|w| w == ["--tools", "Read,Grep,Glob"]) && sk.iter().any(|a| a == "--strict-mcp-config"));
    let (_, free) = adapter::command(Provider::Claude, Mode::Free, "q", Some("s1"), &[], false);
    assert!(free.windows(2).any(|w| w == ["--mcp-config", ".mcp.json"]));
    assert!(free.iter().any(|a| a == "--strict-mcp-config"));
    assert!(free.windows(2).any(|w| w == ["--resume", "s1"]));
    let (prog, args) = adapter::command(Provider::Codex, Mode::Free, "q", None, &[srv("context7", false), srv("vercel", true), srv("bad name", false), srv("astrodai", true)], false);
    assert_eq!(prog, "codex");
    assert!(args.windows(2).any(|w| w == ["-c", r#"sandbox_mode="read-only""#]));
    assert!(!args.iter().any(|a| a == "-s"), "codex exec resume rejects -s");
    // A follow-up puts the session right after `resume`, before every option.
    let (_, follow) = adapter::command(Provider::Codex, Mode::Licensed, "q", Some("abc"), &[], false);
    assert_eq!(&follow[..3], ["exec", "resume", "abc"]);
    assert!(follow.windows(2).any(|w| w == ["-c", r#"sandbox_mode="read-only""#]));
    assert!(args.iter().any(|a| a == "mcp_servers.astrodai.url=\"https://astrodai.com/mcp\""));
    assert_eq!(args.last().unwrap(), "q");
    // The user's own MCP servers are replaced by switched-off entries; odd names are skipped.
    assert!(args.iter().any(|a| a == r#"mcp_servers.context7={command="false",enabled=false}"#));
    assert!(args.iter().any(|a| a == r#"mcp_servers.vercel={url="http://127.0.0.1:9/",enabled=false}"#), "web-address servers get a url entry");
    assert!(!args.iter().any(|a| a.contains("bad name")));
    assert!(!args.iter().any(|a| a.starts_with("mcp_servers.astrodai={")));
    // Per-mode rule (plan OV-B): free Claude has no file tools and the free rule; licensed has the files rule.
    let (_, free) = adapter::command(Provider::Claude, Mode::Free, "q", None, &[], false);
    assert!(free.windows(2).any(|w| w == ["--tools", ""]));
    assert!(free.iter().any(|a| a == adapter::FREE_RULE) && !free.iter().any(|a| a == adapter::LICENSED_RULE));
    let (_, lic) = adapter::command(Provider::Claude, Mode::Licensed, "q", None, &[], false);
    assert!(lic.iter().any(|a| a == adapter::LICENSED_RULE) && !lic.iter().any(|a| a.contains("mcp__astrodai")));
}

// ---------- workspace ----------

#[test]
fn workspace_builds_versions_and_switches_current() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let v1 = workspace::build(root, Some(SAMPLE), Mode::Licensed, "English").unwrap();
    assert_eq!(v1.version, "v1");
    assert_eq!(workspace::current(root).as_deref(), Some("v1"));
    let d = &v1.dir;
    assert_eq!(fs::read_to_string(d.join("chart.md")).unwrap(), SAMPLE);
    assert_eq!(fs::read_to_string(d.join("CLAUDE.md")).unwrap(), fs::read_to_string(d.join("AGENTS.md")).unwrap());
    assert!(fs::read_to_string(d.join("CLAUDE.md")).unwrap().contains("Do not write, edit or create any file"));
    assert!(fs::read_to_string(d.join("index.md")).unwrap().contains("Vimsottari periods with dates"));
    assert_eq!(fs::read_dir(d.join("sections")).unwrap().count(), 13);
    assert!(!d.join(".mcp.json").exists());

    // A buyer note in the vault survives a new version; v1 stays on disk.
    fs::write(root.join("vault/My note.md"), "mine").unwrap();
    let v2 = workspace::build(root, Some(SAMPLE), Mode::Licensed, "Hindi").unwrap();
    assert_eq!(workspace::current(root).as_deref(), Some(v2.version.as_str()));
    assert!(root.join("versions/v1/chart.md").exists());
    assert_eq!(fs::read_to_string(root.join("vault/My note.md")).unwrap(), "mine");
    assert!(fs::read_to_string(v2.dir.join("CLAUDE.md")).unwrap().contains("The language is Hindi"));
}

#[test]
fn a_bad_file_leaves_the_current_version_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    workspace::build(root, Some(SAMPLE), Mode::Licensed, "English").unwrap();
    let newer = SAMPLE.replacen('\n', "\nastrodai file format 9 · chart c_6789fb743fb1d7ba\n", 1);
    assert!(workspace::build(root, Some(&newer), Mode::Licensed, "English").is_err());
    assert_eq!(workspace::current(root).as_deref(), Some("v1"));
    let leftovers: Vec<_> = fs::read_dir(root.join("versions")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
}

#[test]
fn free_workspace_has_the_mcp_config_and_no_chart() {
    let dir = tempfile::tempdir().unwrap();
    let b = workspace::build(dir.path(), None, Mode::Free, "English").unwrap();
    assert!(fs::read_to_string(b.dir.join(".mcp.json")).unwrap().contains("https://astrodai.com/mcp"));
    assert!(!b.dir.join("chart.md").exists());
    assert!(fs::read_to_string(b.dir.join("AGENTS.md")).unwrap().contains("find_birthplace first"));
}

// ---------- saving and memory ----------

#[test]
fn answers_are_saved_and_memory_is_capped_and_skips_incomplete_turns() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path();
    let usage = adapter::Usage { input_tokens: 10, output_tokens: 5, cached_input_tokens: 90, cost_usd: Some(0.36) };
    let a = saver::save(vault, "2026-11-25 19:40", "What period am I in?", "Venus, then Saturn.\nMore.", "claude", "v1", Some(&usage), true).unwrap();
    let b = saver::save(vault, "2026-11-25 19:41", "What period am I in?", "again", "codex", "v1", None, true).unwrap();
    assert_ne!(a.path, b.path);
    let text = fs::read_to_string(&a.path).unwrap();
    assert!(text.contains("question: \"What period am I in?\"") && text.contains("tokens_in: 100") && text.contains("list_cost_usd: 0.36"));
    assert!(fs::read_to_string(&b.path).unwrap().contains("usage: not reported"));
    saver::save(vault, "2026-11-25 19:42", "Cut off", "partial", "claude", "v1", None, false).unwrap();
    saver::save(vault, "2026-11-20 10:00", "Old file \"quote\"", "Earlier answer.", "claude", "v0", None, true).unwrap();

    let memory = saver::rebuild_memory(vault, "v1").unwrap();
    assert!(memory.contains("What period am I in? → Venus, then Saturn."));
    assert!(!memory.contains("Cut off"));
    assert!(memory.contains("Old file \"quote\" → Earlier answer.") && memory.contains("*(from previous file)*"));
    assert!(memory.find("19:41").is_none() && memory.find("again").unwrap() < memory.find("Venus").unwrap());

    for i in 0..400 {
        saver::save(vault, &format!("2026-10-{:02} 10:{:02}", 1 + i % 28, i % 60), &format!("question number {i} about career and timing"), "a long first line of an answer that goes on for a while", "claude", "v1", None, true).unwrap();
    }
    let capped = saver::rebuild_memory(vault, "v1").unwrap();
    assert!(capped.split_whitespace().count() <= saver::MEMORY_WORDS);
    assert!(capped.contains("What period am I in?"), "newest kept first");
}

#[test]
fn memory_keeps_your_notes_deletions_and_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path();
    let a = saver::save(vault, "2026-11-20 10:00", "Career?", "Slow build.", "claude", "v1", None, true).unwrap();
    saver::save(vault, "2026-11-21 10:00", "Marriage?", "Later.", "claude", "v1", None, true).unwrap();
    let first = saver::rebuild_memory(vault, "v1").unwrap();
    assert!(first.contains("## From your readings") && first.contains("## Your notes"));

    // The person deletes the Career line, rewrites the Marriage line and adds a note.
    let career = a.path.file_stem().unwrap().to_string_lossy().to_string();
    let edited: String = first
        .lines()
        .filter(|l| !l.contains(&career))
        .map(|l| if l.contains("Marriage?") { l.replace("Later.", "Later, after 2027 (my words).") } else { l.to_string() })
        .collect::<Vec<_>>()
        .join("\n")
        + "\nI changed jobs in March 2025.\n";
    fs::write(vault.join("Memory.md"), edited).unwrap();

    // A new answer arrives and the note is rebuilt.
    saver::save(vault, "2026-11-22 10:00", "Money?", "Steady.", "claude", "v1", None, true).unwrap();
    let again = saver::rebuild_memory(vault, "v1").unwrap();
    assert!(again.contains("Money? → Steady."));
    assert!(!again.contains("Career?"), "a deleted line stays deleted");
    assert!(again.contains("Later, after 2027 (my words)."), "a rewritten line keeps the person's words");
    assert!(again.contains("I changed jobs in March 2025."), "Your notes are kept");
    // And it holds on the next rebuild too.
    let third = saver::rebuild_memory(vault, "v1").unwrap();
    assert!(!third.contains("Career?") && third.contains("my words") && third.contains("March 2025"));

    // Windows CRLF line endings inside Memory.md and saved readings are preserved cleanly.
    fs::write(vault.join("Memory.md"), third.replace('\n', "\r\n")).unwrap();
    let crlf_rebuild = saver::rebuild_memory(vault, "v1").unwrap();
    assert!(!crlf_rebuild.contains("Career?") && crlf_rebuild.contains("my words") && crlf_rebuild.contains("March 2025"));

    let prompt = saver::memory_for_prompt(vault).unwrap();
    assert!(prompt.contains("Money?") && prompt.contains("March 2025"));
    assert!(!prompt.contains("# Memory"));
}

#[test]
fn the_chart_list_uses_the_name_in_the_title() {
    use companion_core::chartfile::client_name;
    assert_eq!(client_name("# astrodai — Complete Chart File — Priya Sharma\nx").as_deref(), Some("Priya Sharma"));
    assert_eq!(client_name("# astrodai — Complete Chart File\n"), None);
    assert_eq!(client_name("# something else\n"), None);
}

#[test]
fn a_language_change_rewrites_the_instructions_and_a_same_file_is_recognised() {
    use companion_core::adapter::Mode;
    use companion_core::workspace;
    let sample = include_str!("fixtures/sample.md");
    let dir = tempfile::tempdir().unwrap();
    let built = workspace::build(dir.path(), Some(sample), Mode::Licensed, "English").unwrap();
    assert!(workspace::same_as_current(dir.path(), sample));
    assert!(!workspace::same_as_current(dir.path(), "other"));
    workspace::write_instructions(dir.path(), Mode::Licensed, "Hindi").unwrap();
    let body = std::fs::read_to_string(built.dir.join("CLAUDE.md")).unwrap();
    assert!(body.contains("The language is Hindi"));
    assert_eq!(body, std::fs::read_to_string(built.dir.join("AGENTS.md")).unwrap());
}
