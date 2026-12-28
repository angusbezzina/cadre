//! Turn the panel's findings into one review. The lead owns the prose, while
//! Cadre owns attribution, evidence links and the independent check history.

use super::*;
use crate::agent::ErrorClass;
use crate::engine::{check_cancel, fan_out, quoted, turn, TurnResult};
use crate::exit::{exit, QUORUM, TIMEOUT};
use crate::schema::{arr, boolean, en, obj, s};
use crate::structured::typed;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const CHECKS: [&str; 6] = [
    "Evidence. The assessment follows from the supplied material and findings. Assumptions, coverage limitations and uncertainty are explicit. Citations support the claims.",
    "Priority. The opening recommendation names the first change and the rationale explains its priority. Both follow from the findings. Severity, confidence and agreement are distinct. A clean review can omit the recommendation.",
    "Clarity. The report reads as one concise account. Repeated symptoms are consolidated without losing distinct causes. The reader needs no transcript or reviewer names.",
    "Completeness. Useful strengths, material dissent, and credible minority risks survive. Dismissals are justified by evidence. The report invents no issues, praise or work.",
    "Actionability. Changes address the causes, say what to do and how to tell it worked. Next steps follow dependency order. A clean subject may need no action.",
    "Consistency. The assessment, takeaways, actions and steps agree. Incompatible remedies are resolved by evidence or given as alternatives with a question and a way to decide.",
];

#[derive(Deserialize)]
struct Judgment {
    check: String,
    pass: bool,
    reason: String,
}

#[derive(Deserialize)]
struct Judgments {
    checks: Vec<Judgment>,
}

fn checks_schema() -> Value {
    obj(vec![(
        "checks",
        arr(obj(vec![
            ("check", en(&["1", "2", "3", "4", "5", "6"])),
            ("pass", boolean()),
            ("reason", s()),
        ])),
    )])
}

// A truncated or empty list must never turn into a clean bill of health.
fn judgments(v: &Value) -> Result<Vec<Judgment>, String> {
    let mut checks = typed::<Judgments>(v)?.checks;
    checks.sort_by(|a, b| a.check.cmp(&b.check));
    if checks.len() != CHECKS.len()
        || checks
            .iter()
            .enumerate()
            .any(|(i, c)| c.check != (i + 1).to_string() || c.reason.trim().is_empty())
    {
        return Err(format!(
            "Include one reasoned judgment per check, numbered 1 through {}",
            CHECKS.len()
        ));
    }
    Ok(checks)
}

fn checklist() -> String {
    CHECKS
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{}. {c}", i + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

const OUTCOMES: &[&str] = &[
    "included",
    "merged",
    "preserved",
    "open",
    "dismissed",
    "withdrawn",
];

// Agreement is filled from recorded positions, never from a model's estimate.
pub(super) fn report_schema() -> Value {
    obj(vec![
        ("recommendation", s()),
        ("rationale", s()),
        ("assessment", s()),
        ("strengths", arr(s())),
        (
            "takeaways",
            arr(obj(vec![
                ("id", s()),
                ("headline", s()),
                ("point", s()),
                ("impact", s()),
                ("evidence", s()),
                ("severity", en(&["critical", "high", "medium", "low"])),
                ("confidence", en(&["high", "medium", "low"])),
                ("findings", arr(s())),
                ("dissent", s()),
            ])),
        ),
        (
            "actions",
            arr(obj(vec![
                ("takeaway", s()),
                ("change", s()),
                ("verify", s()),
            ])),
        ),
        (
            "questions",
            arr(obj(vec![
                ("question", s()),
                ("resolve", s()),
                ("findings", arr(s())),
            ])),
        ),
        ("next_steps", arr(s())),
        (
            "dispositions",
            arr(obj(vec![
                ("finding", s()),
                ("outcome", en(OUTCOMES)),
                ("reason", s()),
            ])),
        ),
    ])
}

const INSTRUCTIONS: &str = r#"Write one concise review for the person who owns this work. Synthesize the panel's findings and responses. Do not invent issues, infer agreement from silence, name reviewers in the prose, or repeat a transcript.
- In recommendation, name the most consequential change to make first. Start with a verb, one sentence under 20 words. In rationale, explain why this comes first in one or two short sentences. If no change is warranted leave both strings empty. Give a brief overall assessment, then state what to preserve in strengths.
- Give each takeaway a distinct headline of at most 12 words naming the concrete problem. Make the point, impact, change and verification each one or two sentences, with no repeated introductions. Keep internal IDs in structured references only, never in reader-facing prose.
- Describe material differences of opinion, not vote totals. Cadre counts support for the latest version only. Refinements and reactions before or during a revision do not confirm the revised wording.
- Consolidate different symptoms of the same underlying cause into one takeaway. Keep distinct causes separate. Use IDs T1, T2, ... . For each, give the point, consequence (impact), concise evidence with a location or excerpt where possible, and the exact finding IDs supporting it. Keep dissent visible in dissent, including how you weighed it, or use an empty string if none.
- Order by impact, critical to low. A documented critical risk from one reviewer comes before a popular cosmetic preference. Base confidence on the evidence, never the vote count. Qualify inferences and missing evidence. Only observed evidence can warrant high confidence.
- For each takeaway, give a practical action linked by its takeaway ID, and say how to verify the result. Resolve incompatible advice using evidence. If the evidence cannot decide, put the alternatives together in one open question, identify the finding IDs and say how to resolve it. Never prescribe incompatible actions together.
- Give concrete next steps in dependency order, without repeating the analysis. Empty sections are empty arrays. Sound work can have no recommended changes.
- Use each finding's latest revision. Give exactly one disposition per original finding ID with a specific reason: included or merged for findings behind a takeaway, preserved for a strength, open for an unresolved question, dismissed for a rejected claim, withdrawn for an author's withdrawal. Never rely on withdrawn or dismissed claims as evidence. Explain what ruled out a dismissed claim."#;

fn parse_report(v: &Value) -> Result<Report, String> {
    let r: Report = typed(v)?;
    if r.assessment.trim().is_empty() {
        return Err("The report needs a nonempty assessment".into());
    }
    if r.takeaways
        .iter()
        .any(|t| priority(t) > 3 || !matches!(t.confidence.as_str(), "high" | "medium" | "low"))
        || r.dispositions
            .iter()
            .any(|d| !OUTCOMES.contains(&d.outcome.as_str()))
    {
        return Err("Use the specified severity, confidence and disposition values.".into());
    }
    Ok(r)
}

// A reviewer contributes at most one position per takeaway, even if they
// made several related observations. Earlier votes cannot endorse a revision
// that their authors have never read.
fn agreement(links: &[&Finding], roster: &[Reviewer]) -> Agreement {
    let mut a = Agreement::default();
    for p in roster {
        let mut supports = false;
        let mut challenges = false;
        let mut uncertain = false;
        for f in links {
            if f.label == p.label {
                supports = true;
            } else if let Some(vote) = f.responses.iter().rev().find(|v| v.label == p.label) {
                if f.superseded(vote) {
                    uncertain = true;
                } else {
                    match vote.stance.as_str() {
                        "support" => supports = true,
                        "challenge" => challenges = true,
                        _ => uncertain = true,
                    }
                }
            }
        }
        let group = if challenges {
            &mut a.dissenters
        } else if supports {
            &mut a.supporters
        } else if uncertain {
            &mut a.uncertain
        } else {
            &mut a.missing
        };
        group.push(p.label.clone());
    }
    a.status = if a.supporters.len() == roster.len() && !roster.is_empty() {
        "unanimous"
    } else if a.supporters.len() > roster.len() / 2 {
        "majority"
    } else if a.supporters.len() == 1 && a.dissenters.is_empty() {
        "single reviewer"
    } else {
        "disputed"
    }
    .into();
    a
}

fn priority(t: &Takeaway) -> usize {
    match t.severity.as_str() {
        "critical" => 0,
        "high" => 1,
        "medium" => 2,
        "low" => 3,
        _ => 4,
    }
}

// Keep an otherwise readable report even when the lead made a bad link.
// These failures are fix requests and, if unresolved, part of the result.
fn validate_report(
    report: &mut Report,
    findings: &[Finding],
    roster: &[Reviewer],
    sources: &[Source],
) -> Vec<String> {
    let mut failures = Vec::new();
    let all: BTreeMap<_, _> = findings.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut linked = BTreeMap::new();
    let mut questions = BTreeSet::new();
    let mut ids = BTreeSet::new();
    report.takeaways.sort_by_key(priority);
    report.actions.sort_by_key(|a| {
        report
            .takeaways
            .iter()
            .position(|t| t.id == a.takeaway)
            .unwrap_or(usize::MAX)
    });
    for t in &mut report.takeaways {
        let id = t.id.as_str();
        if id.trim().is_empty() || !ids.insert(id) {
            failures.push(format!("Takeaway '{id}' needs a unique, nonempty ID."));
        }
        if [t.point.as_str(), &t.impact, &t.evidence]
            .iter()
            .any(|s| s.trim().is_empty())
        {
            failures.push(format!("{id} needs a specific point, impact and evidence."));
        }
        let mut links = Vec::new();
        for key in &t.findings {
            match all.get(key.as_str()) {
                Some(&f) if !f.withdrawn() => {
                    if linked.insert(key.as_str(), t.severity.as_str()).is_some() {
                        failures.push(format!(
                            "Link {key} to one takeaway only. Consolidate repeated issues."
                        ));
                    }
                    links.push(f);
                }
                _ => failures.push(format!(
                    "{id} cites unknown or withdrawn finding {key}. Replace the reference."
                )),
            }
        }
        if links.is_empty() {
            failures.push(format!("{id} needs a surviving finding as evidence."));
        }
        if t.confidence == "high" && !links.iter().any(|f| f.current().basis == "observed") {
            failures.push(format!(
                "{id} lacks observed evidence. Qualify the claim and lower confidence."
            ));
        }
        t.agreement = agreement(&links, roster);
        if !t.agreement.dissenters.is_empty() && t.dissent.trim().is_empty() {
            failures.push(format!(
                "{id} is contested. Explain the counterargument and why the recommendation stands."
            ));
        }
        if !report.actions.iter().any(|a| a.takeaway == id) {
            failures.push(format!(
                "{id} needs a linked action and a way to verify it."
            ));
        }
    }
    for a in &report.actions {
        if !ids.contains(a.takeaway.as_str())
            || a.change.trim().is_empty()
            || a.verify.trim().is_empty()
        {
            failures.push(format!("Action for '{}' must link to a takeaway, specify a change and explain how to verify it.",a.takeaway));
        }
    }
    for q in &report.questions {
        if q.question.trim().is_empty() || q.resolve.trim().is_empty() || q.findings.is_empty() {
            failures.push(
                "Each open question needs the decision, how to settle it and supporting findings."
                    .into(),
            );
        }
        for key in &q.findings {
            if !all.get(key.as_str()).is_some_and(|f| !f.withdrawn()) {
                failures.push(format!("Open question cites unknown or withdrawn finding {key}. Replace the reference."));
            }
            questions.insert(key.as_str());
        }
    }
    if !report.actions.is_empty() && report.next_steps.is_empty() {
        failures.push("Sequence the actions in next steps.".into());
    }
    if report
        .strengths
        .iter()
        .chain(&report.next_steps)
        .any(|s| s.trim().is_empty())
    {
        failures.push("Remove blank strengths or next steps.".into());
    }
    let mut seen = BTreeSet::new();
    for d in &report.dispositions {
        let id = d.finding.as_str();
        let Some(&f) = all.get(id) else {
            failures.push(format!("Remove disposition for unknown finding {id}."));
            continue;
        };
        if !seen.insert(id) || d.reason.trim().is_empty() {
            failures.push(format!("{id} needs exactly one disposition with a reason."));
        }
        let valid = if f.withdrawn() {
            d.outcome == "withdrawn"
        } else if linked.contains_key(id) {
            matches!(d.outcome.as_str(), "included" | "merged")
        } else if questions.contains(id) {
            d.outcome == "open"
        } else {
            d.outcome == "dismissed"
                || (d.outcome == "preserved"
                    && f.current().kind == "strength"
                    && !report.strengths.is_empty())
        };
        if !valid {
            failures.push(format!(
                "Reconcile the '{}' disposition of {id} with its status and report links.",
                d.outcome
            ));
        }
    }
    if !report.strengths.is_empty() && !report.dispositions.iter().any(|d| d.outcome == "preserved")
    {
        failures
            .push("Connect strengths to preserved findings or remove unsupported praise.".into());
    }
    for f in findings {
        let id = f.id.as_str();
        if !seen.contains(id) {
            failures.push(format!("Record the outcome and reason for {id}."));
        }
        let obs = f.current();
        if !f.withdrawn() {
            if let Err(err) = review::validate_observation(obs, sources) {
                failures.push(format!("Invalid evidence for {id}: {err}"));
            }
            if obs.kind == "concern"
                && obs.severity == "critical"
                && obs.basis == "observed"
                && obs.confidence != "low"
                && linked.get(id) != Some(&"critical")
                && agreement(&[f], roster).dissenters.is_empty()
            {
                failures.push(format!(
                    "Preserve the documented critical concern {id} as a critical takeaway."
                ));
            }
        }
    }
    failures
}

fn ask_lead(
    ctx: &Ctx,
    tag: &str,
    agent: &Participant,
    prompt: &str,
) -> anyhow::Result<TurnResult<Report>> {
    ctx.store
        .emit(json!({"type":"phase_started","phase":tag,"agents":[agent.agent.id()]}));
    let out = turn(
        ctx,
        tag,
        agent,
        SYSTEM,
        prompt,
        &report_schema(),
        &parse_report,
        None,
    );
    ctx.store.emit(json!({"type":"phase_finished","phase":tag}));
    check_cancel(ctx)?;
    Ok(out.result)
}

fn synthesize<'a>(
    ctx: &Ctx,
    requested: &str,
    parts: &'a [Participant],
    prompt: &str,
) -> anyhow::Result<(&'a Participant, Report)> {
    let mut candidates: Vec<_> = parts.iter().collect();
    // Inputs carry resolved IDs. Matching the adapter name alone could
    // choose the wrong model when one adapter appears twice in the roster.
    candidates.sort_by_key(|p| p.agent.id() != requested);
    let mut timeouts = 0;
    for p in candidates {
        match ask_lead(ctx, "synthesis", p, prompt)? {
            TurnResult::Ok(r) => {
                crate::engine::cache_dropouts(ctx, "synthesis", parts);
                return Ok((p, r));
            }
            TurnResult::Failed(e) if e.class == ErrorClass::Timeout => timeouts += 1,
            _ => (),
        }
        ctx.store
            .note(format!("{} could not synthesize the review.", p.agent.id()));
    }
    Err(exit(
        if timeouts == parts.len() {
            TIMEOUT
        } else {
            QUORUM
        },
        "no reviewer produced a usable critique. See the run's events.",
    ))
}

fn editorial_checks(
    ctx: &Ctx,
    judges: &[Participant],
    attempt: u32,
    material: &str,
    report: &str,
) -> anyhow::Result<Vec<Check>> {
    let prompt = format!("{material}\n\n{report}\n\nIndependently assess the finished report as a whole. Check the quality of the review, not whether the subject has serious problems. A supported critical finding or unresolved substantive disagreement is valid. Cadre computes agreement on the current findings. Uncertain includes refinements and votes cast before or during a revision, even if supportive then. Use each numbered criterion exactly once. Set check to its number as a string, pass to a boolean, and give a brief, specific reason. For each failure identify the passage, the problem and the needed correction.\n\n{}",checklist());
    let tag = if attempt == 1 { "check" } else { "check.2" };
    let outs = fan_out(
        ctx,
        tag,
        judges,
        SYSTEM,
        &checks_schema(),
        &|_| prompt.clone(),
        &judgments,
        None,
    )?;
    crate::engine::cache_dropouts(ctx, tag, judges);
    let mut checks = Vec::new();
    for (p, out) in judges.iter().zip(outs) {
        let failures = match out.result {
            TurnResult::Ok(v) => v
                .into_iter()
                .enumerate()
                .filter(|(_, j)| !j.pass)
                .map(|(i, j)| {
                    format!(
                        "{}: {}",
                        CHECKS[i].split('.').next().unwrap_or("Report"),
                        j.reason
                    )
                })
                .collect(),
            TurnResult::Failed(_) | TurnResult::Degraded(_) => vec![format!(
                "Independent check by reviewer {} unavailable or incomplete.",
                p.label
            )],
        };
        checks.push(Check {
            attempt,
            by: p.agent.id(),
            failures,
        });
    }
    Ok(checks)
}

pub(super) fn consolidate(
    ctx: &Ctx,
    inp: &CritiqueInputs,
    parts: &[Participant],
    result: &mut CritiqueResult,
) -> anyhow::Result<()> {
    let findings = quoted(
        "observations",
        "panel",
        &serde_json::to_string(&result.findings)?,
    );
    let evidence = format!("{}\n{findings}", material(inp));
    let prompt = format!("{evidence}\n\n{INSTRUCTIONS}");
    let (lead, mut report) = synthesize(ctx, &inp.lead, parts, &prompt)?;
    result.lead = lead.agent.id();
    if result.lead != inp.lead {
        result.coverage.push(format!(
            "The requested lead was unavailable. Reviewer {} consolidated the review.",
            lead.label
        ));
    }
    let judges: Vec<_> = parts
        .iter()
        .filter(|p| p.agent.id() != result.lead)
        .cloned()
        .collect();
    result.judges = judges.iter().map(|p| p.agent.id()).collect();

    // A single correction, independent of the peer challenge budget. Keep
    // every used check so the latest verdict can be traced through a resume.
    let mut previous = None;
    let stop = loop {
        let attempt = 1 + result.revisions;
        let mut failures = validate_report(
            &mut report,
            &result.findings,
            &result.participants,
            &inp.sources,
        );
        if previous.as_ref() == Some(&report) {
            break "unchanged";
        }
        if judges.is_empty() {
            failures.push("No independent reviewer available to check the report.".into());
        }
        let current = quoted("report", "current", &serde_json::to_string(&report)?);
        result.checks.push(Check {
            attempt,
            by: "cadre".into(),
            failures: failures.clone(),
        });
        for check in editorial_checks(ctx, &judges, attempt, &evidence, &current)? {
            failures.extend(check.failures.iter().cloned());
            result.checks.push(check);
        }
        result.remaining_failures = failures;
        if result.remaining_failures.is_empty() {
            break "passed";
        }
        if result.revisions >= 1 {
            break "cap";
        }
        let feedback = quoted("feedback", "checks", &result.remaining_failures.join("\n"));
        let fix = format!("{prompt}\n\n{current}\n\n{feedback}\n\nCorrect the report above. Resolve the failed checks without changing supported conclusions or inventing new evidence. Return the complete revised report. Cadre calculates agreement.");
        result.revisions += 1;
        match ask_lead(ctx, "fix", lead, &fix)? {
            TurnResult::Ok(revised) => {
                previous = Some(report);
                report = revised;
            }
            _ => {
                crate::engine::cache_dropouts(ctx, "fix", std::slice::from_ref(lead));
                break "fix_failed";
            }
        }
    };
    result.check_stop_reason = stop.into();
    result.report = report;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> (CritiqueResult, Vec<Source>) {
        let result =
            serde_json::from_str(include_str!("../../tests/fixtures/critique.json")).unwrap();
        let run: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/critique-run.json")).unwrap();
        (result, typed(&run["inputs"]["sources"]).unwrap())
    }

    #[test]
    fn endorsements_are_per_reviewer_and_apply_only_to_the_version_seen() {
        let (r, _) = example();
        let mut f = r.findings[0].clone();
        f.responses.retain(|v| v.label == "C");
        let a = agreement(&[&f, &f], &r.participants);
        assert_eq!(a.supporters, ["A", "C"]);
        assert_eq!(a.status, "majority");
        assert_eq!(a.missing, ["B"]);
        f.responses.push(Response {
            round: 1,
            label: "A".into(),
            stance: "revise".into(),
            reason: "Narrowed the claim.".into(),
            revision: Some(f.original.clone()),
        });
        let a = agreement(&[&f], &r.participants);
        assert_eq!(a.status, "single reviewer");
        assert_eq!(a.uncertain, ["C"]);
        f.responses.push(Response {
            round: 2,
            label: "C".into(),
            stance: "challenge".into(),
            reason: "There is a skip option.".into(),
            revision: None,
        });
        let a = agreement(&[&f], &r.participants);
        assert_eq!(a.status, "disputed");
        assert_eq!(a.dissenters, ["C"]);
    }

    #[test]
    fn a_majority_does_not_erase_dissent_or_replace_traceable_evidence() {
        let (mut r, sources) = example();
        let validate = |r: &mut CritiqueResult| {
            validate_report(&mut r.report, &r.findings, &r.participants, &sources)
        };
        assert!(validate(&mut r).is_empty());
        r.findings[0].responses[1].stance = "challenge".into();
        r.findings[0].responses[1].reason = "Only owners need to configure their team.".into();
        assert!(validate(&mut r).iter().any(|s| s.contains("contested")));
        let t = &mut r.report.takeaways[0];
        assert_eq!(t.agreement.status, "majority");
        assert_eq!(t.agreement.dissenters, ["C"]);
        t.dissent = "Some accounts may be exempt. Measure team owners separately.".into();
        assert!(validate(&mut r).is_empty());
        r.report.takeaways[0].findings.push("Z1".into());
        r.report.actions[0].takeaway = "T404".into();
        r.report.dispositions.pop();
        r.findings[0].original.evidence = "No signup is needed.".into();
        let warnings = validate(&mut r).join("\n");
        for problem in ["Z1", "T404", "A2", "Invalid evidence"] {
            assert!(warnings.contains(problem), "{warnings}");
        }
    }

    #[test]
    fn a_documented_critical_minority_finding_precedes_the_consensus() {
        let (mut r, sources) = example();
        let mut risk = r.findings[0].clone();
        risk.responses.clear();
        risk.id = "A3".into();
        risk.original.severity = "critical".into();
        r.findings.push(risk);
        let report = &mut r.report;
        report.dispositions.push(Disposition {
            finding: "A3".into(),
            outcome: "dismissed".into(),
            reason: "Only one reviewer raised this.".into(),
        });
        let validate =
            |report: &mut Report| validate_report(report, &r.findings, &r.participants, &sources);
        assert!(validate(report)
            .iter()
            .any(|s| s.contains("critical concern A3")));
        report.dispositions.last_mut().unwrap().outcome = "included".into();
        report.takeaways.push(Takeaway {
            id: "T2".into(),
            severity: "critical".into(),
            findings: vec!["A3".into()],
            ..report.takeaways[0].clone()
        });
        report.actions.push(Action {
            takeaway: "T2".into(),
            ..report.actions[0].clone()
        });
        assert!(validate(report).is_empty());
        assert_eq!(report.takeaways[0].agreement.status, "single reviewer");
        assert_eq!(report.takeaways[1].agreement.status, "unanimous");
        assert_eq!(report.actions[0].takeaway, "T2");
    }

    #[test]
    fn checks_cannot_be_empty_partial_or_duplicated() {
        let mut checks: Vec<_> = (1..=6)
            .map(|i| json!({"check": i.to_string(), "pass": true, "reason":"Supported."}))
            .collect();
        assert!(judgments(&json!({"checks":[]})).is_err());
        assert!(judgments(&json!({"checks":checks})).is_ok());
        checks[0]["check"] = json!("2");
        assert!(judgments(&json!({"checks":checks})).is_err());
        checks.pop();
        assert!(judgments(&json!({"checks":checks})).is_err());
    }
}
