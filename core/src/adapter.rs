//! Running the buyer's own AI CLI and reading its structured output (plan ENG-1.2, T2 results).
//!
//! ```text
//! question ─▶ command(provider, mode, resume) ─▶ CLI (cwd = workspace, read-only)
//!                                                  │ one JSON object per line
//!                                         parse_line ─▶ Event::{Progress, Warning, Done, Failed}
//! ```
//! The AI writes nothing (owner decision after T2): Claude gets read tools only,
//! Codex runs with `-s read-only`. The app saves the final answer itself.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MCP_URL: &str = "https://astrodai.com/mcp";

/// Appended to Claude's system prompt, per mode (plan OV-B). One rule for both modes blocked
/// Claude free mode: free mode has no chart files and must use the astrodai tools.
pub const LICENSED_RULE: &str = "Answer only from the files in the current folder, following its CLAUDE.md. Do not use any other tool, plugin or outside source.";
pub const FREE_RULE: &str = "Answer only with the astrodai tools and the birth details in the question, following the CLAUDE.md in the current folder. Do not use any other tool, plugin or outside source.";

pub fn rule(mode: Mode) -> &'static str {
    match mode {
        Mode::Licensed => LICENSED_RULE,
        Mode::Free => FREE_RULE,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
}

/// Free mode answers from the free MCP; licensed mode reads the chart files in the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Free,
    Licensed,
}

/// Program and arguments for one question. The caller sets cwd to the workspace version folder.
///
/// `codex_servers` is the user's own Codex MCP server list (setup::codex_mcp_names). Each one is
/// replaced for this run by a switched-off entry: read-only stops file writes, not MCP tools, and
/// `-c mcp_servers={}` merges instead of clearing (both checked live, 26 Nov 2026).
/// One of the user's own Codex MCP servers. The switch-off entry must match its type:
/// a `command` added to a web-address server (or the other way round) breaks Codex's config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpServer {
    pub name: String,
    pub http: bool,
}

/// `skills`: this message names one of the user's installed skills (skills::route). Claude then
/// loads the user's own settings so skills are found; tools stay read-only and MCP stays strict.
pub fn command(provider: Provider, mode: Mode, prompt: &str, resume: Option<&str>, codex_servers: &[McpServer], skills: bool) -> (String, Vec<String>) {
    let mut args: Vec<String> = Vec::new();
    match provider {
        Provider::Claude => {
            args.extend(["-p", prompt, "--output-format", "stream-json", "--verbose"].map(String::from));
            // Isolation from the user's own Claude setup (live run, 25 Nov 2026: without it Claude
            // reached for the user's own astrology plugins instead of the workspace files).
            // --bare is not usable: it never reads the subscription login from the keychain.
            let tools = if mode == Mode::Free { "" } else { "Read,Grep,Glob" };
            args.extend(["--tools", tools, "--strict-mcp-config"].map(String::from));
            if skills {
                args.extend(["--setting-sources", "user,project"].map(String::from));
            } else {
                args.extend(["--setting-sources", "project", "--disable-slash-commands"].map(String::from));
            }
            args.extend(["--append-system-prompt".to_string(), rule(mode).to_string()]);
            let mut allowed: Vec<&str> = match mode {
                Mode::Licensed => vec!["Read", "Grep", "Glob"],
                // Per-run MCP config: the user's global Claude settings are never touched.
                Mode::Free => {
                    args.extend(["--mcp-config", ".mcp.json"].map(String::from));
                    vec!["mcp__astrodai"]
                }
            };
            if skills {
                allowed.push("Skill");
            }
            args.push("--allowedTools".into());
            args.extend(allowed.into_iter().map(String::from));
            if let Some(id) = resume {
                args.extend(["--resume".to_string(), id.to_string()]);
            }
            ("claude".into(), args)
        }
        Provider::Codex => {
            args.push("exec".into());
            if let Some(id) = resume {
                args.extend(["resume".to_string(), id.to_string()]);
            }
            // `codex exec resume` rejects `-s`, so the sandbox is set the same way for both
            // (live check, 26 Nov 2026: resume with -s exited with a usage error).
            args.extend(["--json", "-c", "sandbox_mode=\"read-only\"", "--skip-git-repo-check"].map(String::from));
            for s in codex_servers.iter().filter(|s| s.name != "astrodai" && valid_name(&s.name)) {
                let off = if s.http { "url=\"http://127.0.0.1:9/\",enabled=false" } else { "command=\"false\",enabled=false" };
                args.extend(["-c".to_string(), format!("mcp_servers.{}={{{off}}}", s.name)]);
            }
            if mode == Mode::Free {
                args.extend(["-c".to_string(), format!("mcp_servers.astrodai.url=\"{MCP_URL}\"")]);
            }
            args.push(prompt.into());
            ("codex".into(), args)
        }
    }
}

/// Server names go into a -c key; anything that is not a plain TOML key is skipped.
fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// What the AI's CLI reports, reduced to what the app needs.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_input_tokens: u64,
    /// Only Claude reports a cost; it is the list price, not what a subscription pays.
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Event {
    /// The session id to resume with.
    Session(String),
    /// Text shown while the answer is being worked out (Codex progress notes, Claude text blocks).
    Progress(String),
    /// Something to log, not to stop on: a user plugin hook message, an unknown event type.
    Warning(String),
    Done { text: String, usage: Usage },
    Failed { code: FailCode, detail: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FailCode {
    NotInstalled,
    NotLoggedIn,
    Cancelled,
    TimedOut,
    UsageLimit,
    Refused,
    Other,
}

pub(crate) fn classify(detail: &str) -> FailCode {
    let d = detail.to_lowercase();
    if d.contains("log in") || d.contains("login") || d.contains("not authenticated") || d.contains("unauthorized") || d.contains("api key") {
        FailCode::NotLoggedIn
    } else if d.contains("usage limit") || d.contains("rate limit") || d.contains("quota") || d.contains("limit reached")
        || (d.contains("hit your") && d.contains("limit")) || d.contains("resets ") {
        FailCode::UsageLimit
    } else {
        FailCode::Other
    }
}

/// Codex says the final answer only by being the last message before `turn.completed`.
#[derive(Default)]
pub struct Parser {
    last_message: Option<String>,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// One line of stdout. Blank and non-JSON lines are ignored (warnings are never raw text).
    pub fn parse_line(&mut self, provider: Provider, line: &str) -> Vec<Event> {
        let line = line.trim();
        if line.is_empty() {
            return vec![];
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return vec![Event::Warning("non-json line".into())];
        };
        match provider {
            Provider::Claude => claude(&v),
            Provider::Codex => self.codex(&v),
        }
    }

    fn codex(&mut self, v: &Value) -> Vec<Event> {
        let kind = v["type"].as_str().unwrap_or("");
        match kind {
            "thread.started" => v["thread_id"].as_str().map(|id| vec![Event::Session(id.into())]).unwrap_or_default(),
            "turn.started" | "item.started" => vec![],
            "item.completed" | "item.updated" => {
                let item = &v["item"];
                match item["type"].as_str().unwrap_or("") {
                    "agent_message" => {
                        let text = item["text"].as_str().unwrap_or("").to_string();
                        self.last_message = Some(text.clone());
                        vec![Event::Progress(text)]
                    }
                    // Codex reports user plugin/hook trouble as "error" items; the turn carries on.
                    "error" => vec![Event::Warning("codex error item".into())],
                    _ => vec![],
                }
            }
            "turn.completed" => {
                let u = &v["usage"];
                let usage = Usage {
                    input_tokens: u["input_tokens"].as_u64().unwrap_or(0),
                    output_tokens: u["output_tokens"].as_u64().unwrap_or(0),
                    cached_input_tokens: u["cached_input_tokens"].as_u64().unwrap_or(0),
                    cost_usd: None,
                };
                match self.last_message.take() {
                    Some(text) if !text.trim().is_empty() => vec![Event::Done { text, usage }],
                    _ => vec![Event::Failed { code: FailCode::Other, detail: "empty answer".into() }],
                }
            }
            "turn.failed" | "error" => {
                let detail = v["error"]["message"].as_str().or(v["message"].as_str()).unwrap_or("turn failed").to_string();
                vec![Event::Failed { code: classify(&detail), detail }]
            }
            other => vec![Event::Warning(format!("unknown codex event {other}"))],
        }
    }
}

fn claude(v: &Value) -> Vec<Event> {
    match v["type"].as_str().unwrap_or("") {
        "system" => match (v["subtype"].as_str(), v["session_id"].as_str()) {
            (Some("init"), Some(id)) => vec![Event::Session(id.into())],
            _ => vec![],
        },
        "assistant" => v["message"]["content"]
            .as_array()
            .map(|c| c.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).map(|t| Event::Progress(t.into())).collect())
            .unwrap_or_default(),
        "user" | "rate_limit_event" | "stream_event" => vec![],
        "result" => {
            let text = v["result"].as_str().unwrap_or("").to_string();
            if v["is_error"].as_bool().unwrap_or(false) || v["subtype"].as_str() != Some("success") {
                let detail = if text.is_empty() { v["subtype"].as_str().unwrap_or("error").to_string() } else { text };
                return vec![Event::Failed { code: classify(&detail), detail }];
            }
            if text.trim().is_empty() {
                return vec![Event::Failed { code: FailCode::Other, detail: "empty answer".into() }];
            }
            let u = &v["usage"];
            let usage = Usage {
                input_tokens: u["input_tokens"].as_u64().unwrap_or(0) + u["cache_creation_input_tokens"].as_u64().unwrap_or(0),
                output_tokens: u["output_tokens"].as_u64().unwrap_or(0),
                cached_input_tokens: u["cache_read_input_tokens"].as_u64().unwrap_or(0),
                cost_usd: v["total_cost_usd"].as_f64(),
            };
            vec![Event::Done { text, usage }]
        }
        other => vec![Event::Warning(format!("unknown claude event {other}"))],
    }
}

/// A run whose output ends without `Done` or `Failed` (process died, killed, cut off) is a failure.
pub fn finish(events: &[Event]) -> Event {
    events
        .iter()
        .rev()
        .find(|e| matches!(e, Event::Done { .. } | Event::Failed { .. }))
        .cloned()
        .unwrap_or(Event::Failed { code: FailCode::Other, detail: "the AI stopped before finishing".into() })
}
