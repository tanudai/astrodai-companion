//! Who and what the app is working on: settings, chart identity, sessions, the
//! local clock and the one-answer lock (plan EN-1, OV-C, S4-6, EN-3).
//!
//! ```text
//! settings.json ─ language, provider, current folder, charts[ {folder, label, mode} ]
//! chart folder  ─ licensed file with id      → c_<16 hex>   (from the order)
//!               ─ imported file without id   → i_<16 hex>   (hash of its birth rows)
//!               ─ free profile               → f_<16 hex>   (hash of the entered birth details)
//! session key   ─ provider + folder + version + mode: any change starts a fresh session
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::adapter::{Mode, Provider};
use crate::chartfile;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chart {
    /// Folder name under the Astrodai root.
    pub folder: String,
    /// What the switcher shows, e.g. "Me", "Ananya", "Imported chart".
    pub label: String,
    pub mode: Mode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub language: String,
    pub provider: Provider,
    pub current: String,
    pub charts: Vec<Chart>,
    /// Optional shared/external Obsidian vault root; when set, chart data lives in <vault>/Astrodai/<label>/.
    #[serde(default)]
    pub vault_path: Option<String>,
}

/// Safe folder name under `<Vault>/Astrodai/` for one chart's label.
pub fn sanitize_vault_subpath(label: &str) -> String {
    let clean: String = label
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '-' })
        .take(50)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() { "Chart".to_string() } else { trimmed.to_string() }
}

impl Settings {
    pub fn current_chart(&self) -> Option<&Chart> {
        self.charts.iter().find(|c| c.folder == self.current)
    }

    /// Adds the chart (or updates its label/mode) and makes it current.
    pub fn add(&mut self, chart: Chart) {
        self.current = chart.folder.clone();
        match self.charts.iter_mut().find(|c| c.folder == chart.folder) {
            Some(c) => *c = chart,
            None => self.charts.push(chart),
        }
    }

    /// Settings → Your charts → Rename. Empty names are refused.
    pub fn rename(&mut self, folder: &str, label: &str) -> bool {
        let label = label.trim();
        match self.charts.iter_mut().find(|c| c.folder == folder) {
            Some(c) if !label.is_empty() => {
                c.label = label.chars().take(60).collect();
                true
            }
            _ => false,
        }
    }

    /// Settings → Your charts → Remove: takes the chart off the list (its folder stays on disk).
    /// The last chart can't be removed; removing the current one makes the first remaining current.
    pub fn remove(&mut self, folder: &str) -> bool {
        if self.charts.len() < 2 || !self.charts.iter().any(|c| c.folder == folder) {
            return false;
        }
        self.charts.retain(|c| c.folder != folder);
        if self.current == folder {
            self.current = self.charts[0].folder.clone();
        }
        true
    }
}

pub fn settings_path(root: &Path) -> PathBuf {
    root.join("settings.json")
}

pub fn load(root: &Path) -> Option<Settings> {
    serde_json::from_str(&fs::read_to_string(settings_path(root)).ok()?).ok()
}

/// Written to a temp file and renamed, so a crash never leaves half a settings file.
pub fn save(root: &Path, s: &Settings) -> io::Result<()> {
    crate::fsutil::write_atomic(&settings_path(root), serde_json::to_string_pretty(s).expect("settings serialise"))
}

fn hash16(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.trim().to_lowercase().as_bytes());
        h.update([0u8]);
    }
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The birth rows of a chart file (BD1|Date, Time, Latitude, Longitude), if present.
fn birth_rows(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("BD1|")).filter(|l| ["Date:", "Time:", "Latitude:", "Longitude:"].iter().any(|k| l[4..].starts_with(k))).collect()
}

/// Folder for a chart file. Files from an order carry their chart id; an imported file
/// without one gets an id from its birth rows, so the same person lands in the same folder
/// and two different people never share one (Codex review, 26 Nov 2026).
pub fn chart_folder(text: &str) -> Result<String, chartfile::FileError> {
    let id = chartfile::file_id(text)?;
    if let Some(c) = id.chart_id {
        return Ok(c);
    }
    let rows = birth_rows(text);
    if rows.len() == 4 {
        return Ok(format!("i_{}", hash16(&rows)));
    }
    // No birth rows: fall back to the data itself, so different files never merge.
    let split = chartfile::split(text)?;
    let data: String = split.sections.iter().map(|s| s.text.as_str()).collect();
    Ok(format!("i_{}", hash16(&[&data])))
}

/// Birth details a free user typed in (plan FREE-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Birth {
    pub name: String,
    /// YYYY-MM-DD
    pub date: String,
    /// HH:MM, or empty when unknown (then 12:00 is used and the answer says so).
    pub time: String,
    pub town: String,
}

impl Birth {
    pub fn folder(&self) -> String {
        format!("f_{}", hash16(&[&self.name, &self.date, &self.time, &self.town]))
    }

    /// The line every free question carries.
    pub fn line(&self) -> String {
        let time = if self.time.trim().is_empty() { "12:00 (time not known, so the rising sign may be off)".to_string() } else { self.time.trim().to_string() };
        format!("Birth details: born {} at {} local time in {}.", self.date.trim(), time, self.town.trim())
    }

    /// Plain checks before anything is saved: real date, HH:MM or empty, a town.
    pub fn validate(&self) -> Result<(), &'static str> {
        if chrono::NaiveDate::parse_from_str(self.date.trim(), "%Y-%m-%d")
            .map(|d| d.format("%Y").to_string())
            .map(|y| y.len() == 4 && y.as_str() >= "1900" && y.as_str() <= "2099")
            .ok()
            != Some(true)
        {
            return Err("date");
        }
        let t = self.time.trim();
        if !t.is_empty() && chrono::NaiveTime::parse_from_str(t, "%H:%M").is_err() {
            return Err("time");
        }
        let town = self.town.trim();
        if town.chars().count() < 2 || town.chars().count() > 120 {
            return Err("town");
        }
        Ok(())
    }
}

/// Free profiles keep their birth details beside the workspace, on this computer only.
pub fn save_birth(chart_root: &Path, b: &Birth) -> io::Result<()> {
    crate::fsutil::write_atomic(&chart_root.join("birth.json"), serde_json::to_string_pretty(b).expect("birth serialise"))
}

pub fn load_birth(chart_root: &Path) -> Option<Birth> {
    serde_json::from_str(&fs::read_to_string(chart_root.join("birth.json")).ok()?).ok()
}

/// The order's companion key, read from the chart file and kept beside that chart's workspace
/// (used to check for corrected files). Never shown, never typed.
pub fn save_key(chart_root: &Path, key: &str) -> io::Result<()> {
    crate::fsutil::write_atomic(&chart_root.join("key"), key)
}

pub fn load_key(chart_root: &Path) -> Option<String> {
    fs::read_to_string(chart_root.join("key")).ok().map(|k| k.trim().to_string()).filter(|k| k.len() == 26)
}

/// A session continues only for the same AI, chart, file version and mode (Codex review).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionKey {
    pub provider: Provider,
    pub folder: String,
    pub version: String,
    pub mode: Mode,
}

/// The computer's local clock (plan S4-6: UTC gave the wrong day 00:00 to 05:30 IST).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Now {
    /// YYYY-MM-DD, local.
    pub date: String,
    /// YYYY-MM-DD HH:MM, local.
    pub stamp: String,
    /// "+05:30"
    pub zone: String,
}

pub fn now_at<Tz: chrono::TimeZone>(t: chrono::DateTime<Tz>) -> Now
where
    Tz::Offset: std::fmt::Display,
{
    Now { date: t.format("%Y-%m-%d").to_string(), stamp: t.format("%Y-%m-%d %H:%M").to_string(), zone: t.format("%:z").to_string() }
}

pub fn now() -> Now {
    now_at(chrono::Local::now())
}

/// One answer at a time (plan EN-3). A second ask while one runs is refused, not queued.
#[derive(Default)]
pub struct AnswerLock(AtomicBool);

pub struct AnswerGuard<'a>(&'a AtomicBool);

impl AnswerLock {
    pub fn try_start(&self) -> Option<AnswerGuard<'_>> {
        self.0.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| AnswerGuard(&self.0))
    }
    /// True while an answer is running (the app waits for it to stop before quitting).
    pub fn busy(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Drop for AnswerGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
