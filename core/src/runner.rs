//! Running the buyer's own AI CLI and reading its structured output (plan ENG-1.2, T2 results).
//!
//! ```text
//! run() ─ spawn (cwd = versions/vN, stdin closed or prompt piped, own process group / Windows job)
//!   ├─ reader thread: stdout bytes ─▶ channel (lossy UTF-8, never stops on odd bytes)
//!   ├─ stderr thread: bounded tail (16 KiB) for auth / limit classification on bare failures
//!   ├─ every 100 ms: line? ─▶ Parser ─▶ on_event; keep the last text (partial answer)
//!   │                cancelled / past deadline? ─▶ kill the whole tree, stop waiting
//!   └─ stdout closed ─▶ wait for exit, still under the deadline (never an unbounded wait)
//!   result: Done | Failed (a missing end event is a failure), plus the partial text
//! ```
//! The reader thread is never joined after a kill: a leftover grandchild holding
//! stdout open must not hang the app (Codex review, 26 Nov 2026).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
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

/// Hides the transient console window when a Windows GUI app runs a CLI or helper tool.
#[cfg(windows)]
pub(crate) fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}
#[cfg(not(windows))]
pub(crate) fn no_window(_: &mut Command) {}

#[cfg(windows)]
mod win_job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimitInformation {
        basic_limit_information: BasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(lp_job_attributes: *const c_void, lp_name: *const u16) -> Handle;
        fn SetInformationJobObject(h_job: Handle, info_class: u32, info: *const c_void, len: u32) -> i32;
        fn AssignProcessToJobObject(h_job: Handle, h_process: Handle) -> i32;
        fn TerminateJobObject(h_job: Handle, u_exit_code: u32) -> i32;
        fn CloseHandle(h_object: Handle) -> i32;
    }

    pub(crate) struct Job(Handle);
    unsafe impl Send for Job {}

    impl Job {
        pub(crate) fn attach(child: &Child) -> Option<Self> {
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return None;
                }
                let mut info = ExtendedLimitInformation::default();
                info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok_set = SetInformationJobObject(
                    h,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    (&info as *const ExtendedLimitInformation).cast(),
                    std::mem::size_of::<ExtendedLimitInformation>() as u32,
                );
                if ok_set == 0 || AssignProcessToJobObject(h, child.as_raw_handle()) == 0 {
                    CloseHandle(h);
                    return None;
                }
                Some(Self(h))
            }
        }

        pub(crate) fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                TerminateJobObject(self.0, 1);
                CloseHandle(self.0);
            }
        }
    }
}

/// Guards a spawned child process on Windows with a Job Object so grandchildren die with it.
pub(crate) struct TreeGuard {
    #[cfg(windows)]
    job: Option<win_job::Job>,
}

impl TreeGuard {
    pub(crate) fn attach(child: &Child) -> Self {
        #[cfg(windows)]
        {
            Self { job: win_job::Job::attach(child) }
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Self {}
        }
    }

    pub(crate) fn kill(&self, child: &mut Child) {
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.terminate();
        }
        kill_tree(child);
    }
}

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
        let mut tk = Command::new("taskkill");
        tk.args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        no_window(&mut tk);
        let _ = tk.status();
    }
    let _ = child.kill();
}

fn is_batch_script(program: &str) -> bool {
    let lower = program.to_ascii_lowercase();
    lower.ends_with(".cmd") || lower.ends_with(".bat")
}

/// On Windows, `.cmd` wrappers truncate arguments at `\n` and `cmd.exe` caps lines at ~8 KiB.
/// Moving the prompt to `stdin` avoids both limits completely.
fn use_stdin_prompt(provider: Provider, program: &str, prompt: &str, args: &mut Vec<String>) -> bool {
    let long = prompt.len() > 8000;
    let needs_stdin = long || (cfg!(windows) && is_batch_script(program));
    if !needs_stdin {
        return false;
    }
    match provider {
        Provider::Claude => {
            if args.len() >= 2 && args[0] == "-p" {
                args.remove(1);
                return true;
            }
        }
        Provider::Codex => {
            if let Some(last) = args.last_mut() {
                *last = "-".into();
                return true;
            }
        }
    }
    false
}

/// Captures up to `limit` bytes of stderr on a detached thread without blocking the child.
pub(crate) fn spawn_stderr_tail(mut err: impl Read + Send + 'static, limit: usize) -> Arc<Mutex<Vec<u8>>> {
    let buf_out = Arc::new(Mutex::new(Vec::new()));
    let shared = buf_out.clone();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n) = err.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            let take = n.min(limit);
            if guard.len() + take > limit {
                let drop_n = (guard.len() + take - limit).min(guard.len());
                guard.drain(..drop_n);
            }
            guard.extend_from_slice(&chunk[..take]);
        }
    });
    buf_out
}

pub fn run(ask: Ask<'_>, mut on_event: impl FnMut(&Event)) -> Outcome {
    let (prog, mut args) = adapter::command(ask.provider, ask.mode, ask.prompt, ask.resume, ask.codex_servers, ask.skills);
    let target = ask.program.unwrap_or(&prog);
    let pipe_stdin = use_stdin_prompt(ask.provider, target, ask.prompt, &mut args);

    let mut cmd = Command::new(target);
    cmd.args(&args)
        .current_dir(ask.dir)
        .stdin(if pipe_stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    own_group(&mut cmd);
    no_window(&mut cmd);

    let failed = |code, detail: String| Outcome { session: None, result: Event::Failed { code, detail }, partial: None, cancelled: false, timed_out: false };
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return failed(FailCode::NotInstalled, format!("could not start {prog}")),
        Err(_) => return failed(FailCode::Other, format!("could not start {prog}")),
    };
    let guard = TreeGuard::attach(&child);

    if pipe_stdin {
        if let Some(mut stdin) = child.stdin.take() {
            let bytes = ask.prompt.as_bytes().to_vec();
            std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
                let _ = stdin.flush();
            });
        }
    }

    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let stderr_tail = spawn_stderr_tail(stderr, 16 * 1024);

    let (tx, rx) = mpsc::channel::<String>();
    // Detached on purpose: see the module note.
    std::thread::spawn(move || {
        let mut r = BufReader::new(stdout);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    while matches!(buf.last(), Some(b'\n' | b'\r')) {
                        buf.pop();
                    }
                    let line = String::from_utf8_lossy(&buf).into_owned();
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let mut parser = Parser::new();
    let mut events: Vec<Event> = Vec::new();
    let mut session = None;
    let mut partial: Option<String> = None;

    let mut handle_line = |line: &str| {
        for e in parser.parse_line(ask.provider, line) {
            match &e {
                Event::Session(id) => session = Some(id.clone()),
                Event::Progress(t) if !t.trim().is_empty() => partial = Some(t.clone()),
                _ => {}
            }
            on_event(&e);
            events.push(e);
        }
    };

    let deadline = Instant::now() + ask.timeout;
    let (mut cancelled, mut timed_out, mut closed) = (false, false, false);
    loop {
        if !closed {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => handle_line(&line),
                Err(mpsc::RecvTimeoutError::Disconnected) => closed = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // The CLI exited; give the stdout reader a brief drain window, then stop
                    // instead of waiting for the deadline if a grandchild holds stdout open.
                    if let Ok(Some(_)) = child.try_wait() {
                        let drain_until = Instant::now() + Duration::from_millis(250);
                        while Instant::now() < drain_until {
                            match rx.recv_timeout(Duration::from_millis(50)) {
                                Ok(line) => handle_line(&line),
                                Err(_) => break,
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
            guard.kill(&mut child);
            let _ = child.try_wait();
            break;
        }
    }

    // Whatever the CLI left running in its group/job (e.g. a tool it started) goes too.
    #[cfg(unix)]
    let _ = Command::new("kill").args(["-TERM", &format!("-{}", child.id())]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    drop(guard);

    let mut result = if cancelled {
        Event::Failed { code: FailCode::Cancelled, detail: "stopped".into() }
    } else if timed_out {
        Event::Failed { code: FailCode::TimedOut, detail: "no answer in time".into() }
    } else {
        adapter::finish(&events)
    };

    // If the CLI exited without a JSON result (e.g. auth or rate-limit message on stderr), classify stderr.
    if matches!(result, Event::Failed { code: FailCode::Other, .. }) {
        let err_bytes = stderr_tail.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let err_text = String::from_utf8_lossy(&err_bytes);
        let code = adapter::classify(&err_text);
        if code != FailCode::Other {
            result = Event::Failed { code, detail: err_text.trim().to_string() };
        }
    }

    let partial = if matches!(result, Event::Done { .. }) { None } else { partial };
    Outcome { session, result, partial, cancelled, timed_out }
}
