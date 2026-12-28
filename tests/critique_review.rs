//! Fail before synthesis if fewer than two independent reviews survive.
mod common;

use common::{events, stdout_json, Env};
use serde_json::json;

#[test]
fn critique_reports_lost_quorum_and_timeouts_without_a_partial_verdict() {
    let env = Env::new("critique-quorum");
    let mut config = String::new();
    for (name, review) in [
        ("clean", json!({"findings":[]})),
        ("offline", json!({"error":"not_signed_in"})),
        ("slow", json!({"error":"timeout"})),
        ("broken", json!("no JSON")),
    ] {
        let fixture = env.fixture(name, json!({"review":review}));
        config.push_str(&format!(
            "[agents.{name}]\nkind = \"fake\"\nfixtures = \"{fixture}\"\n"
        ));
    }
    env.config(&config);
    for (roster, code) in [
        ("clean,offline", 4),
        ("clean,broken", 4),
        ("clean,slow", 6),
        ("clean,offline,slow", 4),
    ] {
        let out = env.cadre(&["critique", "An idea", "--agents", roster, "--json"]);
        assert_eq!(out.status.code(), Some(code), "{roster}: {out:?}");
        let result = stdout_json(&out);
        assert_eq!(result["error"]["code"], code);
        assert!(result.get("report").is_none());
        let events = events(&out);
        let started = events
            .iter()
            .filter(|e| e["type"] == "phase_started")
            .map(|e| e["phase"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(started, ["review"]);
        if roster.contains("broken") {
            assert!(events
                .iter()
                .any(|e| e["type"] == "turn_finished" && e["degraded"] == true));
        }
    }
}
