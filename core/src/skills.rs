//! "/" commands in the question box (owner, 26 Nov 2026): the chart file's own shortcuts
//! (/career, /period …) and the skills installed for the AI in use.
//!
//! ```text
//! "/career"            ─▶ chart shortcut ─▶ sent as written (the file's instructions handle it)
//! "/humanizer some text"─▶ installed skill ─▶ Claude: "/humanizer some text", user skills on for this run
//!                                             Codex:  "Use the $humanizer skill. some text"
//! anything else        ─▶ plain question
//! ```
//! Skills are switched on only for a message that names one; every other question keeps the
//! isolation from the user's own setup (plan OV-B). The AI stays read-only either way.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::adapter::Provider;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Command {
    pub name: String,
    pub description: String,
}

/// Where each AI keeps the user's skills (checked on this Mac, 26 Nov 2026).
pub fn skill_dirs(home: &Path, provider: Provider) -> Vec<PathBuf> {
    match provider {
        Provider::Claude => vec![home.join(".claude").join("skills")],
        Provider::Codex => vec![home.join(".agents").join("skills"), home.join(".codex").join("skills")],
    }
}

fn front(text: &str, key: &str) -> Option<String> {
    let norm = text.replace("\r\n", "\n");
    let block = norm.strip_prefix("---\n")?.split("\n---").next()?;
    block.lines().find_map(|l| l.strip_prefix(&format!("{key}:")).map(|v| v.trim().trim_matches('"').to_string()))
}

fn short(s: &str) -> String {
    let s: String = s.chars().take(140).collect();
    if s.chars().count() < 140 { s } else { format!("{}…", s.trim_end()) }
}

/// Installed skills for this AI, by name. Hidden ones (name starting with "_") are left out.
pub fn installed(home: &Path, provider: Provider) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    for dir in skill_dirs(home, provider) {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let Ok(text) = fs::read_to_string(e.path().join("SKILL.md")) else { continue };
            let name = front(&text, "name").unwrap_or_else(|| e.file_name().to_string_lossy().to_string());
            if name.starts_with('_') || !valid(&name) || out.iter().any(|c| c.name == name) {
                continue;
            }
            out.push(Command { name, description: short(&front(&text, "description").unwrap_or_default()) });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':')
}

/// The chart file's own shortcuts, from either layout:
/// inline "/career — work, direction, standing /money — …" or a list "- `/career` — work, …".
pub fn shortcuts(chart: &str) -> Vec<Command> {
    let re = regex::Regex::new(r"(?:^|[\s(])`?/([a-z][a-z0-9-]*)`?\s+—\s+([^`\n]*?)(?:\s+(?:-\s+)?`?/[a-z]|\s*<<|\s*$)").expect("regex");
    let mut out: Vec<Command> = Vec::new();
    for line in chart.lines() {
        let mut at = 0;
        while let Some(m) = re.captures_at(line, at) {
            let whole = m.get(0).unwrap();
            let (name, desc) = (m[1].to_string(), m[2].trim().trim_end_matches(['.', ',']).to_string());
            if !desc.is_empty() && !out.iter().any(|c| c.name == name) {
                out.push(Command { name, description: desc });
            }
            // Continue from the end of the description, so the next "/name" is found.
            at = m.get(2).unwrap().end().max(whole.start() + 1);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// An installed skill: run with the user's skills on for this message.
    Skill { name: String, rest: String },
    /// A chart shortcut or a plain question: sent as written.
    Plain,
}

pub fn route(question: &str, skills: &[Command]) -> Route {
    let q = question.trim();
    let Some(cmd) = q.strip_prefix('/') else { return Route::Plain };
    let (name, rest) = cmd.split_once(char::is_whitespace).map(|(n, r)| (n, r.trim())).unwrap_or((cmd, ""));
    if skills.iter().any(|s| s.name == name) {
        Route::Skill { name: name.to_string(), rest: rest.to_string() }
    } else {
        Route::Plain
    }
}

/// What the AI is sent for a skill.
pub fn skill_message(provider: Provider, name: &str, rest: &str) -> String {
    match provider {
        Provider::Claude => format!("/{name} {rest}").trim_end().to_string(),
        Provider::Codex => format!("Use the ${name} skill. {rest}").trim_end().to_string(),
    }
}
