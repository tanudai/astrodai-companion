//! The Setup screen's installers (owner: Obsidian is required; anything missing is installed
//! from the app, one button per tool, the exact command shown first).
//!
//! ```text
//!  Setup screen ── Install (one tool) ──▶ recipe(tool, os) ──▶ run(): output lines streamed,
//!                                          fixed text only,     Stop kills the whole tree,
//!                                          official sources     time limit, exit code kept
//! ```
//! Recipes are fixed in the app: no typing, no arguments from the screen. Each fetches only
//! from the tool maker's own address (claude.ai, chatgpt.com, Obsidian's GitHub releases, winget).

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::runner::{no_window, own_group, TreeGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Claude,
    Codex,
    Obsidian,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recipe {
    pub program: String,
    pub args: Vec<String>,
    /// Extra environment, e.g. telling an installer nobody is there to answer its questions.
    pub env: Vec<(String, String)>,
    /// What the screen shows before Install is pressed.
    pub shown: String,
}

/// Mac: Obsidian's own signed disk image from its GitHub releases, signature and Apple
/// notarization checked, copied into ~/Applications (no admin password). Swapped in at the end,
/// so a failed run leaves any earlier copy as it was. `DEST` exists for tests only.
const OBSIDIAN_MAC: &str = r#"set -euo pipefail
dest="${DEST:-$HOME/Applications}"
api="https://api.github.com/repos/obsidianmd/obsidian-releases/releases/latest"
echo "Finding the latest Obsidian release…"
url=$(curl -fsSL "$api" | grep -o '"browser_download_url": *"[^"]*\.dmg"' | grep -vi arm64 | head -1 | sed 's/.*"\(https[^"]*\)"/\1/')
case "$url" in
  https://github.com/obsidianmd/obsidian-releases/releases/download/*) ;;
  *) echo "Could not find Obsidian's download on GitHub."; exit 3 ;;
esac
tmp=$(mktemp -d)
trap 'hdiutil detach "$tmp/mnt" -quiet >/dev/null 2>&1 || true; rm -rf "$tmp"' EXIT
echo "Downloading $url"
curl -fL --progress-bar -o "$tmp/obsidian.dmg" "$url"
hdiutil attach "$tmp/obsidian.dmg" -nobrowse -readonly -mountpoint "$tmp/mnt" -quiet
app="$tmp/mnt/Obsidian.app"
echo "Checking Obsidian's signature…"
codesign --verify --deep --strict "$app"
spctl --assess --type execute "$app"
codesign -dv "$app" 2>&1 | grep -q '^TeamIdentifier=6JSW4SJWN9$' || { echo "This copy isn't signed by Obsidian."; exit 4; }
mkdir -p "$dest"
rm -rf "$dest/Obsidian.app.new"
ditto "$app" "$dest/Obsidian.app.new"
rm -rf "$dest/Obsidian.app"
mv "$dest/Obsidian.app.new" "$dest/Obsidian.app"
echo "Obsidian is installed in $dest."
"#;

fn sh(program: &str, script: &str, shown: &str) -> Recipe {
    Recipe { program: program.into(), args: vec!["-c".into(), script.into()], env: vec![], shown: shown.into() }
}

fn ps(line: &str) -> Recipe {
    Recipe {
        program: "powershell".into(),
        args: vec!["-NoProfile".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-Command".into(), format!("$ErrorActionPreference = 'Stop'; {line}")],
        env: vec![],
        shown: line.into(),
    }
}

pub fn recipe(tool: Tool, windows: bool) -> Recipe {
    let mut r = base(tool, windows);
    if tool == Tool::Codex {
        // Codex's installer can ask "Start Codex now?"; the app has no terminal to answer it.
        r.env.push(("CODEX_NON_INTERACTIVE".into(), "1".into()));
    }
    r
}

fn base(tool: Tool, windows: bool) -> Recipe {
    match (tool, windows) {
        (Tool::Claude, false) => sh("/bin/bash", "curl -fsSL https://claude.ai/install.sh | bash", "curl -fsSL https://claude.ai/install.sh | bash"),
        (Tool::Codex, false) => sh("/bin/sh", "curl -fsSL https://chatgpt.com/codex/install.sh | sh", "curl -fsSL https://chatgpt.com/codex/install.sh | sh"),
        (Tool::Obsidian, false) => sh("/bin/bash", OBSIDIAN_MAC, "Download Obsidian from its official GitHub releases, check its signature, put it in Applications"),
        (Tool::Claude, true) => ps("irm https://claude.ai/install.ps1 | iex"),
        (Tool::Codex, true) => ps("irm https://chatgpt.com/codex/install.ps1 | iex"),
        (Tool::Obsidian, true) => Recipe {
            program: "winget".into(),
            args: ["install", "-e", "--id", "Obsidian.Obsidian", "--silent", "--accept-source-agreements", "--accept-package-agreements"].map(String::from).to_vec(),
            env: vec![],
            shown: "winget install -e --id Obsidian.Obsidian".into(),
        },
    }
}

pub const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub cancelled: bool,
    pub timed_out: bool,
    /// Could not start the installer at all (e.g. winget missing on an old Windows).
    pub not_started: bool,
    /// The last lines of output, kept on screen for "Copy output".
    pub tail: Vec<String>,
}

/// Runs a recipe, sending each output line (stdout and stderr, progress bars split on `\r`).
pub fn run(r: &Recipe, cancel: Arc<AtomicBool>, timeout: Duration, mut on_line: impl FnMut(&str)) -> Outcome {
    let mut cmd = Command::new(&r.program);
    cmd.args(&r.args).envs(r.env.iter().map(|(k, v)| (k, v))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    own_group(&mut cmd);
    no_window(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return Outcome { ok: false, exit_code: None, cancelled: false, timed_out: false, not_started: true, tail: vec![format!("Could not start {}", r.program)] },
    };
    let guard = TreeGuard::attach(&child);
    let (tx, rx) = mpsc::channel::<String>();
    let pump = |mut src: Box<dyn Read + Send>, tx: mpsc::Sender<String>| {
        std::thread::spawn(move || {
            let (mut buf, mut line) = ([0u8; 4096], Vec::new());
            while let Ok(n) = src.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if b == b'\n' || b == b'\r' {
                        if !line.is_empty() && tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                            return;
                        }
                        line.clear();
                    } else {
                        line.push(b);
                    }
                }
            }
            if !line.is_empty() {
                let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
            }
        });
    };
    pump(Box::new(child.stdout.take().expect("piped")), tx.clone());
    pump(Box::new(child.stderr.take().expect("piped")), tx);
    let deadline = Instant::now() + timeout;
    let mut tail: Vec<String> = Vec::new();
    let (mut cancelled, mut timed_out) = (false, false);
    let mut keep = |l: String, tail: &mut Vec<String>| {
        on_line(&l);
        tail.push(l);
        if tail.len() > 40 {
            tail.remove(0);
        }
    };
    let status = loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => keep(l, &mut tail),
            Err(mpsc::RecvTimeoutError::Disconnected) => break child.wait().ok(),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(s)) = child.try_wait() {
                    let drain_until = Instant::now() + Duration::from_millis(200);
                    while Instant::now() < drain_until {
                        match rx.recv_timeout(Duration::from_millis(40)) {
                            Ok(l) => keep(l, &mut tail),
                            Err(_) => break,
                        }
                    }
                    break Some(s);
                }
            }
        }
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
        } else if Instant::now() > deadline {
            timed_out = true;
        }
        if cancelled || timed_out {
            guard.kill(&mut child);
            break child.try_wait().ok().flatten();
        }
    };
    drop(guard);
    let exit_code = status.and_then(|s| s.code());
    Outcome { ok: !cancelled && !timed_out && exit_code == Some(0), exit_code, cancelled, timed_out, not_started: false, tail }
}
