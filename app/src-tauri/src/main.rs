//! Astrodai Companion: the window around companion-core.
//!
//! ```text
//! React screen ──invoke──▶ command here ──▶ companion-core (tested: profile, workspace,
//!      ▲                                     runner, saver, setup)
//!      └──── "answer" events while the AI streams
//! ```
//! This file only connects buttons to the core (plan EN-1). Everything lives in
//! ~/Documents/Astrodai (Documents, not AppData: the Store build virtualises AppData).
//! The chart file itself unlocks full mode (no licence keys). The AI writes nothing; the core saves answers.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use companion_core::adapter::{Event, Mode, Provider};
use companion_core::profile::{self, AnswerLock, Birth, Chart, SessionKey, Settings};
use companion_core::setup::{self, Code, Diagnostics};
use companion_core::{install, log, runner, saver, skills, sync, timing, workspace};
use serde::Serialize;
use tauri::{Emitter, Manager, State, Window};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(300);

struct App {
    root: PathBuf,
    home: PathBuf,
    cancel: Mutex<Arc<AtomicBool>>,
    session: Mutex<Option<(SessionKey, String)>>,
    lock: AnswerLock,
    /// The user's own Codex MCP servers, switched off for every run (plan OV-B).
    codex_servers: Mutex<Vec<companion_core::adapter::McpServer>>,
    /// Last check's tool versions and Obsidian presence, so help, diagnostics and the run log
    /// don't start every tool again (review finding 6).
    seen: Mutex<Option<Seen>>,
    /// Stop button of the running installer (Setup screen).
    install_cancel: Mutex<Arc<AtomicBool>>,
}

#[derive(Clone)]
struct Seen {
    claude: Option<String>,
    codex: Option<String>,
    obsidian_installed: bool,
}

#[derive(Serialize)]
struct Problem {
    code: Code,
    /// The fix button for this problem (Log in, Update, Install, Get Obsidian, Open in Obsidian).
    action: Option<setup::Action>,
    /// Plan limits only: when it resets, from the AI's own message.
    detail: Option<String>,
    what: &'static str,
    why: &'static str,
    fix: &'static str,
    help_url: String,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn problem(code: Code) -> Problem {
    let t = code.text();
    Problem { code, action: code.action(), detail: None, what: t.what, why: t.why, fix: t.fix, help_url: code.help_url() }
}

fn io_problem(e: std::io::Error) -> Problem {
    problem(setup::from_io(&e))
}

fn windows() -> bool {
    cfg!(windows)
}

fn found(app: &App, p: Provider) -> Option<PathBuf> {
    setup::find(p, &std::env::var("PATH").unwrap_or_default(), &app.home, windows())
}

fn extra_windows_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            dirs.push(local.join("Programs\\OpenAI\\Codex\\bin"));
            dirs.push(local.join("Programs\\claude"));
            dirs.push(local.join("Microsoft\\WinGet\\Links"));
            dirs.push(local.join("Microsoft\\WindowsApps"));
            dirs.push(local.join("Programs\\nodejs"));
        }
        if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
            dirs.push(roaming.join("npm"));
        }
        if let Some(pf) = std::env::var_os("ProgramFiles").map(PathBuf::from) {
            dirs.push(pf.join("nodejs"));
        }
    }
    dirs
}

fn obsidian_installed(home: &std::path::Path) -> bool {
    if setup::obsidian_app_paths(home, windows()).iter().any(|p| p.exists()) {
        return true;
    }
    #[cfg(windows)]
    {
        for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
                if base.join("Programs\\Obsidian\\Obsidian.exe").exists() || base.join("Obsidian\\Obsidian.exe").exists() {
                    return true;
                }
            }
        }
    }
    false
}

fn obsidian_json_path(home: &std::path::Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        let p = roaming.join("obsidian\\obsidian.json");
        if p.exists() {
            return p;
        }
    }
    setup::obsidian_config(home, windows())
}

// ---------- setup ----------

#[derive(Serialize)]
struct AiCheck {
    provider: Provider,
    ok: bool,
    version: Option<String>,
    problem: Option<Problem>,
}

/// Version and login for one tool, each with a time limit (plan OV-A).
fn check_one(bin: Option<PathBuf>, provider: Provider) -> (AiCheck, Option<String>) {
    let version_out = bin.as_deref().and_then(|b| setup::probe(b, &["--version"], setup::PROBE_TIMEOUT));
    let login_out = bin.as_deref().and_then(|b| setup::probe(b, setup::login_status_args(provider), setup::PROBE_TIMEOUT));
    let mcp_out = match (provider, bin.as_deref()) {
        (Provider::Codex, Some(b)) => setup::probe(b, setup::CODEX_MCP_LIST, setup::PROBE_TIMEOUT),
        _ => None,
    };
    let version = version_out.as_deref().and_then(setup::parse_version).map(|(a, b, c)| format!("{a}.{b}.{c}"));
    let check = match setup::check_ai(provider, bin.as_deref(), false, version_out.as_deref(), login_out.as_deref()) {
        Ok(()) => AiCheck { provider, ok: true, version, problem: None },
        Err(code) => AiCheck { provider, ok: false, version, problem: Some(problem(code)) },
    };
    (check, mcp_out)
}

#[derive(Serialize)]
struct Status {
    settings: Option<Settings>,
    mode: Option<Mode>,
    births: HashMap<String, Birth>,
    ai: Vec<AiCheck>,
    obsidian_ok: bool,
    /// Obsidian is required (owner): the Setup screen stays until this is true.
    obsidian_installed: bool,
    obsidian_problem: Option<Problem>,
    vault: String,
    detected_vaults: Vec<setup::DetectedVault>,
    default_new_vault: String,
}

fn vault_root_of(app: &App, s: &Settings) -> PathBuf {
    if let Some(p) = s.vault_path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    app.root.join(&s.current).join("vault")
}

fn vault_of(app: &App, s: &Settings) -> PathBuf {
    if let Some(p) = s.vault_path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        let label = s.current_chart().map(|c| c.label.as_str()).unwrap_or(&s.current);
        return PathBuf::from(p).join("Astrodai").join(profile::sanitize_vault_subpath(label));
    }
    app.root.join(&s.current).join("vault")
}

#[tauri::command]
async fn status(app: State<'_, App>) -> Result<Status, ()> {
    let settings = profile::load(&app.root);
    let (claude_bin, codex_bin) = (found(&app, Provider::Claude), found(&app, Provider::Codex));
    // Both tools are checked side by side, so one slow tool can't hold up the other.
    let claude = tauri::async_runtime::spawn_blocking(move || check_one(claude_bin, Provider::Claude));
    let codex = tauri::async_runtime::spawn_blocking(move || check_one(codex_bin, Provider::Codex));
    let (claude, _) = claude.await.map_err(|_| ())?;
    let (codex, mcp) = codex.await.map_err(|_| ())?;
    if let Some(json) = mcp {
        *lock(&app.codex_servers) = setup::codex_mcp_names(&json);
    }
    let vault_root = settings.as_ref().map(|s| vault_root_of(&app, s)).unwrap_or_else(|| app.root.join("vault"));
    let vault = settings.as_ref().map(|s| vault_of(&app, s)).unwrap_or_else(|| app.root.join("vault"));
    // Windows-aware Obsidian detection (upstream helpers); vault-root check and vault list (local work).
    let installed = obsidian_installed(&app.home);
    let json = fs::read_to_string(obsidian_json_path(&app.home)).ok();
    let obsidian = setup::check_obsidian(installed, json.as_deref(), &vault_root);
    let detected_vaults = json.as_deref().map(setup::detected_vaults).unwrap_or_default();
    let default_new_vault: String = app.root.join("Vault").to_string_lossy().into();
    *lock(&app.seen) = Some(Seen { claude: claude.version.clone(), codex: codex.version.clone(), obsidian_installed: installed });
    let births = settings
        .as_ref()
        .map(|s| {
            s.charts
                .iter()
                .filter(|c| c.mode == Mode::Free)
                .filter_map(|c| profile::load_birth(&app.root.join(&c.folder)).map(|b| (c.folder.clone(), b)))
                .collect()
        })
        .unwrap_or_default();
    Ok(Status {
        mode: settings.as_ref().and_then(|s| s.current_chart().map(|c| c.mode)),
        births,
        settings,
        ai: vec![claude, codex],
        obsidian_ok: obsidian.is_ok(),
        obsidian_installed: installed,
        obsidian_problem: obsidian.err().map(problem),
        vault: vault.to_string_lossy().into(),
        detected_vaults,
        default_new_vault,
    })
}

/// Builds (or adds a new version to) one chart's workspace and makes it current.
fn add_chart(app: &App, folder: String, text: Option<&str>, mode: Mode, label: &str, language: &str, provider: Provider) -> Result<Settings, Problem> {
    let root = app.root.join(&folder);
    // The same file connected again keeps its current version instead of adding an identical one.
    let unchanged = text.map(|t| workspace::same_as_current(&root, t)).unwrap_or(false);
    if !unchanged {
        workspace::build(&root, text, mode, language).map_err(|e| match e {
            workspace::BuildError::File(f) => problem(setup::from_file(&f)),
            workspace::BuildError::Io(io) => io_problem(io),
        })?;
    }
    let mut s = profile::load(&app.root).unwrap_or(Settings { language: language.into(), provider, current: String::new(), charts: vec![], vault_path: None });
    s.language = language.into();
    s.provider = provider;
    s.add(Chart { folder, label: label.into(), mode });
    profile::save(&app.root, &s).map_err(io_problem)?;
    *lock(&app.session) = None;
    Ok(s)
}

fn licensed_folder(text: &str) -> Result<String, Problem> {
    profile::chart_folder(text).map_err(|e| problem(setup::from_file(&e)))
}

/// A free profile: birth details checked, kept beside the workspace on this computer (plan FREE-1).
fn add_free(app: &App, birth: Birth, language: &str, provider: Provider) -> Result<Settings, Problem> {
    birth.validate().map_err(|_| problem(Code::BirthDetailsInvalid))?;
    let folder = birth.folder();
    profile::save_birth(&app.root.join(&folder), &birth).map_err(io_problem)?;
    let label = if birth.name.trim().is_empty() { "Me".to_string() } else { birth.name.trim().to_string() };
    add_chart(app, folder, None, Mode::Free, &label, language, provider)
}

#[tauri::command]
fn continue_free(app: State<App>, language: String, provider: Provider, birth: Birth) -> Result<Settings, Problem> {
    add_free(&app, birth, &language, provider)
}

/// Settings → Your charts → Add a person (free profile), keeping the current language and AI.
#[tauri::command]
fn add_person(app: State<App>, birth: Birth) -> Result<Settings, Problem> {
    let s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    add_free(&app, birth, &s.language, s.provider)
}

/// Settings → Your charts → Edit birth details for a free profile.
#[tauri::command]
fn update_birth(app: State<App>, folder: String, birth: Birth) -> Result<Settings, Problem> {
    birth.validate().map_err(|_| problem(Code::BirthDetailsInvalid))?;
    let mut s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    if !s.charts.iter().any(|c| c.folder == folder && c.mode == Mode::Free) {
        return Err(problem(Code::FileNoData));
    }
    profile::save_birth(&app.root.join(&folder), &birth).map_err(io_problem)?;
    let trimmed = birth.name.trim();
    if !trimmed.is_empty() {
        s.rename(&folder, trimmed);
    }
    profile::save(&app.root, &s).map_err(io_problem)?;
    *app.session.lock().unwrap() = None;
    Ok(s)
}

/// Connect a chart file: the PDF from the reading page (converted on this computer) or a .md.
/// `data` is the file's bytes as base64. Runs PDF extraction off the main UI thread.
#[tauri::command]
async fn import_file(app: State<'_, App>, data: String, language: String, provider: Provider, upgrade_from: Option<String>) -> Result<Settings, Problem> {
    let (bytes, text) = tauri::async_runtime::spawn_blocking(move || -> Result<(Vec<u8>, String), Problem> {
        let bytes = decode_base64(&data).ok_or_else(|| problem(Code::FileNotAstrodai))?;
        let text = sync::to_text(&bytes).map_err(|e| problem(setup::from_file(&e)))?;
        Ok((bytes, text))
    })
    .await
    .map_err(|_| problem(Code::FileNotAstrodai))??;
    let folder = licensed_folder(&text)?;
    let prev = profile::load(&app.root);
    let old_vault = upgrade_from
        .as_deref()
        .filter(|f| f.starts_with("f_") && *f != folder)
        .and_then(|f| prev.as_ref().map(|p| {
            let mut tmp = p.clone();
            tmp.current = f.to_string();
            vault_of(&app, &tmp)
        }));
    let label = companion_core::chartfile::client_name(&text).unwrap_or_else(|| "Imported chart".into());
    // A chart already in the list keeps the name the user gave it.
    let label = prev.and_then(|s| s.charts.iter().find(|c| c.folder == folder).map(|c| c.label.clone())).unwrap_or(label);
    let s = add_chart(&app, folder.clone(), Some(&text), Mode::Licensed, &label, &language, provider)?;
    if let Some(from_vault) = old_vault {
        copy_vault_contents(&from_vault, &vault_of(&app, &s));
    }
    if bytes.starts_with(b"%PDF") {
        workspace::attach_pdf(&app.root.join(&folder), &bytes).map_err(io_problem)?;
    }
    // The key inside a file from an order is kept for the corrected-file check (owner: no typed keys).
    if let Some(key) = companion_core::chartfile::file_id(&text).ok().and_then(|id| id.key) {
        profile::save_key(&app.root.join(&folder), &key).map_err(io_problem)?;
    }
    Ok(s)
}

#[tauri::command]
fn switch_chart(app: State<App>, folder: String) -> Result<Settings, Problem> {
    let mut s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    // A chart no longer in the list (stale screen): nothing to switch; the screen refreshes.
    if !s.charts.iter().any(|c| c.folder == folder) {
        return Ok(s);
    }
    s.current = folder;
    profile::save(&app.root, &s).map_err(io_problem)?;
    let vault = vault_of(&app, &s);
    let _ = ensure_starter_notes(&app, &s, &vault);
    Ok(s)
}

/// Settings → Your charts → Rename.
#[tauri::command]
fn rename_chart(app: State<App>, folder: String, label: String) -> Result<Settings, Problem> {
    let mut s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    let old_label = s.charts.iter().find(|c| c.folder == folder).map(|c| c.label.clone());
    if s.rename(&folder, &label) {
        if let (Some(base), Some(old_l)) = (s.vault_path.as_deref().map(str::trim).filter(|p| !p.is_empty()), old_label) {
            let new_l = s.charts.iter().find(|c| c.folder == folder).map(|c| c.label.clone()).unwrap_or_default();
            let old_dir = PathBuf::from(base).join("Astrodai").join(profile::sanitize_vault_subpath(&old_l));
            let new_dir = PathBuf::from(base).join("Astrodai").join(profile::sanitize_vault_subpath(&new_l));
            if old_dir != new_dir && old_dir.exists() && !new_dir.exists() {
                let _ = fs::rename(&old_dir, &new_dir);
            }
        }
        profile::save(&app.root, &s).map_err(io_problem)?;
    }
    Ok(s)
}

/// Settings → Your charts → Remove. Only the list changes; the folder and its readings stay on disk.
#[tauri::command]
fn remove_chart(app: State<App>, folder: String) -> Result<Settings, Problem> {
    let mut s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    if s.remove(&folder) {
        profile::save(&app.root, &s).map_err(io_problem)?;
        *lock(&app.session) = None;
    }
    Ok(s)
}

/// Settings → Language: saved, and the AI instruction files of every chart rewritten (plan DR7).
#[tauri::command]
fn set_language(app: State<App>, language: String) -> Result<Settings, Problem> {
    if language != "English" && language != "Hindi" {
        return Err(problem(Code::WorkspaceNotWritable));
    }
    let mut s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    for c in &s.charts {
        workspace::write_instructions(&app.root.join(&c.folder), c.mode, &language).map_err(io_problem)?;
    }
    s.language = language;
    profile::save(&app.root, &s).map_err(io_problem)?;
    *lock(&app.session) = None;
    Ok(s)
}

#[tauri::command]
fn set_provider(app: State<App>, provider: Provider) -> Result<(), Problem> {
    let mut s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    s.provider = provider;
    profile::save(&app.root, &s).map_err(io_problem)
}

// ---------- asking ----------

#[derive(Serialize, Clone)]
#[serde(tag = "kind")]
enum Stream {
    Progress { text: String },
}

#[derive(Serialize)]
struct Answer {
    text: Option<String>,
    usage: Option<companion_core::adapter::Usage>,
    saved: Option<String>,
    /// True when the answer stopped part way (Stop, plan limit, timeout).
    incomplete: bool,
    problem: Option<Problem>,
}

#[tauri::command]
async fn ask(window: Window, app: State<'_, App>, question: String) -> Result<Answer, Problem> {
    let Some(_guard) = app.lock.try_start() else {
        return Err(problem(Code::AiBusy));
    };
    let s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    let chart = s.current_chart().cloned().ok_or_else(|| problem(Code::FileNoData))?;
    let root = app.root.join(&chart.folder);
    let version = workspace::current(&root).ok_or_else(|| problem(Code::FileNoData))?;
    let dir = root.join("versions").join(&version);
    let key = SessionKey { provider: s.provider, folder: chart.folder.clone(), version: version.clone(), mode: chart.mode };
    let resume = lock(&app.session).clone().filter(|(k, _)| *k == key).map(|(_, id)| id);
    let cancel = Arc::new(AtomicBool::new(false));
    *lock(&app.cancel) = cancel.clone();
    let program = found(&app, s.provider).map(|p| p.to_string_lossy().to_string());
    let servers = lock(&app.codex_servers).clone();
    let now = profile::now();
    let birth_line = if chart.mode == Mode::Free { profile::load_birth(&root).map(|b| b.line()) } else { None };
    let vault = vault_of(&app, &s);
    // Life notes + memory of earlier readings, capped (plan S1-1, E3).
    let context = saver::context_for_prompt(&vault);
    // "/name …" naming an installed skill runs it; the skill name must open the message.
    let installed = skills::installed(&app.home, s.provider);
    let route = skills::route(&question, &installed);
    let use_skills = matches!(route, skills::Route::Skill { .. });
    let prompt = match &route {
        skills::Route::Skill { name, rest } => {
            let ctx = runner::prompt_with(&now.date, &[birth_line.as_deref().unwrap_or(""), context.as_deref().unwrap_or("")], "(see the request above)");
            format!("{}\n\n{ctx}", skills::skill_message(s.provider, name, rest))
        }
        skills::Route::Plain => runner::prompt_with(&now.date, &[birth_line.as_deref().unwrap_or(""), context.as_deref().unwrap_or("")], &question),
    };
    let started = std::time::Instant::now();
    let (provider, mode) = (s.provider, chart.mode);
    let w = window.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        let go = |resume: Option<&str>| {
            runner::run(
                runner::Ask { provider, mode, dir: &dir, prompt: &prompt, resume, timeout: ANSWER_TIMEOUT, cancel: cancel.clone(), program: program.as_deref(), codex_servers: &servers, skills: use_skills },
                |e| {
                    if let Event::Progress(t) = e {
                        let _ = w.emit("answer", Stream::Progress { text: t.clone() });
                    }
                },
            )
        };
        let first = go(resume.as_deref());
        // A follow-up that fails before answering is asked once more as a fresh session
        // (memory carries the context); Stop, plan limits and timeouts are not retried (plan EN-2).
        let retry = resume.is_some() && first.partial.is_none() && matches!(first.result, Event::Failed { code: companion_core::adapter::FailCode::Other, .. });
        if retry { go(None) } else { first }
    })
    .await
    .map_err(|_| problem(Code::AiFailed))?;
    if let Some(id) = out.session.clone() {
        *lock(&app.session) = Some((key, id));
    }
    let ai = match s.provider { Provider::Claude => "claude", Provider::Codex => "codex" };
    let stamp = format!("{} {}", now.stamp, now.zone);
    // One log line per answer: no question, answer or chart text (plan S8-8).
    let (result, tokens) = match &out.result {
        Event::Done { usage, .. } => ("ok".to_string(), Some((usage.input_tokens + usage.cached_input_tokens, usage.output_tokens))),
        Event::Failed { code, .. } => (setup::from_fail(*code).anchor().to_string(), None),
        _ => ("ai-failed".to_string(), None),
    };
    let cli_version = lock(&app.seen).clone().and_then(|v| match s.provider { Provider::Claude => v.claude, Provider::Codex => v.codex });
    let _ = log::append(&app.root, &log::Run { at: now.stamp.clone(), ai: ai.into(), cli_version, mode: format!("{:?}{}", chart.mode, if use_skills { "+skill" } else { "" }).to_lowercase(), result, ms: started.elapsed().as_millis() as u64, tokens_in: tokens.map(|t| t.0), tokens_out: tokens.map(|t| t.1) }, &now.date);
    match out.result {
        Event::Done { text, usage } => {
            // The answer is shown even if saving fails (plan OV-A).
            let saved = saver::save(&vault, &stamp, &question, &text, ai, &version, Some(&usage), true);
            let _ = saver::rebuild_memory(&vault, &version);
            Ok(match saved {
                Ok(p) => Answer { text: Some(text), usage: Some(usage), saved: Some(p.path.to_string_lossy().into()), incomplete: false, problem: None },
                Err(e) => Answer { text: Some(text), usage: Some(usage), saved: None, incomplete: false, problem: Some(io_problem(e)) },
            })
        }
        Event::Failed { code, detail } => {
            let mut p = problem(setup::from_fail(code));
            if p.code == Code::AiUsageLimit {
                p.detail = setup::reset_hint(&detail);
            }
            // What already arrived is kept, marked incomplete, and left out of memory (plan S2-4).
            let saved = out.partial.as_deref().and_then(|t| saver::save(&vault, &stamp, &question, t, ai, &version, None, false).ok());
            Ok(Answer { text: out.partial, usage: None, saved: saved.map(|p| p.path.to_string_lossy().into()), incomplete: true, problem: Some(p) })
        }
        _ => Ok(Answer { text: None, usage: None, saved: None, incomplete: true, problem: Some(problem(Code::AiFailed)) }),
    }
}

/// Runs the tool's own login or update command in the background (login finishes in the browser),
/// or returns the page to open for Install / Get Obsidian / Open in Obsidian.
#[tauri::command]
fn fix(app: State<App>, provider: Option<Provider>, action: setup::Action) -> Result<Option<String>, Problem> {
    match action {
        setup::Action::GetObsidian => return Ok(Some(setup::OBSIDIAN_DOWNLOAD.into())),
        setup::Action::OpenInObsidian => return Ok(obsidian_url(app)),
        _ => {}
    }
    let provider = provider.ok_or_else(|| problem(Code::AiNotInstalled))?;
    if action == setup::Action::Install {
        return Ok(Some(setup::install_page(provider).into()));
    }
    let bin = found(&app, provider).ok_or_else(|| problem(Code::AiNotInstalled))?;
    let args = setup::fix_args(provider, action).ok_or_else(|| problem(Code::AiFailed))?;
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map_err(|_| problem(Code::AiFailed))?;
    Ok(None)
}

// ---------- chart sync with the key inside the file (plan S1-2, S1-3) ----------

fn epoch() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Asks astrodai.com which files each order has; adds family charts and corrected files.
/// `force` skips the once-a-day limit (right after a keyed file is connected). Offline: no changes.
#[tauri::command]
async fn sync_charts(app: State<'_, App>, force: bool) -> Result<Vec<sync::Change>, Problem> {
    let Some(s) = profile::load(&app.root) else { return Ok(vec![]) };
    if !force && !sync::due(&app.root, epoch()) {
        return Ok(vec![]);
    }
    // PDFs already on this computer (e.g. the file just connected) are not converted again.
    let known: Vec<Vec<u8>> = s.charts.iter().filter_map(|c| {
        let r = app.root.join(&c.folder);
        fs::read(r.join("versions").join(workspace::current(&r)?).join("chart.pdf")).ok()
    }).collect();
    let mut downloads: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut pdfs: Vec<(String, Vec<u8>)> = Vec::new();
    for key in sync::keys(&app.root, &s) {
        let k = key.clone();
        let files = tauri::async_runtime::spawn_blocking(move || -> Option<Vec<(String, Vec<u8>)>> {
            let body = match ureq::post(sync::LICENCE_URL).timeout(Duration::from_secs(20)).send_json(serde_json::json!({ "key": k })) {
                Ok(r) => r.into_string().ok()?,
                Err(_) => return None,
            };
            let sync::Reply::Files(list) = sync::parse_reply(&body)? else { return None };
            list.into_iter()
                .map(|f| {
                    let mut bytes = Vec::new();
                    std::io::Read::read_to_end(&mut ureq::get(&f.url).timeout(Duration::from_secs(120)).call().ok()?.into_reader(), &mut bytes).ok()?;
                    Some((f.label, bytes))
                })
                .collect()
        })
        .await
        .ok()
        .flatten();
        let Some(files) = files else { continue };
        // PDFs (what buyers receive) are converted here; anything unreadable is skipped, not fatal.
        let texts: Vec<(String, String)> = files
            .into_iter()
            .filter(|(_, bytes)| !known.contains(bytes))
            .filter_map(|(label, bytes)| {
                let text = sync::to_text(&bytes).ok()?;
                if bytes.starts_with(b"%PDF") {
                    pdfs.push((text.clone(), bytes));
                }
                Some((label, text))
            })
            .collect();
        downloads.push((key, texts));
    }
    // Settings are read again now, after the downloads (review finding 2).
    let changes = sync::apply_fresh(&app.root, &downloads).map_err(|e| match e {
        workspace::BuildError::File(f) => problem(setup::from_file(&f)),
        workspace::BuildError::Io(io) => io_problem(io),
    })?;
    for c in &changes {
        let folder = match c { sync::Change::Added { folder, .. } | sync::Change::Corrected { folder, .. } => folder };
        if let Some((_, bytes)) = pdfs.iter().find(|(t, _)| profile::chart_folder(t).ok().as_deref() == Some(folder.as_str())) {
            let _ = workspace::attach_pdf(&app.root.join(folder), bytes);
        }
    }
    let _ = sync::mark_checked(&app.root, epoch());
    if !changes.is_empty() {
        *lock(&app.session) = None;
    }
    Ok(changes)
}

// ---------- home: Today + timeline from the file (plan E1, E2, DS-2) ----------

#[derive(Serialize)]
struct Home {
    today: timing::Today,
    /// The Today note as Markdown (also written to vault/Today.md once a day).
    note: String,
    mains: Vec<timing::Period>,
    /// Sub-periods of the running main period.
    subs: Vec<timing::Period>,
}

#[tauri::command]
fn home_screen(app: State<App>) -> Option<Home> {
    let s = profile::load(&app.root)?;
    let chart = s.current_chart()?;
    if chart.mode != Mode::Licensed {
        return None;
    }
    let root = app.root.join(&chart.folder);
    let text = fs::read_to_string(root.join("versions").join(workspace::current(&root)?).join("chart.md")).ok()?;
    let all = timing::periods(&text);
    if all.is_empty() {
        return None;
    }
    let date = profile::now().date;
    let today = timing::today(&all, &date);
    let note = timing::today_note(&today);
    let vault = vault_of(&app, &s);
    let _ = fs::create_dir_all(&vault);
    let path = vault.join("Today.md");
    if !fs::read_to_string(&path).map(|t| t.starts_with(&note.lines().next().unwrap_or("").to_string())).unwrap_or(false) {
        let _ = fs::write(&path, &note);
    }
    let main_lord = today.main.as_ref().map(|m| m.lords.clone());
    let subs = all.iter().filter(|p| p.level() == 2 && Some(&p.lords[..1].to_vec()) == main_lord.as_ref()).cloned().collect();
    let mains = all.iter().filter(|p| p.level() == 1).cloned().collect();
    Some(Home { today, note, mains, subs })
}

// ---------- "/" commands: chart shortcuts + installed skills ----------

#[derive(Serialize)]
struct Commands {
    shortcuts: Vec<skills::Command>,
    skills: Vec<skills::Command>,
}

#[tauri::command]
fn commands(app: State<App>) -> Commands {
    let Some(s) = profile::load(&app.root) else { return Commands { shortcuts: vec![], skills: vec![] } };
    let shortcuts = s
        .current_chart()
        .filter(|c| c.mode == Mode::Licensed)
        .and_then(|c| {
            let root = app.root.join(&c.folder);
            fs::read_to_string(root.join("versions").join(workspace::current(&root)?).join("head.md")).ok()
        })
        .map(|t| skills::shortcuts(&t))
        .unwrap_or_default();
    Commands { shortcuts, skills: skills::installed(&app.home, s.provider) }
}

/// The last check's versions; checks once if the app hasn't yet.
async fn seen(app: State<'_, App>) -> Result<Seen, ()> {
    if let Some(v) = lock(&app.seen).clone() {
        return Ok(v);
    }
    let a = app.clone();
    status(a).await?;
    lock(&app.seen).clone().ok_or(())
}

/// "Copy diagnostics" (plan S8-8): versions, chart count and recent run codes only.
#[tauri::command]
async fn diagnostics(app: State<'_, App>) -> Result<String, ()> {
    let charts = profile::load(&app.root).map(|s| s.charts.len()).unwrap_or(0);
    let runs = log::read(&app.root);
    let v = seen(app).await?;
    Ok(log::diagnostics(env!("CARGO_PKG_VERSION"), std::env::consts::OS, v.claude.as_deref(), v.codex.as_deref(), Some(v.obsidian_installed), charts, &runs))
}

/// Saves a share card (PNG made on screen) into Documents/Astrodai/Shared and returns its path (plan E4).
#[tauri::command]
fn save_share(app: State<App>, name: String, png_base64: String) -> Result<String, Problem> {
    use std::io::Write;
    let bytes = decode_base64(&png_base64).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err(problem(Code::WorkspaceNotWritable));
    }
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '-' }).take(80).collect();
    let stem = safe.trim();
    let stem = if stem.is_empty() { "reading" } else { stem };
    let dir = app.root.join("Shared");
    fs::create_dir_all(&dir).map_err(io_problem)?;
    let path = dir.join(format!("{stem}.png"));
    fs::File::create(&path).and_then(|mut f| f.write_all(&bytes)).map_err(io_problem)?;
    Ok(path.to_string_lossy().into())
}

fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let table = |c: u8| -> Option<u32> {
        Some(match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None } as u32)
    };
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= table(*c)? << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..chunk.len().saturating_sub(1)]);
    }
    Some(out)
}

// ---------- life notes (plan E3) ----------

#[tauri::command]
fn add_life_note(app: State<App>, text: String) -> Result<Vec<String>, Problem> {
    let s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    let vault = vault_of(&app, &s);
    saver::add_life_note(&vault, &profile::now().date, &text).map_err(io_problem)?;
    Ok(saver::life_notes(&vault))
}

#[tauri::command]
fn life_notes(app: State<App>) -> Vec<String> {
    profile::load(&app.root).map(|s| saver::life_notes(&vault_of(&app, &s))).unwrap_or_default()
}

// ---------- Setup screen: install what's missing (owner: Obsidian required) ----------

#[derive(Serialize, Clone)]
struct InstallLine {
    tool: install::Tool,
    line: String,
}

/// The command the Setup screen shows before Install is pressed.
#[tauri::command]
fn install_recipe(tool: install::Tool) -> String {
    install::recipe(tool, windows()).shown
}

/// Runs one fixed installer, streaming its output as "install" events.
#[tauri::command]
async fn install_tool(window: Window, app: State<'_, App>, tool: install::Tool) -> Result<install::Outcome, ()> {
    let cancel = Arc::new(AtomicBool::new(false));
    *lock(&app.install_cancel) = cancel.clone();
    let recipe = install::recipe(tool, windows());
    let out = tauri::async_runtime::spawn_blocking(move || {
        install::run(&recipe, cancel, install::INSTALL_TIMEOUT, |l| {
            let _ = window.emit("install", InstallLine { tool, line: l.to_string() });
        })
    })
    .await
    .map_err(|_| ())?;
    // The next check looks again (new tool versions, Obsidian present).
    *lock(&app.seen) = None;
    Ok(out)
}

#[tauri::command]
fn stop_install(app: State<App>) {
    lock(&app.install_cancel).store(true, Ordering::Relaxed);
}

#[tauri::command]
fn stop(app: State<App>) {
    lock(&app.cancel).store(true, Ordering::Relaxed);
}

// ---------- readings, Obsidian, help ----------

#[derive(Serialize)]
struct Reading {
    file: String,
    text: String,
}

#[tauri::command]
fn readings(app: State<App>) -> Vec<Reading> {
    let Some(s) = profile::load(&app.root) else { return vec![] };
    let dir = vault_of(&app, &s).join("Readings");
    let mut out: Vec<Reading> = fs::read_dir(dir)
        .map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".md")).filter_map(|e| Some(Reading { file: e.file_name().to_string_lossy().into(), text: fs::read_to_string(e.path()).ok()? })).collect())
        .unwrap_or_default();
    out.sort_by(|a, b| b.file.cmp(&a.file));
    out
}

#[tauri::command]
fn obsidian_url(app: State<App>) -> Option<String> {
    let s = profile::load(&app.root)?;
    Some(setup::obsidian_open_url(&vault_root_of(&app, &s)))
}

fn ensure_starter_notes(app: &App, s: &Settings, vault: &PathBuf) -> Result<(), Problem> {
    fs::create_dir_all(vault.join("Readings")).map_err(io_problem)?;
    if let Some(chart) = s.current_chart() {
        if chart.mode == Mode::Free {
            let note = vault.join("Birth details.md");
            if !note.exists() {
                if let Some(b) = profile::load_birth(&app.root.join(&chart.folder)) {
                    let time = if b.time.trim().is_empty() { "Not known (12:00 used)".to_string() } else { b.time.trim().to_string() };
                    let name_line = if b.name.trim().is_empty() { String::new() } else { format!("- **Name:** {}\n", b.name.trim()) };
                    let body = format!(
                        "# {} — Birth details (Free mode)\n\n{}- **Date:** {}\n- **Time:** {}\n- **Town:** {}\n\nSaved readings appear in `Readings/` and your dated notes live in `Life notes.md`.\n",
                        chart.label, name_line, b.date.trim(), time, b.town.trim()
                    );
                    let _ = fs::write(&note, body);
                }
            }
        }
    }
    Ok(())
}

/// Opens the current chart's Obsidian vault directly from Rust, creating a starter note for free
/// charts so the vault is never empty when opened.
#[tauri::command]
fn open_obsidian(handle: tauri::AppHandle, app: State<App>) -> Result<(), Problem> {
    use tauri_plugin_opener::OpenerExt;
    let s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    let vault = vault_of(&app, &s);
    ensure_starter_notes(&app, &s, &vault)?;
    let url = setup::obsidian_open_url(&vault_root_of(&app, &s));
    if handle.opener().open_url(&url, None::<&str>).is_ok() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if Command::new("open").arg(&url).status().map(|st| st.success()).unwrap_or(false) {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    if Command::new("cmd").args(["/c", "start", "", &url]).status().map(|st| st.success()).unwrap_or(false) {
        return Ok(());
    }
    Err(problem(Code::ObsidianNotInstalled))
}

fn copy_vault_contents(from: &PathBuf, to: &PathBuf) {
    if from == to || !from.exists() {
        return;
    }
    let _ = fs::create_dir_all(to.join("Readings"));
    for name in ["Life notes.md", "Memory.md", "Today.md", "Birth details.md"] {
        let src = from.join(name);
        let dst = to.join(name);
        if src.is_file() && !dst.exists() {
            let _ = fs::copy(&src, &dst);
        }
    }
    if let Ok(entries) = fs::read_dir(from.join("Readings")) {
        for e in entries.flatten() {
            let src = e.path();
            let dst = to.join("Readings").join(e.file_name());
            if src.is_file() && !dst.exists() {
                let _ = fs::copy(&src, &dst);
            }
        }
    }
}

#[tauri::command]
fn set_obsidian_vault(app: State<App>, path: Option<String>, create: bool) -> Result<Settings, Problem> {
    let mut s = profile::load(&app.root).ok_or_else(|| problem(Code::WorkspaceNotWritable))?;
    let old_vault = vault_of(&app, &s);
    let next_path = path.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    if let Some(base) = next_path.as_deref() {
        let root = PathBuf::from(base);
        if create {
            fs::create_dir_all(&root).map_err(io_problem)?;
            let welcome = root.join("Welcome.md");
            if !welcome.exists() {
                let _ = fs::write(&welcome, "# Astrodai Vault\n\nYour chart readings, life notes, and daily timelines live in `Astrodai/`.\n");
            }
        } else if !root.is_dir() {
            return Err(problem(Code::WorkspaceNotWritable));
        }
    }
    s.vault_path = next_path;
    profile::save(&app.root, &s).map_err(io_problem)?;
    let vault = vault_of(&app, &s);
    copy_vault_contents(&old_vault, &vault);
    ensure_starter_notes(&app, &s, &vault)?;
    Ok(s)
}

#[tauri::command]
async fn pick_obsidian_folder() -> Result<Option<String>, Problem> {
    #[cfg(target_os = "macos")]
    {
        let out = tauri::async_runtime::spawn_blocking(|| {
            Command::new("osascript")
                .args(["-e", "POSIX path of (choose folder with prompt \"Choose an Obsidian vault folder\")"])
                .output()
        })
        .await
        .map_err(|_| problem(Code::WorkspaceNotWritable))?
        .map_err(io_problem)?;
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().trim_end_matches('/').to_string();
            return Ok((!p.is_empty()).then_some(p));
        }
        return Ok(None);
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'Choose an Obsidian vault folder'; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.SelectedPath }";
        let out = tauri::async_runtime::spawn_blocking(move || {
            Command::new("powershell").args(["-NoProfile", "-Command", script]).output()
        })
        .await
        .map_err(|_| problem(Code::WorkspaceNotWritable))?
        .map_err(io_problem)?;
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().trim_end_matches(['\\', '/']).to_string();
            return Ok((!p.is_empty()).then_some(p));
        }
        return Ok(None);
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let out = tauri::async_runtime::spawn_blocking(|| {
            Command::new("zenity").args(["--file-selection", "--directory", "--title=Choose an Obsidian vault folder"]).output()
                .or_else(|_| Command::new("kdialog").args(["--getexistingdirectory", "."]).output())
        })
        .await
        .map_err(|_| problem(Code::WorkspaceNotWritable))?
        .map_err(io_problem)?;
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().trim_end_matches('/').to_string();
            return Ok((!p.is_empty()).then_some(p));
        }
        Ok(None)
    }
}

// ---------- DIY sandboxed widgets (~/Documents/Astrodai/diy) ----------

#[derive(Serialize)]
struct DiyWidget {
    file: String,
    title: String,
    html: String,
}

fn diy_dir(app: &App) -> PathBuf {
    app.root.join("diy")
}

fn read_diy_widgets(dir: &PathBuf) -> Vec<DiyWidget> {
    let mut out: Vec<DiyWidget> = fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".html"))
                .filter_map(|e| {
                    let file = e.file_name().to_string_lossy().to_string();
                    let html = fs::read_to_string(e.path()).ok()?;
                    let title = file.trim_end_matches(".html").replace('-', " ");
                    Some(DiyWidget { file, title, html })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.file.cmp(&b.file));
    out
}

#[tauri::command]
fn diy_list(app: State<App>) -> Vec<DiyWidget> {
    let dir = diy_dir(&app);
    let _ = fs::create_dir_all(&dir);
    read_diy_widgets(&dir)
}

const WIDGET_BRIDGE: &str = r#"<script>
(function(){
  var file = location.pathname.replace(/^\/+/, '');
  window.ASTRODAI = window.ASTRODAI || {};
  window.ASTRODAI_API = {
    copy: function(text){ parent.postMessage({ type: 'astrodai:clipboard', text: String(text || '') }, '*'); return Promise.resolve(); },
    saveState: function(value){ parent.postMessage({ type: 'astrodai:storage:set', file: file, value: value }, '*'); },
    ask: function(question){ parent.postMessage({ type: 'astrodai:ask', question: String(question || '') }, '*'); }
  };
  window.addEventListener('message', function(e){
    if (e.data && e.data.type === 'astrodai:init') {
      window.ASTRODAI = e.data.ctx || {};
      window.ASTRODAI_STATE = e.data.state || null;
      window.dispatchEvent(new CustomEvent('astrodai:ready', { detail: window.ASTRODAI }));
    }
  });
  window.addEventListener('error', function(e){
    parent.postMessage({ type: 'astrodai:error', file: file, message: e.message || 'Widget script error' }, '*');
  });
  window.addEventListener('load', function(){
    parent.postMessage({ type: 'astrodai:resize', file: file, height: document.documentElement.scrollHeight }, '*');
  });
})();
</script>"#;

fn with_widget_bridge(html: &str) -> String {
    if let Some(i) = html.to_ascii_lowercase().find("<head>") {
        let mut out = String::with_capacity(html.len() + WIDGET_BRIDGE.len() + 1);
        out.push_str(&html[..i + 6]);
        out.push_str(WIDGET_BRIDGE);
        out.push_str(&html[i + 6..]);
        out
    } else {
        format!("<!doctype html><html><head><meta charset=\"utf-8\">{WIDGET_BRIDGE}</head><body>{html}</body></html>")
    }
}
fn strip_code_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest.find('\n').map(|i| &rest[i + 1..]).unwrap_or(rest);
        if let Some(end) = after_lang.rfind("```") {
            return after_lang[..end].trim().to_string();
        }
    }
    trimmed.to_string()
}

#[tauri::command]
fn diy_save(app: State<App>, name: String, html: String) -> Result<Vec<DiyWidget>, Problem> {
    let dir = diy_dir(&app);
    fs::create_dir_all(&dir).map_err(io_problem)?;
    let slug: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(50)
        .collect();
    let base = if slug.is_empty() { "widget".to_string() } else { slug };
    let mut candidate = format!("{base}.html");
    let mut n = 2u32;
    while dir.join(&candidate).exists() {
        candidate = format!("{base}-{n}.html");
        n += 1;
    }
    fs::write(dir.join(&candidate), strip_code_fences(&html)).map_err(io_problem)?;
    Ok(read_diy_widgets(&dir))
}

#[tauri::command]
fn diy_remove(app: State<App>, file: String) -> Result<Vec<DiyWidget>, Problem> {
    let dir = diy_dir(&app);
    let safe = PathBuf::from(&file).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if safe.ends_with(".html") {
        let p = dir.join(&safe);
        if p.exists() {
            fs::remove_file(p).map_err(io_problem)?;
        }
    }
    Ok(read_diy_widgets(&dir))
}

#[tauri::command]
fn diy_folder(app: State<App>) -> Result<String, Problem> {
    let dir = diy_dir(&app);
    fs::create_dir_all(&dir).map_err(io_problem)?;
    Ok(dir.to_string_lossy().into())
}

#[derive(Serialize)]
struct Help {
    prompt: String,
    claude: String,
    chatgpt: String,
}

#[tauri::command]
async fn help(app: State<'_, App>, code: Code, step: String) -> Result<Help, ()> {
    let v = seen(app).await?;
    let d = Diagnostics { app_version: env!("CARGO_PKG_VERSION").into(), os: std::env::consts::OS.into(), step, claude: v.claude, codex: v.codex, obsidian_installed: Some(v.obsidian_installed) };
    let prompt = setup::help_prompt(code, &d);
    let links = setup::help_links(&prompt);
    Ok(Help { prompt, claude: links.claude, chatgpt: links.chatgpt })
}

fn main() {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    // A Dock- or Start-launched app gets a short PATH; the AI tools need theirs (node for npm installs).
    let mut path = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ';' } else { ':' };
    for d in setup::known_dirs(&home, cfg!(windows)).into_iter().chain(extra_windows_dirs()) {
        let s = d.to_string_lossy();
        if !path.split(sep).any(|p| p.trim().trim_matches('"').eq_ignore_ascii_case(&s)) {
            if !path.is_empty() && !path.ends_with(sep) {
                path.push(sep);
            }
            path.push_str(&s);
        }
    }
    std::env::set_var("PATH", path);
    let root = home.join("Documents").join("Astrodai");
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("astrodai-widget", |ctx, req| {
            let app = ctx.app_handle().state::<App>();
            let raw_name = percent_encoding::percent_decode_str(req.uri().path().trim_start_matches('/')).decode_utf8_lossy().to_string();
            let safe = PathBuf::from(&raw_name).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let body = if safe.ends_with(".html") {
                fs::read_to_string(diy_dir(&app).join(&safe))
                    .map(|h| with_widget_bridge(&h))
                    .unwrap_or_else(|_| "<!doctype html><html><body>Widget not found</body></html>".into())
            } else {
                "<!doctype html><html><body>Invalid widget</body></html>".into()
            };
            tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; connect-src 'none';")
                .body(body.into_bytes())
                .unwrap()
        })
        .manage(App {
            root,
            home,
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            session: Mutex::new(None),
            lock: AnswerLock::default(),
            codex_servers: Mutex::new(Vec::new()),
            seen: Mutex::new(None),
            install_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
        })
        .invoke_handler(tauri::generate_handler![status, continue_free, add_person, update_birth, switch_chart, rename_chart, remove_chart, set_language, import_file, set_provider, install_recipe, install_tool, stop_install, ask, fix, stop, sync_charts, add_life_note, life_notes, home_screen, commands, diagnostics, save_share, readings, obsidian_url, open_obsidian, set_obsidian_vault, pick_obsidian_folder, diy_list, diy_save, diy_remove, diy_folder, help])
        .build(tauri::generate_context!())
        .expect("error while running Astrodai Companion")
        .run(|handle, event| {
            // Quitting mid-answer stops the AI tool too; it runs in its own process group, so it
            // would otherwise keep going and use the person's plan (review finding 4).
            if let tauri::RunEvent::ExitRequested { .. } = event {
                let app = handle.state::<App>();
                lock(&app.install_cancel).store(true, Ordering::Relaxed);
                if app.lock.busy() {
                    lock(&app.cancel).store(true, Ordering::Relaxed);
                    let until = std::time::Instant::now() + Duration::from_secs(3);
                    while app.lock.busy() && std::time::Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });
}

#[cfg(test)]
mod diy_tests {
    use super::*;

    #[test]
    fn bridge_goes_inside_head_even_after_non_ascii_text() {
        let html = "<!-- İstanbul ünïcode --><html><HEAD><title>x</title></head><body>hi</body></html>";
        let out = with_widget_bridge(html);
        let head = out.find("<HEAD>").unwrap();
        assert!(out[head + 6..].starts_with(WIDGET_BRIDGE));
        assert!(out.ends_with("<body>hi</body></html>"));
    }

    #[test]
    fn bridge_wraps_a_fragment_without_head() {
        let out = with_widget_bridge("<div>hi</div>");
        assert!(out.contains(WIDGET_BRIDGE));
        assert!(out.ends_with("<body><div>hi</div></body></html>"));
    }

    #[test]
    fn code_fences_from_the_ai_are_removed() {
        assert_eq!(strip_code_fences("```html\n<p>x</p>\n```"), "<p>x</p>");
        assert_eq!(strip_code_fences("  <p>x</p>  "), "<p>x</p>");
    }
}
