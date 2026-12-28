//! Exercise the executable, run store and rendered review together. All material
//! is synthetic. No agent binary, upstream service or network access is needed.
mod common;
use common::{events, stdout_json, Env};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

fn success(o: Output) -> Value {
    let result = stdout_json(&o);
    assert!(
        o.status.success(),
        "{result:#}\n{}",
        String::from_utf8_lossy(&o.stderr)
    );
    result
}

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn inputs(result: &Value) -> Value {
    read(Path::new(result["run_dir"].as_str().unwrap()).join("run.json"))["inputs"].take()
}

fn check(issue: Option<&str>) -> Value {
    let checks=(1..=6).map(|i|{
        let issue=issue.filter(|_|i==6);
        json!({"check":i.to_string(),"pass":issue.is_none(),"reason":issue.unwrap_or("Supported by the cited findings.")})
    }).collect::<Vec<_>>();
    json!({"checks":checks})
}

fn clean() -> Value {
    json!({"assessment":"The preview includes the requested price and renewal date. No changes needed.",
        "strengths":[],"takeaways":[],"actions":[],"questions":[],"next_steps":[],"dispositions":[]})
}

fn setup(name: &str, agents: &[(&str, Value)]) -> Env {
    let env = Env::new(name);
    let roster = agents.iter().map(|(a, _)| *a).collect::<Vec<_>>();
    let mut config = format!("roster = {roster:?}\n");
    for (name, extra) in agents {
        let mut script = json!({"review":{"findings":[]},"synthesis":clean(),"check":check(None)});
        script
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let path = env.fixture(name, script);
        config.push_str(&format!(
            "[agents.{name}]\nkind = \"fake\"\nfixtures = \"{path}\"\n"
        ));
    }
    env.config(&config);
    env
}

fn panel(name: &str) -> Env {
    setup(name, &[("north", json!({})), ("west", json!({}))])
}

fn page(env: &Env, id: &str) -> String {
    let o = env.cadre(&["show", id]);
    assert!(o.status.success());
    String::from_utf8(o.stdout).unwrap()
}

#[test]
fn a_complete_review_merges_onboarding_friction_and_can_be_read_offline() {
    let mut fixture: Value = serde_json::from_str(include_str!("fixtures/critique.json")).unwrap();
    fixture["report"]["recommendation"] =
        json!("Let people create a project before setting up a team.");
    fixture["report"]["rationale"] = json!("Setup prevents users from trying the product.");
    fixture["report"]["takeaways"][0]["headline"] = json!("Team setup blocks the first project");
    let run: Value = serde_json::from_str(include_str!("fixtures/critique-run.json")).unwrap();
    let mut synthesis = fixture["report"].clone();
    synthesis["takeaways"][0]
        .as_object_mut()
        .unwrap()
        .remove("agreement");
    let mut scripts = vec![];
    for p in fixture["participants"].as_array().unwrap() {
        let mut review = vec![];
        let mut challenge = vec![];
        let mut defence = vec![];
        for f in fixture["findings"].as_array().unwrap() {
            if f["label"] == p["label"] {
                review.push(f["original"].clone());
                defence.push(json!({"id":f["id"],"stance":"defend","reason":"The requirement is explicit.","revision":null}));
            } else {
                challenge.push(json!({"id":f["id"],"stance":"support","reason":"The supplied flow confirms this."}));
            }
        }
        scripts.push((
            p["agent"].as_str().unwrap(),
            json!({
                "review":{"findings":review},"challenge":{"responses":challenge},
                "defence":{"responses":defence},"synthesis":synthesis
            }),
        ));
    }
    let env = setup("critique-onboarding", &scripts);
    let path = env.dir.join("work/onboarding.md");
    let source = run["inputs"]["sources"][0]["text"].as_str().unwrap();
    fs::write(&path, source).unwrap();
    let o = env.cadre(&[
        "critique",
        "Assess onboarding",
        "--from",
        "onboarding.md",
        "--json",
    ]);
    let progress = events(&o);
    assert_eq!(
        progress.len(),
        String::from_utf8_lossy(&o.stderr).lines().count()
    );
    assert_eq!(progress[0]["kind"], "critique");
    assert_eq!(progress[0]["roster"], fixture["roster"]);
    assert_eq!(progress.last().unwrap()["type"], "run_finished");
    let r = success(o);
    assert_eq!(r["report"], fixture["report"]);
    assert_eq!(r["review_type"], "product");
    assert_eq!(r["max_rounds"], 1);
    assert_eq!(r["rounds_used"], 1);
    assert_eq!(r["stop_reason"], "resolved");
    assert_eq!(r["judges"], json!(["west", "east"]));
    assert_eq!(r["findings"].as_array().unwrap().len(), 4);
    let schema = success(env.cadre(&["schema", "critique"]));
    assert_eq!(
        schema["properties"]["schemaVersion"]["const"],
        r["schemaVersion"]
    );
    for key in schema["required"].as_array().unwrap() {
        assert!(r.get(key.as_str().unwrap()).is_some());
    }
    let html = fs::read_to_string(r["files"][0].as_str().unwrap()).unwrap();
    assert!(html.contains("Defer team settings"));
    assert!(html.contains("Team setup blocks the first project"));
    assert!(html.contains("Let people create a project before setting up a team."));
    assert!(!html.contains(source));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    fs::write(&path, "Changed while the review was underway.").unwrap();
    let id = r["run"].as_str().unwrap();
    let default = page(&env, id);
    assert!(default.contains("Defer team settings") && default.contains("day one"));
    assert!(!default.contains("A1 ·"));
    for length in ["short", "page", "full"] {
        let o = env.cadre(&["show", id, "--length", length, "--format", "md", "--json"]);
        assert!(events(&o).is_empty());
        let mut shown = success(o);
        let md = fs::read_to_string(shown["files"][0].as_str().unwrap()).unwrap();
        assert!(md.contains("Defer team settings") && md.contains("day one"));
        assert_eq!(md.contains("Findings and responses"), length == "full");
        shown["files"] = r["files"].clone();
        assert_eq!(shown, r);
    }
    let list = success(env.cadre(&["runs", "--json"]));
    assert_eq!(list["runs"][0]["kind"], "critique");
    assert_eq!(list["runs"][0]["subject"], "onboarding.md");
    let rerun = success(env.cadre(&[
        "rerun", id, "--rounds", "0", "--lead", "east", "--length", "short", "--json",
    ]));
    assert_ne!(rerun["run"], id);
    assert_eq!(rerun["lead"], "east");
    assert_eq!(rerun["rounds_used"], 0);
    assert_eq!(inputs(&rerun)["sources"], inputs(&r)["sources"]);
    assert_eq!(inputs(&rerun)["length"], "short");
    assert_eq!(success(env.cadre(&["show", id, "--json"])), r);
}

#[test]
fn clean_subjects_need_no_work_and_usage_errors_do_not_call_reviewers() {
    let mut env = panel("critique-clean");
    for kind in ["general", "proposal", "product", "code", "auto"] {
        let r = success(env.cadre_stdin(
            &["critique", "-", "--type", kind, "--json"],
            Some("Show price and renewal date in the preview."),
        ));
        assert_eq!(
            r["review_type"],
            if kind == "auto" { "general" } else { kind }
        );
        assert_eq!(r["report"], clean());
        assert_eq!(r["rounds_used"], 0);
        assert_eq!(r["judges"], json!(["west"]));
        assert!(!page(&env, "last").contains("Next steps"));
    }
    for flags in [
        vec![],
        vec![" "],
        vec!["--from", "missing.md"],
        vec!["--from", "-", "--from", "-"],
        vec!["-", "--from", "-"],
        vec!["--run", "last", "--from", "a"],
        vec!["test", "--rounds", "4"],
        vec!["test", "--lead", "east"],
        vec!["test", "--agents", "west,west"],
        vec!["test", "--type", "other"],
        vec!["--run", "last"],
        vec!["--run", "unknown"],
    ] {
        let args = [&["critique", "--json"][..], &flags].concat();
        let o = env.cadre(&args);
        assert_eq!(o.status.code(), Some(2), "{flags:?}: {o:?}");
        assert!(events(&o).is_empty());
    }
    assert_eq!(
        env.cadre(&["critique", "a", "--agents", "west"])
            .status
            .code(),
        Some(3)
    );
    env.var("CADRE_DEPTH", "1");
    assert_eq!(env.cadre(&["critique", "a"]).status.code(), Some(2));
}

#[test]
fn context_and_sources_stay_separate_and_aliases_cannot_overwrite_them() {
    let env = panel("critique-material");
    let work = env.dir.join("work");
    fs::create_dir(work.join("src")).unwrap();
    let source = work.join("src/plan.md");
    let original = format!("{}☀ end", "a".repeat(99_999));
    fs::write(&source, &original).unwrap();
    fs::write(work.join("critique.md"), "Notes").unwrap();
    fs::write(work.join("second.md"), "Second source").unwrap();
    let flags = [
        "critique",
        "Assess",
        "--from",
        "src/plan.md",
        "--from",
        "second.md",
        "--context",
        "critique.md",
        "--format",
        "md",
        "--grounded",
        "--json",
    ];
    let rejected = env.cadre(&[&flags[..], &["--out", "."]].concat());
    assert_eq!(rejected.status.code(), Some(2));
    assert!(events(&rejected).is_empty());
    let r = success(env.cadre(&[&flags[..], &["--out", "copy"]].concat()));
    let inp = inputs(&r);
    let sources = &inp["sources"];
    assert_eq!(sources[0]["name"], "src/plan.md");
    assert_eq!(sources[0]["text"].as_str().unwrap().len(), 99_999);
    assert_eq!(sources[1]["id"], "S2");
    assert_eq!(sources[2]["id"], "C1");
    assert_eq!(sources[2]["text"], "Notes");
    assert!(r["sources"][0].get("text").is_none());
    let md = fs::read_to_string(work.join("copy/critique.md")).unwrap();
    assert!(
        md.contains("truncated") && md.contains("cannot inspect"),
        "{md}"
    );
    assert_eq!(
        env.cadre(&["show", "last", "--out", "."]).status.code(),
        Some(2)
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&source, work.join("critique.html")).unwrap();
        fs::hard_link(&source, work.join("src/critique.md")).unwrap();
        for (dest, format) in [(".", "html"), ("src", "md")] {
            assert_eq!(
                env.cadre(&["show", "last", "--format", format, "--out", dest])
                    .status
                    .code(),
                Some(2)
            );
        }
    }
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
    assert_eq!(
        fs::read_to_string(work.join("critique.md")).unwrap(),
        "Notes"
    );
}

fn saved(env: &Env, id: &str, mut result: Value) -> PathBuf {
    let path = env.dir.join("state/runs").join(id);
    fs::create_dir_all(&path).unwrap();
    let run = json!({"id":id,"inputs":{"context":[{"text":"private context"}],"grounded":true}});
    fs::write(path.join("run.json"), run.to_string()).unwrap();
    result["run"] = json!(id);
    result["participants"] = json!([{"agent":"private identity"}]);
    fs::write(path.join("result.json"), result.to_string()).unwrap();
    path
}

#[test]
fn review_only_the_finished_work_and_pin_last_before_creating_a_run() {
    let env = panel("critique-saved");
    let old = saved(
        &env,
        "20000101-000001-a",
        json!({"kind":"collab","recipe":"doc",
        "content":{"title":"Roadmap","sections":[{"heading":"April","body":"Release the app."}],"notes":[{"topic":"private note","decision":"internal"}]}}),
    );
    let before = fs::read(old.join("result.json")).unwrap();
    let r = success(env.cadre(&["critique", "Feasibility", "--run", "last", "--json"]));
    assert_eq!(r["brief"], "Feasibility");
    assert_eq!(r["source_run"], "20000101-000001-a");
    assert!(inputs(&r).to_string().contains("Release the app."));
    assert_eq!(inputs(&r)["grounded"], false);
    assert!(!inputs(&r)["sources"].to_string().contains("private"));
    assert_eq!(
        env.cadre(&["show", "last", "--out", old.to_str().unwrap()])
            .status
            .code(),
        Some(2)
    );
    let cases = [
        (
            "files",
            json!({"title":"Example","files":[{"path":"lib.rs","content":"fn start() {}","by":["A"]},{"path":"build.sh","content":"exit 0"}]}),
            "lib.rs",
        ),
        (
            "mock",
            json!({"title":"Plans","shell":"web","screens":[{"name":"Upgrade","state":"Trial","html":"<p>Buy</p>"}]}),
            "<p>Buy</p>",
        ),
        (
            "onepager",
            json!({"title":"Shipping","question":"Now?","answer":"Wait.","reasons":[{"point":"No evidence."}],"next_step":"Gather evidence."}),
            "Gather evidence.",
        ),
        (
            "custom",
            json!({"title":"Recipe","sections":[{"body":"Finished text."}]}),
            "Finished text.",
        ),
        (
            "epic",
            json!({"epic":{"title":"Work","description":"Implementation","acceptance":"Measurable progress."},"features":[],"tasks":[]}),
            "Measurable progress.",
        ),
    ];
    for (n, (recipe, content, expected)) in cases.into_iter().enumerate() {
        let id = format!("20000102-00000{n}-abc");
        saved(
            &env,
            &id,
            json!({"kind":"collab","recipe":recipe,"content":content}),
        );
        let review = success(env.cadre(&["critique", "--run", &id[..15], "--json"]));
        assert_eq!(review["source_run"], id);
        assert!(inputs(&review)["sources"].to_string().contains(expected));
        if recipe == "mock" {
            assert!(review["coverage"].to_string().contains("HTML only"));
        }
        if recipe == "files" {
            assert_eq!(inputs(&review)["sources"][1]["name"], "build.sh");
        }
    }
    let debate = "20000103-000001-b";
    saved(
        &env,
        debate,
        json!({"kind":"debate","decision":"Wait.","arguments":[{"point":"Test first.","by":["private identity"]}],"counterarguments":[{"point":"Demand","response":"Try a pilot.","status":"answered"}]}),
    );
    let d = success(env.cadre(&["critique", "--run", debate, "--json"]));
    assert!(inputs(&d).to_string().contains("Try a pilot."));
    assert!(!inputs(&d)["sources"].to_string().contains("private"));
    let repeated = success(env.cadre(&["rerun", r["run"].as_str().unwrap(), "--json"]));
    assert_eq!(repeated["source_run"], r["source_run"]);
    assert_eq!(fs::read(old.join("result.json")).unwrap(), before);
    let bad = saved(
        &env,
        "20000104-000001-c",
        json!({"kind":"collab","recipe":"files","content":{}}),
    );
    for id in ["20000102", "20000104"] {
        let o = env.cadre(&["critique", "--run", id, "--json"]);
        assert_eq!(o.status.code(), Some(2));
        assert!(events(&o).is_empty());
    }
    fs::write(bad.join("result.json"), "{").unwrap();
    assert_eq!(
        env.cadre(&["critique", "--run", "20000104"]).status.code(),
        Some(2)
    );
    fs::remove_file(bad.join("result.json")).unwrap();
    assert_eq!(
        env.cadre(&["critique", "--run", "20000104"]).status.code(),
        Some(2)
    );
}

fn concern(quote: &str, point: &str, impact: &str, change: &str, severity: &str) -> Value {
    json!({"kind":"concern","point":point,"source":"S1","location":"excerpt","evidence":quote,
        "basis":"observed","impact":impact,"change":change,"severity":severity,"confidence":"high"})
}

fn takeaway(obs: &Value, id: &str, links: &[&str]) -> Value {
    json!({"id":id,"point":obs["point"],"impact":obs["impact"],"evidence":obs["evidence"],
        "severity":obs["severity"],"confidence":obs["confidence"],"findings":links,"dissent":""})
}

#[test]
fn recheck_a_contradictory_proposal_review_even_without_peer_rounds() {
    let quote = "Conversion will rise by 20%.";
    let mut obs = concern(
        quote,
        "The forecast has no baseline.",
        "The investment may miss its target.",
        "Run a pilot before rollout.",
        "high",
    );
    obs["kind"] = json!("assumption");
    obs["basis"] = json!("inferred");
    obs["confidence"] = json!("medium");
    let mut report = clean();
    report["assessment"] =
        json!("Treat the conversion lift as a hypothesis and validate it before expanding.");
    report["takeaways"] = json!([takeaway(&obs, "T1", &["A1"])]);
    report["actions"] = json!([{"takeaway":"T1","change":obs["change"],"verify":"Compare conversion with a control cohort over the same period."}]);
    report["next_steps"] = json!([
        "Record current conversion.",
        "Pilot the change.",
        "Expand only if the measured lift supports the forecast."
    ]);
    report["dispositions"] = json!([{"finding":"A1","outcome":"included","reason":"The proposal supplies no baseline."}]);
    let mut first = report.clone();
    first["assessment"] = json!("Roll out immediately.");
    let env = setup(
        "critique-forecast",
        &[
            (
                "north",
                json!({"review":{"findings":[obs]},"synthesis":first,"fix":report}),
            ),
            (
                "west",
                json!({"check":check(Some("The assessment says roll out immediately despite the pilot prerequisite. Require validation first.")),"check.2":check(None)}),
            ),
        ],
    );
    let r = success(env.cadre(&[
        "critique",
        "Proposal: Conversion will rise by 20%.",
        "--rounds",
        "0",
        "--json",
    ]));
    assert_eq!(r["review_type"], "proposal");
    assert_eq!(r["rounds_used"], 0);
    assert_eq!(r["revisions"], 1);
    assert_eq!(r["checks"].as_array().unwrap().len(), 4);
    assert_eq!(r["check_stop_reason"], "passed");
    let review = page(&env, "last");
    assert!(review.contains("hypothesis") && !review.contains("immediately"));
    assert!(review.find("Record current").unwrap() < review.find("Expand only").unwrap());
}

#[test]
fn code_review_puts_an_evidenced_single_reviewer_risk_before_a_popular_preference() {
    let diff = "diff --git a/backup.rs b/backup.rs\n+let x = save(&data);\n+delete_original();";
    let serious = concern(
        "let x = save(&data);\n+delete_original();",
        "The original is deleted even when saving fails.",
        "A failed backup can lose the only copy.",
        "Delete the original only after a successful save.",
        "critical",
    );
    let cosmetic = concern(
        "let x = save(&data);",
        "The variable name hides its purpose.",
        "The result is harder to follow.",
        "Use a descriptive name for the save result.",
        "low",
    );
    let mut report = clean();
    report["assessment"] = json!("Protect the original before merging the backup change.");
    // Feed the lead's output in the wrong order to exercise priority sorting.
    report["takeaways"] = json!([
        takeaway(&cosmetic, "T2", &["A1", "B1", "C1"]),
        takeaway(&serious, "T1", &["C2"])
    ]);
    report["actions"] = json!([{"takeaway":"T2","change":cosmetic["change"],"verify":"Check the name at the call site."},
        {"takeaway":"T1","change":serious["change"],"verify":"Simulate a failed save and confirm the original remains readable."}]);
    report["next_steps"] = json!([
        "Add a failing regression test.",
        "Guard deletion and clarify the result name.",
        "Run the test for both save outcomes."
    ]);
    report["dispositions"]=json!(["A1","B1","C1","C2"].map(|id|json!({"finding":id,"outcome":if id=="C2"{"included"}else{"merged"},"reason":"Direct evidence in the diff."})));
    let env = setup(
        "critique-backup",
        &[
            (
                "north",
                json!({"review":{"findings":[cosmetic]},"synthesis":report}),
            ),
            ("west", json!({"review":{"findings":[cosmetic]}})),
            ("east", json!({"review":{"findings":[cosmetic,serious]}})),
        ],
    );
    let r = success(env.cadre_stdin(
        &[
            "critique",
            "Look for regressions",
            "--from",
            "-",
            "--rounds",
            "0",
            "--json",
        ],
        Some(diff),
    ));
    assert_eq!(r["review_type"], "code");
    let t = &r["report"]["takeaways"];
    assert_eq!(t[0]["severity"], "critical");
    assert_eq!(t[0]["agreement"]["status"], "single reviewer");
    assert_eq!(t[1]["agreement"]["status"], "unanimous");
    assert_eq!(r["report"]["actions"][0]["takeaway"], "T1");
    let review = page(&env, "last");
    assert!(review.find("only copy").unwrap() < review.find("harder to follow").unwrap());
}

#[test]
fn incompatible_changes_are_one_decision_with_a_way_to_resolve_it() {
    let obs = |change: &str| {
        concern(
            "one default view",
            "The best default depends on how people use the dashboard.",
            "One view may hide the information people need first.",
            change,
            "medium",
        )
    };
    let mut report = clean();
    report["assessment"] =
        json!("Choose the default view after observing the most common first task.");
    report["questions"] = json!([{"question":"Should the dashboard open on a chart or a table?",
        "resolve":"Compare time to identify a trend versus time to find an exact value, weighted by task frequency.",
        "findings":["A1","B1"]}]);
    report["dispositions"] = json!(["A1", "B1"]
        .map(|id| json!({"finding":id,"outcome":"open","reason":"Task frequency is unknown."})));
    let env = setup(
        "critique-conflict",
        &[
            (
                "north",
                json!({"review":{"findings":[obs("Use a chart.")]}, "synthesis":report}),
            ),
            ("west", json!({"review":{"findings":[obs("Use a table.")]}})),
        ],
    );
    let r = success(env.cadre(&[
        "critique",
        "Choose one default view for the dashboard.",
        "--rounds",
        "0",
        "--json",
    ]));
    assert_eq!(r["report"]["actions"], json!([]));
    let review = page(&env, "last");
    assert!(review.contains("chart or a table") && review.contains("task frequency"));
    assert!(!review.contains("Use a table.") && !review.contains("Use a chart."));
}

#[test]
fn piped_code_preserves_whitespace_and_uses_the_configured_length() {
    let env = panel("critique-indented-code");
    let config = fs::read_to_string(env.dir.join("config.toml")).unwrap();
    env.config(&format!("length = \"short\"\n{config}"));
    let code = "    def parse(self):\n        return 1\n";
    let review = success(env.cadre_stdin(&["critique", "--json"], Some(code)));
    let saved = inputs(&review);
    assert_eq!(saved["sources"][0]["text"], code);
    assert_eq!(saved["length"], "short");
    assert_eq!(review["review_type"], "code");
    let revised = success(env.cadre_stdin(&["critique", "--from", "-", "--json"], Some(code)));
    assert_eq!(inputs(&revised)["sources"], saved["sources"]);
    assert_eq!(review["sources"][0]["name"], "stdin");
}
