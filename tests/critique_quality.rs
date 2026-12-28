//! A usable report can outlive a failed check. Only a complete independent
//! editorial pass may clear it, even with no peer challenge rounds.
mod common;
use common::{events, stdout_json, Env};
use serde_json::{json, Value};

fn report(assessment: &str) -> Value {
    json!({"assessment":assessment, "strengths":[], "takeaways":[], "actions":[],
           "questions":[], "next_steps":[], "dispositions":[]})
}

fn check(failure: Option<&str>) -> Value {
    let checks: Vec<_> = (1..=6)
        .map(|number| {
            let problem = failure.filter(|_| number == 3);
            json!({"check": number.to_string(),"pass":problem.is_none(),
               "reason":problem.unwrap_or("Consistent with the material.")})
        })
        .collect();
    json!({"checks":checks})
}

fn configure(env: &Env, mut first: Value, mut second: Value) {
    let mut config = String::new();
    for (id, replies) in [("north", &mut first), ("west", &mut second)] {
        replies["review"] = json!({"findings":[]});
        let path = env.fixture(id, replies.clone());
        config.push_str(&format!(
            "[agents.{id}]\nkind = \"fake\"\nfixtures = \"{path}\"\nsessions = []\n"
        ));
    }
    env.config(&config);
}

const ARGS: &[&str] = &[
    "critique",
    "Show a preview before printing.",
    "--agents",
    "north,west",
    "--rounds",
    "0",
    "--json",
];

#[test]
fn the_actual_lead_never_judges_the_review_even_on_resume() {
    let env = Env::new("fallback-lead");
    let good = report("The preview already precedes printing. No changes needed.");
    configure(
        &env,
        json!({"synthesis":{"error":"timeout"},"check":check(None)}),
        json!({"synthesis":good,"check":check(Some("Self-check should never run."))}),
    );
    let out = env.cadre(ARGS);
    let result = stdout_json(&out);
    assert!(out.status.success(), "{result}");
    assert_eq!(result["lead"], "west");
    assert_eq!(result["judges"], json!(["north"]));
    assert_eq!(result["rounds_used"], 0);
    assert_eq!(result["check_stop_reason"], "passed");
    // A recovered first choice must not replace the already approved author.
    configure(&env, json!({"synthesis":report("I am back.")}), json!({}));
    let resumed = env.cadre(&["resume", "last", "--json"]);
    assert_eq!(stdout_json(&resumed), result);
    assert!(events(&resumed).iter().all(|e| e["type"] != "turn_started"));
}

#[test]
fn requesting_a_default_model_does_not_pick_the_first_model_of_that_adapter() {
    let env = Env::new("lead-model");
    configure(
        &env,
        json!({"synthesis":report("The preview already precedes printing."),"check":check(None)}),
        json!({}),
    );
    let out = env.cadre(&[
        "critique",
        "Show a preview before printing.",
        "--agents",
        "north:small,north",
        "--lead",
        "north",
        "--json",
    ]);
    let result = stdout_json(&out);
    assert!(out.status.success(), "{result}");
    assert_eq!(result["lead"], "north");
    assert_eq!(result["judges"], json!(["north:small"]));
}

#[test]
fn incomplete_judgments_and_failed_fixes_cannot_approve_the_report() {
    let env = Env::new("missing-check");
    let original = report("The preview already precedes printing.");
    for missing in [json!({"error":"timeout"}), json!({"checks":[]})] {
        configure(
            &env,
            json!({"synthesis":original,"check":check(None),"fix":{"error":"failed"}}),
            json!({"check":missing}),
        );
        let out = env.cadre(ARGS);
        let result = stdout_json(&out);
        assert_eq!(out.status.code(), Some(7), "{result}");
        assert_eq!(result["report"], original);
        assert_eq!(result["check_stop_reason"], "fix_failed");
        assert!(result["remaining_failures"][0]
            .as_str()
            .unwrap()
            .contains("Independent check"));
        assert_eq!(
            env.cadre(&["show", result["run"].as_str().unwrap()])
                .status
                .code(),
            Some(7)
        );
    }
}

#[test]
fn unchanged_and_exhausted_corrections_leave_specific_visible_feedback() {
    let env = Env::new("correction-policy");
    let initial = report("Looks okay.");
    let failure = "Replace 'Looks okay' with a specific assessment of the preview.";
    for (fix, stop) in [(initial.clone(), "unchanged"), (report("Good."), "cap")] {
        configure(
            &env,
            json!({"synthesis":initial,"fix":fix}),
            json!({"check":check(Some(failure)), "check.2":check(Some("Explain why the preview meets the need."))}),
        );
        let out = env.cadre(ARGS);
        let result = stdout_json(&out);
        assert_eq!(out.status.code(), Some(7), "{result}");
        assert_eq!(result["check_stop_reason"], stop);
        assert_eq!(result["revisions"], 1);
        assert_eq!(result["report"], fix);
        let msg = if stop == "unchanged" {
            failure
        } else {
            "Explain why"
        };
        assert!(result["remaining_failures"][0]
            .as_str()
            .unwrap()
            .contains(msg));
        let phases: Vec<_> = events(&out)
            .into_iter()
            .filter(|e| e["type"] == "phase_started")
            .map(|e| e["phase"].clone())
            .collect();
        assert_eq!(phases.contains(&json!("check.2")), stop == "cap");
        assert_eq!(phases.iter().filter(|p| *p == "fix").count(), 1);
    }
}

#[test]
fn no_synthesis_is_an_execution_failure_instead_of_a_report_with_failed_checks() {
    let env = Env::new("no-synthesis");
    for (class, code) in [("timeout", 6), ("failed", 4)] {
        let failure = json!({"synthesis":{"error":class}});
        configure(&env, failure.clone(), failure);
        let out = env.cadre(ARGS);
        assert_eq!(out.status.code(), Some(code));
        assert!(events(&out).iter().all(|e| e["phase"] != "check"));
    }
}
