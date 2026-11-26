//! Runs one question: spawn the CLI in the workspace version folder, stream its
//! JSON lines through the parser, stop on cancel or timeout (plan OV-6, OV-A).
//!
//! ```text
//! run() ─ spawn (cwd = versions/vN, stdin closed, own process group)
//!   ├─ reader thread: stdout lines ─▶ channel
//!   ├─ every 100 ms: line? ─▶ Parser ─▶ on_event; keep the last text (partial answer)
//!   │                cancelled / past deadline? ─▶ kill the whole tree, stop waiting
//!   └─ stdout closed ─▶ wait for exit, still under the deadline (never an unbounded wait)
//!   result: Done | Failed (a missing end event is a failure), plus the partial text
//! ```
//! The reader thread is never joined after a kill: a leftover grandchild holding
//! stdout open must not hang the app (Codex review, 26 Nov 2026).

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::adapter::{self, Event, FailCode, Mode, Parser, Provider};

pub struct Ask<'a> {
    pub provider: Provider,
    pub mode: Mode,
    pub dir: &'a Path,
    pub prompt: &'a str,
    pub resume: Option<&'a str>,
    pub timeout: Duration,
    pub cancel: Arc<AtomicBool>,
    /// The binary to start (found by setup::find); None = the plain name on PATH.
    pub program: Option<&'a str>,
    /// The user's own Codex MCP servers, switched off for this run.
    pub codex_servers: &'a [adapter::McpServer],
    /// The message runs an installed skill (skills::route).
    pub skills: bool,
}

pub struct Outcome {
    pub session: Option<String>,
    /// `Done` or `Failed`.
    pub result: Event,
    /// The last text that streamed in, kept when the answer did not finish (plan S2-4).
    pub partial: Option<String>,
    pub cancelled: bool,
    pub timed_out: bool,
}

/// The question as the AI sees it: today's local date first (plan OV-9, S4-6).
pub fn prompt(today: &str, question: &str) -> String {
    prompt_with(today, &[], question)
}

/// The same, with context lines before the question: the free profile's birth line (plan FREE-1),
/// later the memory and life notes (plan S1-1, E3). Empty lines are left out.
pub fn prompt_with(today: &str, context: &[&str], question: &str) -> String {
    let mut out = format!("Today is {today}.");
    for c in context.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
        out.push('\n');
        out.push_str(c);
    }
    out.push_str(&format!("\nQuestion: {}", question.trim()));
    out
}

#[cfg(unix)]
pub(crate) fn own_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}
#[cfg(not(unix))]
pub(crate) fn own_group(_: &mut Command) {}

/// Stops the CLI and everything it started.
pub(crate) fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        // Negative pid: the whole group, so tools the CLI started stop too.
        let _ = Command::new("kill").args(["-TERM", &format!("-{}", child.id())]).status();
        std::thread::sleep(Duration::from_millis(300));
        let _ = Command::new("kill").args(["-KILL", &format!("-{}", child.id())]).status();
    }
    #[cfg(windows)]
    {
        // taskkill ships with Windows; /T takes the child processes too.
        let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).status();
    }
    let _ = child.kill();
}

pub fn run(ask: Ask<'_>, mut on_event: impl FnMut(&Event)) -> Outcome {
    let (prog, args) = adapter::command(ask.provider, ask.mode, ask.prompt, ask.resume, ask.codex_servers, ask.skills);
    let mut cmd = Command::new(ask.program.unwrap_or(&prog));
    cmd.args(&args).current_dir(ask.dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    own_group(&mut cmd);
    let failed = |code, detail: String| Outcome { session: None, result: Event::Failed { code, detail }, partial: None, cancelled: false, timed_out: false };
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return failed(FailCode::NotInstalled, format!("could not start {prog}")),
        Err(_) => return failed(FailCode::Other, format!("could not start {prog}")),
    };
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel::<String>();
    // Detached on purpose: see the module note.
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let mut parser = Parser::new();
    let mut events: Vec<Event> = Vec::new();
    let mut session = None;
    let mut partial: Option<String> = None;
    let deadline = Instant::now() + ask.timeout;
    let (mut cancelled, mut timed_out, mut closed) = (false, false, false);
    loop {
        if !closed {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => {
                    for e in parser.parse_line(ask.provider, &line) {
                        match &e {
                            Event::Session(id) => session = Some(id.clone()),
                            Event::Progress(t) if !t.trim().is_empty() => partial = Some(t.clone()),
                            _ => {}
                        }
                        on_event(&e);
                        events.push(e);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => closed = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // The CLI exited but something it started still holds stdout open:
                    // take what already arrived and stop, instead of waiting for the deadline.
                    if let Ok(Some(_)) = child.try_wait() {
                        for line in rx.try_iter() {
                            for e in parser.parse_line(ask.provider, &line) {
                                if let Event::Session(id) = &e { session = Some(id.clone()); }
                                on_event(&e);
                                events.push(e);
                            }
                        }
                        break;
                    }
                }
            }
        } else {
            // Output finished: wait for the exit, but never past the deadline.
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        if ask.cancel.load(Ordering::Relaxed) {
            cancelled = true;
        } else if Instant::now() > deadline {
            timed_out = true;
        }
        if cancelled || timed_out {
            kill_tree(&mut child);
            let _ = child.try_wait();
            break;
        }
    }
    // Whatever the CLI left running in its group (e.g. a tool it started) goes too.
    #[cfg(unix)]
    let _ = Command::new("kill").args(["-TERM", &format!("-{}", child.id())]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let result = if cancelled {
        Event::Failed { code: FailCode::Cancelled, detail: "stopped".into() }
    } else if timed_out {
        Event::Failed { code: FailCode::TimedOut, detail: "no answer in time".into() }
    } else {
        adapter::finish(&events)
    };
    let partial = if matches!(result, Event::Done { .. }) { None } else { partial };
    Outcome { session, result, partial, cancelled, timed_out }
}
