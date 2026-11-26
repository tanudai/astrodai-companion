//! Live check: build a workspace from a chart file and ask one question.
//! cargo run --example ask -- <claude|codex> <chart.md|free> <workspace dir> "<question>"
use std::sync::{atomic::AtomicBool, Arc};
use std::time::Duration;

use companion_core::adapter::{Event, Mode, Provider};
use companion_core::{runner, saver, workspace};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let provider = if a[1] == "codex" { Provider::Codex } else { Provider::Claude };
    let (mode, chart) = if a[2] == "free" { (Mode::Free, None) } else { (Mode::Licensed, Some(std::fs::read_to_string(&a[2]).unwrap())) };
    let root = std::path::Path::new(&a[3]);
    let built = workspace::build(root, chart.as_deref(), mode, "English").expect("workspace");
    let context = saver::context_for_prompt(&root.join("vault"));
    let prompt = runner::prompt_with(&companion_core::profile::now().date, &[context.as_deref().unwrap_or("")], &a[4]);
    let servers = companion_core::setup::probe(std::path::Path::new("codex"), companion_core::setup::CODEX_MCP_LIST, Duration::from_secs(10)).map(|j| companion_core::setup::codex_mcp_names(&j)).unwrap_or_default();
    eprintln!("codex servers switched off: {servers:?}");
    let out = runner::run(runner::Ask { provider, mode, dir: &built.dir, prompt: &prompt, resume: None, timeout: Duration::from_secs(240), cancel: Arc::new(AtomicBool::new(false)), program: None, codex_servers: &servers, skills: false }, |e| {
        if let Event::Progress(t) = e { eprintln!("… {}", t.lines().next().unwrap_or("")); }
    });
    match out.result {
        Event::Done { text, usage } => {
            let saved = saver::save(&root.join("vault"), "2026-11-25 20:00", &a[4], &text, &a[1], &built.version, Some(&usage), true).unwrap();
            saver::rebuild_memory(&root.join("vault"), &built.version).unwrap();
            println!("{text}\n\nsaved: {}\nusage: {usage:?}", saved.path.display());
        }
        other => println!("FAILED: {other:?}"),
    }
}
