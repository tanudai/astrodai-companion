//! Chart sync with the key that travels inside the chart file (owner, 26 Nov 2026; plan S1-2, S1-3).
//!
//! ```text
//! key (from the file) ─▶ POST /api/companion/licence ─▶ files of the order
//!   each file ─▶ its chart id (id line)
//!     not in the app yet        ─▶ Added     (family members in the same order)
//!     in the app, text changed  ─▶ Corrected (new version, switched in one step)
//!     same text                 ─▶ nothing
//! ```
//! Runs right after a keyed file is connected, then at most once a day. Offline or refused:
//! nothing changes and the app carries on.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::adapter::Mode;
use crate::chartfile;
use crate::profile::{self, Chart, Settings};
use crate::workspace::{self, BuildError};

pub const LICENCE_URL: &str = "https://astrodai.com/api/companion/licence";
/// At most one check a day.
pub const CHECK_EVERY_SECS: u64 = 20 * 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFile {
    pub seq: u32,
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Files(Vec<RemoteFile>),
    /// The server's error code (invalid_key, unknown_key, revoked, rate_limited).
    Refused(String),
}

/// Reads the endpoint's reply. Only https links to astrodai.com reading files are followed.
pub fn parse_reply(body: &str) -> Option<Reply> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    if v["ok"] == serde_json::Value::Bool(false) {
        return Some(Reply::Refused(v["error"]["code"].as_str().unwrap_or("unknown_key").to_string()));
    }
    if v["ok"] != serde_json::Value::Bool(true) {
        return None;
    }
    let files = v["files"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let url = f["url"].as_str()?;
                    url.starts_with("https://astrodai.com/reading/").then(|| RemoteFile { seq: f["seq"].as_u64().unwrap_or(0) as u32, label: f["label"].as_str().unwrap_or("").trim().to_string(), url: url.to_string() })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Reply::Files(files))
}

pub fn due(root: &Path, now_secs: u64) -> bool {
    let last = fs::read_to_string(root.join(".last-sync")).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
    now_secs.saturating_sub(last) >= CHECK_EVERY_SECS
}

pub fn mark_checked(root: &Path, now_secs: u64) -> std::io::Result<()> {
    fs::create_dir_all(root)?;
    fs::write(root.join(".last-sync"), now_secs.to_string())
}

/// The distinct keys the app holds, one per order.
pub fn keys(root: &Path, s: &Settings) -> Vec<String> {
    let mut out: Vec<String> = s.charts.iter().filter_map(|c| profile::load_key(&root.join(&c.folder))).collect();
    out.sort();
    out.dedup();
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    Added { folder: String, label: String },
    Corrected { folder: String, label: String, version: String },
}

/// A downloaded file as chart text: PDFs (what buyers receive) are converted on this computer.
pub fn to_text(bytes: &[u8]) -> Result<String, chartfile::FileError> {
    if bytes.starts_with(b"%PDF") {
        chartfile::from_pdf(bytes)
    } else {
        String::from_utf8(bytes.to_vec()).map_err(|_| chartfile::FileError::NotAnAstrodaiFile)
    }
}

/// Applies downloaded files (label, text) for one order. Keeps the current chart current.
pub fn apply(root: &Path, s: &mut Settings, files: &[(String, String)], key: &str) -> Result<Vec<Change>, BuildError> {
    let mut changes = Vec::new();
    let current = s.current.clone();
    for (label, text) in files {
        let folder = profile::chart_folder(text).map_err(BuildError::File)?;
        let chart_root = root.join(&folder);
        let label = if !label.is_empty() { label.clone() } else { chartfile::client_name(text).unwrap_or_else(|| "Chart".to_string()) };
        match s.charts.iter().find(|c| c.folder == folder).cloned() {
            Some(existing) => {
                        if workspace::same_as_current(&chart_root, text) {
                    continue;
                }
                let built = workspace::build(&chart_root, Some(text), Mode::Licensed, &s.language)?;
                changes.push(Change::Corrected { folder, label: existing.label, version: built.version });
            }
            None => {
                workspace::build(&chart_root, Some(text), Mode::Licensed, &s.language)?;
                s.add(Chart { folder: folder.clone(), label: label.clone(), mode: Mode::Licensed });
                changes.push(Change::Added { folder: folder.clone(), label });
            }
        }
        if chartfile::file_id(text).ok().and_then(|i| i.key).as_deref() == Some(key) || profile::load_key(&chart_root).is_none() {
            profile::save_key(&chart_root, key).map_err(BuildError::Io)?;
        }
    }
    if s.charts.iter().any(|c| c.folder == current) {
        s.current = current;
    }
    Ok(changes)
}

/// Applies every order's downloaded files to the settings as they are on disk **now**, then saves.
/// Downloads can take minutes; reading settings before them would undo a chart switch or a person
/// added meanwhile (review finding 2).
pub fn apply_fresh(root: &Path, downloads: &[(String, Vec<(String, String)>)]) -> Result<Vec<Change>, BuildError> {
    let Some(mut s) = profile::load(root) else { return Ok(vec![]) };
    let mut changes = Vec::new();
    for (key, files) in downloads {
        changes.extend(apply(root, &mut s, files, key)?);
    }
    profile::save(root, &s).map_err(BuildError::Io)?;
    Ok(changes)
}
