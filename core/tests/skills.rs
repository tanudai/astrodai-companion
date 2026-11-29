use std::fs;

use companion_core::adapter::Provider;
use companion_core::skills::{self, Route};

const SAMPLE: &str = include_str!("fixtures/sample.md");

#[test]
fn chart_shortcuts_come_from_either_file_layout() {
    let names: Vec<String> = skills::shortcuts(SAMPLE).into_iter().map(|c| c.name).collect();
    for n in ["menu", "career", "money", "period", "year", "remedies", "wrap", "time"] {
        assert!(names.contains(&n.to_string()), "{n} missing from {names:?}");
    }
    assert!(!names.iter().any(|n| n.starts_with("career-prediction")), "web addresses are not shortcuts");
    let career = skills::shortcuts(SAMPLE).into_iter().find(|c| c.name == "career").unwrap();
    assert_eq!(career.description, "work, direction, standing");

    let list = "- `/menu` — what you can ask, grouped\n- `/career` — work, direction, standing\n- `/money` — income, what earns and what leaks\n";
    let got: Vec<(String, String)> = skills::shortcuts(list).into_iter().map(|c| (c.name, c.description)).collect();
    assert_eq!(got, [("menu".into(), "what you can ask, grouped".into()), ("career".into(), "work, direction, standing".into()), ("money".into(), "income, what earns and what leaks".into())]);
}

#[test]
fn installed_skills_are_read_per_ai_with_name_and_description() {
    let home = tempfile::tempdir().unwrap();
    let mk = |dir: &str, folder: &str, body: &str| {
        let d = home.path().join(dir).join(folder);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("SKILL.md"), body).unwrap();
    };
    mk(".claude/skills", "humanizer", "---\nname: humanizer\ndescription: Remove signs of AI writing.\n---\nbody");
    mk(".claude/skills", "_hidden", "---\nname: _hidden\ndescription: x\n---\n");
    mk(".claude/skills", "no-front", "just text");
    mk(".agents/skills", "grill-me", "---\r\nname: grill-me\r\ndescription: \"Interview me relentlessly.\"\r\n---\r\n");
    let claude = skills::installed(home.path(), Provider::Claude);
    assert_eq!(claude.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["humanizer", "no-front"]);
    assert_eq!(claude[0].description, "Remove signs of AI writing.");
    let codex = skills::installed(home.path(), Provider::Codex);
    assert_eq!(codex.iter().map(|c| (c.name.as_str(), c.description.as_str())).collect::<Vec<_>>(), [("grill-me", "Interview me relentlessly.")]);
}

#[test]
fn a_message_naming_a_skill_runs_it_and_everything_else_is_plain() {
    let installed = vec![skills::Command { name: "humanizer".into(), description: "".into() }];
    assert_eq!(skills::route("/humanizer  make this plain ", &installed), Route::Skill { name: "humanizer".into(), rest: "make this plain".into() });
    assert_eq!(skills::route("/career", &installed), Route::Plain, "chart shortcuts go as written");
    assert_eq!(skills::route("What about /humanizer?", &installed), Route::Plain);
    assert_eq!(skills::skill_message(Provider::Claude, "humanizer", "make this plain"), "/humanizer make this plain");
    assert_eq!(skills::skill_message(Provider::Codex, "humanizer", "make this plain"), "Use the $humanizer skill. make this plain");
}
