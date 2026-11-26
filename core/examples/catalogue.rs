//! Prints the setup problem list as JSON for the website's help page, so the
//! page and the app use the same words. `cargo run -q --example catalogue > …/companion-help.json`
use companion_core::setup::ALL;

fn main() {
    let items: Vec<_> = ALL.iter().map(|c| {
        let t = c.text();
        serde_json::json!({ "anchor": c.anchor(), "what": t.what, "why": t.why, "fix": t.fix })
    }).collect();
    println!("{}", serde_json::to_string_pretty(&items).unwrap());
}
