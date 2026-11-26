//! A local log of runs and "Copy diagnostics" (plan S8-8, OV-12).
//!
//! One JSON line per answer in `<root>/logs/runs.jsonl`: date, AI, CLI version, result code,
//! milliseconds, tokens. Never the question, the answer, chart text or file paths.
//! Lines older than 30 days are dropped when the log is written.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const KEEP_DAYS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// "YYYY-MM-DD HH:MM" local.
    pub at: String,
    pub ai: String,
    pub cli_version: Option<String>,
    pub mode: String,
    /// "ok" or a help-catalogue anchor such as "ai-usage-limit".
    pub result: String,
    pub ms: u64,
    pub tokens_in: Option<u64>,
    pub tokens_out: Option<u64>,
}

fn path(root: &Path) -> std::path::PathBuf {
    root.join("logs").join("runs.jsonl")
}

pub fn read(root: &Path) -> Vec<Run> {
    fs::read_to_string(path(root)).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Appends one run and drops lines older than KEEP_DAYS before `today` ("YYYY-MM-DD").
pub fn append(root: &Path, run: &Run, today: &str) -> io::Result<()> {
    let cutoff = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d").ok().map(|d| (d - chrono::Duration::days(KEEP_DAYS)).format("%Y-%m-%d").to_string());
    let mut runs: Vec<Run> = read(root).into_iter().filter(|r| cutoff.as_deref().map(|c| r.at.as_str() >= c).unwrap_or(true)).collect();
    runs.push(run.clone());
    fs::create_dir_all(root.join("logs"))?;
    let body: String = runs.iter().map(|r| serde_json::to_string(r).expect("run serialise") + "\n").collect();
    let tmp = root.join("logs").join(".runs.tmp");
    fs::write(&tmp, body)?;
    fs::rename(tmp, path(root))
}

/// The text "Copy diagnostics" puts on the clipboard: an allowlist only.
pub fn diagnostics(app_version: &str, os: &str, claude: Option<&str>, codex: Option<&str>, obsidian: Option<bool>, charts: usize, runs: &[Run]) -> String {
    let mut out = format!(
        "Astrodai Companion diagnostics\napp {app_version} · {os}\nClaude Code {} · Codex {} · Obsidian {}\ncharts: {charts}\n\nlast runs (no questions or answers are recorded):\n",
        claude.unwrap_or("not found"),
        codex.unwrap_or("not found"),
        match obsidian { Some(true) => "installed", Some(false) => "not installed", None => "unknown" },
    );
    for r in runs.iter().rev().take(20) {
        out.push_str(&format!(
            "{} {} {} {} {} ms{}\n",
            r.at,
            r.ai,
            r.cli_version.as_deref().unwrap_or("?"),
            r.mode,
            r.ms,
            if r.result == "ok" { String::new() } else { format!(" · {}", r.result) }
        ));
    }
    out
}
