//! Interrupt a real process between peer replies. The last adapter stays
//! blocked until Cadre stops it, so no sleep duration determines when to signal.
mod common;

use common::{events, stdout_json, Env};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};

const CORRECTED: &str = "Defer team settings until someone invites a teammate.";

fn check(pass: bool) -> Value {
    let checks: Vec<_> = (1..=6)
        .map(|n| {
            let fail = !pass && n == 3;
            json!({"check":n.to_string(),"pass":!fail,"reason":if fail {
            "Replace 'Improve it' with what to defer and until when."
        } else { "Clear and consistent." }})
        })
        .collect();
    json!({"checks":checks})
}

fn setup(env: &Env) {
    let example: Value = serde_json::from_str(include_str!("fixtures/critique.json")).unwrap();
    let original = &example["findings"][0]["original"];
    let mut revision = original.clone();
    revision["point"] = json!(CORRECTED);
    let mut report = example["report"].clone();
    report["assessment"] = json!(CORRECTED);
    report["strengths"] = json!([]);
    report["takeaways"][0]["findings"] = json!(["A1"]);
    report["dispositions"] =
        json!([{"finding":"A1","outcome":"included","reason":"Configuration delays activation."}]);
    let mut first = report.clone();
    first["assessment"] = json!("Improve it.");
    let lead = env.fixture("lead", json!({
        "review": {"findings":[original]},
        "defence.1": {"responses":[{"id":"A1","stance":"revise","reason":"Name the trigger","revision":revision}]},
        "synthesis":first,"fix":report
    }));
    let peer = json!({
        "review":{"findings":[]},
        "challenge.1":{"responses":[{"id":"A1","stance":"refine","reason":"Specify when to request settings."}]},
        "check":check(false),"check.2":check(true)
    });
    let fast = env.fixture("fast", peer.clone());
    for phase in ["review", "challenge.1", "check", "check.2"] {
        env.fixture(phase, peer[phase].clone());
    }
    env.config(&format!(
        r#"
[agents.lead]
kind = "fake"
fixtures = "{lead}"
[agents.fast]
kind = "fake"
fixtures = "{fast}"
[agents.slow]
kind = "exec"
command = "/bin/sh"
timeout_secs = 5
args = ["-c", '''
cat >/dev/null
for phase in review challenge.1 check check.2; do
    [ -f "$HOME/$phase.done" ] && continue
    if [ "$phase" = "$BLOCK_PHASE" ]; then exec sleep 10; fi
    touch "$HOME/$phase.done"
    exec cat "$HOME/$phase.json"
done
exit 1
''']
"#
    ));
}

fn interrupted_at(phase: &str) {
    let mut env = Env::new(&format!("critique-resume-{phase}"));
    setup(&env);
    let fixture: Value = serde_json::from_str(include_str!("fixtures/critique-run.json")).unwrap();
    let text = fixture["inputs"]["sources"][0]["text"].as_str().unwrap();
    let mut child = env
        .command(&["critique", text, "--json", "--agents", "lead,fast,slow"])
        .env("BLOCK_PHASE", phase)
        .spawn()
        .unwrap();
    let log = BufReader::new(child.stderr.take().unwrap());
    let mut finished = vec![];
    let (mut fast_done, mut slow_started, mut signalled) = (false, false, false);
    for line in log.lines() {
        let e: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if e["type"] == "turn_finished" {
            finished.push((e["phase"].clone(), e["label"].clone()));
        }
        if e["phase"] == phase {
            fast_done |= e["agent"] == "fast" && e["type"] == "turn_finished";
            slow_started |= e["agent"] == "slow" && e["type"] == "turn_started";
            if !signalled && fast_done && slow_started {
                // Only the still-running child created by this test.
                assert_eq!(
                    unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) },
                    0
                );
                signalled = true;
            }
        }
    }
    let stopped = child.wait_with_output().unwrap();
    assert!(signalled);
    assert_eq!(stopped.status.code(), Some(130), "{stopped:?}");
    assert_eq!(stdout_json(&stopped)["error"]["code"], 130);
    env.var("BLOCK_PHASE", "");
    let out = env.cadre(&["resume", "last", "--json"]);
    let result = stdout_json(&out);
    assert!(out.status.success(), "{result}");
    let log = events(&out);
    for (tag, label) in finished {
        let matching = |e: &&Value| e["phase"] == tag && e["label"] == label;
        assert_eq!(
            log.iter()
                .filter(matching)
                .filter(|e| e["cached"] == true)
                .count(),
            1,
            "{tag}/{label}"
        );
        assert!(!log
            .iter()
            .filter(matching)
            .any(|e| e["type"] == "turn_started"));
    }
    assert!(log
        .iter()
        .any(|e| e["phase"] == phase && e["type"] == "turn_started" && e["agent"] == "slow"));
    assert_eq!(result["revisions"], 1);
    assert_eq!(result["check_stop_reason"], "passed");
    assert_eq!(result["report"]["assessment"], CORRECTED);
    assert_eq!(result["lead"], "lead");
    assert_eq!(result["judges"], json!(["fast", "slow"]));
    assert_eq!(result["coverage"], json!([]));
    let finding = &result["findings"][0];
    assert_eq!(finding["id"], "A1");
    let replies = finding["responses"].as_array().unwrap();
    assert_eq!(
        replies.iter().map(|r| &r["label"]).collect::<Vec<_>>(),
        ["B", "C", "A"]
    );
    assert_eq!(replies[2]["revision"]["point"], CORRECTED);
    assert_eq!(result["checks"].as_array().unwrap().len(), 6);
    assert_eq!(result["checks"][1]["attempt"], 1);
    assert!(!result["checks"][1]["failures"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(result["checks"][5]["attempt"], 2);
}

#[test]
fn critique_resumes_partial_peer_challenge() {
    interrupted_at("challenge.1");
}

#[test]
fn critique_resumes_partial_editorial_recheck() {
    interrupted_at("check.2");
}
