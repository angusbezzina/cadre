//! Check the public CLI against one persisted run. Rendering/preview must
//! work with no adapters and without access to the original workspace.
mod common;

use common::{stdout_json, Env};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

fn saved(name: &str, update: impl FnOnce(&mut Value, &mut Value)) -> (Env, PathBuf, Value) {
    let env = Env::new(name);
    let mut run: Value = serde_json::from_str(include_str!("fixtures/critique-run.json")).unwrap();
    let mut result: Value = serde_json::from_str(include_str!("fixtures/critique.json")).unwrap();
    let dir = env.dir.join("state/runs").join(run["id"].as_str().unwrap());
    result["run_dir"] = json!(dir);
    fs::create_dir_all(dir.join("turns")).unwrap();
    update(&mut run["inputs"], &mut result);
    fs::write(dir.join("run.json"), run.to_string()).unwrap();
    fs::write(dir.join("result.json"), result.to_string()).unwrap();
    (env, dir, result)
}

fn local_bundle(dir: &std::path::Path) -> Value {
    let html = fs::read_to_string(dir.join("out/critique.html")).unwrap();
    assert!(html.len() < 1_000_000);
    assert!(html.contains("id=\"cadre-local\" data-local>"));
    let body = html
        .split_once("id=\"cadre-bundle\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    serde_json::from_str(body).unwrap()
}

#[test]
fn critique_reports_keep_priority_caveats_and_history_at_each_length() {
    let (env, dir, result) = saved("critique-views", |_, r| {
        r["coverage"] = json!(["Only the first 100000 bytes were reviewed."]);
        r["remaining_failures"] = json!(["Verify the rollout order."]);
        let t = &mut r["report"]["takeaways"][0];
        t["severity"] = json!("critical");
        t["agreement"] = json!({"status":"single reviewer","supporters":["B"],"dissenters":["A"],"uncertain":["C"],"missing":[]});
        t["dissent"] = json!("The business plan requires initial team setup.");
        r["report"]["questions"] = json!([{
            "question":"Must the team already exist?",
            "resolve":"Confirm the invitation policy.",
            "findings":["A1"]
        }]);
        r["findings"][0]["responses"][2]["stance"] = json!("revise");
        r["findings"][0]["responses"][2]["revision"] = r["findings"][0]["original"].clone();
        r["findings"][0]["responses"][2]["revision"]["point"] = json!("Revised concern.");
    });
    for length in ["short", "page", "full"] {
        let show = |format| env.cadre(&["show", "last", "--length", length, "--format", format]);
        let md = show("md");
        assert_eq!(md.status.code(), Some(7));
        let terminal = String::from_utf8(md.stdout).unwrap();
        let markdown = fs::read_to_string(dir.join("out/critique.md")).unwrap();
        assert_eq!(show("html").status.code(), Some(7));
        let bundle = local_bundle(&dir);
        assert_eq!(bundle["critique"]["length"], length);
        assert_eq!(bundle["markdown"], markdown);
        assert_eq!(bundle["remainingFailures"], result["remaining_failures"]);
        for body in [&terminal, &markdown] {
            for phrase in [
                "Verify the rollout order.",
                "critical impact",
                "single reviewer",
                "The business plan requires initial team setup.",
                "Only the first 100000 bytes were reviewed.",
                "Confirm the invitation policy.",
                result["report"]["assessment"].as_str().unwrap(),
                result["report"]["actions"][0]["change"].as_str().unwrap(),
                result["report"]["actions"][0]["verify"].as_str().unwrap(),
            ] {
                assert!(
                    body.contains(phrase),
                    "missing {phrase} from {length}: {body}"
                );
            }
            assert_eq!(body.contains("What works"), length != "short");
            assert_eq!(body.contains("Next steps"), length != "short");
            assert_eq!(body.contains("Revised concern."), length == "full");
            assert_eq!(body.contains("Outcome · merged"), length == "full");
            assert_eq!(body.contains("Report checks"), length == "full");
        }
        assert!(bundle["critique"]["history"]
            .to_string()
            .contains("Revised concern."));
        assert_eq!(stdout_json(&env.cadre(&["show", "last", "--json"])), result);
    }
}

#[test]
fn critique_pairs_actions_by_id_and_preserves_unlinked_advice() {
    let (env, dir, result) = saved("critique-issues", |_, r| {
        let report = &mut r["report"];
        report["recommendation"] = json!("Make setup optional.");
        report["rationale"] = json!("New users are blocked.");
        report["takeaways"][0]["headline"] = json!("Setup blocks trial users");
        let mut second = report["takeaways"][0].clone();
        second["id"] = json!("T2");
        second["point"] = json!("The form has no labels.");
        second["headline"] = json!("Missing labels");
        report["takeaways"].as_array_mut().unwrap().push(second);
        let actions = report["actions"].as_array_mut().unwrap();
        actions.insert(0, json!({"takeaway":"T2","change":"Label the fields.","verify":"Check the accessibility tree."}));
        actions.push(json!({"takeaway":"T2","change":"Mark required fields.","verify":"Check form submission."}));
        actions.push(
            json!({"takeaway":"T3","change":"Remove the extra screen.","verify":"Count screens."}),
        );
        r["remaining_failures"] = json!(["Action for T3 has no matching issue."]);
    });
    assert_eq!(
        env.cadre(&["show", "last", "--format", "html"])
            .status
            .code(),
        Some(7)
    );
    let bundle = local_bundle(&dir);
    let page = &bundle["critique"];
    assert_eq!(page["subject"], "onboarding.md");
    assert_eq!(page["recommendation"], result["report"]["recommendation"]);
    assert_eq!(page["rationale"], result["report"]["rationale"]);
    let find = |title: &str| {
        &page["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["title"] == title)
            .unwrap()["items"]
    };
    let issues = find("Key takeaways");
    assert_eq!(issues[0]["issue"]["headline"], "Setup blocks trial users");
    assert_eq!(
        issues[0]["issue"]["actions"],
        json!([result["report"]["actions"][1]])
    );
    assert_eq!(
        issues[1]["issue"]["actions"],
        json!([
            result["report"]["actions"][0],
            result["report"]["actions"][2]
        ])
    );
    assert!(find("Unlinked changes")[0]["text"]
        .as_str()
        .unwrap()
        .contains("extra screen"));
    assert_eq!(bundle["remainingFailures"], result["remaining_failures"]);
    let md = bundle["markdown"].as_str().unwrap();
    assert!(
        md.find("Make setup optional.").unwrap() < md.find("Unresolved check failures").unwrap()
    );
    assert!(md.find("Defer team settings").unwrap() < md.find("The form has no labels.").unwrap());
}

#[test]
fn legacy_critique_distinguishes_prior_votes_from_refinements() {
    let (env, dir, result) = saved("critique-votes", |_, r| {
        let t = &mut r["report"]["takeaways"][0];
        t["findings"] = json!(["A1"]);
        t["agreement"] = json!({"status":"single reviewer","supporters":["A"],"dissenters":[],"uncertain":["B","C"],"missing":[]});
        let f = &mut r["findings"][0];
        f["responses"][2]["revision"] = f["original"].clone();
        f["responses"][2]["stance"] = json!("revise");
        f["responses"][1]["round"] = json!(2);
        f["responses"][1]["stance"] = json!("refine");
    });
    assert!(env
        .cadre(&["show", "last", "--format", "html"])
        .status
        .success());
    let bundle = local_bundle(&dir);
    let page = &bundle["critique"];
    let issue = &page["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["title"] == "Key takeaways")
        .unwrap()["items"][0]["issue"];
    assert_eq!(issue["support"], 1);
    assert_eq!(issue["earlier"], 1);
    assert_eq!(issue["refinements"], 1);
    assert_eq!(issue["disputed"], 0);
    assert!(page["history"]
        .to_string()
        .contains("Reviewed an earlier version — B"));
    assert!(page["history"]
        .to_string()
        .contains("Suggested refinements — C"));
    assert_eq!(stdout_json(&env.cadre(&["show", "last", "--json"])), result);
}

#[test]
fn sound_subject_has_no_empty_sections() {
    let (env, dir, _) = saved("critique-clean", |_, r| {
        r["findings"] = json!([]);
        r["report"] = json!({
            "assessment":"The example is clear and complete.",
            "strengths":[],"takeaways":[],"actions":[],"questions":[],"next_steps":[],"dispositions":[]
        });
    });
    let o = env.cadre(&["show", "last", "--format", "md"]);
    assert!(o.status.success());
    assert_eq!(
        fs::read_to_string(dir.join("out/critique.md")).unwrap(),
        "# Product critique\n\n## Overall assessment\n\nThe example is clear and complete.\n"
    );
}

#[test]
fn preview_and_stubbed_share_only_export_the_review() {
    let (env, dir, _) = saved("critique-share", |inp, r| {
        inp["sources"][0]["text"] = json!("private subject dump");
        inp["brief"] = json!("private focus");
        r["brief"] = inp["brief"].clone();
        r["participants"][2]["failed"] = json!("private vendor error");
        r["participants"][0]["model"] = json!("/example/model");
        r["report"]["recommendation"] = json!("Review /example/onboarding.md.");
        r["report"]["rationale"] = json!("The project is in /example/work.");
        r["report"]["takeaways"][0]["headline"] = json!("Missing step in /example/onboarding.md");
        r["report"]["actions"][0]["change"] = json!("Update /example/onboarding.md.");
        r["report"]["assessment"] =
            json!("</script><script>bad()</script> ![tracking](https://example.org)\n# header");
        r["findings"][0]["original"]["evidence"] =
            json!("Quoted excerpt sk-abcdefghijabcdefghijabcdefghij from /example/onboarding.md");
    });
    fs::write(dir.join("turns/private.json"), "private raw response").unwrap();
    env.config(r#"[share]
command = "test -s {md} && test -s {html} && test -s {json} && echo sent > uploaded && echo https://reports.example/{run}"
remove_command = "echo {url} > removed"
"#);
    assert!(env
        .cadre(&["show", "last", "--format", "html", "--length", "short"])
        .status
        .success());
    let original = local_bundle(&dir);
    let preview = stdout_json(&env.cadre(&["share", "last", "--dry-run", "--json"]));
    assert!(!env.dir.join("work/uploaded").exists());
    assert!(preview["url"].is_null());
    assert!(preview["warnings"].to_string().contains("sensitive"));
    assert!(preview["warnings"].to_string().contains("API key"));
    assert_eq!(preview["files"].as_array().unwrap().len(), 3);
    for path in preview["files"].as_array().unwrap() {
        let path = path.as_str().unwrap();
        let data = fs::read_to_string(path).unwrap();
        for leak in [
            "private subject dump",
            "private focus",
            "private vendor error",
            "private raw response",
            "/example/",
            "run_dir",
            "source_paths",
            "id=\"cadre-local\"",
        ] {
            assert!(!data.contains(leak), "leaked {leak} in {path}");
        }
        assert!(data.contains("https://example.org"));
        if path.ends_with(".md") {
            assert!(!data.contains("<script>") && !data.contains("![tracking]"));
            assert!(!data.contains("\n# header"));
        } else {
            assert!(data.contains("Quoted excerpt"));
            if path.ends_with(".html") {
                assert!(!data.contains("<script>bad()"));
            }
        }
    }
    let share = stdout_json(&env.cadre(&["share", "last", "--json"]));
    assert!(share["warnings"].to_string().contains("sensitive"));
    assert!(env.dir.join("work/uploaded").exists());
    let updated = local_bundle(&dir);
    assert_eq!(updated["shareUrl"], share["url"]);
    assert_eq!(updated["critique"], original["critique"]);
    let removal = stdout_json(&env.cadre(&["share", "last", "--remove", "--json"]));
    assert_eq!(removal["removed"], share["url"]);
    assert!(env.dir.join("work/removed").exists());
    assert!(local_bundle(&dir)["shareUrl"].is_null());
}

#[cfg(unix)]
#[test]
fn preview_refuses_a_symlink_to_review_material() {
    let (env, dir, _) = saved("critique-collision", |_, _| {});
    let subject = dir.join("subject.md");
    fs::write(&subject, "untouched").unwrap();
    let mut run: Value = serde_json::from_slice(&fs::read(dir.join("run.json")).unwrap()).unwrap();
    run["inputs"]["source_paths"] = json!([subject.canonicalize().unwrap()]);
    fs::write(dir.join("run.json"), run.to_string()).unwrap();
    fs::create_dir_all(dir.join("share")).unwrap();
    std::os::unix::fs::symlink(&subject, dir.join("share/cadre.json")).unwrap();
    assert_eq!(
        env.cadre(&["share", "last", "--dry-run"]).status.code(),
        Some(2)
    );
    assert_eq!(fs::read_to_string(subject).unwrap(), "untouched");
}
