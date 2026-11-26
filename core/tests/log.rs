use companion_core::log::{self, Run};

fn run(at: &str, result: &str) -> Run {
    Run { at: at.into(), ai: "claude".into(), cli_version: Some("2.1.331".into()), mode: "licensed".into(), result: result.into(), ms: 11987, tokens_in: Some(35000), tokens_out: Some(874) }
}

#[test]
fn runs_are_appended_and_old_lines_dropped_after_30_days() {
    let dir = tempfile::tempdir().unwrap();
    log::append(dir.path(), &run("2026-10-01 10:00", "ok"), "2026-10-01").unwrap();
    log::append(dir.path(), &run("2026-10-20 10:00", "ai-usage-limit"), "2026-10-20").unwrap();
    log::append(dir.path(), &run("2026-11-26 10:00", "ok"), "2026-11-26").unwrap();
    let runs = log::read(dir.path());
    // Written on 26 Nov: 1 Oct and 20 Oct are more than 30 days old, so only the newest line stays.
    assert_eq!(runs.iter().map(|r| r.at.as_str()).collect::<Vec<_>>(), ["2026-11-26 10:00"]);
}

#[test]
fn diagnostics_hold_the_allowlist_only() {
    let runs = vec![run("2026-11-26 10:00", "ok"), run("2026-11-26 10:05", "ai-usage-limit")];
    let d = log::diagnostics("0.1.0", "macos", Some("2.1.331"), None, Some(true), 2, &runs);
    assert!(d.contains("Claude Code 2.1.331 · Codex not found · Obsidian installed"));
    assert!(d.contains("charts: 2"));
    assert!(d.contains("2026-11-26 10:05 claude 2.1.331 licensed 11987 ms · ai-usage-limit"));
    // The Run type has no field that could carry a question, answer, path or key.
    let fields = serde_json::to_value(&runs[0]).unwrap();
    let keys: Vec<&String> = fields.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 8, "{keys:?}");
}
