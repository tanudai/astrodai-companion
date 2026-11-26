//! Periods from both file layouts (plan E1, E2), checked against rows printed in the files.
use companion_core::timing::{self, Period};

const SAMPLE: &str = include_str!("fixtures/sample.md");

const CURRENT_LAYOUT: &str = "VIM|Ra:1979-07-26 08:55:39>1997-07-25 23:45:14
VIM|Ju:1997-07-25 23:45:14>2013-07-26 02:09:06
VIM|Sa:2013-07-26 02:09:06>2032-07-25 22:57:20
VIM|Sa/Sa:2013-07-26 02:09:06>2016-07-29 08:00:00
VIM|Sa/Me:2016-07-29 08:00:00>2019-04-08 10:00:00
VIM|Sa/Ke:2019-04-08 10:00:00>2020-05-18 10:00:00
VIM|Sa/Ve:2020-05-18 10:00:00>2023-07-18 10:00:00
VIM|Sa/Su:2023-07-18 10:00:00>2024-06-29 10:00:00
VIM|Sa/Mo:2024-06-29 10:00:00>2026-01-28 10:00:00
VIM|Sa/Ma:2026-01-28 10:00:00>2027-03-09 10:00:00
VIM|Sa/Ma/Ma:2026-01-28 10:00:00>2026-02-21 10:00:00
VIM|Sa/Ma/Ra:2026-11-20 10:00:00>2026-12-01 10:00:00
VIM|Sa/Ma/Ju:2026-12-01 10:00:00>2027-01-10 10:00:00
VIM|Xx/Yy:2026-01-01 10:00:00>2026-02-01 10:00:00
";

#[test]
fn the_older_layout_matches_the_sample_files_own_rows() {
    let all = timing::periods(SAMPLE);
    assert_eq!(all.iter().filter(|p| p.level() == 1).count(), 9);
    let run = timing::running(&all, "2026-11-25 12:00");
    let lords: Vec<&str> = run.iter().map(|p| p.lord()).collect();
    // Sample file rows: Venus main 2011-11-03 to 2031-11-03; Ve/Sa ends 2027-11-03 13:13; Mars smaller 2026-10-04 to 2026-12-09.
    assert_eq!(lords, ["Ve", "Sa", "Ma"]);
    assert_eq!((run[0].start.as_str(), run[0].end.as_str()), ("2011-11-03 10:48", "2031-11-03 13:58"));
    assert_eq!((run[1].start.as_str(), run[1].end.as_str()), ("2024-09-02 19:53", "2027-11-03 13:13"));
    assert_eq!((run[2].start.as_str(), run[2].end.as_str()), ("2026-10-04 14:01", "2026-12-09 22:57"));
}

#[test]
fn the_current_layout_reads_each_row_and_skips_unknown_lords() {
    let all = timing::periods(CURRENT_LAYOUT);
    assert_eq!(all.len(), 13, "the Xx/Yy row is skipped");
    let run = timing::running(&all, "2026-11-25 12:00");
    assert_eq!(run.iter().map(|p| p.lords.join("/")).collect::<Vec<_>>(), ["Sa", "Sa/Ma", "Sa/Ma/Ra"]);
    assert!(timing::periods("no periods here").is_empty());
}

#[test]
fn today_counts_days_and_lists_what_starts_this_week() {
    let all = timing::periods(CURRENT_LAYOUT);
    let t = timing::today(&all, "2026-11-25");
    assert_eq!(t.main.as_ref().unwrap().lord(), "Sa");
    assert_eq!(t.sub.as_ref().unwrap().lord(), "Ma");
    assert_eq!(t.days_into_sub, Some(301));
    assert_eq!(t.days_left_in_sub, Some(104));
    assert_eq!(t.starting_soon.iter().map(|p| p.lords.join("/")).collect::<Vec<_>>(), ["Sa/Ma/Ju"]);
    assert_eq!(t.next_sub, None, "next sub-period not in this short excerpt");
    let note = timing::today_note(&t);
    assert!(note.starts_with("# Today, 25 Nov 2026"));
    assert!(note.contains("**Main period:** Saturn (26 Jul 2013 to 25 Jul 2032)"));
    assert!(note.contains("**Sub-period:** Mars (28 Jan 2026 to 9 Mar 2027), day 302 of 405"));
    assert!(note.contains("1 Dec 2026: Jupiter smaller period"));
    assert!(note.contains("No AI was used"));

    let s = timing::today(&timing::periods(SAMPLE), "2026-11-25");
    assert_eq!(s.next_sub.as_ref().map(|p| p.lords.join("/")).as_deref(), Some("Ve/Me"));
    let empty = timing::today_note(&timing::today(&[], "2026-11-25"));
    assert!(empty.contains("no Vimsottari period for today"));
}

#[test]
fn a_tap_on_a_period_becomes_a_plain_question() {
    let sub = Period { lords: vec!["Ve".into(), "Sa".into()], start: "2024-09-02 19:53".into(), end: "2027-11-03 13:13".into() };
    assert_eq!(timing::question_for(&sub), "What does my Saturn sub-period within the Venus main period (2 Sep 2024 to 3 Nov 2027) mean for me?");
}
