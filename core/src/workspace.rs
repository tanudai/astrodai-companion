//! The workspace folder for one chart. It works without the app: open
//! `current/` in Claude Code or Codex and ask (owner principle).
//!
//! ```text
//! <root>/
//!   workspace.json            layout version (migrations key off it)
//!   current                   text file: "v3"  ← switched in one rename
//!   versions/v3/
//!     chart.md                the whole file, as delivered
//!     head.md                 instructions, legend, computed layer, rules
//!     sections/NN-*.md        one per data group
//!     index.md                section map: which section answers what
//!     CLAUDE.md, AGENTS.md    one template, identical body
//!     .mcp.json               free mode only, this folder only
//!   vault/                    the app writes here; the AI never writes anywhere
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::adapter::{Mode, MCP_URL};
use crate::chartfile::{self, FileId, Split};

pub const LAYOUT_VERSION: u32 = 1;

/// Which sections answer which kinds of question. Matched on the section's group name.
const SECTION_MAP: &[(&str, &str)] = &[
    ("Birth details", "birth date, time, place, ayanamsa"),
    ("Complete calculations", "planets, signs, nakshatras, navamsa at a glance"),
    ("Basic calculations", "longitudes, divisional positions, taras, combustion, sahams"),
    ("Shadbala", "planet and house strength"),
    ("Other strengths", "Tajaka strengths"),
    ("Yogas", "yogas and what they promise"),
    ("Divisional (amsa) rulers", "divisional chart rulers, D-60 deity class"),
    ("KP", "KP cusps, star and sub lords"),
    ("Houses", "house cusps and occupants"),
    ("Longitude sums", "sensitive points from sums of longitudes"),
    ("Dasha systems", "other dasha systems (Yogini, Chara, Narayana and more)"),
    ("Divisional charts", "every divisional chart as houses: career D-10, marriage D-9, children D-7 and others"),
    ("Vimsottari", "Vimsottari periods with dates: what is running now and next"),
];

fn map_line(name: &str) -> &'static str {
    SECTION_MAP.iter().find(|(k, _)| name.starts_with(k)).map(|(_, v)| *v).unwrap_or("other tables")
}

/// The one instruction template (plan ENG-2.6). Same body for CLAUDE.md and AGENTS.md.
pub fn instructions(language: &str, mode: Mode) -> String {
    let files = match mode {
        Mode::Licensed => "- Always read `head.md` first: the file's own instructions, the legend, the computed layer and the rules.\n- Then open only the sections in `sections/` that the question needs; `index.md` says which section answers what. Open more if the first ones are not enough.\n- `chart.md` is the whole file in one piece, if you need it. If there is a `chart.pdf`, it is the original the text was taken from: open it only if a table in the text looks broken.",
        Mode::Free => "- There is no chart file here. Use the astrodai tools (find_birthplace first, then chart_overview, life_area or current_chapter).\n- Answers from the free tools are limited per birth date and town: do not call a tool again for a chart once it has answered.",
    };
    format!(
        "# Astrodai workspace (companion app)\n\n\
App mode overrides the opening steps in the file's instructions:\n\
- The language is {language}. Depth is short and clear unless the question asks for more. Do not ask the opening questions; answer the question you are given, in the block shape when it is a reading.\n\
- Today's date is given with each question; if it is not (the folder opened without the app), use today's date or ask for it. Use it to find the running periods.\n\
- Every other rule in the file still applies: claims only from rows in the file, no health diagnosis, reframe hard points.\n\n\
Files:\n{files}\n\
- Do not write, edit or create any file. The app saves your answer.\n"
    )
}

/// Rewrites CLAUDE.md / AGENTS.md in the current version, e.g. after a language change in Settings.
pub fn write_instructions(root: &Path, mode: Mode, language: &str) -> io::Result<()> {
    let v = current(root).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no version"))?;
    let dir = root.join("versions").join(v);
    let body = instructions(language, mode);
    crate::fsutil::write_atomic(&dir.join("CLAUDE.md"), &body)?;
    crate::fsutil::write_atomic(&dir.join("AGENTS.md"), &body)
}

/// True when the current version already holds exactly this chart text (re-importing the same file).
pub fn same_as_current(root: &Path, text: &str) -> bool {
    current(root).and_then(|v| fs::read_to_string(root.join("versions").join(v).join("chart.md")).ok()).as_deref() == Some(text)
}

/// Keeps the original PDF beside the text in the current version (buyers receive PDFs only).
pub fn attach_pdf(root: &Path, bytes: &[u8]) -> io::Result<()> {
    let v = current(root).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no version"))?;
    crate::fsutil::write_atomic(&root.join("versions").join(v).join("chart.pdf"), bytes)
}

pub fn index(split: &Split) -> String {
    let mut out = String::from("# Section map\n\nOpen the sections a question needs. Every section keeps the file's row codes; the legend is in head.md.\n\n");
    for s in &split.sections {
        out.push_str(&format!("- `sections/{}`: {} ({})\n", s.file, s.name, map_line(&s.name)));
    }
    out
}

#[derive(Debug)]
pub enum BuildError {
    File(chartfile::FileError),
    Io(io::Error),
}
impl From<io::Error> for BuildError {
    fn from(e: io::Error) -> Self {
        BuildError::Io(e)
    }
}

pub struct Built {
    pub version: String,
    pub id: Option<FileId>,
    pub dir: PathBuf,
}

/// Reads `current`, if any.
pub fn current(root: &Path) -> Option<String> {
    fs::read_to_string(root.join("current")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn next_version(root: &Path) -> String {
    let n = fs::read_dir(root.join("versions"))
        .map(|d| d.filter_map(|e| e.ok()?.file_name().to_str()?.strip_prefix('v')?.parse::<u32>().ok()).max().unwrap_or(0))
        .unwrap_or(0);
    format!("v{}", n + 1)
}

/// Stages a new version, validates it, then switches `current` in one rename.
/// A failure leaves the previous version current and removes the half-built one.
pub fn build(root: &Path, chart: Option<&str>, mode: Mode, language: &str) -> Result<Built, BuildError> {
    fs::create_dir_all(root.join("versions"))?;
    fs::create_dir_all(root.join("vault").join("Readings"))?;
    crate::fsutil::write_atomic(&root.join("workspace.json"), format!("{{\"layout\":{LAYOUT_VERSION}}}\n"))?;
    let version = next_version(root);
    let staging = root.join("versions").join(format!(".{version}.staging"));
    let _ = fs::remove_dir_all(&staging);
    let result = (|| -> Result<Option<FileId>, BuildError> {
        fs::create_dir_all(staging.join("sections"))?;
        let mut id = None;
        if let (Mode::Licensed, Some(text)) = (mode, chart) {
            id = Some(chartfile::file_id(text).map_err(BuildError::File)?);
            let split = chartfile::split(text).map_err(BuildError::File)?;
            if split.join() != text {
                return Err(BuildError::File(chartfile::FileError::NoDataBlock));
            }
            fs::write(staging.join("chart.md"), text)?;
            fs::write(staging.join("head.md"), &split.head)?;
            for s in &split.sections {
                fs::write(staging.join("sections").join(&s.file), &s.text)?;
            }
            fs::write(staging.join("index.md"), index(&split))?;
        }
        if mode == Mode::Free {
            fs::write(staging.join(".mcp.json"), format!("{{\"mcpServers\":{{\"astrodai\":{{\"type\":\"http\",\"url\":\"{MCP_URL}\"}}}}}}\n"))?;
        }
        let body = instructions(language, mode);
        fs::write(staging.join("CLAUDE.md"), &body)?;
        fs::write(staging.join("AGENTS.md"), &body)?;
        Ok(id)
    })();
    let id = match result {
        Ok(id) => id,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    let dir = root.join("versions").join(&version);
    crate::fsutil::rename_retry(&staging, &dir)?;
    crate::fsutil::write_atomic(&root.join("current"), &version)?;
    Ok(Built { version, id, dir })
}
