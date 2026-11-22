//! End-to-end runs of the binary against scripted agents: fake agents for the
//! protocols, and shell one-liners for the exec adapter. No model, no network.

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

struct Env {
    dir: PathBuf,
}

impl Env {
    fn new(name: &str) -> Env {
        let dir = std::env::temp_dir().join(format!("cadre-it-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("work")).unwrap();
        Env { dir }
    }

    fn fixture(&self, name: &str, v: Value) -> String {
        let p = self.dir.join(format!("{name}.json"));
        std::fs::write(&p, v.to_string()).unwrap();
        p.display().to_string()
    }

    fn config(&self, toml: &str) {
        std::fs::write(self.dir.join("config.toml"), toml).unwrap();
    }

    fn cadre(&self, args: &[&str]) -> Output {
        self.cadre_stdin(args, None)
    }

    fn cadre_stdin(&self, args: &[&str], stdin: Option<&str>) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_cadre"));
        c.args(args)
            .current_dir(self.dir.join("work"))
            .env("CADRE_HOME", self.dir.join("state"))
            .env("CADRE_CONFIG", self.dir.join("config.toml"))
            .env("CADRE_SHUFFLE", "0")
            .env("HOME", &self.dir)
            .env_remove("CADRE_DEPTH")
            .env_remove("CADRE_AGENTS")
            .env_remove("CADRE_JUDGE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        if let Some(s) = stdin {
            child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
        } else {
            drop(child.stdin.take());
        }
        child.wait_with_output().unwrap()
    }
}

fn stdout_json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}):\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    })
}

fn events(o: &Output) -> Vec<Value> {
    String::from_utf8_lossy(&o.stderr)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn position(p: &str) -> Value {
    json!({"position": p, "claims": [format!("{p} because of evidence")], "confidence": 0.7})
}

fn rebuttal(stance: &str, p: &str) -> Value {
    json!({"strongest_objection": "x", "response": "y", "stance": stance, "moved_by": if stance == "hold" { "" } else { "B: claim" }, "position": p, "claims": [], "confidence": 0.6})
}

fn judgement(outcome: &str, winner: &str, scores: &[(&str, f64)]) -> Value {
    json!({
        "outcome": outcome, "winner": winner, "rationale": "Because B is right.",
        "logic": ["first", "second"], "conceded": ["A conceded latency"], "dissent": "Cost.",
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
    assert_eq!(v["logic"].as_array().unwrap().len(), 2);
    let ev = events(&o);
    assert!(ev
        .iter()
        .any(|e| e["type"] == "phase_started" && e["phase"] == "rebuttal.1"));
    assert!(ev.iter().all(|e| e["schemaVersion"] == 1));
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
        let all = json!({"position": p, "claims": [], "confidence": 0.5, "strongest_objection": "o", "response": "r", "stance": "hold", "moved_by": "", "outcome": "winner", "winner": "A", "rationale": "A is right", "logic": ["l"], "conceded": [], "dissent": "d", "scores": [{"participant": "A", "evidence": 9, "logic": 9, "objection": 9, "practicality": 9, "reason": "r"}, {"participant": "B", "evidence": 1, "logic": 1, "objection": 1, "practicality": 1, "reason": "r"}]});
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
            {"point": "Faster.", "evidence": [{"by": "A", "stance": "supports", "says": "**6 s** median."}]},
            {"point": "Fewer resets.", "evidence": [{"by": "B", "stance": "supports", "says": "Resets fall **80%**."}, {"by": "C", "stance": "dissents", "says": "Device loss adds support."}]},
            {"point": "Wide support.", "evidence": [{"by": "C", "stance": "supports", "says": "Every major browser."}]}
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
    assert!(md.contains("dissents:*"));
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
    assert!(html.contains("<strong>sign-in time falls from 34 s to 6 s</strong>"));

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
    assert!(!html.contains("cdn.example"));
    assert!(html.contains("<div class=app>Pro plan</div>") && html.contains("data-shell=\"web\""));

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
