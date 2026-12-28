//! Independent reviews first. Every peer round targets the unresolved findings
//! from the preceding round, and preserves the original evidence on withdrawal.
use super::*;
use crate::agent::ErrorClass;
use crate::engine::{cache_dropouts, fan_out, fan_out_with, turn, TurnResult};
use crate::exit::{exit, QUORUM, TIMEOUT};
use crate::schema::{arr, en, obj, s};
use crate::structured::typed;
use crate::util::{hash_str, Rng};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn criteria(kind: ReviewType, sources: &[Source]) -> (ReviewType, Vec<String>) {
    use ReviewType::*;
    let resolved = if kind == Auto { detect(sources) } else { kind };
    let checks: &[&str] = match resolved {
        Proposal => &[
            "assumptions",
            "feasibility",
            "evidence",
            "risks",
            "alternatives",
        ],
        Product => &[
            "value",
            "differentiation",
            "usability",
            "adoption",
            "viability",
        ],
        Code => &[
            "correctness",
            "reliability",
            "maintainability",
            "performance",
            "test coverage",
        ],
        General | Auto => &["strengths", "blind spots", "consistency", "improvements"],
    };
    (resolved, checks.iter().map(|s| s.to_string()).collect())
}

// Only use the subject, never the supporting documents. Prefer an explicit
// override or General to guessing between two plausible disciplines.
fn detect(sources: &[Source]) -> ReviewType {
    let (mut code, mut proposal, mut product) = (false, false, false);
    for src in sources.iter().filter(|s| !s.context) {
        let name = src.name.to_ascii_lowercase();
        let text = src.text.trim_start();
        let ext = name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
        if matches!(
            ext,
            "diff"
                | "patch"
                | "rs"
                | "js"
                | "jsx"
                | "ts"
                | "tsx"
                | "py"
                | "go"
                | "java"
                | "c"
                | "h"
                | "cpp"
                | "cs"
                | "rb"
                | "swift"
                | "kt"
                | "sh"
                | "sql"
        ) || text.starts_with("diff --git ")
            || (text.starts_with("--- ") && text.contains("\n+++ "))
            || ["fn ", "pub fn ", "def ", "function ", "class ", "func "]
                .iter()
                .any(|s| text.starts_with(s) && text.contains('('))
        {
            code = true;
            continue;
        }
        let heading =
            format!("{name} {}", text.chars().take(400).collect::<String>()).to_ascii_lowercase();
        for word in heading.split(|c: char| !c.is_ascii_alphanumeric()) {
            match word {
                "proposal" | "propose" | "rfc" | "feasibility" => proposal = true,
                "product" | "onboarding" | "usability" | "ux" | "wireframe" => product = true,
                _ => (),
            }
        }
    }
    match (code, proposal, product) {
        (true, false, false) => ReviewType::Code,
        (false, true, false) => ReviewType::Proposal,
        (false, false, true) => ReviewType::Product,
        _ => ReviewType::General,
    }
}

const KINDS: &[&str] = &["strength", "concern", "assumption", "question"];
const BASES: &[&str] = &["observed", "inferred", "missing"];
const SEVERITIES: &[&str] = &["critical", "high", "medium", "low"];
const CONFIDENCE: &[&str] = &["high", "medium", "low"];

pub(crate) fn observation_schema() -> Value {
    obj(vec![
        ("kind", en(KINDS)),
        ("point", s()),
        ("source", s()),
        ("location", s()),
        ("evidence", s()),
        ("basis", en(BASES)),
        ("impact", s()),
        ("change", s()),
        ("severity", en(SEVERITIES)),
        ("confidence", en(CONFIDENCE)),
    ])
}

const EVIDENCE: &str = "For each observation state the point and its impact. Use a source ID such as S1, a location (line, section or behaviour), and a short verbatim excerpt from that source as evidence. Leave evidence empty if no exact quote is available and source empty if no supplied source applies. Use observed only for directly supported facts with exact evidence. Mark assumptions, questions or claims about unsupplied material as inferred or missing, with medium or low confidence. Give every concern a concrete change. Severity measures potential harm, confidence measures the evidence.";

pub(super) fn validate_observation(obs: &Observation, sources: &[Source]) -> Result<(), String> {
    if !KINDS.contains(&obs.kind.as_str())
        || !BASES.contains(&obs.basis.as_str())
        || !SEVERITIES.contains(&obs.severity.as_str())
        || !CONFIDENCE.contains(&obs.confidence.as_str())
    {
        return Err("Use the specified kind, basis, severity and confidence values.".into());
    }
    if obs.point.trim().is_empty()
        || obs.impact.trim().is_empty()
        || (obs.kind == "concern" && obs.change.trim().is_empty())
    {
        return Err("Give every point its impact and every concern a concrete change.".into());
    }
    if obs.basis == "observed" {
        if obs.evidence.trim().is_empty() || matches!(obs.kind.as_str(), "assumption" | "question")
        {
            return Err("Only a fact with verbatim evidence can be observed.".into());
        }
    } else if obs.confidence == "high" {
        return Err("Only an observed fact may have high confidence.".into());
    }
    if !obs.source.is_empty() || !obs.evidence.is_empty() {
        let src = sources
            .iter()
            .find(|s| s.id == obs.source)
            .ok_or("Use a supplied source ID or clear both source and evidence.")?;
        if !src.text.contains(&obs.evidence) {
            return Err(format!(
                "Evidence for {} must be an exact quote from that source.",
                src.id
            ));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct Review {
    findings: Vec<Observation>,
}

fn review_prompt(material: &str) -> String {
    format!("{material}\nReview independently. Consider what to preserve, the most material concerns, assumptions and unanswered questions. Keep one finding per issue and prioritise the user's focus. Do not invent praise or problems. An empty findings array is valid. {EVIDENCE}")
}

// Group exact evidence matches (or repeated points) provisionally. Never
// deduplicate the observations themselves. The lead decides what to merge.
fn record(
    result: &mut CritiqueResult,
    label: &str,
    review: Review,
    groups: &mut BTreeMap<(String, String), String>,
) {
    for (i, obs) in review.findings.into_iter().enumerate() {
        let id = format!("{label}{}", i + 1);
        let anchor = if obs.evidence.is_empty() {
            obs.point.trim().to_lowercase()
        } else {
            obs.evidence.clone()
        };
        let group = groups
            .entry((obs.source.clone(), anchor))
            .or_insert_with(|| id.clone())
            .clone();
        result.findings.push(Finding {
            id,
            label: label.into(),
            group,
            original: obs,
            responses: vec![],
        });
    }
}

pub(super) fn collect(
    ctx: &Ctx,
    inp: &CritiqueInputs,
    parts: &[Participant],
    result: &mut CritiqueResult,
) -> anyhow::Result<Vec<Participant>> {
    let material = material(inp);
    let prompt = review_prompt(&material);
    let outs = fan_out(
        ctx,
        "review",
        parts,
        SYSTEM,
        &obj(vec![("findings", arr(observation_schema()))]),
        &|_| prompt.clone(),
        &|v| {
            let review: Review = typed(v)?;
            for obs in &review.findings {
                validate_observation(obs, &inp.sources)?;
            }
            Ok(review)
        },
        None,
    )?;
    let mut usable = vec![];
    let mut groups = BTreeMap::new();
    let mut timeouts = 0;
    for (p, out) in parts.iter().zip(outs) {
        let failed = match out.result {
            TurnResult::Ok(review) => {
                usable.push(p.clone());
                record(result, &p.label, review, &mut groups);
                None
            }
            TurnResult::Degraded(_) => Some("Unusable review after repair".to_string()),
            TurnResult::Failed(e) => {
                if e.class == ErrorClass::Timeout {
                    timeouts += 1;
                }
                Some(format!("{:?}", e.class))
            }
        };
        if let Some(reason) = &failed {
            result.coverage.push(format!(
                "Reviewer {} dropped out during the independent review ({reason}).",
                p.label
            ));
        }
        result.participants.push(Reviewer {
            agent: p.agent.id(),
            label: p.label.clone(),
            model: out.model.or_else(|| p.agent.known_model()),
            failed,
        });
    }
    if usable.len() < 2 {
        let failures = result
            .participants
            .iter()
            .filter_map(|p| p.failed.as_ref().map(|f| format!("{}: {f}", p.agent)))
            .collect::<Vec<_>>();
        let timeout = timeouts > 0 && timeouts == failures.len();
        return Err(exit(
            if timeout { TIMEOUT } else { QUORUM },
            format!(
                "fewer than two usable independent reviews: {}",
                failures.join(", ")
            ),
        ));
    }
    cache_dropouts(ctx, "review", parts);
    let mut active: Vec<usize> = (0..result.findings.len()).collect();
    for round in 1..=inp.rounds {
        if active.is_empty() {
            break;
        }
        let round = Round {
            ctx,
            sources: &inp.sources,
            material: &material,
            parts: &usable,
            number: round,
        };
        round.exchange(Phase::Challenge, &active, result)?;
        round.exchange(Phase::Defence, &active, result)?;
        result.rounds_used = round.number;
        active.retain(|&i| unresolved(&result.findings[i], round.number, usable.len()));
    }
    result.stop_reason = if inp.rounds == 0 {
        "disabled"
    } else if result.findings.is_empty() {
        "no findings"
    } else if active.is_empty() {
        "resolved"
    } else {
        "round limit"
    }
    .into();
    Ok(usable)
}

// An unanswered or revised claim remains open. Even a persuasive defence
// needs a new peer judgment before it can be counted as accepted.
fn unresolved(f: &Finding, round: u32, n: usize) -> bool {
    if f.withdrawn() {
        return false;
    }
    let accepted = f
        .responses
        .iter()
        .filter(|r| r.round == round && matches!(r.stance.as_str(), "support" | "defend"))
        .count();
    accepted != n
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Challenge,
    Defence,
}

#[derive(Deserialize)]
struct Reply {
    id: String,
    stance: String,
    reason: String,
    revision: Option<Observation>,
}

#[derive(Deserialize)]
struct Replies {
    responses: Vec<Reply>,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Challenge => "challenge",
            Self::Defence => "defence",
        }
    }

    fn stances(self) -> &'static [&'static str] {
        match self {
            Self::Challenge => &["support", "challenge", "refine", "uncertain"],
            Self::Defence => &["defend", "revise", "withdraw"],
        }
    }

    fn schema(self) -> Value {
        let mut fields = vec![("id", s()), ("stance", en(self.stances())), ("reason", s())];
        if self == Self::Defence {
            fields.push((
                "revision",
                json!({"anyOf": [observation_schema(), {"type":"null"}]}),
            ));
        }
        obj(vec![("responses", arr(obj(fields)))])
    }

    fn validate(
        self,
        v: &Value,
        items: &[&Finding],
        sources: &[Source],
    ) -> Result<Vec<Reply>, String> {
        let replies = typed::<Replies>(v)?.responses;
        let mut expected: BTreeSet<_> = items.iter().map(|f| f.id.as_str()).collect();
        for r in &replies {
            if !expected.remove(r.id.as_str()) {
                return Err("Respond only to the supplied finding IDs, once each.".into());
            }
            if !self.stances().contains(&r.stance.as_str()) || r.reason.trim().is_empty() {
                return Err("Give a valid stance and a reason for every finding.".into());
            }
            if (r.stance == "revise") != r.revision.is_some() {
                return Err("Only a revision needs a replacement observation.".into());
            }
            if let Some(obs) = &r.revision {
                validate_observation(obs, sources)?;
            }
        }
        if !expected.is_empty() {
            return Err(format!("Missing responses for {expected:?}."));
        }
        Ok(replies)
    }
}

struct Round<'a> {
    ctx: &'a Ctx<'a>,
    sources: &'a [Source],
    material: &'a str,
    parts: &'a [Participant],
    number: u32,
}

impl Round<'_> {
    fn items<'a>(
        &self,
        phase: Phase,
        active: &[usize],
        findings: &'a [Finding],
        label: &str,
    ) -> Vec<&'a Finding> {
        let mut items: Vec<_> = active
            .iter()
            .map(|&i| &findings[i])
            .filter(|f| match phase {
                Phase::Challenge => f.label != label,
                Phase::Defence => {
                    f.label == label && f.responses.iter().any(|r| r.round == self.number)
                }
            })
            .collect();
        Rng::new(hash_str(&format!(
            "{}-{label}-{}",
            self.ctx.store.id, self.number
        )))
        .shuffle(&mut items);
        items
    }

    fn prompt(&self, phase: Phase, items: &[&Finding]) -> String {
        let mut prompt = format!(
            "{}\nRound {}. Respond once per finding ID with a stance and a specific reason. ",
            self.material, self.number
        );
        match phase {
            Phase::Challenge => prompt.push_str("Test each peer observation against the subject. Support only if the evidence warrants it. Challenge with counterevidence, refine an overstatement, or say uncertain if you cannot tell. Evaluate the current version and consider the author's last answer."),
            Phase::Defence => prompt.push_str(&format!("Respond to feedback on your own observations. Defend with evidence, revise to correct the point, or withdraw it. For revise supply the complete replacement observation in revision, otherwise null. {EVIDENCE}")),
        }
        for f in items {
            let mut responses: Vec<_> = f
                .responses
                .iter()
                .filter(|r| match phase {
                    Phase::Challenge => r.label == f.label && r.round + 1 == self.number,
                    Phase::Defence => r.round == self.number,
                })
                .map(|r| json!({"label":r.label, "stance":r.stance, "reason":r.reason}))
                .collect();
            Rng::new(hash_str(&format!(
                "{}-{}-{}",
                self.ctx.store.id, f.id, self.number
            )))
            .shuffle(&mut responses);
            prompt.push('\n');
            prompt.push_str(&quoted(
                "finding",
                &f.id,
                &json!({
                    "id": f.id, "observation": f.current(), "responses": responses
                })
                .to_string(),
            ));
        }
        prompt
    }

    fn exchange(
        &self,
        phase: Phase,
        active: &[usize],
        result: &mut CritiqueResult,
    ) -> anyhow::Result<()> {
        let tag = format!("{}.{}", phase.name(), self.number);
        let schema = phase.schema();
        let assignments: BTreeMap<_, _> = self
            .parts
            .iter()
            .map(|p| {
                (
                    &p.label,
                    self.items(phase, active, &result.findings, &p.label),
                )
            })
            .collect();
        let parts: Vec<_> = self
            .parts
            .iter()
            .filter(|p| !assignments[&p.label].is_empty())
            .cloned()
            .collect();
        if parts.is_empty() {
            return Ok(());
        }
        let outs = fan_out_with(self.ctx, &tag, &parts, &|p| {
            let items = &assignments[&p.label];
            turn(
                self.ctx,
                &tag,
                p,
                SYSTEM,
                &self.prompt(phase, items),
                &schema,
                &|v| phase.validate(v, items, self.sources),
                None,
            )
        })?;
        cache_dropouts(self.ctx, &tag, &parts);
        for (p, out) in parts.iter().zip(outs) {
            let TurnResult::Ok(replies) = out.result else {
                result.coverage.push(format!(
                    "Reviewer {} could not complete the {} in round {}. Their earlier observations remain in the review.",
                    p.label, phase.name(), self.number
                ));
                continue;
            };
            for r in replies {
                // Each ID was checked against this participant's assignment.
                let f = result
                    .findings
                    .iter_mut()
                    .find(|f| f.id == r.id)
                    .expect("validated finding");
                f.responses.push(Response {
                    round: self.number,
                    label: p.label.clone(),
                    stance: r.stance,
                    reason: r.reason,
                    revision: r.revision,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Agent;
    use crate::store::Store;
    use std::fs;
    use std::time::Duration;

    fn input() -> CritiqueInputs {
        let run: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/critique-run.json")).unwrap();
        typed(&run["inputs"]).unwrap()
    }

    fn example() -> CritiqueResult {
        serde_json::from_str(include_str!("../../tests/fixtures/critique.json")).unwrap()
    }

    #[test]
    fn detection_is_conservative_ignores_context_and_honours_overrides() {
        use ReviewType::*;
        let mut src = input().sources;
        assert_eq!(criteria(Auto, &src).0, Product);
        src[0].name = "brief".into();
        src[0].text = "Proposal for a pilot".into();
        let mut context = src[0].clone();
        context.name = "study.rs".into();
        context.context = true;
        src.push(context);
        assert_eq!(criteria(Auto, &src).0, Proposal);
        src[0].text = "Product proposal".into();
        assert_eq!(criteria(Auto, &src).0, General);
        src[0].text = "--- a/foo\n+++ b/foo\n".into();
        assert_eq!(criteria(Auto, &src).0, Code);
        for kind in [Proposal, Code, Product, General] {
            assert_eq!(criteria(kind, &src).0, kind);
        }
    }

    #[test]
    fn anchors_and_certainty_are_validated_before_reuse() {
        let sources = input().sources;
        let mut obs = example().findings.remove(0).original;
        assert!(validate_observation(&obs, &sources).is_ok());
        obs.evidence = "Invented quotation".into();
        assert!(validate_observation(&obs, &sources).is_err());
        obs.evidence.clear();
        assert!(validate_observation(&obs, &sources).is_err());
        obs.basis = "inferred".into();
        assert!(validate_observation(&obs, &sources).is_err());
        obs.confidence = "medium".into();
        assert!(validate_observation(&obs, &sources).is_ok());
        obs.source = "unknown".into();
        assert!(validate_observation(&obs, &sources).is_err());
    }

    struct TestRun(Store);

    impl TestRun {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("cadre-review-{}", crate::util::hex(16)));
            fs::create_dir(&path).unwrap();
            fs::write(path.join("run.json"), "{}").unwrap();
            Self(Store::open(path.to_str().unwrap(), false).unwrap())
        }

        fn ctx(&self) -> Ctx<'_> {
            Ctx {
                store: &self.0,
                grounded: false,
                cwd: self.0.dir.clone(),
                timeout: Duration::from_secs(5),
            }
        }

        fn run(&self, rounds: u32, parts: &[Participant]) -> anyhow::Result<CritiqueResult> {
            let mut inp = input();
            inp.rounds = rounds;
            let mut result = example();
            result.rounds_used = 0;
            result.participants.clear();
            result.findings.clear();
            result.coverage.clear();
            collect(&self.ctx(), &inp, parts, &mut result)?;
            Ok(result)
        }
    }

    impl Drop for TestRun {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0.dir);
        }
    }

    fn fake(label: &str, responses: Value) -> Participant {
        Participant {
            label: label.into(),
            agent: Agent {
                name: format!("anonymous-agent-{}", crate::util::hex(16)),
                model: Some("private-model".into()),
                spec: typed(&json!({"kind":"fake", "responses": responses})).unwrap(),
            },
        }
    }

    fn reply(id: &str, stance: &str) -> Value {
        json!({"id": id, "stance": stance, "reason": format!("{stance} the point about timing")})
    }

    #[test]
    fn independent_prompts_are_identical_and_isolated() {
        let run = TestRun::new();
        let mut parts = [fake("A", json!({})), fake("B", json!({}))];
        for p in &mut parts {
            p.agent.spec = typed(&json!({
                "kind":"exec", "command":"/bin/sh",
                "args":["-c", r#"cat > "$LOG"; echo '{"findings":[]}'"#],
                "env":{"LOG": p.label},
            }))
            .unwrap();
        }
        let r = run.run(2, &parts).unwrap();
        let a = fs::read_to_string(run.0.work_dir().join("A")).unwrap();
        assert_eq!(a, fs::read_to_string(run.0.work_dir().join("B")).unwrap());
        assert!(a.contains(&input().sources[0].text));
        assert!(!a.contains("private-model") && !a.contains("anonymous-agent"));
        assert!(r.findings.is_empty());
        assert_eq!(r.rounds_used, 0);
        assert_eq!(r.stop_reason, "no findings");
    }

    #[test]
    fn peer_exchange_repairs_self_review_revises_and_replays_only_open_findings() {
        let run = TestRun::new();
        let all = example().findings;
        let mut revision = all[0].original.clone();
        revision.point = "Configuration delays setup for new teams.".into();
        let parts = [
            fake(
                "A",
                json!({
                    "review":{"findings":[all[0].original]},
                    "challenge.1":[{"responses":[reply("A1", "support")]}, {"responses":[reply("B1","challenge"),reply("C1","support")]}],
                    "defence.1":{"responses":[{"id":"A1","stance":"revise","reason":"Limit scope to new teams","revision":revision}]},
                    "defence.2":{"responses":[reply("A1","defend")]}
                }),
            ),
            fake(
                "B",
                json!({
                    "review":{"findings":[all[1].original]},
                    "challenge.1":{"responses":[reply("A1","refine"),reply("C1","support")]},
                    "defence.1":{"responses":[reply("B1","withdraw")]},
                    "challenge.2":{"responses":[reply("A1","support")]}
                }),
            ),
            fake(
                "C",
                json!({
                    "review":{"findings":[all[2].original]},
                    "challenge.1":{"responses":[reply("A1","uncertain"),reply("B1","support")]},
                    "defence.1":{"responses":[reply("C1","defend")]},
                    "challenge.2":{"responses":[reply("A1","support")]}
                }),
            ),
        ];
        let r = run.run(3, &parts).unwrap();
        assert_eq!(r.rounds_used, 2);
        assert_eq!(r.stop_reason, "resolved");
        assert!(r.coverage.is_empty());
        let [a, b, c] = &r.findings[..] else { panic!() };
        assert_eq!(a.id, "A1");
        assert_eq!(a.group, b.group);
        assert_ne!(a.id, b.id);
        assert_eq!(a.current(), &revision);
        assert_ne!(a.current(), &a.original);
        assert_eq!(a.responses.len(), 6);
        assert!(b.withdrawn());
        assert_eq!(c.responses.len(), 3);
        assert!(run.0.load_turn("challenge.1", "A").unwrap().repaired);
        assert!(run.0.load_turn("challenge.2", "A").is_none());
        let replay = run.run(3, &parts).unwrap();
        assert_eq!(json!(r.findings), json!(replay.findings));
        let log = fs::read_to_string(run.0.dir.join("events.ndjson")).unwrap();
        assert_eq!(log.matches("\"type\":\"turn_started\"").count(), 12);
    }

    #[test]
    fn challenge_prompt_omits_self_and_identities_and_rejects_bad_references() {
        let run = TestRun::new();
        let findings = example().findings;
        let round = Round {
            ctx: &run.ctx(),
            sources: &[],
            material: "",
            parts: &[],
            number: 1,
        };
        let items = round.items(Phase::Challenge, &[0, 1], &findings, "A");
        let prompt = round.prompt(Phase::Challenge, &items);
        assert!(prompt.contains("B1") && !prompt.contains("A1"));
        for p in example().participants {
            assert!(!prompt.contains(&p.agent));
        }
        for bad in [
            vec![reply("B1", "support"), reply("B1", "refine")],
            vec![reply("X1", "challenge")],
            vec![reply("A1", "uncertain")],
            vec![],
        ] {
            assert!(Phase::Challenge
                .validate(&json!({"responses":bad}), &items, &[])
                .is_err());
        }
    }

    #[test]
    fn dropout_keeps_evidence_and_silence_cannot_end_a_disagreement() {
        let run = TestRun::new();
        let obs = example().findings.remove(0).original;
        let mut parts = [
            fake(
                "A",
                json!({"review":{"findings":[obs]},"defence":{"responses":[reply("A1","defend")]}}),
            ),
            fake(
                "B",
                json!({"review":{"findings":[]}, "challenge.1":{"responses":[reply("A1","challenge")]}, "challenge.2":{"error":"timeout"}}),
            ),
            fake("C", json!({"review":{"error":"failed"}})),
        ];
        let r = run.run(2, &parts).unwrap();
        assert_eq!(r.stop_reason, "round limit");
        assert_eq!(r.coverage.len(), 2);
        assert_eq!(r.findings[0].responses.len(), 2);
        assert_eq!(r.findings[0].current(), &obs);
        assert!(r.participants[2].failed.is_some());
        parts[2].agent.spec.responses = Some(json!({"review":{"findings":[]}}));
        let replay = run.run(2, &parts).unwrap();
        assert_eq!(r.coverage, replay.coverage);
        let zero = TestRun::new().run(0, &parts).unwrap();
        assert!(zero.findings[0].responses.is_empty());
        assert_eq!(zero.stop_reason, "disabled");
    }

    #[test]
    fn failed_quorum_can_retry_but_degraded_reviews_never_count() {
        let run = TestRun::new();
        let mut parts = [
            fake("A", json!({"review":{"findings":[]}})),
            fake("B", json!({"review":{"error":"timeout"}})),
        ];
        let err = run.run(0, &parts).unwrap_err();
        assert_eq!(crate::exit::classify(&err).0, TIMEOUT);
        parts[1].agent.spec.responses = Some(json!({"review":"garbled"}));
        let err = run.run(0, &parts).unwrap_err();
        assert_eq!(crate::exit::classify(&err).0, QUORUM);
    }
}
