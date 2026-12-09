//! End-to-end runs of the binary against scripted agents: fake agents for the
//! protocols, and shell one-liners for the exec adapter. No model, no network.

mod common;

use common::{events, stdout_json, Env};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

fn position(p: &str) -> Value {
    json!({"position": p, "claims": [format!("{p} because of evidence")], "confidence": 0.7})
}

fn rebuttal(stance: &str, p: &str) -> Value {
    json!({"strongest_objection": "x", "response": "y", "stance": stance, "moved_by": if stance == "hold" { "" } else { "B: claim" }, "position": p, "claims": [], "confidence": 0.6})
}

fn judgement(outcome: &str, winner: &str, scores: &[(&str, f64)]) -> Value {
    json!({
        "outcome": outcome, "winner": winner,
        "question_summary": "Which store should we use?",
        "decision": "Use **SQLite** until writes outgrow one machine.",
        "detail": "Start with one file and move when concurrent writes block.",
        "arguments": [{"point": "One file is enough at this size.", "by": ["B"]}, {"point": "Migration later is cheap.", "by": "B, C"}],
        "counterarguments": [{"point": "Concurrent writers will block.", "by": ["A"], "response": "Writes are rare here.", "status": "answered"}, {"point": "Backups need care.", "by": ["C"], "response": "Untested.", "status": "open"}],
        "conceded": ["A conceded latency"],
        "scores": scores.iter().map(|(l, s)| json!({"participant": l, "evidence": s, "logic": s, "objection": s, "practicality": s, "reason": "r"})).collect::<Vec<_>>()
    })
}

fn fake(name: &str, fixtures: &str) -> String {
    format!("[agents.{name}]\nkind = \"fake\"\nmodel = \"{name}-model\"\nfixtures = \"{fixtures}\"\nsessions = []\n\n")
}

fn three_fakes(env: &Env, judge: Value) -> String {
    let mut cfg = String::from("timeout_secs = 5\n\n");
    for (name, p) in [
        ("f1", "Use Postgres"),
        ("f2", "Use SQLite"),
        ("f3", "Use files"),
    ] {
        let fx = env.fixture(name, json!({"opening": position(p), "rebuttal": rebuttal("hold", p), "judge": judge.clone()}));
        cfg.push_str(&fake(name, &fx));
    }
    cfg
}

#[test]
fn debate_names_the_winner_and_its_model() {
    let env = Env::new("winner");
    env.config(&three_fakes(
        &env,
        judgement("winner", "B", &[("A", 6.0), ("B", 9.0), ("C", 5.0)]),
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["outcome"], "winner");
    assert_eq!(v["winner"]["agent"], "f2:f2-model");
    assert_eq!(v["winner"]["model"], "f2-model");
    assert_eq!(v["scores"][0]["label"], "B");
    assert_eq!(v["scores"][0]["total"], 36.0);
    assert_eq!(v["judge"]["was_participant"], true);
    assert_eq!(v["rounds_run"], 1);
    assert_eq!(v["arguments"].as_array().unwrap().len(), 2);
    assert!(v["decision"].as_str().unwrap().contains("**SQLite**"));
    // "B, C" as one string still names two agents.
    assert_eq!(v["arguments"][1]["by"].as_array().unwrap().len(), 2);
    assert_eq!(v["arguments"][1]["by"][1]["agent"], "f3:f3-model");
    assert_eq!(v["counterarguments"][1]["status"], "open");
    assert_eq!(v["length"], "page");
    assert_eq!(v["limits"]["decision"], 25);
    assert_eq!(
        v["detail"],
        "Start with one file and move when concurrent writes block."
    );
    assert_eq!(v["question_summary"], "Which store should we use?");
    assert!(v.get("rationale").is_none());
    let ev = events(&o);
    assert!(ev
        .iter()
        .any(|e| e["type"] == "phase_started" && e["phase"] == "rebuttal.1"));
    assert!(ev.iter().all(|e| e["schemaVersion"] == 7));

    let report = v["files"][0].as_str().expect("a debate lists its report");
    assert!(report.ends_with("out/debate.html"), "{report}");
    let html = std::fs::read_to_string(report).unwrap();
    assert!(
        html.len() < 1_000_000,
        "local HTML exceeded 1 MB: {}",
        html.len()
    );
    assert!(fetches(&html).is_empty(), "{:?}", fetches(&html));
    let bundle = extract_bundle(&html);
    assert_eq!(bundle["bundleVersion"], 1);
    assert_eq!(bundle["kind"], "debate");
    assert_eq!(bundle["debate"]["verdict"]["question"], "Which store?");
    assert!(bundle["debate"]["verdict"]["decision"]
        .as_str()
        .unwrap()
        .contains("**SQLite**"));
    assert_eq!(
        bundle["debate"]["verdict"]["detail"],
        "Start with one file and move when concurrent writes block."
    );
    assert_eq!(bundle["debate"]["verdict"]["length"], "page");
    assert_eq!(
        bundle["debate"]["verdict"]["counterarguments"][1]["status"],
        "open"
    );
    assert!(
        bundle["debate"]["movement"]["participants"]
            .as_array()
            .unwrap()
            .len()
            == 3
    );
    assert!(
        !html.contains("{{"),
        "an unfilled slot is left in the report"
    );

    // A long question shows the judge's one-line summary, the question as
    // asked in the bundle, and the summary as the title.
    let asked = format!("Which store? {}", long(30));
    let o = env.cadre(&[
        "--json", "debate", &asked, "--agents", "f1,f2,f3", "--judge", "f1",
    ]);
    let v = stdout_json(&o);
    let html = std::fs::read_to_string(v["files"][0].as_str().unwrap()).unwrap();
    assert!(html.contains("<title>Debate: Which store should we use?</title>"));
    let bundle = extract_bundle(&html);
    assert_eq!(
        bundle["debate"]["verdict"]["questionSummary"],
        "Which store should we use?"
    );
    assert_eq!(bundle["debate"]["verdict"]["question"], asked);

    let run = v["run"].as_str().unwrap();
    let o = env.cadre(&["--json", "show", run, "--length", "full", "--out", "again"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let shown = stdout_json(&o);
    assert_eq!(shown["length"], "full");
    let full = std::fs::read_to_string(env.dir.join("work/again/debate.html")).unwrap();
    let full_bundle = extract_bundle(&full);
    assert_eq!(full_bundle["debate"]["verdict"]["length"], "full");
    assert!(full_bundle["debate"]["rounds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["id"] == "opening"));
    assert!(full_bundle["debate"]["rounds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["title"] == "Rebuttal round 1"));
    assert!(!full_bundle["debate"]["ballots"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(full.contains("Use SQLite"));
}

#[test]
fn length_chooses_what_the_terminal_and_report_show() {
    let env = Env::new("length");
    env.config(&three_fakes(
        &env,
        judgement("winner", "B", &[("A", 6.0), ("B", 9.0), ("C", 5.0)]),
    ));
    let o = env.cadre(&[
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
        "--length",
        "short",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let short = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(short.starts_with("Decision\n  Use SQLite until"), "{short}");
    assert!(short.contains("How the panel moved"), "{short}");
    assert!(short.contains("Why (2)"), "{short}");
    assert!(short.contains("Counterargument (1 answered)"), "{short}");
    assert!(short.contains("Concurrent writers will block."));
    assert!(short.contains("Answered: Writes are rare here."));
    assert!(short.contains("Share: cadre share "), "{short}");
    assert!(
        !short.contains("Backups need care."),
        "short shows one counterargument"
    );
    assert!(!short.contains("Scores"), "short shows no scores");
    assert!(short.contains("--length page"));

    let page = env.cadre(&["show", "last"]);
    let page = String::from_utf8_lossy(&page.stdout).to_string();
    assert!(page.starts_with("Decision\n"), "{page}");
    assert!(
        !page.contains("Backups need care."),
        "show keeps the run's length"
    );

    let page = env.cadre(&["show", "last", "--length", "page"]);
    let page = String::from_utf8_lossy(&page.stdout).to_string();
    assert!(
        page.contains("Counterarguments (1 answered, 1 open)"),
        "{page}"
    );
    assert!(page.contains("Backups need care."));
    assert!(page.contains("Still open: Untested."));
    assert!(page.contains("Scores (out of 40)"));
    assert!(!page.contains("Final positions"));

    let full = env.cadre(&["show", "last", "--length", "full"]);
    let full = String::from_utf8_lossy(&full.stdout).to_string();
    for part in [
        "Conceded",
        "Why the scores",
        "Final positions",
        "Use Postgres",
    ] {
        assert!(full.contains(part), "full is missing {part}");
    }
    let html = std::fs::read_to_string(
        env.dir
            .join("state/runs")
            .read_dir()
            .unwrap()
            .flatten()
            .next()
            .unwrap()
            .path()
            .join("out/debate.html"),
    )
    .unwrap();
    assert!(
        html.contains("Rebuttal round 1"),
        "show --length full re-renders the report"
    );
}

fn long(n: usize) -> String {
    vec!["word"; n].join(" ") + "."
}

#[test]
fn an_answer_over_its_limits_is_sent_back_once_then_cut() {
    let env = Env::new("limits");
    let judge = judgement("winner", "B", &[("A", 6.0), ("B", 9.0), ("C", 5.0)]);
    let mut cfg = String::from("timeout_secs = 5\n\n[limits]\nposition = 10\n\n");
    // f1 is long, then shortens when asked; f2 stays long; f3 is within limits.
    let replies = [
        ("f1", json!([position(&long(40)), position("Use Postgres")])),
        ("f2", json!(position(&format!("Use SQLite. {}", long(40))))),
        ("f3", json!(position("Use files"))),
    ];
    for (name, opening) in replies {
        let fx = env.fixture(
            name,
            json!({"opening": opening, "rebuttal": rebuttal("hold", "Hold it"), "judge": judge.clone()}),
        );
        cfg.push_str(&fake(name, &fx));
    }
    env.config(&cfg);
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f3",
        "--rounds",
        "0",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["limits"]["position"], 10);
    let ev = events(&o);
    let done = |agent: &str| {
        ev.iter()
            .find(|e| {
                e["type"] == "turn_finished"
                    && e["phase"] == "opening"
                    && e["agent"].as_str().unwrap().starts_with(agent)
            })
            .cloned()
            .unwrap()
    };
    assert_eq!(done("f1")["repaired"], true);
    assert_eq!(done("f1")["trimmed"], false);
    assert_eq!(done("f2")["trimmed"], true);
    assert_eq!(done("f3")["repaired"], false);
    assert!(ev.iter().any(|e| e["type"] == "note"
        && e["message"]
            .as_str()
            .unwrap()
            .contains("cut to fit the limits")));
    let f2 = v["participants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["agent"].as_str().unwrap().starts_with("f2"))
        .unwrap();
    assert_eq!(f2["final_position"], "Use SQLite.", "cut at the sentence");

    let bad = env.cadre(&[
        "--json", "debate", "Q?", "--agents", "f1,f2", "--limit", "words=3",
    ]);
    assert_eq!(bad.status.code(), Some(2));
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&bad.stdout),
        String::from_utf8_lossy(&bad.stderr)
    );
    assert!(said.contains("decision, detail, arguments"), "{said}");
}

#[test]
fn rerun_repeats_a_debate_with_the_settings_given() {
    let env = Env::new("rerun");
    env.config(&three_fakes(
        &env,
        judgement("winner", "B", &[("A", 6.0), ("B", 9.0)]),
    ));
    let first = stdout_json(&env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
    ]));
    let o = env.cadre(&[
        "--json", "rerun", "last", "--agents", "f1,f2", "--rounds", "0", "--length", "short",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_ne!(v["run"], first["run"]);
    assert_eq!(v["question"], "Which store?");
    assert_eq!(v["participants"].as_array().unwrap().len(), 2);
    assert_eq!(v["rounds_run"], 0);
    assert_eq!(v["length"], "short");
    assert_eq!(
        v["judge"]["agent"], first["judge"]["agent"],
        "the judge carries over"
    );
    assert!(events(&o).iter().any(|e| e["type"] == "note"
        && e["message"]
            .as_str()
            .unwrap()
            .contains(&format!("a rerun of {}", first["run"].as_str().unwrap()))));
}

#[test]
fn debate_out_copies_the_report() {
    let env = Env::new("debate-out");
    env.config(&three_fakes(
        &env,
        judgement("winner", "B", &[("A", 6.0), ("B", 9.0), ("C", 5.0)]),
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
        "--out",
        "reports",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    let copied = env.dir.join("work/reports/debate.html");
    assert!(copied.exists());
    assert!(v["files"][0]
        .as_str()
        .unwrap()
        .ends_with("work/reports/debate.html"));
}

#[test]
fn a_tie_exits_5() {
    let env = Env::new("tie");
    env.config(&three_fakes(
        &env,
        judgement("tie", "", &[("A", 8.0), ("B", 8.0), ("C", 5.0)]),
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
    ]);
    assert_eq!(o.status.code(), Some(5));
    assert!(stdout_json(&o)["winner"].is_null());
}

#[test]
fn quorum_lost_exits_4_and_all_timeouts_exit_6() {
    let env = Env::new("quorum");
    let ok = env.fixture("ok", json!({"opening": position("p"), "rebuttal": rebuttal("hold", "p"), "judge": judgement("winner", "A", &[("A", 5.0)])}));
    let bad = env.fixture(
        "bad",
        json!({"default": {"error": "not_signed_in", "message": "please log in"}}),
    );
    let slow = env.fixture(
        "slow",
        json!({"default": {"delay_ms": 3000, "reply": position("late")}}),
    );
    env.config(&format!(
        "timeout_secs = 1\n\n{}{}{}{}",
        fake("ok", &ok),
        fake("bad", &bad),
        fake("slow1", &slow),
        fake("slow2", &slow)
    ));
    let o = env.cadre(&[
        "--json", "debate", "Q", "--agents", "ok,bad", "--judge", "ok",
    ]);
    assert_eq!(o.status.code(), Some(4));
    assert!(stdout_json(&o)["error"]["message"]
        .as_str()
        .unwrap()
        .contains("please log in"));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Q",
        "--agents",
        "slow1,slow2",
        "--judge",
        "ok",
    ]);
    assert_eq!(
        o.status.code(),
        Some(6),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn bad_output_is_repaired_once_then_kept_as_degraded() {
    let env = Env::new("repair");
    let judge = judgement("winner", "A", &[("A", 7.0), ("B", 6.0), ("C", 2.0)]);
    let a = env.fixture("a", json!({"opening": ["I think Postgres.", position("Postgres")], "rebuttal": rebuttal("hold", "Postgres"), "judge": judge}));
    let b = env.fixture(
        "b",
        json!({"opening": position("SQLite"), "rebuttal": rebuttal("concede", "Postgres")}),
    );
    let c = env.fixture("c", json!({"default": "Honestly, files. No JSON from me."}));
    env.config(&format!(
        "{}{}{}",
        fake("a", &a),
        fake("b", &b),
        fake("c", &c)
    ));
    let o = env.cadre(&["--json", "debate", "Q", "--agents", "a,b,c", "--judge", "a"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let ev = events(&o);
    assert!(ev.iter().any(|e| e["type"] == "turn_finished"
        && e["label"] == "A"
        && e["phase"] == "opening"
        && e["repaired"] == true));
    assert!(ev
        .iter()
        .any(|e| e["type"] == "turn_finished" && e["label"] == "C" && e["degraded"] == true));
    let v = stdout_json(&o);
    assert_eq!(v["participants"][2]["degraded"], true);
    assert_eq!(v["participants"][1]["final_stance"], "concede");
}

#[test]
fn panel_judging_excludes_self_scores() {
    let env = Env::new("panel");
    let mut cfg = String::new();
    // Each judge rates itself 10 (ignored) and the others as below; B wins on others' scores.
    let views = [
        ("p1", "A", [("A", 10.0), ("B", 8.0), ("C", 4.0)]),
        ("p2", "B", [("A", 6.0), ("B", 10.0), ("C", 5.0)]),
        ("p3", "C", [("A", 5.0), ("B", 9.0), ("C", 10.0)]),
    ];
    for (name, _, scores) in views {
        let fx = env.fixture(name, json!({"opening": position(name), "rebuttal": rebuttal("hold", name), "panel": judgement("winner", "B", &scores)}));
        cfg.push_str(&fake(name, &fx));
    }
    env.config(&cfg);
    let o = env.cadre(&[
        "--json", "debate", "Q", "--agents", "p1,p2,p3", "--judge", "panel",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["judge"]["mode"], "panel");
    assert_eq!(v["winner"]["label"], "B");
    // B: (8 + 9) / 2 per category = 8.5, total 34; A: (6 + 5) / 2 = 5.5, total 22.
    assert_eq!(v["scores"][0]["total"], 34.0);
    let a = v["scores"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["label"] == "A")
        .unwrap();
    assert_eq!(a["total"], 22.0);
}

#[test]
fn exec_adapter_runs_any_cli_and_kills_on_timeout() {
    let env = Env::new("exec");
    // One reply that satisfies every phase's schema, so a dumb CLI can play.
    let reply = |p: &str| {
        let all = json!({"position": p, "claims": [], "confidence": 0.5, "strongest_objection": "o", "response": "r", "stance": "hold", "moved_by": "", "outcome": "winner", "winner": "A", "question_summary": "q", "decision": "A is right", "detail": "d", "arguments": [{"point": "l", "by": ["A"]}], "counterarguments": [{"point": "d", "by": ["B"], "response": "r", "status": "answered"}], "conceded": [], "scores": [{"participant": "A", "evidence": 9, "logic": 9, "objection": 9, "practicality": 9, "reason": "r"}, {"participant": "B", "evidence": 1, "logic": 1, "objection": 1, "practicality": 1, "reason": "r"}]});
        env.fixture(p, all)
    };
    let (tabs, spaces) = (reply("Tabs"), reply("Spaces"));
    // Prompt on stdin, answer on stdout: the minimum contract for an exec agent.
    env.config(&format!(
        "[agents.sh1]\nkind = \"exec\"\ncommand = \"sh\"\nargs = [\"-c\", \"cat > /dev/null; cat {tabs}\"]\n\n[agents.sh2]\nkind = \"exec\"\ncommand = \"sh\"\nargs = [\"-c\", \"cat > /dev/null; echo 'Here it is:'; cat {spaces}\"]\n\n[agents.hang]\nkind = \"exec\"\ncommand = \"sh\"\nargs = [\"-c\", \"sleep 30 & sleep 30\"]\ntimeout_secs = 1\n"
    ));
    let start = std::time::Instant::now();
    let o = env.cadre(&[
        "--json",
        "debate",
        "Tabs or spaces?",
        "--agents",
        "sh1,sh2,hang",
        "--judge",
        "sh1",
    ]);
    assert!(
        start.elapsed().as_secs() < 20,
        "the hung agent was not killed"
    );
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["winner"]["agent"], "sh1");
    let ev = events(&o);
    assert!(ev
        .iter()
        .any(|e| e["type"] == "turn_failed" && e["agent"] == "hang" && e["class"] == "timeout"));
}

#[test]
fn nested_runs_and_small_rosters_are_refused() {
    let env = Env::new("guards");
    let fx = env.fixture("x", json!({"default": position("p")}));
    env.config(&fake("x", &fx));
    let mut c = Command::new(env!("CARGO_BIN_EXE_cadre"));
    let o = c
        .args(["--json", "debate", "Q", "--agents", "x,x"])
        .env("CADRE_HOME", env.dir.join("state"))
        .env("CADRE_CONFIG", env.dir.join("config.toml"))
        .env("CADRE_DEPTH", "1")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let o = env.cadre(&["--json", "debate", "Q", "--agents", "x"]);
    assert_eq!(o.status.code(), Some(3));
    let o = env.cadre(&["--json", "debate", "Q", "--agents", "x,nope"]);
    assert_eq!(o.status.code(), Some(2));
}

fn onepager() -> Value {
    json!({
        "title": "Passkeys For Sign-in",
        "question": "Should we move sign-in to passkeys?",
        "answer": "Yes: **sign-in time falls from 34 s to 6 s**.",
        "reasons": [
            {"point": "Faster.", "perspectives": [{"by": "A", "gist": "Median sign-in drops to 6 s.", "claims": [{"stance": "supports", "says": "**6 s** median."}]}]},
            {"point": "Fewer resets.", "perspectives": [{"by": "B", "gist": "Password resets fall sharply.", "claims": [{"stance": "supports", "says": "Resets fall **80%**."}]}, {"by": "C", "gist": "Device loss brings new support work.", "claims": [{"stance": "dissents", "says": "Device loss adds support."}]}]},
            {"point": "Wide support.", "perspectives": [{"by": "C", "gist": "Every major browser has it.", "claims": [{"stance": "supports", "says": "Every major browser."}]}]}
        ],
        "differing": [{"by": ["C"], "view": "Keep passwords a year.", "outcome": "overruled", "why": "Two systems cost more."}],
        "next_step": "No decision needed: for information."
    })
}

fn collab_config(env: &Env, content: Value, fix: Option<Value>) -> String {
    let mut cfg = String::new();
    for name in ["c1", "c2", "c3"] {
        let mut fx = json!({
            "draft": content.clone(),
            "critique": {"reviews": [{"draft": "A", "keep": ["k"], "change": [], "missing": []}, {"draft": "B", "keep": [], "change": ["c"], "missing": []}, {"draft": "C", "keep": [], "change": [], "missing": ["m"]}]},
            "synthesis": {"content": content.clone(), "provenance": [{"element": "summary", "from": ["A", "C"]}]},
            "check": {"checks": [{"check": "1", "pass": true, "reason": "ok"}]}
        });
        if let Some(f) = &fix {
            fx["fix"] = json!({"content": f, "provenance": []});
        }
        let path = env.fixture(name, fx);
        cfg.push_str(&fake(name, &path));
    }
    cfg
}

#[test]
fn a_collab_reruns_with_its_brief_and_new_agents_and_lead() {
    let env = Env::new("collab-rerun");
    env.config(&collab_config(&env, onepager(), None));
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,c2,c3",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );

    let o = env.cadre(&[
        "--json", "rerun", "last", "--agents", "c1,c2", "--lead", "c2",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["recipe"], "onepager");
    let dir = std::path::PathBuf::from(v["run_dir"].as_str().unwrap());
    let run: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("run.json")).unwrap()).unwrap();
    assert_eq!(run["inputs"]["brief"], "Spike passkeys");
    assert_eq!(run["inputs"]["lead"], "c2");
    assert_eq!(run["inputs"]["agents"].as_array().unwrap().len(), 2);

    // Debate settings, and a lead outside the agents, are refused.
    let o = env.cadre(&["--json", "rerun", "last", "--rounds", "2"]);
    assert_eq!(o.status.code(), Some(2));
    let o = env.cadre(&["--json", "rerun", "last", "--lead", "c3"]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn onepager_renders_markdown_html_and_a_user_template() {
    let env = Env::new("onepager");
    env.config(&collab_config(&env, onepager(), None));
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,c2,c3",
        "--out",
        "md",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    let md = std::fs::read_to_string(v["files"][0].as_str().unwrap()).unwrap();
    assert!(md.starts_with("# Passkeys For Sign-in"));
    assert!(md.contains("## Differing opinions"));
    assert!(md.contains(", against: Device loss brings new support work."));
    assert!(md.contains("     - Against: Device loss adds support."));
    assert_eq!(v["provenance"][0]["from"][0], "c1:c1-model");
    assert!(v["remaining_failures"].as_array().unwrap().is_empty());

    let o = env.cadre(&[
        "--json", "show", "last", "--format", "html", "--out", "html",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let html = std::fs::read_to_string(env.dir.join("work/html/onepager.html")).unwrap();
    assert!(html.len() < 1_000_000);
    assert!(fetches(&html).is_empty(), "{:?}", fetches(&html));
    let bundle = extract_bundle(&html);
    assert_eq!(bundle["kind"], "onepager");
    assert!(bundle["onepager"]["content"]["answer"]
        .as_str()
        .unwrap()
        .contains("**sign-in time falls from 34 s to 6 s**"));
    assert!(!bundle["icons"].as_object().unwrap().is_empty());

    let t = env.dir.join("t.html");
    std::fs::write(&t, "<html><head><title>{{title}}</title></head><body class=mine>{{answer}}{{section:why}}</body></html>").unwrap();
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,c2,c3",
        "--template",
        t.to_str().unwrap(),
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let out = std::fs::read_to_string(stdout_json(&o)["files"][0].as_str().unwrap()).unwrap();
    assert!(
        out.contains("<body class=mine>")
            && out.contains("<title>Passkeys For Sign-in</title>")
            && out.contains("id=\"why\"")
    );

    std::fs::write(&t, "<html>no slots</html>").unwrap();
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "x",
        "--agents",
        "c1,c2,c3",
        "--template",
        t.to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn mock_fails_a_check_then_is_fixed_once() {
    let env = Env::new("mock");
    let screen = |html: &str| json!({"title": "Billing", "shell": "web", "notes": "n", "screens": [{"name": "Plan", "state": "The plan.", "path": "/billing", "html": html}]});
    let bad = screen("<script src=\"https://cdn.example/x.js\"></script><div class=app>Plan</div>");
    let good = screen("<div class=app>Pro plan</div>");
    env.config(&collab_config(&env, bad, Some(good)));
    let o = env.cadre(&[
        "--json",
        "collab",
        "mock",
        "Billing page",
        "--agents",
        "c1,c2,c3",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["fixed"], true);
    assert!(
        v["remaining_failures"].as_array().unwrap().is_empty(),
        "{v}"
    );
    let html = std::fs::read_to_string(v["files"][0].as_str().unwrap()).unwrap();
    assert!(html.len() < 1_000_000);
    assert!(fetches(&html).is_empty(), "{:?}", fetches(&html));
    assert!(!html.contains("cdn.example"));
    let bundle = extract_bundle(&html);
    assert_eq!(bundle["kind"], "mock");
    assert_eq!(bundle["mock"]["content"]["shell"], "web");
    assert!(bundle["mock"]["content"]["screens"][0]["html"]
        .as_str()
        .unwrap()
        .contains("Pro plan"));

    let o = env.cadre(&["--json", "templates", "export", "tpl"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let mock_t = env.dir.join("work/tpl/mock.html");
    assert!(mock_t.exists() && env.dir.join("work/tpl/onepager.html").exists());
    let o = env.cadre(&["--json", "templates", "export", "tpl"]);
    assert_eq!(o.status.code(), Some(2));
    let edited = std::fs::read_to_string(&mock_t)
        .unwrap()
        .replace("<body", "<body class=ours");
    std::fs::write(&mock_t, edited).unwrap();
    let o = env.cadre(&[
        "--json",
        "show",
        "last",
        "--template",
        mock_t.to_str().unwrap(),
        "--out",
        "re",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let html = std::fs::read_to_string(env.dir.join("work/re/mock.html")).unwrap();
    assert!(html.contains("class=ours") && html.contains("Pro plan"));
}

#[test]
fn epic_is_written_and_apply_is_a_dry_run_without_yes() {
    let env = Env::new("epic");
    let epic = json!({
        "epic": {"title": "Offline mode", "description": "Work offline.", "design": "Queue writes.", "acceptance": "Airplane mode works.", "priority": 1},
        "features": [{"key": "f1", "title": "Queue", "description": "A write queue.", "design": "", "acceptance": "Writes survive restart.", "priority": 1}],
        "tasks": [
            {"key": "t1", "feature": "f1", "title": "Store", "description": "Persist the queue.", "design": "", "acceptance": "Test passes.", "priority": 1, "depends_on": []},
            {"key": "t2", "feature": "f1", "title": "Flush", "description": "Flush on reconnect.", "design": "", "acceptance": "Test passes.", "priority": 2, "depends_on": ["t1"]}
        ]
    });
    env.config(&collab_config(&env, epic, None));
    let o = env.cadre(&[
        "--json",
        "collab",
        "epic",
        "Offline mode",
        "--agents",
        "c1,c2,c3",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let files: Vec<String> = stdout_json(&o)["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap().to_string())
        .collect();
    assert!(
        files.iter().any(|f| f.ends_with("epic.json"))
            && files.iter().any(|f| f.ends_with("apply.sh"))
    );
    let o = env.cadre(&["--json", "apply", "last"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["tasks"], 2);
    assert_eq!(v["dependencies"], 1);
}

#[test]
fn resume_replays_finished_turns() {
    let env = Env::new("resume");
    env.config(&three_fakes(
        &env,
        judgement("winner", "C", &[("A", 6.0), ("B", 7.0), ("C", 9.0)]),
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f2",
    ]);
    assert_eq!(o.status.code(), Some(0));
    let run_dir = PathBuf::from(stdout_json(&o)["run_dir"].as_str().unwrap());
    std::fs::remove_file(run_dir.join("result.json")).unwrap();
    std::fs::remove_file(run_dir.join("turns/judge-J1.json")).unwrap();
    let id = run_dir.file_name().unwrap().to_str().unwrap().to_string();
    let o = env.cadre(&["--json", "resume", &id]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(stdout_json(&o)["winner"]["agent"], "f3:f3-model");
    let ev = events(&o);
    let cached = ev
        .iter()
        .filter(|e| e["type"] == "turn_finished" && e["cached"] == true)
        .count();
    assert_eq!(cached, 6, "three openings and three rebuttals replay");
    assert!(ev
        .iter()
        .any(|e| e["type"] == "turn_started" && e["phase"] == "judge"));
    assert!(Path::new(&run_dir.join("result.json")).exists());
}

#[test]
fn question_can_come_from_stdin_and_judge_defaults_to_the_most_used_agent() {
    let env = Env::new("stdin");
    let judge = judgement("winner", "A", &[("A", 9.0), ("B", 2.0)]);
    let sessions = env.dir.join("sessions-g2");
    std::fs::create_dir_all(&sessions).unwrap();
    for i in 0..3 {
        std::fs::write(sessions.join(format!("{i}.jsonl")), "{}").unwrap();
    }
    let g1 = env.fixture("g1", json!({"opening": position("p"), "rebuttal": rebuttal("hold", "p"), "judge": judge.clone()}));
    let g2 = env.fixture(
        "g2",
        json!({"opening": position("q"), "rebuttal": rebuttal("hold", "q"), "judge": judge}),
    );
    env.config(&format!(
        "{}[agents.g2]\nkind = \"fake\"\nfixtures = \"{g2}\"\nsessions = [\"{}\"]\n",
        fake("g1", &g1),
        sessions.display()
    ));
    let o = env.cadre_stdin(
        &["--json", "debate", "--agents", "g1,g2"],
        Some("A question from stdin?"),
    );
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["question"], "A question from stdin?");
    assert_eq!(v["judge"]["agent"], "g2");
    assert!(v["judge"]["source"]
        .as_str()
        .unwrap()
        .contains("3 sessions"));
}

#[test]
fn skill_install_writes_once_where_each_agent_looks() {
    let env = Env::new("skill");
    let o = env.cadre(&["skill"]);
    let printed = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(printed.starts_with("---\nname: cadre\n"), "{printed}");

    let dry = stdout_json(&env.cadre(&[
        "--json",
        "skill",
        "install",
        "--agents",
        "claude,codex,agy",
        "--dry-run",
    ]));
    assert!(dry["installed"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["status"] == "would write"));
    assert!(!env.dir.join(".claude/skills/cadre/SKILL.md").exists());

    let v =
        stdout_json(&env.cadre(&["--json", "skill", "install", "--agents", "claude,codex,agy"]));
    let paths: Vec<&str> = v["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["path"].as_str().unwrap())
        .collect();
    // Codex reads the shared folder, so it gets no copy of its own.
    assert_eq!(paths.len(), 3, "{paths:?}");
    for p in [
        ".agents/skills/cadre/SKILL.md",
        ".claude/skills/cadre/SKILL.md",
        ".gemini/config/skills/cadre/SKILL.md",
    ] {
        let text = std::fs::read_to_string(env.dir.join(p)).unwrap();
        assert_eq!(text, printed, "{p}");
    }

    std::fs::write(env.dir.join(".claude/skills/cadre/SKILL.md"), "old").unwrap();
    let again = stdout_json(&env.cadre(&["--json", "skill", "install", "--agents", "claude,agy"]));
    let status: Vec<&str> = again["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["status"].as_str().unwrap())
        .collect();
    assert_eq!(status, ["updated", "unchanged"]);

    let shared = stdout_json(&env.cadre(&["--json", "skill", "install"]));
    assert_eq!(shared["installed"][0]["agent"], "shared");

    let bad = env.cadre(&["--json", "skill", "install", "--agents", "nope"]);
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn an_exec_agent_can_take_its_system_prompt_from_a_written_file() {
    let env = Env::new("exec-files");
    // Fails loudly if the system text reaches stdin, or the file is missing.
    let script = r#"in=$(cat)
sys=$(cat "$SYS_FILE")
say() { printf '{"role":"assistant","content":%s}\n' "$1"; }
case "$in" in *harness*) say '"system text leaked into the prompt"'; exit 0;; esac
case "$sys" in *harness*) ;; *) say '"no system file"'; exit 0;; esac
case "$in" in
  *17*) say '"{\"answer\": \"forty-two\", \"sum\": 42}"';;
  *MARMALADE*) say '"MARMALADE"';;
  *) printf '{"role":"user","content":"ignored"}\n'; say '"pineapple"';;
esac
"#;
    let path = env.dir.join("agent.sh");
    std::fs::write(&path, script).unwrap();
    env.config(&format!(
        "[agents.filer]\nkind = \"exec\"\ncommand = \"sh\"\nargs = [\"{}\"]\nenv = {{ SYS_FILE = \"{{files}}/prompts/system.md\" }}\n\n[agents.filer.files]\n\"prompts/system.md\" = \"---\\ntools: []\\n---\\n{{system}}\\n\"\n\n[agents.filer.output]\nformat = \"ndjson\"\ntype_key = \"role\"\nevent_type = \"assistant\"\ntext = \"/content\"\n",
        path.display()
    ));
    let o = env.cadre(&["--json", "agents", "test", "filer"]);
    let v = stdout_json(&o);
    assert_eq!(v["passed"], true, "{v}");
    // The per-call folders are gone.
    let leftovers = walk_names(&env.dir.join("state"));
    assert!(
        !leftovers.iter().any(|n| n.ends_with(".files")),
        "{leftovers:?}"
    );
}

fn walk_names(p: &Path) -> Vec<String> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            out.push(e.file_name().to_string_lossy().to_string());
            if e.path().is_dir() {
                out.extend(walk_names(&e.path()));
            }
        }
    }
    out
}

/// A stand-in for the GitHub CLI: logs its arguments and prints a gist URL.
fn fake_gh(env: &mut Env) -> PathBuf {
    let bin = env.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = env.dir.join("gh.log");
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> {}\nif [ \"$2\" = create ]; then echo https://gist.github.com/someone/abc123def; fi\n",
        log.display()
    );
    let gh = bin.join("gh");
    std::fs::write(&gh, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    env.var("PATH", &path);
    log
}

/// Extracts the inlined `#cadre-bundle` JSON payload from a rendered HTML page.
fn extract_bundle(html: &str) -> Value {
    let marker = "<script type=\"application/json\" id=\"cadre-bundle\">";
    let start = html.find(marker).expect("missing #cadre-bundle") + marker.len();
    let end = start
        + html[start..]
            .find("</script>")
            .expect("unclosed #cadre-bundle");
    serde_json::from_str(&html[start..end]).expect("invalid #cadre-bundle JSON")
}

/// Every reference in a page that would fetch from the network.
fn fetches(html: &str) -> Vec<&str> {
    [
        "src=\"http",
        "src='http",
        "src=\"//",
        "url(http",
        "url(//",
        "@import",
        "<link rel=\"stylesheet\" href=\"http",
    ]
    .into_iter()
    .filter(|p| html.contains(p))
    .collect()
}

#[test]
fn a_debate_renders_as_markdown_at_every_length() {
    let env = Env::new("debate-md");
    let mut judge = judgement("winner", "B", &[("A", 6.0), ("B", 9.0), ("C", 5.0)]);
    judge["detail"] = json!("# Not a heading | nor a cell.");
    let mut cfg = three_fakes(&env, judge);
    let bad = env.fixture(
        "bad",
        json!({"default": {"error": "not_signed_in", "message": "please log in"}}),
    );
    cfg.push_str(&fake("bad", &bad));
    env.config(&cfg);
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3,bad",
        "--judge",
        "f1",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let run = stdout_json(&o)["run"].as_str().unwrap().to_string();
    let html = std::fs::read_to_string(stdout_json(&o)["files"][0].as_str().unwrap()).unwrap();
    assert!(fetches(&html).is_empty(), "{:?}", fetches(&html));
    assert!(html.contains("id=\"cadre-bundle\"") && html.contains("cadre-file"));

    let md = |length: &str| {
        let o = env.cadre(&[
            "--json", "show", &run, "--format", "md", "--length", length, "--out", length,
        ]);
        assert_eq!(
            o.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
        let v = stdout_json(&o);
        assert!(v["files"][0]
            .as_str()
            .unwrap()
            .ends_with(&format!("{length}/debate.md")));
        std::fs::read_to_string(env.dir.join(format!("work/{length}/debate.md"))).unwrap()
    };
    let short = md("short");
    for part in [
        "# Debate: Which store should we use?\n",
        "**Decision:** Use **SQLite** until writes outgrow one machine.",
        "\\# Not a heading \\| nor a cell.",
        "*Decided by the judges (1 dropped out). Won by f2 (f2-model).*",
        "## How the panel moved\n\n| Agent | Score | Stance | Shift |",
        "## Why\n\n1. One file is enough at this size. (f2)\n2. Migration later is cheap. (f2, f3)\n",
        "## Counterargument\n\n- Concurrent writers will block. (f1)\n  *Answered:* Writes are rare here.\n",
        "bad (bad-model) dropped out: NotSignedIn: please log in",
        "\n---\n\ncadre run ",
    ] {
        assert!(short.contains(part), "short is missing {part}:\n{short}");
    }
    assert!(!short.contains("## Scores") && !short.contains("Backups need care"));
    let page = md("page");
    assert!(page.contains("## Counterarguments") && page.contains("*Still open:* Untested."));
    assert!(
        page.contains("| f2 (f2-model) | 9 | 9 | 9 | 9 | **36** |"),
        "{page}"
    );
    assert!(!page.contains("## Conceded"));
    let full = md("full");
    for part in [
        "## Conceded",
        "## Why the scores",
        "## Final positions",
        "- **f1** (hold): Use Postgres",
    ] {
        assert!(full.contains(part), "full is missing {part}:\n{full}");
    }

    // A tie says so.
    let env = Env::new("tie-md");
    env.config(&three_fakes(
        &env,
        judgement("tie", "", &[("A", 8.0), ("B", 8.0), ("C", 5.0)]),
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
    ]);
    assert_eq!(o.status.code(), Some(5));
    let o = env.cadre(&["--json", "show", "last", "--format", "md"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let md = std::fs::read_to_string(stdout_json(&o)["files"][0].as_str().unwrap()).unwrap();
    assert!(md.contains("*Tie: no single answer won.*"), "{md}");
}

#[test]
fn share_shows_asks_uploads_links_and_removes() {
    let mut env = Env::new("share");
    let log = fake_gh(&mut env);
    let mut judge = judgement("winner", "B", &[("A", 6.0), ("B", 9.0), ("C", 5.0)]);
    judge["detail"] = json!("Rotate the key sk-abcdefghijklmnopqrstuvwx1234 first.");
    env.config(&three_fakes(&env, judge));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let report = stdout_json(&o)["files"][0].as_str().unwrap().to_string();
    let run_dir = PathBuf::from(stdout_json(&o)["run_dir"].as_str().unwrap());

    // A dry run writes the files and uploads nothing (defaults to `last` when run is omitted).
    let o = env.cadre(&["--json", "share", "--dry-run"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["target"], "gist");
    assert!(
        v["warnings"][0]
            .as_str()
            .unwrap()
            .contains("an API key (sk-abcd"),
        "{v}"
    );
    let files: Vec<String> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap().to_string())
        .collect();
    assert!(
        files[0].ends_with("/share/debate-which-store-should-we-use.md"),
        "{files:?}"
    );
    assert!(files[1].ends_with("/share/cadre.json"), "{files:?}");
    assert_eq!(
        files.len(),
        2,
        "default gist upload sends only md + cadre.json"
    );
    let bundle_text = std::fs::read_to_string(&files[1]).unwrap();
    let shared_bundle: Value = serde_json::from_str(&bundle_text).unwrap();
    assert_eq!(shared_bundle["bundleVersion"], 1);
    assert_eq!(shared_bundle["kind"], "debate");
    assert!(
        !bundle_text.contains(env.dir.to_str().unwrap()),
        "shared cadre.json leaked local path"
    );
    assert!(!log.exists(), "a dry run called gh");

    // Uploads directly without --yes (and defaults to the latest run).
    let o = env.cadre(&["--json", "share"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    let expected_viewer = "https://angusbezzina.github.io/cadre/view/#g=someone/abc123def";
    assert_eq!(v["url"], expected_viewer);
    assert_eq!(v["gist_url"], "https://gist.github.com/someone/abc123def");
    let called = std::fs::read_to_string(&log).unwrap();
    assert!(
        called.starts_with("gist create --desc Debate: Which store should we use? (cadre run "),
        "{called}"
    );
    assert!(called.find(".md").unwrap() < called.find("cadre.json").unwrap());
    assert!(!called.contains(".page.html"));
    let shares: Value =
        serde_json::from_str(&std::fs::read_to_string(run_dir.join("shares.json")).unwrap())
            .unwrap();
    assert_eq!(shares[0]["id"], "abc123def");
    assert_eq!(shares[0]["owner"], "someone");
    assert_eq!(shares[0]["url"], expected_viewer);
    assert_eq!(
        shares[0]["gist_url"],
        "https://gist.github.com/someone/abc123def"
    );
    // The page now copies its live viewer link, and its Markdown ends with it.
    let html = std::fs::read_to_string(&report).unwrap();
    let local_bundle = extract_bundle(&html);
    assert_eq!(local_bundle["shareUrl"], expected_viewer);
    assert_eq!(
        local_bundle["gistUrl"],
        "https://gist.github.com/someone/abc123def"
    );
    assert!(local_bundle["markdown"]
        .as_str()
        .unwrap()
        .contains(&format!("· {expected_viewer}\n")));

    let o = env.cadre(&["--json", "share", "--remove"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(std::fs::read_to_string(&log)
        .unwrap()
        .contains("gist delete abc123def --yes"));
    assert!(!run_dir.join("shares.json").exists());
    let after_remove = extract_bundle(&std::fs::read_to_string(&report).unwrap());
    assert!(after_remove.get("shareUrl").is_none() || after_remove["shareUrl"].is_null());
    let o = env.cadre(&["--json", "share", "--remove"]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn share_can_upload_with_your_own_command() {
    let env = Env::new("share-cmd");
    let mut cfg = collab_config(&env, onepager(), None);
    let sent = env.dir.join("sent");
    let sent_json = env.dir.join("sent.json");
    let sent_html = env.dir.join("sent.html");
    cfg = format!(
        "[share]\ncommand = \"cp {{md}} {sent} && cp {{json}} {sent_json} && cp {{html}} {sent_html} && echo uploaded: https://pages.example/{{run}}\"\nremove_command = \"echo gone {{url}} > {sent}.gone\"\n\n{cfg}",
        sent = sent.display(),
        sent_json = sent_json.display(),
        sent_html = sent_html.display(),
    );
    env.config(&cfg);
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,c2,c3",
        "--format",
        "html",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    let run = v["run"].as_str().unwrap().to_string();
    let html = std::fs::read_to_string(v["files"][0].as_str().unwrap()).unwrap();
    assert!(fetches(&html).is_empty(), "{:?}", fetches(&html));
    assert!(html.contains("<meta name=\"cadre-file\" content=\"passkeys-for-sign-in\">"));

    let o = env.cadre(&["--json", "share", &run, "--yes"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["url"], format!("https://pages.example/{run}"));
    assert_eq!(v["target"], "command");
    let md = std::fs::read_to_string(&sent).unwrap();
    assert!(md.starts_with("# Passkeys For Sign-in"));
    let j: Value = serde_json::from_str(&std::fs::read_to_string(&sent_json).unwrap()).unwrap();
    assert_eq!(j["kind"], "onepager");
    let h = std::fs::read_to_string(&sent_html).unwrap();
    assert!(!h.contains(" data-local") && h.contains("id=\"cadre-bundle\""));
    assert!(v["pages"][0].as_str().unwrap().ends_with("onepager.html"));

    // The mock and one-pager kinds re-render as Markdown too.
    let o = env.cadre(&["--json", "show", &run, "--format", "md", "--out", "md"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let md = std::fs::read_to_string(env.dir.join("work/md/onepager.md")).unwrap();
    assert!(
        md.trim_end()
            .ends_with(&format!("https://pages.example/{run}")),
        "{md}"
    );

    let o = env.cadre(&["--json", "share", &run, "--remove"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(std::fs::read_to_string(format!("{}.gone", sent.display()))
        .unwrap()
        .contains(&format!("gone https://pages.example/{run}")));
}

#[test]
fn share_viewer_url_config_and_bundle_schema() {
    let mut env = Env::new("share-viewer-url");
    let _log = fake_gh(&mut env);
    let fakes = three_fakes(
        &env,
        judgement("winner", "B", &[("A", 6.0), ("B", 9.0), ("C", 5.0)]),
    );

    // Custom viewer_url wraps gist links with the configured viewer base.
    env.config(&format!(
        "{fakes}\n[share]\nviewer_url = \"https://viewer.internal/cadre\"\n"
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Which store?",
        "--agents",
        "f1,f2,f3",
        "--judge",
        "f1",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let o = env.cadre(&["--json", "share", "last", "--yes"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(
        v["url"],
        "https://viewer.internal/cadre/#g=someone/abc123def"
    );
    assert_eq!(v["gist_url"], "https://gist.github.com/someone/abc123def");

    // Showing the shared debate in terminal prints Link: <viewer_url>.
    let shown = env.cadre(&["show", "last"]);
    let text = String::from_utf8_lossy(&shown.stdout).to_string();
    assert!(
        text.contains("Link: https://viewer.internal/cadre/#g=someone/abc123def"),
        "{text}"
    );

    // Empty viewer_url disables wrapping and returns the raw gist URL.
    env.config(&format!("{fakes}\n[share]\nviewer_url = \"\"\n"));
    let o = env.cadre(&["--json", "share", "last", "--yes"]);
    assert_eq!(o.status.code(), Some(0));
    let v = stdout_json(&o);
    assert_eq!(v["url"], "https://gist.github.com/someone/abc123def");

    // `cadre schema bundle` returns a valid JSON Schema for cadre.json.
    let o = env.cadre(&["schema", "bundle"]);
    assert_eq!(o.status.code(), Some(0));
    let schema: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(schema["properties"]["bundleVersion"]["const"], 1);
    assert!(schema["properties"]["debate"]["properties"]["movement"].is_object());
}

fn artifact_onepager(subhead: &str) -> Value {
    json!({
        "title": "Product Landing Page",
        "headline": "Keep what's yours, yours.",
        "subhead": subhead,
        "sections": [
            {
                "heading": "You handed it over because it was easy.",
                "body": "Your family photos and tax returns sit on rented servers.\n\n[Name] keeps them on your own Mac and iPhone."
            },
            {
                "heading": "Buy it once. Stop renting.",
                "body": "Mac app: **$99 once** for the first 300 buyers.\n\n- iPhone and iPad app free.\n- 14-day free trial, no credit card."
            }
        ],
        "notes": [
            {"topic": "Headline choice", "decision": "Four words a reader can repeat to a friend.", "by": ["A", "C"]}
        ],
        "differing": [
            {"by": ["B"], "view": "Put disk speed in the main flow.", "outcome": "overruled", "why": "Kept technical proof at the end."}
        ]
    })
}

#[test]
fn artifact_onepager_returns_finished_copy_catches_paraphrase_and_includes_content() {
    let env = Env::new("artifact-onepager");
    let paraphrased =
        artifact_onepager("Subhead in C's draft, paraphrased: your files stay private.");
    let verbatim = artifact_onepager("Family photos, tax returns, and private journals on your own Mac and iPhone, with private AI, for $99 once.");
    let mut cfg = collab_config(&env, paraphrased, Some(verbatim.clone()));
    // Add an extra usable fake agent outside the roster to verify roster/usable reporting.
    let extra_fx = env.fixture("c4", json!({"draft": verbatim}));
    cfg.push_str(&fake("c4", &extra_fx));
    env.config(&cfg);

    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Write a one-page landing page (marketing one-pager). Do not write a strategy memo about the page; write the page.",
        "--agents",
        "c1,c2,c3",
        "--out",
        "page",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let ev = events(&o);
    let started = ev.iter().find(|e| e["type"] == "run_started").unwrap();
    assert_eq!(started["roster"], json!(["c1", "c2", "c3"]));
    assert_eq!(started["roster_source"], "--agents");
    assert!(started["usable"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x == "c4"));
    assert_eq!(started["outside_roster"], json!(["c4"]));

    let v = stdout_json(&o);
    assert_eq!(
        v["fixed"], true,
        "paraphrase machine check should be caught and fixed"
    );
    assert_eq!(v["fix_attempted"], true);
    assert!(v["remaining_failures"].as_array().unwrap().is_empty());
    assert_eq!(v["roster"], json!(["c1", "c2", "c3"]));
    assert_eq!(v["outside_roster"], json!(["c4"]));
    assert_eq!(v["content"]["headline"], "Keep what's yours, yours.");
    assert!(v["content_file"]
        .as_str()
        .unwrap()
        .ends_with("out/content.json"));
    assert!(v["participants"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["draft_file"].as_str().unwrap().contains("turns/draft-")));

    let md = std::fs::read_to_string(v["files"][0].as_str().unwrap()).unwrap();
    assert!(md.starts_with("# Keep what's yours, yours.\n"), "{md}");
    assert!(md.contains("Family photos, tax returns, and private journals"));
    assert!(!md.contains("paraphrased"));
    assert!(!md.contains("## Next step"));
    assert!(!md.contains("**Question:**"));
    assert!(md.find("## Buy it once. Stop renting.").unwrap() < md.find("## Panel notes").unwrap());

    let o = env.cadre(&[
        "--json", "show", "last", "--format", "html", "--out", "html",
    ]);
    assert_eq!(o.status.code(), Some(0));
    let html = std::fs::read_to_string(env.dir.join("work/html/onepager.html")).unwrap();
    let bundle = extract_bundle(&html);
    assert_eq!(bundle["onepager"]["content"]["mode"], "artifact");
    assert_eq!(
        bundle["onepager"]["content"]["sections"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn remaining_check_failures_report_fixed_false_exit_7_and_warn_on_page() {
    let env = Env::new("checks-fail");
    let content = onepager();
    let mut cfg = String::new();
    for name in ["c1", "c2", "c3"] {
        let fx = json!({
            "draft": content.clone(),
            "critique": {"reviews": [{"draft": "A", "keep": ["k"], "change": [], "missing": []}, {"draft": "B", "keep": [], "change": ["c"], "missing": []}, {"draft": "C", "keep": [], "change": [], "missing": ["m"]}]},
            "synthesis": {"content": content.clone(), "provenance": [{"element": "summary", "from": ["A"]}]},
            "fix": {"content": content.clone(), "provenance": [{"element": "summary", "from": ["A"]}]},
            "check": {"checks": [{"check": "1", "pass": false, "reason": "bold clause missing a number"}]}
        });
        let path = env.fixture(name, fx);
        cfg.push_str(&fake(name, &path));
    }
    env.config(&cfg);

    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,c2,c3",
        "--format",
        "html",
    ]);
    assert_eq!(
        o.status.code(),
        Some(7),
        "remaining failures must exit 7, stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(
        v["fixed"], false,
        "fixed must be false when checks remain failing"
    );
    assert_eq!(v["fix_attempted"], true);
    let rem = v["remaining_failures"].as_array().unwrap();
    assert!(!rem.is_empty());

    // HTML page bundle carries remainingFailures so the page warns the reader.
    let html = std::fs::read_to_string(v["files"][0].as_str().unwrap()).unwrap();
    let bundle = extract_bundle(&html);
    assert!(!bundle["remainingFailures"].as_array().unwrap().is_empty());

    // Markdown also renders the unresolved check failures.
    let o_md = env.cadre(&["--json", "show", "last", "--format", "md", "--out", "md"]);
    assert_eq!(o_md.status.code(), Some(0));
    let md = std::fs::read_to_string(env.dir.join("work/md/onepager.md")).unwrap();
    assert!(md.contains("## Unresolved check failures"), "{md}");
    assert!(md.contains("bold clause missing a number"), "{md}");

    // Terminal summary names the failing check.
    let shown = env.cadre(&["show", "last"]);
    let text = String::from_utf8_lossy(&shown.stdout);
    assert!(
        text.contains("Checks still failing after the fix pass:"),
        "{text}"
    );
    assert!(text.contains("bold clause missing a number"), "{text}");
}

#[test]
fn rate_limited_draft_is_retried_and_substituted_when_allowed() {
    let env = Env::new("rate-limit-sub");
    let good = onepager();
    let reviews = json!({"reviews": [{"draft": "A", "keep": ["k"], "change": [], "missing": []}, {"draft": "B", "keep": ["k"], "change": [], "missing": []}, {"draft": "C", "keep": ["k"], "change": [], "missing": []}, {"draft": "D", "keep": ["k"], "change": [], "missing": []}]});
    let synth = json!({"content": good.clone(), "provenance": [{"element": "all", "from": ["A"]}]});
    let pass_checks = json!({"checks": [{"check": "1", "pass": true, "reason": "ok"}]});

    // Case 1: c2 hits rate_limited once, then succeeds on retry.
    let fx_ok = env.fixture(
        "ok",
        json!({"draft": good.clone(), "critique": reviews.clone(), "synthesis": synth.clone(), "check": pass_checks.clone()}),
    );
    let fx_flaky = env.fixture(
        "flaky",
        json!({
            "draft": [{"error": "rate_limited", "message": "429 try again"}, good.clone()],
            "critique": reviews.clone(),
            "synthesis": synth.clone(),
            "check": pass_checks.clone()
        }),
    );
    let fx_always_rl = env.fixture(
        "always_rl",
        json!({"draft": {"error": "rate_limited", "message": "usage limit reached"}}),
    );
    env.config(&format!(
        "{}{}{}{}{}",
        fake("c1", &fx_ok),
        fake("c2", &fx_flaky),
        fake("c3", &fx_ok),
        fake("c4", &fx_ok),
        fake("rl", &fx_always_rl),
    ));

    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,c2,c3",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    let c2 = v["participants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["agent"].as_str().unwrap().starts_with("c2"))
        .unwrap();
    assert_eq!(c2["draft"], "ok");
    assert_eq!(c2["retried"], true);

    // Case 2: rl stays rate-limited, no --substitute -> outside_roster names c4 and note mentions it.
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,rl,c3",
    ]);
    assert_eq!(o.status.code(), Some(0));
    let v = stdout_json(&o);
    assert!(v["outside_roster"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x == "c4"));
    let ev = events(&o);
    assert!(ev
        .iter()
        .any(|e| e["type"] == "note" && e["message"].as_str().unwrap().contains("--substitute")));

    // Case 3: rl stays rate-limited, WITH --substitute -> a usable outside agent fills in.
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "c1,rl,c3",
        "--substitute",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    let parts = v["participants"].as_array().unwrap();
    assert_eq!(
        parts.len(),
        4,
        "substitute should be added as 4th participant"
    );
    assert!(parts.iter().any(|p| p["substituted_for"]
        .as_str()
        .is_some_and(|s| s.starts_with("rl"))
        && p["draft"] == "ok"));
}

#[test]
fn doctor_json_marks_which_usable_agents_are_in_roster_and_unknown_models_explain_why() {
    let env = Env::new("doctor-roster");
    let fx = env.fixture("x", json!({"draft": onepager(), "critique": {"reviews": []}, "synthesis": {"content": onepager(), "provenance": []}, "check": {"checks": []}}));
    env.config(&format!(
        "roster = [\"f1\", \"f2\"]\n\n{}{}{}",
        fake("f1", &fx),
        fake("f2", &fx),
        fake("f3", &fx),
    ));
    let o = env.cadre(&["--json", "doctor"]);
    assert_eq!(o.status.code(), Some(0));
    let v = stdout_json(&o);
    assert_eq!(v["roster"], json!(["f1", "f2"]));
    assert_eq!(v["roster_source"], "config");
    let ua = v["usable_agents"].as_array().unwrap();
    let find = |n: &str| ua.iter().find(|x| x["name"] == n).unwrap();
    assert_eq!(find("f1")["in_roster"], true);
    assert_eq!(find("f2")["in_roster"], true);
    assert_eq!(find("f3")["in_roster"], false);
    assert!(find("f3")["reason"]
        .as_str()
        .unwrap()
        .contains("not in configured roster"));

    // Exec agent that reports no model includes model_reason explaining why model is null.
    let all = json!({
        "title": "Passkeys For Sign-in",
        "question": "Should we move sign-in to passkeys?",
        "answer": "Yes: **sign-in time falls to 6 s**.",
        "reasons": [
            {"point": "Faster.", "perspectives": [{"by": "A", "gist": "Median 6 s.", "claims": [{"stance": "supports", "says": "6 s."}]}]},
            {"point": "Cheaper.", "perspectives": [{"by": "B", "gist": "Fewer resets.", "claims": [{"stance": "supports", "says": "80% fewer."}]}]},
            {"point": "Broad.", "perspectives": [{"by": "A", "gist": "Every browser.", "claims": [{"stance": "supports", "says": "All browsers."}]}]}
        ],
        "differing": [],
        "next_step": "No decision needed: for information.",
        "reviews": [],
        "content": onepager(),
        "provenance": [{"element": "all", "from": ["A"]}],
        "checks": [{"check": "1", "pass": true, "reason": "ok"}]
    });
    let all_path = env.fixture("sh-all", all);
    env.config(&format!(
        "[agents.sh1]\nkind = \"exec\"\ncommand = \"sh\"\nargs = [\"-c\", \"cat > /dev/null; cat {all_path}\"]\n\n[agents.sh2]\nkind = \"exec\"\ncommand = \"sh\"\nargs = [\"-c\", \"cat > /dev/null; cat {all_path}\"]\n"
    ));
    let o = env.cadre(&[
        "--json",
        "collab",
        "onepager",
        "Spike passkeys",
        "--agents",
        "sh1,sh2",
    ]);
    assert_eq!(o.status.code(), Some(0));
    let v = stdout_json(&o);
    for p in v["participants"].as_array().unwrap() {
        assert!(p["model"].is_null());
        assert!(
            p["model_reason"].as_str().is_some_and(|r| !r.is_empty()),
            "expected model_reason when model is null: {p}"
        );
    }
}
