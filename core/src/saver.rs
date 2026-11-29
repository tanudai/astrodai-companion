//! Saving answers into the vault and keeping the memory note (plan T3 / OV-8).
//!
//! The app writes every file here; the AI never writes. The memory note is
//! rebuilt from saved readings with no AI call: one line per completed answer,
//! newest first, capped at MEMORY_WORDS, linked to the saved reading.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::adapter::Usage;

pub const MEMORY_WORDS: usize = 1500;

pub struct Saved {
    pub path: PathBuf,
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let s = out.trim_end_matches('-').to_string();
    if s.is_empty() { "reading".into() } else { s }
}

fn yaml(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " "))
}

/// Writes `vault/Readings/<date> <slug>.md`. `stamp` is the local date-time, e.g. "2026-11-25 19:40".
/// An incomplete answer (cancelled, limit hit) is saved and marked so; memory leaves it out.
pub fn save(vault: &Path, stamp: &str, question: &str, answer: &str, provider: &str, version: &str, usage: Option<&Usage>, complete: bool) -> io::Result<Saved> {
    let dir = vault.join("Readings");
    fs::create_dir_all(&dir)?;
    let date = stamp.get(..10).unwrap_or(stamp);
    let mut path = dir.join(format!("{date} {}.md", slug(question)));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{date} {} {n}.md", slug(question)));
        n += 1;
    }
    let usage_line = match usage {
        Some(u) => format!("tokens_in: {}\ntokens_out: {}\n{}", u.input_tokens + u.cached_input_tokens, u.output_tokens, u.cost_usd.map(|c| format!("list_cost_usd: {c:.2}\n")).unwrap_or_default()),
        None => "usage: not reported\n".into(),
    };
    let body = format!(
        "---\nquestion: {}\nasked: {stamp}\nai: {provider}\nfile_version: {version}\ncomplete: {complete}\n{usage_line}---\n\n## {}\n\n{}\n",
        yaml(question),
        question.trim(),
        answer.trim()
    );
    crate::fsutil::write_atomic(&path, body)?;
    Ok(Saved { path })
}

struct Entry {
    stamp: String,
    question: String,
    first_line: String,
    link: String,
    version: String,
}

fn front(text: &str, key: &str) -> Option<String> {
    let block = text.strip_prefix("---\n")?.split("\n---").next()?;
    let raw = block.lines().find_map(|l| l.strip_prefix(&format!("{key}: ")))?.trim();
    match raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        Some(inner) => Some(inner.replace("\\\"", "\"").replace("\\\\", "\\")),
        None => Some(raw.to_string()),
    }
}

/// Rebuilds `vault/Memory.md` from the saved readings. `current_version` flags lines from older files.
pub fn rebuild_memory(vault: &Path, current_version: &str) -> io::Result<String> {
    let mut entries: Vec<Entry> = Vec::new();
    if let Ok(dir) = fs::read_dir(vault.join("Readings")) {
        for e in dir.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".md") || name.starts_with('.') {
                continue;
            }
            let text = fs::read_to_string(e.path())?.replace("\r\n", "\n");
            if front(&text, "complete").as_deref() != Some("true") {
                continue;
            }
            let body = text.splitn(3, "\n---\n").nth(1).unwrap_or("");
            let first_line = body.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("").to_string();
            entries.push(Entry {
                stamp: front(&text, "asked").unwrap_or_default(),
                question: front(&text, "question").unwrap_or_default(),
                first_line,
                link: name.trim_end_matches(".md").to_string(),
                version: front(&text, "file_version").unwrap_or_default(),
            });
        }
    }
    entries.sort_by(|a, b| b.stamp.cmp(&a.stamp).then(b.link.cmp(&a.link)));

    // Keep what the person did to the note (Codex review, 26 Nov 2026):
    // - "## Your notes" is theirs and copied over untouched;
    // - an app line they deleted stays deleted (remembered in .memory-hidden);
    // - an app line they rewrote keeps their wording (compared with .memory-last).
    let path = vault.join("Memory.md");
    let existing = fs::read_to_string(&path).ok().map(|s| s.replace("\r\n", "\n"));
    let last = lines_by_link(&fs::read_to_string(vault.join(".memory-last")).unwrap_or_default());
    let mut hidden: Vec<String> = fs::read_to_string(vault.join(".memory-hidden")).unwrap_or_default().lines().map(String::from).filter(|l| !l.is_empty()).collect();
    let (current, notes) = match &existing {
        Some(text) => {
            let (app, notes) = match text.find(NOTES_HEADING) { Some(i) => (&text[..i], text[i + NOTES_HEADING.len()..].trim_start_matches('\n').to_string()), None => (text.as_str(), String::new()) };
            let current = lines_by_link(app);
            for link in last.iter().map(|(l, _)| l) {
                if !current.iter().any(|(c, _)| c == link) && !hidden.contains(link) {
                    hidden.push(link.clone());
                }
            }
            (current, notes)
        }
        None => (Vec::new(), String::new()),
    };

    let mut out = String::from("# Memory\n\nWhat was asked before, newest first. Built by the app from saved readings. Delete or rewrite any line; the app keeps your changes. Add anything under Your notes.\n\n## From your readings\n\n");
    let mut words = out.split_whitespace().count() + notes.split_whitespace().count();
    let mut written = String::new();
    for e in entries {
        if hidden.contains(&e.link) {
            continue;
        }
        let old = if !current_version.is_empty() && e.version != current_version { " *(from previous file)*" } else { "" };
        let generated = format!("- {} · {} → {} [[{}]]{old}", e.stamp.get(..10).unwrap_or(&e.stamp), e.question, e.first_line, e.link);
        let edited = current.iter().find(|(l, _)| *l == e.link).map(|(_, line)| line.clone()).filter(|line| last.iter().find(|(l, _)| *l == e.link).map(|(_, prev)| prev != line).unwrap_or(false));
        let line = format!("{}\n", edited.unwrap_or(generated.clone()));
        let w = line.split_whitespace().count();
        if words + w > MEMORY_WORDS {
            break;
        }
        words += w;
        out.push_str(&line);
        written.push_str(&format!("{generated}\n"));
    }
    out.push_str(&format!("\n{NOTES_HEADING}\n\n{notes}"));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    crate::fsutil::write_atomic(&path, &out)?;
    crate::fsutil::write_atomic(&vault.join(".memory-last"), written)?;
    crate::fsutil::write_atomic(&vault.join(".memory-hidden"), hidden.join("\n"))?;
    Ok(out)
}

const NOTES_HEADING: &str = "## Your notes";

/// (link, whole line) for every app line, found by its [[link]].
fn lines_by_link(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| l.starts_with("- "))
        .filter_map(|l| {
            let a = l.rfind("[[")?;
            let b = l[a..].find("]]")? + a;
            Some((l[a + 2..b].to_string(), l.to_string()))
        })
        .collect()
}

/// The note as the AI should see it with each question (plan S1-1): the whole file, already capped.
pub fn memory_for_prompt(vault: &Path) -> Option<String> {
    let text = fs::read_to_string(vault.join("Memory.md")).ok()?.replace("\r\n", "\n");
    let body = text.split_once("## From your readings").map(|(_, b)| b.trim()).unwrap_or(text.trim());
    (!body.replace(NOTES_HEADING, "").trim().is_empty()).then(|| body.to_string())
}


// ---------- life notes (plan E3) ----------

/// The person's own dated notes about their life, sent with every question. Kept in the vault as
/// plain Markdown so they can be edited in Obsidian.
pub fn add_life_note(vault: &Path, date: &str, text: &str) -> io::Result<()> {
    let text = text.trim().replace(['\n', '\r'], " ");
    if text.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(vault)?;
    let path = vault.join("Life notes.md");
    let mut body = fs::read_to_string(&path).unwrap_or_else(|_| "# Life notes\n\nWhat is happening in your life. These go to your AI with each question, so answers can be specific.\n\n".into()).replace("\r\n", "\n");
    if !body.ends_with('\n') {
        body.push('\n');
    }
    body.push_str(&format!("- {date}: {text}\n"));
    crate::fsutil::write_atomic(&path, body)
}

pub fn life_notes(vault: &Path) -> Vec<String> {
    fs::read_to_string(vault.join("Life notes.md")).unwrap_or_default().lines().filter_map(|l| l.strip_prefix("- ")).map(String::from).collect()
}

/// The "What you know about me" block for each question (plan S1-1 + E3): life notes first,
/// newest first, then the memory of earlier readings; capped at MEMORY_WORDS in all.
pub fn context_for_prompt(vault: &Path) -> Option<String> {
    let mut words = 0usize;
    let mut out = String::new();
    let mut add = |line: &str, out: &mut String| -> bool {
        let w = line.split_whitespace().count();
        if words + w > MEMORY_WORDS {
            return false;
        }
        words += w;
        out.push_str(line);
        out.push('\n');
        true
    };
    let notes: Vec<String> = life_notes(vault).into_iter().rev().collect();
    if !notes.is_empty() {
        add("What I have told you about my life:", &mut out);
        for n in &notes {
            if !add(&format!("- {n}"), &mut out) {
                break;
            }
        }
    }
    if let Some(memory) = memory_for_prompt(vault) {
        if add("What I asked before (from my saved readings):", &mut out) {
            for l in memory.lines().filter(|l| !l.trim().is_empty()) {
                if !add(l, &mut out) {
                    break;
                }
            }
        }
    }
    (!out.trim().is_empty()).then(|| out.trim_end().to_string())
}
