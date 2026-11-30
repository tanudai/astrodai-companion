use companion_core::adapter::{Mode, Provider};
use companion_core::profile::{self, AnswerLock, Birth, Chart, Settings};

const SAMPLE: &str = include_str!("fixtures/sample.md");

#[test]
fn settings_round_trip_and_switching_charts() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Settings { language: "English".into(), provider: Provider::Claude, current: String::new(), charts: vec![], vault_path: None };
    s.add(Chart { folder: "c_1".into(), label: "Me".into(), mode: Mode::Licensed });
    s.add(Chart { folder: "f_2".into(), label: "Mother".into(), mode: Mode::Free });
    assert_eq!(s.current, "f_2");
    s.add(Chart { folder: "c_1".into(), label: "Me (corrected)".into(), mode: Mode::Licensed });
    assert_eq!(s.charts.len(), 2);
    assert_eq!(s.current_chart().unwrap().label, "Me (corrected)");
    profile::save(dir.path(), &s).unwrap();
    assert_eq!(profile::load(dir.path()).unwrap(), s);
    assert!(!dir.path().join(".settings.tmp").exists());
    assert!(profile::load(&dir.path().join("missing")).is_none());
}

#[test]
fn chart_folders_keep_people_apart() {
    // A file with an id uses it.
    let with_id = SAMPLE.replacen('\n', "\nastrodai file format 1 · chart c_6789fb743fb1d7ba\n", 1);
    assert_eq!(profile::chart_folder(&with_id).unwrap(), "c_6789fb743fb1d7ba");
    // An imported file without one gets a stable id from its birth rows.
    let a = profile::chart_folder(SAMPLE).unwrap();
    assert!(a.starts_with("i_") && a.len() == 18);
    assert_eq!(profile::chart_folder(SAMPLE).unwrap(), a, "same person, same folder");
    // A different person (different birth date) never shares that folder.
    let other = SAMPLE.replace("BD1|Date: 27 February 2001", "BD1|Date: 28 February 2001");
    assert_ne!(profile::chart_folder(&other).unwrap(), a);
    // Not an Astrodai file at all.
    assert!(profile::chart_folder("# notes\n").is_err());
}

#[test]
fn free_birth_details_are_checked_and_carried_in_plain_words() {
    let b = Birth { name: "".into(), date: "1990-06-15".into(), time: "09:30".into(), town: "Sydney, Australia".into() };
    assert_eq!(b.validate(), Ok(()));
    assert_eq!(b.line(), "Birth details: born 1990-06-15 at 09:30 local time in Sydney, Australia.");
    assert!(b.folder().starts_with("f_"));
    let unknown = Birth { time: "".into(), ..b.clone() };
    assert!(unknown.line().contains("12:00 (time not known"));
    assert_ne!(unknown.folder(), b.folder());
    for (bad, field) in [
        (Birth { date: "1990-02-30".into(), ..b.clone() }, "date"),
        (Birth { date: "15/06/1990".into(), ..b.clone() }, "date"),
        (Birth { date: "1850-01-01".into(), ..b.clone() }, "date"),
        (Birth { time: "25:00".into(), ..b.clone() }, "time"),
        (Birth { time: "9.30am".into(), ..b.clone() }, "time"),
        (Birth { town: " ".into(), ..b.clone() }, "town"),
        (Birth { town: "x".repeat(200), ..b.clone() }, "town"),
    ] {
        assert_eq!(bad.validate(), Err(field), "{bad:?}");
    }
}

#[test]
fn local_date_is_the_users_day_not_utc() {
    use chrono::TimeZone;
    // 23:30 UTC on 25 Nov is 05:00 on 26 Nov in India.
    let utc = chrono::Utc.with_ymd_and_hms(2026, 11, 25, 23, 30, 0).unwrap();
    let ist = chrono::FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
    let n = profile::now_at(utc.with_timezone(&ist));
    assert_eq!((n.date.as_str(), n.stamp.as_str(), n.zone.as_str()), ("2026-11-26", "2026-11-26 05:00", "+05:30"));
}

#[test]
fn only_one_answer_runs_at_a_time() {
    let lock = AnswerLock::default();
    let first = lock.try_start();
    assert!(first.is_some());
    assert!(lock.try_start().is_none(), "second ask refused while one runs");
    drop(first);
    assert!(lock.try_start().is_some(), "free again after the first finishes");
}

#[test]
fn free_profiles_keep_birth_details_beside_their_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let b = Birth { name: "Mother".into(), date: "1965-03-02".into(), time: "".into(), town: "Pune".into() };
    let root = dir.path().join(b.folder());
    assert!(profile::load_birth(&root).is_none());
    profile::save_birth(&root, &b).unwrap();
    assert_eq!(profile::load_birth(&root), Some(b));
}

#[test]
fn free_questions_carry_the_birth_line_before_the_question() {
    use companion_core::runner;
    let b = Birth { name: "".into(), date: "1990-06-15".into(), time: "09:30".into(), town: "Sydney".into() };
    let p = runner::prompt_with("2026-11-26", &[&b.line(), ""], "What period am I in?");
    assert_eq!(p, "Today is 2026-11-26.\nBirth details: born 1990-06-15 at 09:30 local time in Sydney.\nQuestion: What period am I in?");
    assert_eq!(runner::prompt("2026-11-26", " q "), "Today is 2026-11-26.\nQuestion: q");
}

#[test]
fn the_key_from_a_file_is_kept_beside_its_chart() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(profile::load_key(dir.path()), None);
    profile::save_key(dir.path(), "ABCDE0123456789FGHJKMNPQRS").unwrap();
    assert_eq!(profile::load_key(dir.path()).as_deref(), Some("ABCDE0123456789FGHJKMNPQRS"));
}

#[test]
fn charts_can_be_renamed_and_removed_but_never_the_last_one() {
    let mut s = Settings { language: "English".into(), provider: Provider::Claude, current: String::new(), charts: vec![], vault_path: None };
    s.add(Chart { folder: "a".into(), label: "Me".into(), mode: Mode::Free });
    assert!(!s.remove("a"), "the only chart stays");
    s.add(Chart { folder: "b".into(), label: "Imported chart".into(), mode: Mode::Licensed });
    assert!(s.rename("b", "  Mother "));
    assert!(!s.rename("b", "   "));
    assert_eq!(s.charts[1].label, "Mother");
    assert!(s.remove("b"));
    assert_eq!((s.current.as_str(), s.charts.len()), ("a", 1));
    assert!(!s.remove("zzz"));
    let lock = profile::AnswerLock::default();
    let g = lock.try_start().unwrap();
    assert!(lock.busy());
    drop(g);
    assert!(!lock.busy());
}
