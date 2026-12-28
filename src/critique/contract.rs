//! Publish the same observation and report shapes that the protocol requests.
//! Cadre fills the agreement field from peer responses after synthesis.
use super::{review, synthesis};
use crate::schema::{arr, boolean, en, int, obj, s};
use serde_json::{json, Value};

pub fn schema() -> Value {
    let nullable = json!({"type":["string","null"]});
    let source = obj(vec![
        ("id", s()),
        ("name", s()),
        ("context", boolean()),
        ("truncated", boolean()),
    ]);
    let reviewer = obj(vec![
        ("agent", s()),
        ("label", s()),
        ("model", nullable.clone()),
        ("failed", nullable.clone()),
    ]);
    let observation = review::observation_schema();
    let response = obj(vec![
        ("round", int()),
        ("label", s()),
        (
            "stance",
            en(&[
                "support",
                "challenge",
                "refine",
                "uncertain",
                "defend",
                "revise",
                "withdraw",
            ]),
        ),
        ("reason", s()),
        ("revision", json!({"anyOf":[observation,{"type":"null"}]})),
    ]);
    let finding = obj(vec![
        ("id", s()),
        ("label", s()),
        ("group", s()),
        ("original", observation),
        ("responses", arr(response)),
    ]);
    let agreement = obj(vec![
        (
            "status",
            en(&["unanimous", "majority", "disputed", "single reviewer"]),
        ),
        ("supporters", arr(s())),
        ("dissenters", arr(s())),
        ("uncertain", arr(s())),
        ("missing", arr(s())),
    ]);
    let mut report = synthesis::report_schema();
    // New lead responses supply these fields. Saved v9 reports may predate them.
    report["required"]
        .as_array_mut()
        .unwrap()
        .retain(|field| field != "recommendation" && field != "rationale");
    let takeaway = &mut report["properties"]["takeaways"]["items"];
    takeaway["required"]
        .as_array_mut()
        .unwrap()
        .retain(|field| field != "headline");
    takeaway["properties"]["agreement"] = agreement;
    takeaway["required"]
        .as_array_mut()
        .unwrap()
        .push(json!("agreement"));
    let check = obj(vec![
        ("attempt", int()),
        ("by", s()),
        ("failures", arr(s())),
    ]);
    let rounds = json!({"type":"integer","minimum":0,"maximum":3});
    let mut schema = obj(vec![
        (
            "schemaVersion",
            json!({"const":crate::store::SCHEMA_VERSION}),
        ),
        ("run", s()),
        ("kind", json!({"const":"critique"})),
        ("brief", s()),
        ("sources", arr(source)),
        ("source_run", nullable),
        (
            "review_type",
            en(&["proposal", "product", "code", "general"]),
        ),
        ("criteria", arr(s())),
        ("grounded", boolean()),
        ("coverage", arr(s())),
        ("roster", arr(s())),
        ("roster_source", s()),
        ("participants", arr(reviewer)),
        ("findings", arr(finding)),
        ("rounds_used", rounds.clone()),
        ("max_rounds", rounds),
        (
            "stop_reason",
            en(&["disabled", "no findings", "resolved", "round limit"]),
        ),
        ("lead", s()),
        ("report", report),
        ("judges", arr(s())),
        ("checks", arr(check)),
        ("revisions", int()),
        (
            "check_stop_reason",
            en(&["passed", "unchanged", "cap", "fix_failed"]),
        ),
        ("remaining_failures", arr(s())),
        ("files", arr(s())),
        ("run_dir", s()),
    ]);
    schema["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
    schema["title"] = json!("cadre critique result");
    schema
}
