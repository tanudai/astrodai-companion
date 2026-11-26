//! The Astrodai chart file: the id line under the title, and the split into
//! section files the AI opens on demand.
//!
//! ```text
//! # astrodai — Complete Chart File — <client>
//! astrodai file format 1 · chart c_<16 hex> · key XXXXX-…   ← id line (older files: absent;
//!                                                               key only in files from an order)
//! …instructions, legend…                          ┐ head.md (always read)
//! #Birth details            ← first data group    │
//! #Basic calculations > …   ← one file per top-   ├ sections/NN-<slug>.md
//! #Yogas > …                  level group name    │
//! ## Computed by astrodai   ← next "## " heading  ┘ tail goes back into head.md
//! ```
//! Joining head-before + every section in order + tail gives the original back.

use serde::Serialize;

/// The newest file format this app understands.
pub const SUPPORTED_FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileId {
    pub format: u32,
    /// `None` for sample files and for files made before the id line existed.
    pub chart_id: Option<String>,
    /// The order's companion key, without dashes (owner: the key travels inside the file).
    pub key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    NotAnAstrodaiFile,
    UnsupportedFormat(u32),
    NoDataBlock,
}

/// Reads the title and the id line. A file without the id line is format 1 with no chart id.
pub fn file_id(text: &str) -> Result<FileId, FileError> {
    let mut lines = text.lines();
    let title = lines.next().unwrap_or("");
    if !title.starts_with("# astrodai — ") {
        return Err(FileError::NotAnAstrodaiFile);
    }
    let second = lines.next().unwrap_or("");
    let Some(rest) = second.strip_prefix("astrodai file format ") else {
        return Ok(FileId { format: 1, chart_id: None, key: None });
    };
    let (format, chart) = rest.split_once(" · chart ").ok_or(FileError::NotAnAstrodaiFile)?;
    let format: u32 = format.trim().parse().map_err(|_| FileError::NotAnAstrodaiFile)?;
    if format > SUPPORTED_FORMAT {
        return Err(FileError::UnsupportedFormat(format));
    }
    let (chart, key) = match chart.split_once(" · key ") {
        Some((c, k)) => (c.trim(), Some(k.trim())),
        None => (chart.trim(), None),
    };
    let valid = chart.len() == 18 && chart.starts_with("c_") && chart[2..].chars().all(|c| c.is_ascii_hexdigit());
    let key = key.map(|k| k.replace('-', "")).filter(|k| k.len() == 26 && k.chars().all(|c| "0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c)));
    Ok(FileId { format, chart_id: valid.then(|| chart.to_string()), key })
}

/// The person's name from the title (`# astrodai — Complete Chart File — <client>`), for the chart list.
pub fn client_name(text: &str) -> Option<String> {
    let title = text.lines().next()?.strip_prefix("# astrodai — ")?;
    let parts: Vec<&str> = title.split(" — ").collect();
    let name = parts.last()?.trim();
    (parts.len() >= 2 && !name.is_empty() && name.len() <= 80).then(|| name.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Section {
    /// Top-level group name, e.g. "Dasha systems".
    pub name: String,
    /// File name inside `sections/`, e.g. "11-dasha-systems.md".
    pub file: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    /// Everything that is not a data group: instructions, legend, computed layer, rules.
    pub head: String,
    pub sections: Vec<Section>,
    before: String,
    after: String,
}

impl Split {
    /// Puts the file back together exactly.
    pub fn join(&self) -> String {
        let mut out = self.before.clone();
        for s in &self.sections {
            out.push_str(&s.text);
        }
        out.push_str(&self.after);
        out
    }
}

/// A data group line: `#Name` or `#Name > Table`, never a markdown heading (`# ` or `##`).
fn group_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('#')?;
    let first = rest.chars().next()?;
    if first == '#' || first == ' ' || first == '@' {
        return None;
    }
    Some(rest.split(" > ").next().unwrap_or(rest).trim())
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Splits the data block into one section per top-level group, keeping every byte.
pub fn split(text: &str) -> Result<Split, FileError> {
    // Byte offsets of every line start, so slices keep the original newlines.
    let mut starts = vec![0usize];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' && i + 1 < text.len() {
            starts.push(i + 1);
        }
    }
    let line_at = |i: usize| {
        let end = starts.get(i + 1).copied().unwrap_or(text.len());
        text[starts[i]..end].trim_end_matches(['\n', '\r'])
    };
    let first = (0..starts.len()).find(|&i| group_name(line_at(i)).is_some()).ok_or(FileError::NoDataBlock)?;
    let end = (first..starts.len()).find(|&i| line_at(i).starts_with("## ")).unwrap_or(starts.len());

    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<(String, usize)> = None;
    let offset = |i: usize| starts.get(i).copied().unwrap_or(text.len());
    for i in first..=end {
        let name = if i < end { group_name(line_at(i)).map(str::to_string) } else { None };
        let boundary = i == end || matches!((&name, &current), (Some(n), Some((c, _))) if n != c);
        if boundary {
            if let Some((cname, from)) = current.take() {
                let n = sections.len() + 1;
                sections.push(Section { file: format!("{n:02}-{}.md", slug(&cname)), name: cname, text: text[offset(from)..offset(i)].to_string() });
            }
        }
        if i < end && current.is_none() {
            if let Some(n) = name {
                current = Some((n, i));
            }
        }
    }
    let before = text[..offset(first)].to_string();
    let after = text[offset(end)..].to_string();
    Ok(Split { head: format!("{before}{after}"), sections, before, after })
}


/// Headings the PDF renders without their "## " marker. Restoring them lets the split find
/// where the data block ends (plan: buyers receive the PDF only; the app converts it locally).
const PDF_HEADINGS: &[&str] = &[
    "Your birth details and date coverage",
    "Map and method",
    "Start here",
    "About this document",
    "Suggested reading style",
    "How ",
    "Chart data — compact",
    "Chart data — readable",
    "Computed by astrodai",
    "Rules for working things out",
    "Add-on:",
    "Reading-style reminder",
];

/// Text taken out of a chart PDF, put back into the shape of the chart file:
/// the title gets "# ", known section headings get "## ", page furniture
/// (the running "ASTRODAI" header and bare page numbers) is dropped.
pub fn from_pdf_text(pdf_text: &str) -> String {
    // Fonts may print "fi", "fl", "ff" as single ligature characters; the id line and rows need plain letters.
    let plain = pdf_text.replace('\u{FB00}', "ff").replace('\u{FB01}', "fi").replace('\u{FB02}', "fl").replace('\u{FB03}', "ffi").replace('\u{FB04}', "ffl");
    let is_row = |t: &str| t.split_once('|').map(|(code, _)| !code.is_empty() && code.len() <= 12 && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '%')).unwrap_or(false);
    let mut out: Vec<String> = Vec::new();
    let (mut titled, mut want_id, mut in_data) = (false, false, false);
    for raw in plain.lines() {
        let t = raw.trim();
        if (!titled || want_id) && t.is_empty() {
            continue;
        }
        if want_id {
            want_id = false;
        }
        if !titled && t.starts_with("astrodai — ") {
            out.push(format!("# {t}"));
            titled = true;
            want_id = true;
            continue;
        }
        // Page furniture: the running header and bare page numbers.
        // The header can come out letter-spaced ("A S T R O D A I"), so compare without spaces.
        let squashed: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        if (squashed.starts_with("ASTRODAI") && !t.contains('|')) || (!t.is_empty() && t.len() <= 5 && t.chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        if titled && PDF_HEADINGS.iter().any(|h| t.starts_with(h)) && !t.contains('|') && t.len() < 120 {
            in_data = false;
            out.push(format!("## {t}"));
            continue;
        }
        if group_name(t).is_some() {
            in_data = true;
        }
        // Inside the data block a long row the PDF wrapped continues on the next line(s): join it back.
        if in_data && !t.is_empty() && !is_row(t) && !t.starts_with('#') && !t.starts_with('@') {
            if let Some(last) = out.iter_mut().rev().find(|l| !l.trim().is_empty()) {
                if is_row(last) || last.starts_with('@') {
                    if !last.ends_with('-') {
                        last.push(' ');
                    }
                    last.push_str(t);
                    continue;
                }
            }
        }
        out.push(t.to_string());
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// A chart PDF from the reading page, turned into chart text on this computer (nothing is sent
/// anywhere). Refused when the PDF has no readable text or isn't an Astrodai chart.
pub fn from_pdf(bytes: &[u8]) -> Result<String, FileError> {
    if !bytes.starts_with(b"%PDF") {
        return Err(FileError::NotAnAstrodaiFile);
    }
    let raw = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes)).map_err(|_| FileError::NotAnAstrodaiFile)?.map_err(|_| FileError::NotAnAstrodaiFile)?;
    let text = from_pdf_text(&raw);
    file_id(&text)?;
    Ok(text)
}
