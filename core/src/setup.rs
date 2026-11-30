//! Setup checks and the error catalogue (plan P3, OV-3, owner 25 Nov: "every error
//! the user can hit after installing, and let Claude or ChatGPT help fix it").
//!
//! ```text
//! check_ai ──▶ find binary (PATH + known folders: a Mac app opened from the Dock
//!              or a Windows app from Start does not get the shell PATH) ─▶ version ─▶ login status
//! check_obsidian ──▶ installed? ─▶ vault registered in obsidian.json?
//! any error ──▶ Problem { code, what, why, fix, anchor }
//!            ──▶ help_prompt(problem, diagnostics) ──▶ "Ask Claude" / "Ask ChatGPT" links
//!                                                  └─▶ or the user's other installed CLI
//! ```
//! Diagnostics are an allowlist: versions, OS, error code, step. Never prompts,
//! chart text, keys or the user's home folder name.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::adapter::{FailCode, Provider};
use crate::chartfile::FileError;

pub const HELP_BASE: &str = "https://astrodai.com/help/companion#";

/// Oldest CLI versions verified against the companion's flags and JSON stream.
pub const MIN_CLAUDE: (u32, u32, u32) = (2, 1, 0);
pub const MIN_CODEX: (u32, u32, u32) = (0, 150, 0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    // AI tool
    AiNotInstalled,
    AiNotFoundByApp,
    AiTooOld,
    AiNotLoggedIn,
    AiUsageLimit,
    AiTimedOut,
    AiStopped,
    AiEmptyAnswer,
    AiFailed,
    AiBusy,
    // free mode
    FreeLimitReached,
    FreeServiceUnreachable,
    BirthDetailsInvalid,
    // Obsidian
    ObsidianNotInstalled,
    ObsidianVaultNotOpened,
    // chart file
    FileNotAstrodai,
    FileNewerFormat,
    FileNoData,
    // install and storage
    InstallNotVerified,
    InstallDownloadFailed,
    UpdateFailed,
    WorkspaceNotWritable,
    DiskFull,
}

pub const ALL: &[Code] = &[
    Code::AiNotInstalled, Code::AiNotFoundByApp, Code::AiTooOld, Code::AiNotLoggedIn, Code::AiUsageLimit, Code::AiTimedOut,
    Code::AiStopped, Code::AiEmptyAnswer, Code::AiFailed, Code::AiBusy, Code::FreeLimitReached, Code::FreeServiceUnreachable, Code::BirthDetailsInvalid,
    Code::ObsidianNotInstalled, Code::ObsidianVaultNotOpened, Code::FileNotAstrodai, Code::FileNewerFormat, Code::FileNoData,
    Code::InstallNotVerified, Code::InstallDownloadFailed, Code::UpdateFailed, Code::WorkspaceNotWritable, Code::DiskFull,
];

/// English wording. Hindi lives in the app's strings file under the same `anchor` key.
pub struct Text {
    pub what: &'static str,
    pub why: &'static str,
    pub fix: &'static str,
}

impl Code {
    pub fn anchor(self) -> &'static str {
        match self {
            Code::AiNotInstalled => "ai-not-installed",
            Code::AiNotFoundByApp => "ai-not-found-by-app",
            Code::AiTooOld => "ai-too-old",
            Code::AiNotLoggedIn => "ai-not-logged-in",
            Code::AiUsageLimit => "ai-usage-limit",
            Code::AiTimedOut => "ai-timed-out",
            Code::AiStopped => "ai-stopped",
            Code::AiEmptyAnswer => "ai-empty-answer",
            Code::AiFailed => "ai-failed",
            Code::AiBusy => "ai-busy",
            Code::FreeLimitReached => "free-limit-reached",
            Code::FreeServiceUnreachable => "free-service-unreachable",
            Code::BirthDetailsInvalid => "free-birth-details",
            Code::ObsidianNotInstalled => "obsidian-not-installed",
            Code::ObsidianVaultNotOpened => "obsidian-vault-not-opened",
            Code::FileNotAstrodai => "file-not-astrodai",
            Code::FileNewerFormat => "file-newer-format",
            Code::FileNoData => "file-no-data",
            Code::InstallNotVerified => "install-not-verified",
            Code::InstallDownloadFailed => "install-download-failed",
            Code::UpdateFailed => "update-failed",
            Code::WorkspaceNotWritable => "workspace-not-writable",
            Code::DiskFull => "disk-full",
        }
    }

    pub fn help_url(self) -> String {
        format!("{HELP_BASE}{}", self.anchor())
    }

    pub fn text(self) -> Text {
        let t = |what, why, fix| Text { what, why, fix };
        match self {
            Code::AiNotInstalled => t("Your AI tool isn't installed on this computer.", "The app runs your own Claude Code or Codex in the background, so one of them has to be installed.", "Press Install. The app runs the official installer, shows every step, then checks again. Or ask Claude or ChatGPT to walk you through it."),
            Code::AiNotFoundByApp => t("Your AI tool is installed, but the app can't find it.", "Apps opened from the Dock or Start menu don't see the folders your terminal uses.", "Press Install to reinstall it where the app looks, then it checks again. Or ask Claude or ChatGPT where it was installed."),
            Code::AiTooOld => t("Your AI tool is older than this app supports.", "Older versions answer in a different format.", "Press Update. It runs the tool's own update command; then press Check again."),
            Code::AiNotLoggedIn => t("Your AI tool isn't logged in.", "The app uses your own subscription, so the tool must be logged in to your account.", "Press Log in and finish in your browser, then press Check again. The app never sees your password."),
            Code::AiUsageLimit => t("Your AI plan's limit is reached for now.", "Claude and ChatGPT plans allow a number of messages every few hours.", "Wait until the time shown, or switch to your other AI if you have one."),
            Code::AiTimedOut => t("The AI took too long to answer.", "Large questions or a slow connection can stall a reply.", "Ask again, or ask about one area at a time."),
            Code::AiStopped => t("You stopped this answer.", "The part that arrived is kept and marked incomplete.", "Ask again when you're ready."),
            Code::AiEmptyAnswer => t("The AI finished without an answer.", "This sometimes happens when a reply is cut off.", "Ask again. If it keeps happening, copy the diagnostics for support."),
            Code::AiFailed => t("The AI stopped with an error.", "Something went wrong inside the AI tool.", "Ask again. If it repeats, update the tool from the setup window."),
            Code::AiBusy => t("An answer is already on its way.", "The app answers one question at a time, so answers don't mix.", "Wait for this answer, or press Stop and ask again."),
            Code::FreeLimitReached => t("The free answers for this birth date and town are used up for now.", "Free mode allows 3 answers every 7 days for each birth date and town.", "Try again after the date shown, or connect the chart file from a Complete File order."),
            Code::BirthDetailsInvalid => t("Those birth details don't look right.", "Free answers need a real date, a time like 09:30 (or 'not sure'), and the town of birth.", "Check the highlighted field and try again."),
            Code::FreeServiceUnreachable => t("The app can't reach Astrodai's free service.", "The connection dropped or the service is busy.", "Check your internet connection and ask again in a minute."),
            Code::ObsidianNotInstalled => t("Obsidian isn't installed.", "Your readings and notes are kept as an Obsidian vault.", "Press Install. The app downloads Obsidian from its official releases, checks its signature, then checks again."),
            Code::ObsidianVaultNotOpened => t("Obsidian doesn't know about your Astrodai vault yet.", "Obsidian lists only vaults it has opened before.", "Press Open in Obsidian once. After that it appears in Obsidian's vault list."),
            Code::FileNotAstrodai => t("This isn't an Astrodai chart file.", "Full mode reads the chart PDF (or .md) from your Astrodai delivery email or reading page.", "Choose the PDF from your delivery email, or download it again from your reading page."),
            Code::FileNewerFormat => t("This chart file is newer than this app.", "Astrodai changed the file's layout after this version of the app.", "Update the app, then open the file again."),
            Code::FileNoData => t("This chart file has no chart data in it.", "The file may be cut short or edited.", "Download the file again from your reading page or delivery email."),
            Code::InstallNotVerified => t("This download couldn't be verified, so nothing was installed.", "The file didn't match Astrodai's signature. It may be damaged or not from Astrodai.", "Download again from astrodai.com/companion or the official store."),
            Code::InstallDownloadFailed => t("The download didn't finish.", "The connection dropped during the download.", "Check your connection and run the install again."),
            Code::UpdateFailed => t("The update didn't finish. Your current version is unchanged.", "The download or the switch-over failed.", "The app tries again next time it opens. You can keep using it meanwhile."),
            Code::WorkspaceNotWritable => t("The app can't save in your Astrodai folder.", "The folder is read-only, moved, or blocked by security software.", "Make sure your Documents folder is available and not blocked by security software, then try again."),
            Code::DiskFull => t("Your disk is full.", "Saving readings needs a little free space.", "Free up some space and ask again."),
        }
    }
}

/// The reset time from a plan-limit message ("You've hit your 5-hour limit · resets 10:10pm (Asia/Calcutta)" → "resets 10:10pm (Asia/Calcutta)").
/// Only this short piece of the AI's text is ever shown; anything else stays out.
pub fn reset_hint(detail: &str) -> Option<String> {
    let i = detail.to_lowercase().find("resets ")?;
    let hint: String = detail[i..].chars().take(60).collect();
    let hint = hint.lines().next()?.trim().to_string();
    (!hint.is_empty()).then_some(hint)
}

pub fn from_fail(code: FailCode) -> Code {
    match code {
        FailCode::NotInstalled => Code::AiNotInstalled,
        FailCode::NotLoggedIn => Code::AiNotLoggedIn,
        FailCode::UsageLimit => Code::AiUsageLimit,
        FailCode::Cancelled => Code::AiStopped,
        FailCode::TimedOut => Code::AiTimedOut,
        FailCode::Refused | FailCode::Other => Code::AiFailed,
    }
}

pub fn from_file(e: &FileError) -> Code {
    match e {
        FileError::NotAnAstrodaiFile => Code::FileNotAstrodai,
        FileError::UnsupportedFormat(_) => Code::FileNewerFormat,
        FileError::NoDataBlock => Code::FileNoData,
    }
}

pub fn from_io(e: &std::io::Error) -> Code {
    match e.kind() {
        std::io::ErrorKind::StorageFull => Code::DiskFull,
        _ => Code::WorkspaceNotWritable,
    }
}

// ---------- finding and checking the AI tool ----------

pub fn binary(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

/// Folders the installers use, searched after PATH. A Dock- or Start-launched app has a short PATH.
pub fn known_dirs(home: &Path, windows: bool) -> Vec<PathBuf> {
    if windows {
        vec![
            home.join(".local\\bin"),
            home.join("AppData\\Local\\Programs\\OpenAI\\Codex\\bin"),
            home.join("AppData\\Roaming\\npm"),
            home.join("AppData\\Local\\Programs\\claude"),
            home.join("AppData\\Local\\Microsoft\\WinGet\\Links"),
            home.join("AppData\\Local\\Microsoft\\WindowsApps"),
            home.join(".cargo\\bin"),
            home.join(".volta\\bin"),
            home.join(".bun\\bin"),
            home.join("scoop\\shims"),
            home.join("AppData\\Local\\Programs\\nodejs"),
            PathBuf::from("C:\\Program Files\\nodejs"),
        ]
    } else {
        vec![home.join(".local/bin"), home.join(".claude/local"), PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin"), home.join(".npm-global/bin"), home.join(".volta/bin"), home.join(".bun/bin")]
    }
}

pub fn find(provider: Provider, path_var: &str, home: &Path, windows: bool) -> Option<PathBuf> {
    let sep = if windows { ';' } else { ':' };
    let names: Vec<String> = if windows {
        vec![format!("{}.exe", binary(provider)), format!("{}.cmd", binary(provider)), format!("{}.bat", binary(provider))]
    } else {
        vec![binary(provider).into()]
    };
    path_var
        .split(sep)
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .chain(known_dirs(home, windows))
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// "2.1.331 (Claude Code)" or "codex-cli 0.167.0" → (2, 1, 331).
pub fn parse_version(out: &str) -> Option<(u32, u32, u32)> {
    out.split(|c: char| c.is_whitespace() || c == '(' || c == ')').find_map(|w| {
        let w = w.trim_start_matches('v');
        let mut it = w.split('.').map(|p| p.parse::<u32>());
        match (it.next(), it.next(), it.next()) {
            (Some(Ok(a)), Some(Ok(b)), Some(Ok(c))) => Some((a, b, c)),
            _ => None,
        }
    })
}

pub fn version_ok(provider: Provider, v: (u32, u32, u32)) -> bool {
    v >= match provider {
        Provider::Claude => MIN_CLAUDE,
        Provider::Codex => MIN_CODEX,
    }
}

/// What a button on a problem does. The fix sentences name exactly these buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Run the tool's own login; it finishes in the browser.
    LogIn,
    /// Run the tool's own update command.
    Update,
    /// Open the tool's official install page.
    Install,
    GetObsidian,
    OpenInObsidian,
}

impl Code {
    /// The button shown on this problem, if any (besides Ask Claude / Ask ChatGPT, always shown).
    pub fn action(self) -> Option<Action> {
        match self {
            Code::AiNotInstalled | Code::AiNotFoundByApp => Some(Action::Install),
            Code::AiTooOld => Some(Action::Update),
            Code::AiNotLoggedIn => Some(Action::LogIn),
            Code::ObsidianNotInstalled => Some(Action::GetObsidian),
            Code::ObsidianVaultNotOpened => Some(Action::OpenInObsidian),
            _ => None,
        }
    }
}

pub const OBSIDIAN_DOWNLOAD: &str = "https://obsidian.md/download";

pub fn install_page(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "https://docs.claude.com/en/docs/claude-code/setup",
        Provider::Codex => "https://developers.openai.com/codex/cli",
    }
}

/// The tool's own command for a fix button: login opens the browser, update updates in place.
pub fn fix_args(provider: Provider, action: Action) -> Option<&'static [&'static str]> {
    match (provider, action) {
        (Provider::Claude, Action::LogIn) => Some(&["auth", "login"]),
        (Provider::Codex, Action::LogIn) => Some(&["login"]),
        (Provider::Claude, Action::Update) => Some(&["update"]),
        (Provider::Codex, Action::Update) => Some(&["update"]),
        _ => None,
    }
}

/// Names from `codex mcp list --json`: every server the user has, from config or plugins.
/// Each one is switched off for the app's runs (adapter::command).
pub fn codex_mcp_names(json: &str) -> Vec<crate::adapter::McpServer> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .map(|a| {
            a.iter()
                .filter_map(|x| Some(crate::adapter::McpServer { name: x["name"].as_str()?.to_string(), http: x["transport"]["type"].as_str().map(|t| t != "stdio").unwrap_or(false) }))
                .collect()
        })
        .unwrap_or_default()
}

pub const CODEX_MCP_LIST: &[&str] = &["mcp", "list", "--json"];

/// Runs a quick check command (`--version`, login status, MCP list) with a time limit, so one
/// broken tool can never freeze the first screen (Codex review, 26 Nov 2026). None on timeout.
pub fn probe(bin: &Path, args: &[&str], timeout: std::time::Duration) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::runner::own_group(&mut cmd);
    crate::runner::no_window(&mut cmd);
    let mut child = cmd.spawn().ok()?;
    let guard = crate::runner::TreeGuard::attach(&child);
    let (mut out, mut err) = (child.stdout.take()?, child.stderr.take()?);
    let (tx_out, rx_out) = std::sync::mpsc::channel();
    let (tx_err, rx_err) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        let _ = tx_out.send(String::from_utf8_lossy(&buf).into_owned());
    });
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = err.read_to_end(&mut buf);
        let _ = tx_err.send(String::from_utf8_lossy(&buf).into_owned());
    });
    let deadline = std::time::Instant::now() + timeout;
    let stdout = match rx_out.recv_timeout(timeout) {
        Ok(s) => s,
        Err(_) => {
            guard.kill(&mut child);
            let _ = child.try_wait();
            return None;
        }
    };
    let rem = deadline.saturating_duration_since(std::time::Instant::now());
    let stderr = match rx_err.recv_timeout(rem.max(std::time::Duration::from_millis(50))) {
        Ok(e) => e,
        Err(_) => {
            guard.kill(&mut child);
            let _ = child.try_wait();
            return None;
        }
    };
    let _ = child.wait();
    Some(format!("{stdout}{stderr}"))
}

pub const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Arguments that report login without spending any of the user's allowance.
pub fn login_status_args(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Claude => &["auth", "status"],
        Provider::Codex => &["login", "status"],
    }
}

/// Claude prints JSON with `loggedIn`; Codex prints "Logged in using …" or "Not logged in".
pub fn parse_login(provider: Provider, out: &str) -> bool {
    match provider {
        Provider::Claude => {
            let trimmed = out.trim();
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                return v["loggedIn"].as_bool().unwrap_or(false);
            }
            if let (Some(a), Some(b)) = (trimmed.find('{'), trimmed.rfind('}')) {
                if a < b {
                    return serde_json::from_str::<serde_json::Value>(&trimmed[a..=b])
                        .ok()
                        .and_then(|v| v["loggedIn"].as_bool())
                        .unwrap_or(false);
                }
            }
            false
        }
        Provider::Codex => {
            let o = out.to_lowercase();
            o.contains("logged in") && !o.contains("not logged in")
        }
    }
}

/// The whole AI check from the outputs of `<cli> --version` and the login command.
pub fn check_ai(provider: Provider, found: Option<&Path>, installed_elsewhere: bool, version_out: Option<&str>, login_out: Option<&str>) -> Result<(), Code> {
    if found.is_none() {
        return Err(if installed_elsewhere { Code::AiNotFoundByApp } else { Code::AiNotInstalled });
    }
    match version_out.and_then(parse_version) {
        Some(v) if version_ok(provider, v) => {}
        _ => return Err(Code::AiTooOld),
    }
    if !login_out.map(|o| parse_login(provider, o)).unwrap_or(false) {
        return Err(Code::AiNotLoggedIn);
    }
    Ok(())
}

// ---------- Obsidian ----------

pub fn obsidian_app_paths(home: &Path, windows: bool) -> Vec<PathBuf> {
    if windows {
        vec![
            home.join("AppData\\Local\\Programs\\Obsidian\\Obsidian.exe"),
            home.join("AppData\\Local\\Obsidian\\Obsidian.exe"),
            PathBuf::from("C:\\Program Files\\Obsidian\\Obsidian.exe"),
            PathBuf::from("C:\\Program Files (x86)\\Obsidian\\Obsidian.exe"),
            home.join("scoop\\apps\\obsidian\\current\\Obsidian.exe"),
        ]
    } else {
        vec![PathBuf::from("/Applications/Obsidian.app"), home.join("Applications/Obsidian.app")]
    }
}

pub fn obsidian_config(home: &Path, windows: bool) -> PathBuf {
    if windows { home.join("AppData\\Roaming\\obsidian\\obsidian.json") } else { home.join("Library/Application Support/obsidian/obsidian.json") }
}

fn norm_vault_path(p: &str) -> String {
    let p = p.trim();
    let p = p.strip_prefix(r"\\?\").unwrap_or(p);
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedVault {
    pub name: String,
    pub path: String,
    pub open: bool,
}

/// Lists every vault registered in Obsidian's obsidian.json, sorted by name.
pub fn detected_vaults(obsidian_json: &str) -> Vec<DetectedVault> {
    let mut out: Vec<DetectedVault> = serde_json::from_str::<serde_json::Value>(obsidian_json)
        .ok()
        .and_then(|v| v["vaults"].as_object().cloned())
        .map(|vaults| {
            vaults
                .values()
                .filter_map(|x| {
                    let path = x["path"].as_str()?.trim().to_string();
                    if path.is_empty() {
                        return None;
                    }
                    let name = Path::new(&path).file_name().and_then(|n| n.to_str()).unwrap_or("Vault").to_string();
                    let open = x["open"].as_bool().unwrap_or(false);
                    Some(DetectedVault { name, path, open })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Reads Obsidian's own vault list. The app never writes this file; "Open in Obsidian" registers the vault.
pub fn vault_registered(obsidian_json: &str, vault: &Path) -> bool {
    let want = norm_vault_path(&vault.to_string_lossy());
    serde_json::from_str::<serde_json::Value>(obsidian_json)
        .ok()
        .and_then(|v| v["vaults"].as_object().cloned())
        .map(|vaults| vaults.values().any(|x| x["path"].as_str().map(|p| norm_vault_path(p) == want).unwrap_or(false)))
        .unwrap_or(false)
}

pub fn check_obsidian(installed: bool, obsidian_json: Option<&str>, vault: &Path) -> Result<(), Code> {
    if !installed {
        return Err(Code::ObsidianNotInstalled);
    }
    if !obsidian_json.map(|j| vault_registered(j, vault)).unwrap_or(false) {
        return Err(Code::ObsidianVaultNotOpened);
    }
    Ok(())
}

/// `obsidian://open?path=…`: opening a folder this way also adds it to Obsidian's vault list.
pub fn obsidian_open_url(vault: &Path) -> String {
    format!("obsidian://open?path={}", encode(&vault.to_string_lossy()))
}

// ---------- help from Claude or ChatGPT ----------

/// Allowlisted facts only (plan OV-12). Nothing free-form from the AI's output goes in here.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Diagnostics {
    pub app_version: String,
    pub os: String,
    pub step: String,
    pub claude: Option<String>,
    pub codex: Option<String>,
    pub obsidian_installed: Option<bool>,
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What the user hands to an AI. Plain words, the fix, the help page, the allowlisted facts.
pub fn help_prompt(code: Code, d: &Diagnostics) -> String {
    let t = code.text();
    let ver = |o: &Option<String>| o.clone().unwrap_or_else(|| "not found".into());
    format!(
        "I'm setting up the Astrodai companion app and got this message: \"{}\" ({}).\n\
Why it happens: {}\nSuggested fix: {}\nHelp page: {}\n\n\
My setup: app {} on {}, step \"{}\", Claude Code {}, Codex {}, Obsidian {}.\n\n\
Please walk me through fixing this one step at a time. Tell me exactly what to click or type, and wait for me after each step. \
Don't ask me for passwords, payment details or birth details.",
        t.what,
        code.anchor(),
        t.why,
        t.fix,
        code.help_url(),
        d.app_version,
        d.os,
        d.step,
        ver(&d.claude),
        ver(&d.codex),
        match d.obsidian_installed { Some(true) => "installed", Some(false) => "not installed", None => "unknown" },
    )
}

#[derive(Debug, Clone, Serialize)]
pub struct HelpLinks {
    /// Opens a new Claude chat with the prompt filled in.
    pub claude: String,
    /// Opens a new ChatGPT chat with the prompt filled in.
    pub chatgpt: String,
}

pub fn help_links(prompt: &str) -> HelpLinks {
    let q = encode(prompt);
    HelpLinks { claude: format!("https://claude.ai/new?q={q}"), chatgpt: format!("https://chatgpt.com/?q={q}") }
}

/// When one AI tool works and the other doesn't, the working one can help in the terminal.
/// Same read-only isolation as answers; it suggests steps, it does not run them.
pub fn cli_help(helper: Provider, prompt: &str) -> (String, Vec<String>) {
    let s = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    match helper {
        Provider::Claude => ("claude".into(), [s(&["-p", prompt, "--output-format", "stream-json", "--verbose", "--tools", "", "--strict-mcp-config", "--setting-sources", "project", "--disable-slash-commands"])].concat()),
        Provider::Codex => ("codex".into(), s(&["exec", "--json", "-s", "read-only", "--skip-git-repo-check", prompt])),
    }
}
