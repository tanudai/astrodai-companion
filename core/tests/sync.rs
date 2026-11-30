//! Family charts and corrected files arrive through the key inside the file (plan S1-2, S1-3).
use companion_core::adapter::{Mode, Provider};
use companion_core::profile::{self, Chart, Settings};
use companion_core::sync::{self, Change, Reply};
use companion_core::{saver, workspace};

const SAMPLE: &str = include_str!("fixtures/sample.md");
const KEY: &str = "ABCDE0123456789FGHJKMNPQRS";

fn file(chart: &str, birth_date: &str) -> String {
    SAMPLE.replacen('\n', &format!("\nastrodai file format 1 · chart {chart} · key ABCDE-01234-56789-FGHJK-MNPQRS\n"), 1).replace("BD1|Date: 27 February 2001", &format!("BD1|Date: {birth_date}"))
}

fn start(root: &std::path::Path) -> Settings {
    let me = file("c_00000000000000a1", "27 February 2001");
    workspace::build(&root.join("c_00000000000000a1"), Some(&me), Mode::Licensed, "English").unwrap();
    profile::save_key(&root.join("c_00000000000000a1"), KEY).unwrap();
    let mut s = Settings { language: "English".into(), provider: Provider::Claude, current: String::new(), charts: vec![], vault_path: None };
    s.add(Chart { folder: "c_00000000000000a1".into(), label: "Me".into(), mode: Mode::Licensed });
    s
}

#[test]
fn the_reply_is_read_safely() {
    let ok = r#"{"ok":true,"files":[{"seq":1,"label":"Me","url":"https://astrodai.com/reading/t.md?file=1"},{"seq":2,"label":" Mother ","url":"https://astrodai.com/reading/t.md?file=2"},{"seq":3,"label":"x","url":"https://evil.example/x.md"}],"erased":false}"#;
    match sync::parse_reply(ok).unwrap() {
        Reply::Files(f) => assert_eq!(f.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(), ["Me", "Mother"]),
        other => panic!("{other:?}"),
    }
    assert_eq!(sync::parse_reply(r#"{"ok":true,"files":[],"erased":true}"#), Some(Reply::Files(vec![])));
    assert_eq!(sync::parse_reply(r#"{"ok":false,"error":{"code":"revoked"}}"#), Some(Reply::Refused("revoked".into())));
    assert_eq!(sync::parse_reply("<html>"), None);
}

#[test]
fn family_charts_are_added_and_the_current_chart_stays_current() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    let files = vec![("Me".to_string(), file("c_00000000000000a1", "27 February 2001")), ("Mother".to_string(), file("c_00000000000000b2", "2 March 1965"))];
    let changes = sync::apply(dir.path(), &mut s, &files, KEY).unwrap();
    assert_eq!(changes, [Change::Added { folder: "c_00000000000000b2".into(), label: "Mother".into() }]);
    assert_eq!(s.charts.len(), 2);
    assert_eq!(s.current, "c_00000000000000a1", "adding family does not switch away from you");
    assert_eq!(profile::load_key(&dir.path().join("c_00000000000000b2")).as_deref(), Some(KEY));
    // Same files again: nothing changes.
    assert!(sync::apply(dir.path(), &mut s, &files, KEY).unwrap().is_empty());
}

#[test]
fn a_corrected_file_becomes_a_new_version_and_old_readings_are_marked() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    let root = dir.path().join("c_00000000000000a1");
    saver::save(&root.join("vault"), "2026-11-20 10:00", "Career?", "Slow build.", "claude", "v1", None, true).unwrap();
    let corrected = file("c_00000000000000a1", "27 February 2001").replace("BD1|Time: 13:55:40", "BD1|Time: 13:58:40");
    let changes = sync::apply(dir.path(), &mut s, &[("Me".into(), corrected.clone())], KEY).unwrap();
    assert_eq!(changes, [Change::Corrected { folder: "c_00000000000000a1".into(), label: "Me".into(), version: "v2".into() }]);
    assert_eq!(workspace::current(&root).as_deref(), Some("v2"));
    assert!(root.join("versions/v1/chart.md").exists(), "the old version is kept");
    let memory = saver::rebuild_memory(&root.join("vault"), "v2").unwrap();
    assert!(memory.contains("*(from previous file)*"));
}

#[test]
fn checks_run_at_most_once_a_day() {
    let dir = tempfile::tempdir().unwrap();
    assert!(sync::due(dir.path(), 1_000_000));
    sync::mark_checked(dir.path(), 1_000_000).unwrap();
    assert!(!sync::due(dir.path(), 1_000_000 + 3600));
    assert!(sync::due(dir.path(), 1_000_000 + sync::CHECK_EVERY_SECS));
}

#[test]
fn one_key_per_order_even_with_several_charts() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    sync::apply(dir.path(), &mut s, &[("Mother".into(), file("c_00000000000000b2", "2 March 1965"))], KEY).unwrap();
    s.add(Chart { folder: "f_free".into(), label: "Friend".into(), mode: Mode::Free });
    assert_eq!(sync::keys(dir.path(), &s), [KEY]);
}

#[test]
fn life_notes_and_memory_go_with_each_question_capped() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path();
    assert_eq!(saver::context_for_prompt(vault), None);
    saver::add_life_note(vault, "2026-11-01", "Changed jobs in March 2025").unwrap();
    saver::add_life_note(vault, "2026-11-20", "Thinking of moving abroad\nnext year").unwrap();
    saver::add_life_note(vault, "2026-11-21", "   ").unwrap();
    assert_eq!(saver::life_notes(vault).len(), 2);
    saver::save(vault, "2026-11-22 10:00", "Career?", "Slow build.", "claude", "v1", None, true).unwrap();
    saver::rebuild_memory(vault, "v1").unwrap();
    let c = saver::context_for_prompt(vault).unwrap();
    let moving = c.find("moving abroad next year").unwrap();
    assert!(moving < c.find("Changed jobs").unwrap(), "newest note first");
    assert!(c.find("Career? → Slow build.").unwrap() > moving, "notes before memory");
    for i in 0..600 {
        saver::add_life_note(vault, "2026-10-01", &format!("note {i} with a few more words in it")).unwrap();
    }
    assert!(saver::context_for_prompt(vault).unwrap().split_whitespace().count() <= saver::MEMORY_WORDS);
}

#[test]
fn a_slow_sync_never_undoes_what_the_user_changed_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = start(dir.path());
    // A free person added while the download was running.
    s.add(Chart { folder: "f_0000000000000001".into(), label: "Dad".into(), mode: Mode::Free });
    profile::save(dir.path(), &s).unwrap();
    let downloads = vec![(KEY.to_string(), vec![(String::new(), file("c_00000000000000b2", "2 March 1965"))])];
    let changes = sync::apply_fresh(dir.path(), &downloads).unwrap();
    let after = profile::load(dir.path()).unwrap();
    assert_eq!(after.current, "f_0000000000000001", "the user's switch is kept");
    assert!(after.charts.iter().any(|c| c.label == "Dad"));
    // No label from the site: the name comes from the file's title.
    assert!(matches!(&changes[..], [Change::Added { label, .. }] if label == "John Doe 3"));
}
