//! The one-pager: either a decision memo (question, topline answer, reasons
//! with each participant's evidence, differing opinions, next step) or a
//! finished artifact (headline, subhead, sections of verbatim publishable copy
//! in reading order, with secondary panel notes and differing opinions).
//! Rendered as Markdown, or as HTML through the unified viewer or a user's
//! own template.

use super::{display_name, EmitOpts, Recipe, Who};
use crate::config::Format;
use crate::icons;
use crate::schema::{arr, en, obj, s};
use crate::util::{html_escape, inline_html};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const TEMPLATE: &str = include_str!("../../templates/onepager.html");

/// Whether a one-pager brief asks for a decision memo or a finished artifact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum OnePagerMode {
    /// Detect from the brief (default).
    #[default]
    Auto,
    /// A decision memo: question, answer, reasons, differing opinions, next step.
    Decision,
    /// A finished artifact / copy in reading order, with panel reasoning secondary.
    Artifact,
}

/// Resolves `Auto` to either `Decision` or `Artifact` from the brief text.
pub fn resolve_mode(brief: &str, explicit: Option<OnePagerMode>) -> OnePagerMode {
    match explicit.unwrap_or(OnePagerMode::Auto) {
        OnePagerMode::Decision => OnePagerMode::Decision,
        OnePagerMode::Artifact => OnePagerMode::Artifact,
        OnePagerMode::Auto => detect_mode(brief),
    }
}

fn detect_mode(brief: &str) -> OnePagerMode {
    let lower = brief.to_lowercase();
    let first_line = lower
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");

    // Explicit rejections of a memo or explicit requests for finished copy always win.
    const STRONG_ARTIFACT: &[&str] = &[
        "not a memo",
        "not a strategy memo",
        "do not write a memo",
        "do not write a strategy memo",
        "don't write a memo",
        "don't write a strategy memo",
        "write the page",
        "write the copy",
        "finished copy",
        "full page copy",
        "page copy",
        "landing page",
        "marketing one-pager",
        "marketing page",
        "homepage copy",
        "home page copy",
        "sales page",
        "pitch page",
        "product page",
        "copywriting",
        "section by section",
        "in reading order",
    ];
    if STRONG_ARTIFACT.iter().any(|p| lower.contains(p)) {
        return OnePagerMode::Artifact;
    }

    // Strong decision memo / spike / question signals.
    const DECISION_PREFIXES: &[&str] = &[
        "spike:",
        "spike ",
        "should ",
        "which ",
        "do we ",
        "can we ",
        "is it ",
        "would ",
        "decide ",
        "evaluate ",
        "compare ",
        "rfc:",
    ];
    const DECISION_PHRASES: &[&str] = &[
        "decision memo",
        "decision doc",
        "decision one-pager",
        "recommendation memo",
        "spike one-pager",
        "decide whether",
        "evaluate whether",
        "pros and cons",
    ];
    if DECISION_PREFIXES.iter().any(|p| first_line.starts_with(p))
        || DECISION_PHRASES.iter().any(|p| lower.contains(p))
    {
        return OnePagerMode::Decision;
    }

    // General finished-document / copy briefs.
    const ARTIFACT_PHRASES: &[&str] = &[
        "blog post",
        "press release",
        "release notes",
        "launch announcement",
        "announcement",
        "readme",
        "newsletter",
        "onboarding email",
        "launch email",
        "write an email",
        "draft an email",
        "write the email",
        "headline, subhead",
        "headline and subhead",
        "calls to action",
        "job description",
        "user guide",
        "getting started guide",
        "faq page",
        "customer faq",
        "policy document",
        "manifesto",
        "write the doc",
        "write the document",
        "write the post",
        "draft the page",
        "draft the copy",
    ];
    if ARTIFACT_PHRASES.iter().any(|p| lower.contains(p)) {
        return OnePagerMode::Artifact;
    }

    OnePagerMode::Decision
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum OnePager {
    Artifact(ArtifactOnePager),
    Decision(DecisionOnePager),
}

impl OnePager {
    pub fn title(&self) -> &str {
        match self {
            OnePager::Artifact(a) => &a.title,
            OnePager::Decision(d) => &d.title,
        }
    }

    pub fn is_artifact(&self) -> bool {
        matches!(self, OnePager::Artifact(_))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ArtifactOnePager {
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub headline: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subhead: String,
    pub sections: Vec<ArtifactSection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<PanelNote>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differing: Vec<Differing>,
    /// The file a document was edited from (`collab doc --from`), by name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// That file's full text after the edits, byte for byte.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ArtifactSection {
    #[serde(default)]
    pub heading: String,
    pub body: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PanelNote {
    pub topic: String,
    pub decision: String,
    #[serde(default, deserialize_with = "crate::debate::letters")]
    pub by: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DecisionOnePager {
    pub title: String,
    pub question: String,
    pub answer: String,
    pub reasons: Vec<Reason>,
    #[serde(default)]
    pub differing: Vec<Differing>,
    pub next_step: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Reason {
    pub point: String,
    /// Each participant's take on the point, one entry per participant.
    #[serde(default)]
    pub perspectives: Vec<Perspective>,
    /// Content written before schema 5 kept evidence flat. Read, never written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Perspective {
    /// The participant's letter.
    #[serde(deserialize_with = "crate::debate::one_letter")]
    pub by: String,
    /// Their take on the point in one line: what a reader sees before opening it.
    pub gist: String,
    pub claims: Vec<Claim>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Claim {
    pub stance: Stance,
    pub says: String,
}

/// One flat item of pre-schema-5 evidence.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Evidence {
    #[serde(deserialize_with = "crate::debate::one_letter")]
    pub by: String,
    pub stance: Stance,
    pub says: String,
}

impl Reason {
    /// The perspectives, with older flat evidence grouped by participant (no gist).
    pub fn views(&self) -> Vec<Perspective> {
        if !self.perspectives.is_empty() {
            return self.perspectives.clone();
        }
        let mut out: Vec<Perspective> = Vec::new();
        for e in &self.evidence {
            let c = Claim {
                stance: e.stance,
                says: e.says.clone(),
            };
            match out.iter_mut().find(|p| p.by.trim() == e.by.trim()) {
                Some(p) => p.claims.push(c),
                None => out.push(Perspective {
                    by: e.by.clone(),
                    gist: String::new(),
                    claims: vec![c],
                }),
            }
        }
        out
    }
}

/// Where a participant comes down on a point, from its claims.
fn lean(claims: &[Claim]) -> (&'static str, &'static str) {
    let pro = claims.iter().any(|c| c.stance == Stance::Supports);
    let con = claims.iter().any(|c| c.stance == Stance::Dissents);
    match (pro, con) {
        (true, true) => ("mixed", "Mixed"),
        (false, true) => ("against", "Against"),
        _ => ("for", "For"),
    }
}

impl Stance {
    fn label(self) -> &'static str {
        match self {
            Stance::Supports => "For",
            Stance::Dissents => "Against",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Stance {
    Supports,
    Dissents,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Differing {
    #[serde(deserialize_with = "crate::debate::letters")]
    pub by: Vec<String>,
    pub view: String,
    pub outcome: Outcome,
    pub why: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Overruled,
    Partly,
    Open,
}

impl Outcome {
    fn label(self) -> &'static str {
        match self {
            Outcome::Overruled => "Overruled",
            Outcome::Partly => "Partly adopted",
            Outcome::Open => "Left open",
        }
    }
}

pub struct OnePagerRecipe;

const GUIDANCE: &str = "Content rules:
- title: a name of two to four words, not a name plus an explanation.
- question: the question the brief asks, restated as one plain question, at most 25 words, that a reader who never saw the brief understands. The page shows the whole brief beneath it.
- answer: the topline answer in one or two sentences, at most 40 words; it is set as a headline. It answers the question directly (yes, no, which, how much) and its decisive clause is in **bold**, naming a quantity, a date or a change.
- reasons: three to five, strongest first. point is one sentence a reader could repeat. perspectives has one entry for each participant who spoke to the point in the drafts and reviews: by is the participant's letter; gist is their take on the point in one line of at most 12 words, which the reader sees before opening the detail; claims lists what they said: stance is supports or dissents, says is the claim in one sentence, quoted or closely paraphrased, with its number or source when it had one. Every reason has at least one supporting claim; include a dissent wherever a participant argued against the point.
- differing: every view a participant held that the answer does not take. by is the letters that held it, view is the view in one sentence, outcome is overruled, partly (some of it was adopted) or open (still unresolved), and why says in one sentence what decided it. Empty only when every participant agreed throughout.
- next_step: one named decider, the decision and a date; or exactly \"No decision needed: for information.\"
- Markdown: **bold** for emphasis, `code` for identifiers, [text](https://…) for sources. Nothing else.
Write plainly. No filler, no hedging boilerplate.";

const ARTIFACT_GUIDANCE: &str = "Content rules:
- Write the finished artifact itself, in reading order, ready to publish as-is. Do NOT write a strategy memo, debate report, or commentary about the artifact.
- title: a short document name (two to six words) for the page title and file name.
- headline: the finished top-level headline (or empty if the artifact starts directly with sections[0]).
- subhead: the finished subhead or deck directly under the headline (or empty if none).
- sections: the complete finished copy in reading order, section by section. Each section has heading (the section heading, or empty for an unheaded block) and body (the complete, publishable copy for that section, word for word). Separate paragraphs with blank lines; use `- ` lists, `**bold**`, `code`, or `[text](https://…)` only where the finished copy calls for them. Never write outlines, descriptions of what a section should say, or meta-commentary.
- notes: secondary panel notes ONLY for extra deliverables or editorial decisions the brief asks for alongside the copy (for example: ranked headline options with why the first wins, or a one-sentence summary for a friend). Each entry has topic, decision, and by (participant letters). Leave empty if the brief only asks for the copy itself.
- differing: views a participant held that were not adopted in the finished artifact. by is the letters that held it, view is the view in one sentence, outcome is overruled, partly (some of it was adopted), or open (still unresolved), and why says in one sentence what decided it. Empty only when every participant agreed throughout.
Honour every fact, tone rule, and constraint in the brief. Never invent facts the brief forbids.";

pub(crate) const ARTIFACT_SYNTHESIS_RULES: &str = "Verbatim copy rules (strict):
- Preserve adopted copy word for word. Never paraphrase, summarise, compress into notes, or refer back to a draft (never write phrases like \"paraphrased\", \"in C's draft\", \"from draft A\", or \"see draft B\").
- Every section's body must hold the complete, publishable text ready to ship with zero hand assembly.
- When applying a reviewer's change, write out the full resulting copy with the edit applied.
- Keep editorial rationale, alternate options, and disagreements in `notes` and `differing` — never inside `headline`, `subhead`, or `sections`.";

impl OnePagerRecipe {
    fn typed(v: &Value) -> Result<OnePager, String> {
        crate::structured::typed(v)
    }

    fn decision_schema() -> Value {
        obj(vec![
            ("title", s()),
            ("question", s()),
            ("answer", s()),
            (
                "reasons",
                arr(obj(vec![
                    ("point", s()),
                    (
                        "perspectives",
                        arr(obj(vec![
                            ("by", s()),
                            ("gist", s()),
                            (
                                "claims",
                                arr(obj(vec![
                                    ("stance", en(&["supports", "dissents"])),
                                    ("says", s()),
                                ])),
                            ),
                        ])),
                    ),
                ])),
            ),
            (
                "differing",
                arr(obj(vec![
                    ("by", arr(s())),
                    ("view", s()),
                    ("outcome", en(&["overruled", "partly", "open"])),
                    ("why", s()),
                ])),
            ),
            ("next_step", s()),
        ])
    }

    pub(crate) fn artifact_schema() -> Value {
        obj(vec![
            ("title", s()),
            ("headline", s()),
            ("subhead", s()),
            ("sections", arr(obj(vec![("heading", s()), ("body", s())]))),
            (
                "notes",
                arr(obj(vec![
                    ("topic", s()),
                    ("decision", s()),
                    ("by", arr(s())),
                ])),
            ),
            (
                "differing",
                arr(obj(vec![
                    ("by", arr(s())),
                    ("view", s()),
                    ("outcome", en(&["overruled", "partly", "open"])),
                    ("why", s()),
                ])),
            ),
        ])
    }
}

impl Recipe for OnePagerRecipe {
    fn name(&self) -> &'static str {
        "onepager"
    }
    fn describe(&self) -> &'static str {
        "a one-pager that answers a question with the participants' evidence"
    }
    fn describe_for(&self, brief: &str, mode: Option<OnePagerMode>) -> &'static str {
        match resolve_mode(brief, mode) {
            OnePagerMode::Artifact => {
                "a finished one-page document holding the exact copy the brief asks for in reading order"
            }
            OnePagerMode::Decision | OnePagerMode::Auto => self.describe(),
        }
    }
    fn guidance(&self) -> &'static str {
        GUIDANCE
    }
    fn guidance_for(&self, brief: &str, mode: Option<OnePagerMode>) -> &'static str {
        match resolve_mode(brief, mode) {
            OnePagerMode::Artifact => ARTIFACT_GUIDANCE,
            OnePagerMode::Decision | OnePagerMode::Auto => GUIDANCE,
        }
    }
    fn synthesis_rules(&self, brief: &str, mode: Option<OnePagerMode>) -> &'static str {
        match resolve_mode(brief, mode) {
            OnePagerMode::Artifact => ARTIFACT_SYNTHESIS_RULES,
            OnePagerMode::Decision | OnePagerMode::Auto => "",
        }
    }
    fn schema(&self) -> Value {
        Self::decision_schema()
    }
    fn schema_for(&self, brief: &str, mode: Option<OnePagerMode>) -> Value {
        match resolve_mode(brief, mode) {
            OnePagerMode::Artifact => Self::artifact_schema(),
            OnePagerMode::Decision | OnePagerMode::Auto => Self::decision_schema(),
        }
    }
    fn validate(&self, v: &Value) -> Result<Value, String> {
        let p = Self::typed(v)?;
        serde_json::to_value(p).map_err(|e| e.to_string())
    }
    fn machine_checks(&self, v: &Value) -> Vec<String> {
        let Ok(p) = Self::typed(v) else {
            return vec!["the content does not match the one-pager schema".into()];
        };
        match p {
            OnePager::Artifact(a) => artifact_machine_checks(&a),
            OnePager::Decision(d) => decision_machine_checks(&d),
        }
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The answer answers the question directly, and its bold clause names a quantity, a date or a change.",
            "Each reason is one sentence and is backed by what a participant actually argued in the drafts or reviews.",
            "Each claim is attributed to the participant who made it, each gist is a fair one-line summary of that participant's claims, and no dissent is missing or softened.",
            "Every view the answer does not take appears under differing opinions with an honest reason it lost.",
            "The next step names a decider, the decision and a date, or says no decision is needed.",
        ]
    }
    fn agent_checks_for(
        &self,
        v: &Value,
        brief: &str,
        mode: Option<OnePagerMode>,
    ) -> Vec<&'static str> {
        let is_artifact = Self::typed(v)
            .map(|p| p.is_artifact())
            .unwrap_or_else(|_| resolve_mode(brief, mode) == OnePagerMode::Artifact);
        if is_artifact {
            vec![
                "The artifact delivers the finished copy the brief asked for in reading order, not a memo or report about it.",
                "Every section contains complete, publishable copy word for word; nothing adopted from the drafts is paraphrased, summarised, or replaced with a reference to a draft.",
                "The copy respects every fact, constraint, and deliverable in the brief without inventing forbidden claims.",
                "Every substantial reviewer suggestion or disagreement not adopted in the finished copy appears under differing opinions with an honest reason.",
            ]
        } else {
            self.agent_checks()
        }
    }
    fn present(&self, v: &Value) -> String {
        match serde_json::from_value::<OnePager>(v.clone()) {
            Ok(p) => markdown(
                &p,
                &EmitOpts {
                    format: Format::Md,
                    template: None,
                    date: String::new(),
                    run: String::new(),
                    elapsed_secs: None,
                    participants: vec![],
                    run_dir: None,
                    remaining_failures: vec![],
                    process: Default::default(),
                },
            ),
            Err(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        }
    }
    fn markdown(&self, v: &Value, opts: &EmitOpts) -> Option<String> {
        let p: OnePager = serde_json::from_value(v.clone()).ok()?;
        Some(markdown(&p, opts))
    }
    fn html(&self, v: &Value, opts: &EmitOpts) -> Result<Option<String>> {
        let p: OnePager = serde_json::from_value(v.clone())?;
        if let Some(t) = &opts.template {
            let template = std::fs::read_to_string(t)
                .with_context(|| format!("reading template {}", t.display()))?;
            return Ok(Some(fill_template(&template, &p, opts)));
        }
        let bundle = crate::bundle::Bundle::from_onepager(&p, opts, false);
        let local = crate::bundle::local_data_for_collab(opts);
        Ok(Some(crate::bundle::render_viewer(&bundle, local.as_ref())))
    }
    fn emit(&self, v: &Value, dir: &Path, opts: &EmitOpts) -> Result<Vec<PathBuf>> {
        let p: OnePager = serde_json::from_value(v.clone())?;
        let (name, body) = render(&p, opts)?;
        let path = dir.join(name);
        std::fs::write(&path, body)?;
        Ok(vec![path])
    }
}

fn decision_machine_checks(p: &DecisionOnePager) -> Vec<String> {
    let mut f = Vec::new();
    let words = p.title.split_whitespace().count();
    if !(1..=6).contains(&words) {
        f.push(format!("the title has {words} words; use two to four"));
    }
    let asked = p.question.split_whitespace().count();
    if asked == 0 {
        f.push("the one-pager does not state the question".into());
    } else if asked > 25 {
        f.push(format!(
            "the question has {asked} words; it is one line, so keep it to 25 (the brief shows in full beneath it)"
        ));
    }
    if p.answer.trim().is_empty() {
        f.push("the one-pager has no answer".into());
    } else if !p.answer.contains("**") {
        f.push("the answer has no **bold** decisive clause".into());
    }
    let words = p.answer.split_whitespace().count();
    if words > 40 {
        f.push(format!(
            "the answer has {words} words; it is set as a headline, so keep it to 40 and move detail into the reasons"
        ));
    }
    let n = p.reasons.len();
    if !(3..=5).contains(&n) {
        f.push(format!("there are {n} reasons; give three to five"));
    }
    for (i, r) in p.reasons.iter().enumerate() {
        let views = r.views();
        let n = i + 1;
        if !views
            .iter()
            .flat_map(|v| &v.claims)
            .any(|c| c.stance == Stance::Supports)
        {
            f.push(format!(
                "reason {n} has no supporting claim from a participant"
            ));
        }
        for (j, v) in views.iter().enumerate() {
            if !is_letter(&v.by) {
                f.push(format!(
                    "a perspective on reason {n} is attributed to `{}`; use a participant's letter",
                    v.by
                ));
            } else if views[..j].iter().any(|o| o.by.trim() == v.by.trim()) {
                f.push(format!(
                    "reason {n} has two perspectives from {}; give each participant one",
                    v.by.trim()
                ));
            }
            let words = v.gist.split_whitespace().count();
            if words == 0 {
                f.push(format!(
                    "{}'s perspective on reason {n} has no gist",
                    v.by.trim()
                ));
            } else if words > 18 {
                f.push(format!(
                    "{}'s gist on reason {n} has {words} words; it is one line, so keep it to 12",
                    v.by.trim()
                ));
            }
            if v.claims.is_empty() {
                f.push(format!(
                    "{}'s perspective on reason {n} has no claims",
                    v.by.trim()
                ));
            }
        }
    }
    for (i, d) in p.differing.iter().enumerate() {
        if d.by.is_empty() || !d.by.iter().all(|b| is_letter(b)) {
            f.push(format!(
                "differing opinion {} must name the letters that held it",
                i + 1
            ));
        }
        if d.why.trim().is_empty() {
            f.push(format!("differing opinion {} does not say why", i + 1));
        }
    }
    let dissents = p
        .reasons
        .iter()
        .flat_map(|r| r.views())
        .flat_map(|v| v.claims)
        .any(|c| c.stance == Stance::Dissents);
    if dissents && p.differing.is_empty() {
        f.push("a reason records a dissent but there are no differing opinions".into());
    }
    if p.next_step.trim().is_empty() {
        f.push("there is no next step; name a decider, decision and date, or say \"No decision needed: for information.\"".into());
    }
    f
}

pub(crate) fn artifact_machine_checks(p: &ArtifactOnePager) -> Vec<String> {
    let mut f = Vec::new();
    let words = p.title.split_whitespace().count();
    if !(1..=8).contains(&words) {
        f.push(format!("the title has {words} words; use two to six"));
    }
    if p.sections.is_empty() {
        f.push("the artifact has no sections; write the finished copy in reading order".into());
    }
    if let Some(leak) = find_draft_leak(&p.headline) {
        f.push(format!(
            "the headline paraphrases or refers back to a draft (`{leak}`); write the finished copy word for word"
        ));
    }
    if let Some(leak) = find_draft_leak(&p.subhead) {
        f.push(format!(
            "the subhead paraphrases or refers back to a draft (`{leak}`); write the finished copy word for word"
        ));
    }
    for (i, sec) in p.sections.iter().enumerate() {
        let n = i + 1;
        if sec.body.trim().is_empty() {
            f.push(format!("section {n} has no body copy"));
        }
        if let Some(leak) = find_draft_leak(&sec.heading) {
            f.push(format!(
                "section {n}'s heading paraphrases or refers back to a draft (`{leak}`); write the finished copy word for word"
            ));
        }
        if let Some(leak) = find_draft_leak(&sec.body) {
            f.push(format!(
                "section {n} paraphrases or refers back to a draft (`{leak}`); write the finished copy word for word"
            ));
        }
    }
    for (i, n) in p.notes.iter().enumerate() {
        if n.topic.trim().is_empty() || n.decision.trim().is_empty() {
            f.push(format!(
                "panel note {} must have both a topic and a decision",
                i + 1
            ));
        }
        if !n.by.iter().all(|b| is_letter(b)) {
            f.push(format!(
                "panel note {} must attribute only participant letters",
                i + 1
            ));
        }
    }
    for (i, d) in p.differing.iter().enumerate() {
        if d.by.is_empty() || !d.by.iter().all(|b| is_letter(b)) {
            f.push(format!(
                "differing opinion {} must name the letters that held it",
                i + 1
            ));
        }
        if d.why.trim().is_empty() {
            f.push(format!("differing opinion {} does not say why", i + 1));
        }
    }
    f
}

/// Detects draft-reference or paraphrase leakage in finished artifact copy
/// (e.g. "Subhead in C's draft, paraphrased", "see draft A", "Participant B").
fn find_draft_leak(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    for phrase in ["paraphrased", "see draft", "same as draft", "as drafted by"] {
        if contains_word_phrase(&lower, phrase) {
            return Some(phrase.to_string());
        }
    }
    // Case-sensitive check for anonymous participant letter references so
    // ordinary English like "draft a message" is never falsely flagged.
    let norm = text.replace('\u{2019}', "'");
    for letter in ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'] {
        for pat in [
            format!("{letter}'s draft"),
            format!("draft {letter}"),
            format!("Draft {letter}"),
            format!("participant {letter}"),
            format!("Participant {letter}"),
        ] {
            if contains_word_phrase(&norm, &pat) {
                return Some(pat);
            }
        }
    }
    None
}

fn contains_word_phrase(haystack: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        let before_ok = haystack[..abs]
            .chars()
            .next_back()
            .map_or(true, |c| !c.is_alphanumeric());
        let after_ok = haystack[end..]
            .chars()
            .next()
            .map_or(true, |c| !c.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn is_letter(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty() && t.len() <= 2 && t.chars().all(|c| c.is_ascii_uppercase())
}

pub fn render(p: &OnePager, opts: &EmitOpts) -> Result<(&'static str, String)> {
    if let Some(t) = &opts.template {
        let template = std::fs::read_to_string(t)
            .with_context(|| format!("reading template {}", t.display()))?;
        return Ok(("onepager.html", fill_template(&template, p, opts)));
    }
    Ok(match opts.format {
        Format::Md => ("onepager.md", markdown(p, opts)),
        Format::Html => {
            let bundle = crate::bundle::Bundle::from_onepager(p, opts, false);
            let local = crate::bundle::local_data_for_collab(opts);
            (
                "onepager.html",
                crate::bundle::render_viewer(&bundle, local.as_ref()),
            )
        }
    })
}

/// A user template must give the content somewhere to go.
pub fn check_template(text: &str) -> Result<(), String> {
    if text.contains("{{content}}") || text.contains("{{section:") || text.contains("{{answer}}") {
        Ok(())
    } else {
        Err("the template has no {{content}}, {{answer}} or {{section:<name>}} slot".into())
    }
}

/// The participant behind a letter, or a stand-in when the run is unknown.
fn who<'a>(opts: &'a EmitOpts, letter: &str) -> (usize, String, Option<&'a Who>) {
    let letter = letter.trim();
    match opts.participants.iter().position(|w| w.label == letter) {
        Some(i) => (
            i % 6 + 1,
            display_name(&opts.participants[i]),
            Some(&opts.participants[i]),
        ),
        None => (
            (letter.bytes().next().unwrap_or(b'A').saturating_sub(b'A') as usize % 6) + 1,
            format!("participant {letter}"),
            None,
        ),
    }
}

fn names(opts: &EmitOpts, letters: &[String]) -> String {
    let v: Vec<String> = letters.iter().map(|l| who(opts, l).1).collect();
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        n => format!("{} and {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

fn byline(opts: &EmitOpts) -> String {
    let mut s = String::from("Written with cadre");
    if !opts.participants.is_empty() {
        let names: Vec<String> = opts.participants.iter().map(display_name).collect();
        s.push_str(&format!(" by {}", names.join(", ")));
    }
    if !opts.date.is_empty() {
        s.push_str(&format!(", {}", opts.date));
    }
    s
}

pub fn markdown_for(p: &OnePager, opts: &EmitOpts) -> String {
    markdown(p, opts)
}

fn markdown(p: &OnePager, opts: &EmitOpts) -> String {
    match p {
        OnePager::Artifact(a) => markdown_artifact(a, opts),
        OnePager::Decision(d) => markdown_decision(d, opts),
    }
}

fn markdown_artifact(p: &ArtifactOnePager, opts: &EmitOpts) -> String {
    use crate::md::{copy_block, inline};
    let top = if !p.headline.trim().is_empty() {
        p.headline.trim()
    } else {
        p.title.trim()
    };
    let mut m = format!("# {}\n", inline(top));
    if !p.subhead.trim().is_empty() {
        m.push_str(&format!("\n{}\n", copy_block(&p.subhead)));
    }
    for sec in &p.sections {
        if !sec.heading.trim().is_empty() {
            m.push_str(&format!("\n## {}\n", inline(&sec.heading)));
        }
        let body = copy_block(&sec.body);
        if !body.is_empty() {
            m.push_str(&format!("\n{body}\n"));
        }
    }
    let has_meta =
        !opts.remaining_failures.is_empty() || !p.notes.is_empty() || !p.differing.is_empty();
    if has_meta {
        m.push_str("\n---\n");
    }
    m.push_str(&opts.unresolved_checks_md());
    if !p.notes.is_empty() || !p.differing.is_empty() {
        m.push_str("\n## Panel notes\n");
        if !p.notes.is_empty() {
            m.push('\n');
            for n in &p.notes {
                let by = if n.by.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", inline(&names(opts, &n.by)))
                };
                m.push_str(&format!(
                    "- **{}**{by}: {}\n",
                    inline(&n.topic),
                    inline(&n.decision)
                ));
            }
        }
        if !p.differing.is_empty() {
            m.push_str("\n### Differing opinions\n\n");
            for d in &p.differing {
                m.push_str(&format!(
                    "- **{}:** {} *{}.* {}\n",
                    inline(&names(opts, &d.by)),
                    inline(&d.view),
                    d.outcome.label(),
                    inline(&d.why)
                ));
            }
        }
    }
    m.push_str(&opts.process_md());
    m.push_str(&opts.md_footer());
    m
}

fn markdown_decision(p: &DecisionOnePager, opts: &EmitOpts) -> String {
    use crate::md::{block, inline};
    let mut m = format!("# {}\n\n", inline(&p.title));
    if !opts.participants.is_empty() {
        m.push_str(&format!("*{}*\n\n", inline(&byline(opts))));
    }
    m.push_str(&format!(
        "**Question:** {}\n\n## Answer\n\n{}\n\n## Why\n",
        inline(&p.question),
        block(&p.answer)
    ));
    for (i, r) in p.reasons.iter().enumerate() {
        m.push_str(&format!("\n{}. {}\n", i + 1, inline(&r.point)));
        for v in ordered(r.views(), opts) {
            let gist = inline(&v.gist);
            m.push_str(&format!(
                "   - **{}**, {}:{}{gist}\n",
                inline(&who(opts, &v.by).1),
                lean(&v.claims).0,
                if gist.is_empty() { "" } else { " " }
            ));
            for c in &v.claims {
                m.push_str(&format!(
                    "     - {}: {}\n",
                    c.stance.label(),
                    inline(&c.says)
                ));
            }
        }
    }
    if !p.differing.is_empty() {
        m.push_str("\n## Differing opinions\n\n");
        for d in &p.differing {
            m.push_str(&format!(
                "- **{}:** {} *{}.* {}\n",
                inline(&names(opts, &d.by)),
                inline(&d.view),
                d.outcome.label(),
                inline(&d.why)
            ));
        }
    }
    m.push_str(&format!("\n## Next step\n\n{}\n", block(&p.next_step)));
    m.push_str(&opts.unresolved_checks_md());
    m.push_str(&opts.process_md());
    m.push_str(&opts.md_footer());
    m
}

/// Perspectives in the participants' order, so each agent keeps its row.
fn ordered(mut views: Vec<Perspective>, opts: &EmitOpts) -> Vec<Perspective> {
    views.sort_by_key(|v| {
        opts.participants
            .iter()
            .position(|w| w.label == v.by.trim())
            .unwrap_or(usize::MAX)
    });
    views
}

/// The model, as a tooltip on the agent's name.
fn model_title(w: Option<&Who>) -> String {
    w.and_then(|w| w.model.as_deref())
        .map(|m| format!(" title=\"{}\"", html_escape(m)))
        .unwrap_or_default()
}

/// The agents who held a view, as a row of overlapping avatars.
fn holders_html(opts: &EmitOpts, letters: &[String]) -> String {
    let items: Vec<(usize, String, String)> = letters
        .iter()
        .map(|l| {
            let (n, name, w) = who(opts, l);
            let tip = match w.and_then(|w| w.model.as_deref()) {
                Some(m) => format!("{name} ({m})"),
                None => name.clone(),
            };
            (n, name, tip)
        })
        .collect();
    super::faces(&items, "Held by")
}

/// One agent's take on a reason: a one-line row that opens onto its claims.
fn perspective_html(v: &Perspective, opts: &EmitOpts) -> String {
    let (n, name, w) = who(opts, &v.by);
    let (cls, label) = lean(&v.claims);
    // Content from before gists: the first claim stands in for one.
    let (gist, claims) = match v.gist.trim() {
        "" => match v.claims.split_first() {
            Some((first, rest)) => (first.says.trim(), rest),
            None => ("", &v.claims[..]),
        },
        g => (g, &v.claims[..]),
    };
    let line = format!(
        "{}<span class=\"name\"{}>{}</span><span class=\"lean {cls}\">{label}</span><span class=\"gist\">{}</span>",
        icons::html(&name),
        model_title(w),
        html_escape(&name),
        inline_html(gist)
    );
    if claims.is_empty() {
        return format!(
            "<div class=\"perspective\" data-agent=\"{n}\"><div class=\"line\">{line}</div></div>"
        );
    }
    let items: String = claims
        .iter()
        .map(|c| {
            let (cls, label) = match c.stance {
                Stance::Supports => ("supports", c.stance.label()),
                Stance::Dissents => ("dissents", c.stance.label()),
            };
            format!(
                "<li class=\"claim {cls}\"><span class=\"tag\">{label}</span><span class=\"says\">{}</span></li>",
                inline_html(c.says.trim())
            )
        })
        .collect();
    format!(
        "<details class=\"perspective\" data-agent=\"{n}\"><summary class=\"line\">{line}{}</summary><ul class=\"claims\">{items}</ul></details>",
        icons::CHEVRON
    )
}

/// The name column's width, so every gist starts at the same place.
fn name_width(opts: &EmitOpts) -> usize {
    opts.participants
        .iter()
        .map(|w| display_name(w).chars().count())
        .max()
        .unwrap_or(11)
        .clamp(4, 18)
}

fn body_to_html(body: &str) -> String {
    let norm = body.replace("\r\n", "\n");
    let mut out = String::new();
    for raw in norm.split("\n\n") {
        let block = raw.trim();
        if block.is_empty() {
            continue;
        }
        let lines: Vec<&str> = block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        if lines
            .iter()
            .all(|l| l.starts_with("- ") || l.starts_with("* "))
        {
            out.push_str("<ul>");
            for l in &lines {
                out.push_str(&format!("<li>{}</li>", inline_html(l[2..].trim())));
            }
            out.push_str("</ul>");
        } else if lines.iter().all(|l| ordered_item(l).is_some()) {
            out.push_str("<ol>");
            for l in &lines {
                if let Some(rest) = ordered_item(l) {
                    out.push_str(&format!("<li>{}</li>", inline_html(rest)));
                }
            }
            out.push_str("</ol>");
        } else if lines.iter().all(|l| l.starts_with("> ")) {
            let inner: Vec<String> = lines.iter().map(|l| inline_html(l[2..].trim())).collect();
            out.push_str(&format!(
                "<blockquote><p>{}</p></blockquote>",
                inner.join("<br>")
            ));
        } else if lines.len() == 1 && lines[0].starts_with('#') {
            let h = lines[0].trim_start_matches('#').trim();
            out.push_str(&format!("<h3>{}</h3>", inline_html(h)));
        } else {
            let inner: Vec<String> = lines.iter().map(|l| inline_html(l)).collect();
            out.push_str(&format!("<p>{}</p>", inner.join("<br>")));
        }
    }
    out
}

fn ordered_item(line: &str) -> Option<&str> {
    let bytes = line.as_bytes();
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&digits) && matches!(bytes.get(digits), Some(b'.') | Some(b')')) {
        let rest = line[digits + 1..].trim_start();
        if !rest.is_empty() {
            return Some(rest);
        }
    }
    None
}

fn decision_sections(p: &DecisionOnePager, opts: &EmitOpts) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let warn = opts.unresolved_checks_html();
    if !warn.is_empty() {
        out.push(("checks", warn));
    }

    let mut s = format!(
        "<section class=\"why\" id=\"why\"><h2>Why</h2><ol class=\"reasons\" style=\"--name-w: {}ch\">",
        name_width(opts) + 1
    );
    for r in &p.reasons {
        s.push_str(&format!(
            "<li class=\"reason\"><p class=\"point\"><span>{}</span></p>",
            inline_html(r.point.trim())
        ));
        let views = ordered(r.views(), opts);
        if !views.is_empty() {
            s.push_str("<div class=\"perspectives\">");
            for v in &views {
                s.push_str(&perspective_html(v, opts));
            }
            s.push_str("</div>");
        }
        s.push_str("</li>");
    }
    s.push_str("</ol></section>");
    out.push(("why", s));

    if !p.differing.is_empty() {
        let mut s = String::from(
            "<section class=\"differing\" id=\"differing\"><h2>Differing opinions</h2><ul class=\"views\">",
        );
        for d in &p.differing {
            s.push_str(&format!(
                "<li class=\"view {}\"><p class=\"view-head\"><span class=\"outcome\">{}</span></p><p class=\"view-text\">{}</p><p class=\"view-why\">{}</p>{}</li>",
                match d.outcome {
                    Outcome::Overruled => "overruled",
                    Outcome::Partly => "partly",
                    Outcome::Open => "open",
                },
                d.outcome.label(),
                inline_html(d.view.trim()),
                inline_html(d.why.trim()),
                holders_html(opts, &d.by)
            ));
        }
        s.push_str("</ul></section>");
        out.push(("differing", s));
    }

    out.push((
        "next",
        format!(
            "<section class=\"next\" id=\"next\"><h2>Next step</h2><p>{}</p></section>",
            inline_html(p.next_step.trim())
        ),
    ));
    out
}

fn artifact_sections(p: &ArtifactOnePager, opts: &EmitOpts) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let warn = opts.unresolved_checks_html();
    if !warn.is_empty() {
        out.push(("checks", warn));
    }

    let mut art = String::from("<article class=\"artifact\" id=\"artifact\">");
    if !p.headline.trim().is_empty() {
        art.push_str(&format!(
            "<h1 class=\"artifact-headline\">{}</h1>",
            inline_html(p.headline.trim())
        ));
    }
    if !p.subhead.trim().is_empty() {
        art.push_str(&format!(
            "<div class=\"artifact-subhead\">{}</div>",
            body_to_html(&p.subhead)
        ));
    }
    for sec in &p.sections {
        art.push_str("<section class=\"artifact-section\">");
        if !sec.heading.trim().is_empty() {
            art.push_str(&format!("<h2>{}</h2>", inline_html(sec.heading.trim())));
        }
        art.push_str(&body_to_html(&sec.body));
        art.push_str("</section>");
    }
    art.push_str("</article>");
    out.push(("artifact", art));

    if !p.notes.is_empty() || !p.differing.is_empty() {
        let mut s = String::from(
            "<details class=\"panel-notes\" id=\"panel-notes\"><summary>Panel notes</summary>",
        );
        if !p.notes.is_empty() {
            s.push_str("<ul class=\"notes\">");
            for n in &p.notes {
                let by = if n.by.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", html_escape(&names(opts, &n.by)))
                };
                s.push_str(&format!(
                    "<li><strong>{}</strong>{by}: {}</li>",
                    inline_html(n.topic.trim()),
                    inline_html(n.decision.trim())
                ));
            }
            s.push_str("</ul>");
        }
        if !p.differing.is_empty() {
            s.push_str("<section class=\"differing\" id=\"differing\"><h2>Differing opinions</h2><ul class=\"views\">");
            for d in &p.differing {
                s.push_str(&format!(
                    "<li class=\"view {}\"><p class=\"view-head\"><span class=\"outcome\">{}</span></p><p class=\"view-text\">{}</p><p class=\"view-why\">{}</p>{}</li>",
                    match d.outcome {
                        Outcome::Overruled => "overruled",
                        Outcome::Partly => "partly",
                        Outcome::Open => "open",
                    },
                    d.outcome.label(),
                    inline_html(d.view.trim()),
                    inline_html(d.why.trim()),
                    holders_html(opts, &d.by)
                ));
            }
            s.push_str("</ul></section>");
        }
        s.push_str("</details>");
        out.push(("differing", s));
    }
    out
}

/// The row under the answer, as on a debate's decision: how the panel's
/// views came out, and which agent wrote the answer.
fn outcome_html(differing: &[Differing], opts: &EmitOpts) -> String {
    let n = opts.participants.len();
    if n == 0 {
        return String::new();
    }
    let fact = |label: &str, value: String| format!("<div><dt>{label}</dt><dd>{value}</dd></div>");
    let outcome = if differing.is_empty() {
        format!("<strong>Agreed</strong>, all {n}")
    } else {
        let count = |o: Outcome| differing.iter().filter(|d| d.outcome == o).count();
        let parts: String = [
            (Outcome::Overruled, "overruled", "overruled"),
            (Outcome::Partly, "partly", "partly adopted"),
            (Outcome::Open, "open", "left open"),
        ]
        .into_iter()
        .filter(|(o, _, _)| count(*o) > 0)
        .map(|(o, class, l)| format!("<li class=\"{class}\"><b>{}</b> {l}</li>", count(o)))
        .collect();
        let k = differing.len();
        format!(
            "<strong>{k} differing view{}</strong><ul class=\"tally\">{parts}</ul>",
            if k == 1 { "" } else { "s" },
        )
    };
    let mut facts = fact("Outcome", outcome);
    if let Some(w) = opts.participants.iter().find(|w| w.lead) {
        let name = super::display_name(w);
        facts.push_str(&fact(
            "Written by",
            format!(
                "<span class=\"who\">{}{}</span>{}",
                icons::html(&name),
                html_escape(&name),
                super::model_html(w)
            ),
        ));
    }
    format!("<dl class=\"outcome-line\">{facts}</dl>")
}

pub(crate) fn fill_template(t: &str, p: &OnePager, opts: &EmitOpts) -> String {
    let (secs, title, question, answer, differing) = match p {
        OnePager::Decision(d) => (
            decision_sections(d, opts),
            d.title.trim(),
            inline_html(d.question.trim()),
            inline_html(d.answer.trim()),
            &d.differing[..],
        ),
        OnePager::Artifact(a) => (
            artifact_sections(a, opts),
            a.title.trim(),
            String::new(),
            if !a.headline.trim().is_empty() {
                inline_html(a.headline.trim())
            } else {
                html_escape(a.title.trim())
            },
            &a.differing[..],
        ),
    };
    let content: String = secs.iter().map(|(_, s)| s.as_str()).collect();
    let mut out = t.to_string();
    for (slot, value) in [
        ("{{content}}", content),
        ("{{title}}", html_escape(title)),
        ("{{question}}", question),
        ("{{full_question}}", super::full_question_html(opts)),
        ("{{answer}}", answer),
        ("{{outcome}}", outcome_html(differing, opts)),
        ("{{agents}}", super::agents_row(&opts.participants)),
        ("{{date}}", html_escape(&opts.date)),
        ("{{stamp}}", html_escape(&super::stamp(opts))),
        ("{{badge}}", super::badge(opts)),
        ("{{rerun}}", super::rerun_html(opts)),
        ("{{share}}", opts.share_html(title, &markdown(p, opts))),
        ("{{print}}", opts.print_head(title)),
        ("{{byline}}", html_escape(&byline(opts))),
        ("{{process}}", opts.process_html()),
    ] {
        out = out.replace(slot, &value);
    }
    for name in ["why", "differing", "next", "artifact", "checks"] {
        let html = secs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, s)| s.as_str())
            .unwrap_or("");
        out = out.replace(&format!("{{{{section:{name}}}}}"), html);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_participant_written_out_in_full_is_read_as_its_letter() {
        let v: Perspective = serde_json::from_value(serde_json::json!({
            "by": "participant A", "gist": "g", "claims": []
        }))
        .unwrap();
        assert_eq!(v.by, "A");
        let d: Differing = serde_json::from_value(serde_json::json!({
            "by": ["Participant B", "participant C"], "view": "v", "outcome": "overruled", "why": "w"
        }))
        .unwrap();
        assert_eq!(d.by, ["B", "C"]);
    }

    fn sample_decision() -> DecisionOnePager {
        serde_json::from_value(serde_json::json!({
            "title": "Cache The Feed",
            "question": "Should we cache the feed?",
            "answer": "Yes: **p95 drops to 40 ms**.",
            "reasons": [
                {"point": "It is faster.", "perspectives": [
                    {"by": "B", "gist": "Faster, but reads go stale.", "claims": [{"stance": "dissents", "says": "Stale reads."}]},
                    {"by": "A", "gist": "Measured p95 at 40 ms.", "claims": [{"stance": "supports", "says": "p95 40 ms <measured>."}]}
                ]},
                {"point": "It is cheap.", "perspectives": [{"by": "B", "gist": "One box serves it.", "claims": [{"stance": "supports", "says": "One box."}]}]},
                {"point": "It is simple.", "perspectives": [{"by": "A", "gist": "Nothing new to run.", "claims": [{"stance": "supports", "says": "<script>alert(1)</script>"}]}]}
            ],
            "differing": [{"by": ["B"], "view": "Stale reads matter.", "outcome": "overruled", "why": "TTL is 5 s."}],
            "next_step": "No decision needed: for information."
        }))
        .unwrap()
    }

    fn sample() -> OnePager {
        OnePager::Decision(sample_decision())
    }

    fn sample_artifact() -> ArtifactOnePager {
        serde_json::from_value(serde_json::json!({
            "title": "Product Landing Page",
            "headline": "Keep what's yours, yours.",
            "subhead": "Private files and local AI on your own Mac and iPhone, for $99 once.",
            "sections": [
                {
                    "heading": "You handed it over because it was easy.",
                    "body": "Your family videos and tax returns sit on rented servers.\n\n- No cloud account.\n- No monthly bill."
                },
                {
                    "heading": "Buy it once. Stop renting.",
                    "body": "Mac app: **$99 once** for the first 300 buyers.\n\nStart your 14-day free trial."
                }
            ],
            "notes": [
                {"topic": "Headline choice", "decision": "Four words a reader can repeat to a friend.", "by": ["A", "C"]}
            ],
            "differing": [
                {"by": ["A"], "view": "Put disk speed in the main flow.", "outcome": "overruled", "why": "Kept technical proof near the end."}
            ]
        }))
        .unwrap()
    }

    fn opts(format: Format) -> EmitOpts {
        EmitOpts {
            format,
            template: None,
            date: "1 January 2027".into(),
            run: String::new(),
            elapsed_secs: None,
            participants: vec![
                Who {
                    label: "A".into(),
                    agent: "codex".into(),
                    model: Some("gpt".into()),
                    lead: false,
                },
                Who {
                    label: "B".into(),
                    agent: "claude".into(),
                    model: None,
                    lead: true,
                },
            ],
            run_dir: None,
            remaining_failures: vec![],
            process: Default::default(),
        }
    }

    #[test]
    fn mode_detection_separates_artifacts_from_decisions() {
        assert_eq!(
            resolve_mode("Write a one-page landing page (marketing one-pager) for a consumer product. Do not write a strategy memo about the page; write the page.\n\n## What to decide and deliver\n1. Headline", None),
            OnePagerMode::Artifact
        );
        assert_eq!(
            resolve_mode("Draft the README for a Rust CLI tool", None),
            OnePagerMode::Artifact
        );
        assert_eq!(
            resolve_mode("Write a launch blog post for v1.0", None),
            OnePagerMode::Artifact
        );
        assert_eq!(
            resolve_mode("Spike: move auth to passkeys", None),
            OnePagerMode::Decision
        );
        assert_eq!(
            resolve_mode("Should we cache the feed?", None),
            OnePagerMode::Decision
        );
        assert_eq!(
            resolve_mode("Write a decision memo on Postgres vs SQLite", None),
            OnePagerMode::Decision
        );
        assert_eq!(
            resolve_mode("Should we cache the feed?", Some(OnePagerMode::Artifact)),
            OnePagerMode::Artifact
        );
        assert_eq!(
            resolve_mode("Write a landing page", Some(OnePagerMode::Decision)),
            OnePagerMode::Decision
        );
    }

    #[test]
    fn artifact_checks_catch_paraphrase_leaks_and_skip_decider_checks() {
        let good = OnePager::Artifact(sample_artifact());
        let v = serde_json::to_value(&good).unwrap();
        assert_eq!(OnePagerRecipe.machine_checks(&v), Vec::<String>::new());

        let checks = OnePagerRecipe.agent_checks_for(&v, "Write a landing page", None);
        assert!(!checks.iter().any(|c| c.contains("decider")));
        assert!(!checks.iter().any(|c| c.contains("next step")));
        assert!(checks.iter().any(|c| c.contains("word for word")));

        let mut bad = sample_artifact();
        bad.subhead = "Subhead in C's draft, paraphrased: your files stay private.".into();
        let f = OnePagerRecipe.machine_checks(&serde_json::to_value(&bad).unwrap());
        assert!(
            f.iter()
                .any(|x| x.contains("paraphrases or refers back to a draft")),
            "{f:?}"
        );

        // Normal copy like "Draft a message" must not falsely trigger.
        let mut normal = sample_artifact();
        normal.sections[0].body = "Draft a message to your family and save it offline.".into();
        let f = OnePagerRecipe.machine_checks(&serde_json::to_value(&normal).unwrap());
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn artifact_markdown_and_html_put_copy_first_and_notes_secondary() {
        let p = OnePager::Artifact(sample_artifact());
        let (name, md) = render(&p, &opts(Format::Md)).unwrap();
        assert_eq!(name, "onepager.md");
        assert!(md.starts_with("# Keep what's yours, yours.\n"));
        assert!(md.contains("## You handed it over because it was easy."));
        assert!(md.contains("- No cloud account."));
        assert!(md.contains("## Buy it once. Stop renting."));
        assert!(!md.contains("## Next step"));
        assert!(!md.contains("**Question:**"));
        let copy_pos = md.find("## Buy it once. Stop renting.").unwrap();
        let notes_pos = md.find("## Panel notes").unwrap();
        assert!(
            copy_pos < notes_pos,
            "finished copy must precede panel notes"
        );

        let mut o = opts(Format::Md);
        o.remaining_failures = vec!["Check 2 failed".into()];
        let (_, md_warn) = render(&p, &o).unwrap();
        assert!(md_warn.contains("## Unresolved check failures"));
        assert!(md_warn.contains("- Check 2 failed"));

        let (_, html) = render(&p, &o).unwrap();
        let _ = html;
        let mut oh = opts(Format::Html);
        oh.remaining_failures = vec!["Check 2 failed".into()];
        let (_, html) = render(&p, &oh).unwrap();
        assert!(html.contains("id=\"cadre-bundle\""));
        assert!(html.contains("Keep what's yours, yours."));
        assert!(html.contains("Check 2 failed"));
    }

    #[test]
    fn checks_pass_on_a_good_page() {
        let v = serde_json::to_value(sample()).unwrap();
        assert_eq!(OnePagerRecipe.machine_checks(&v), Vec::<String>::new());
    }

    #[test]
    fn the_question_is_one_line() {
        let mut p = sample_decision();
        p.question = "word ".repeat(30);
        let v = serde_json::to_value(OnePager::Decision(p)).unwrap();
        assert!(OnePagerRecipe
            .machine_checks(&v)
            .iter()
            .any(|f| f.contains("the question has 30 words")));
    }

    #[test]
    fn a_dissent_needs_a_differing_opinion() {
        let mut p = sample_decision();
        p.differing.clear();
        let v = serde_json::to_value(OnePager::Decision(p)).unwrap();
        assert!(OnePagerRecipe
            .machine_checks(&v)
            .iter()
            .any(|f| f.contains("no differing opinions")));
    }

    #[test]
    fn html_escapes_and_attributes() {
        // Default HTML uses the unified embedded JSON viewer with script-safe escaping.
        let (name, html) = render(&sample(), &opts(Format::Html)).unwrap();
        assert_eq!(name, "onepager.html");
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("\\u003cscript>alert(1)\\u003c/script>"));
        assert!(html.contains("id=\"cadre-bundle\""));
        assert!(html.contains("**p95 drops to 40 ms**"));
        assert!(html.contains("\"displayName\":\"claude\""));
        assert!(html.contains("\"lean\":\"against\""));
        assert!(html.len() < 1_000_000);
        // Classic built-in slot template still escapes and attributes cleanly for custom templates.
        let classic = fill_template(TEMPLATE, &sample(), &opts(Format::Html));
        assert!(!classic.contains("<script>alert"));
        assert!(classic.contains("&lt;script&gt;"));
        assert!(classic.contains("<strong>p95 drops to 40 ms</strong>"));
        assert!(classic.contains("data-agent=\"2\""));
        assert!(classic.contains(">claude</span>"));
        assert!(classic.contains("<details class=\"perspective\""));
        assert!(classic.contains("<span class=\"lean against\">Against</span>"));
        assert!(classic.contains("agent-icon") && !classic.contains("swatch"));
        assert!(!classic.contains("{{"));
        let why = &classic[classic.find("id=\"why\"").unwrap()..];
        assert!(why.find("Measured p95").unwrap() < why.find("reads go stale").unwrap());
    }

    #[test]
    fn content_from_before_perspectives_still_renders() {
        let p: OnePager = serde_json::from_value(serde_json::json!({
            "title": "Cache The Feed",
            "question": "Should we cache the feed?",
            "answer": "Yes: **p95 drops to 40 ms**.",
            "reasons": [
                {"point": "Faster.", "evidence": [{"by": "A", "stance": "supports", "says": "p95 40 ms."}, {"by": "B", "stance": "dissents", "says": "Stale reads."}, {"by": "A", "stance": "supports", "says": "Fewer calls."}]},
                {"point": "Cheap.", "evidence": [{"by": "B", "stance": "supports", "says": "One box."}]},
                {"point": "Simple.", "evidence": [{"by": "A", "stance": "supports", "says": "No new service."}]}
            ],
            "differing": [{"by": ["B"], "view": "Stale reads matter.", "outcome": "overruled", "why": "TTL is 5 s."}],
            "next_step": "No decision needed: for information."
        }))
        .unwrap();
        let OnePager::Decision(ref d) = p else {
            panic!("expected decision one-pager");
        };
        let views = d.reasons[0].views();
        assert_eq!(views.len(), 2);
        assert_eq!(views[0].claims.len(), 2);
        let (_, html) = render(&p, &opts(Format::Html)).unwrap();
        assert!(html.contains("id=\"cadre-bundle\""));
        assert!(html.contains("p95 40 ms.") && html.contains("Fewer calls."));
        let classic = fill_template(TEMPLATE, &p, &opts(Format::Html));
        // The first claim stands in for the missing gist; the rest open below it.
        assert!(classic.contains("<span class=\"gist\">p95 40 ms.</span>"));
        assert!(classic.contains("Fewer calls."));
        assert!(classic.contains("<div class=\"line\">"));
        // Old content round-trips without losing its evidence.
        let v = OnePagerRecipe
            .validate(&serde_json::to_value(&p).unwrap())
            .unwrap();
        assert!(v["reasons"][0].get("evidence").is_some());
    }

    #[test]
    fn gists_are_checked() {
        let mut p = sample_decision();
        p.reasons[0].perspectives[0].gist = String::new();
        p.reasons[1].perspectives[0].gist = "word ".repeat(25);
        let v = serde_json::to_value(OnePager::Decision(p)).unwrap();
        let f = OnePagerRecipe.machine_checks(&v);
        assert!(f.iter().any(|x| x.contains("has no gist")), "{f:?}");
        assert!(f.iter().any(|x| x.contains("25 words")), "{f:?}");
    }

    #[test]
    fn markdown_has_every_section() {
        let (name, md) = render(&sample(), &opts(Format::Md)).unwrap();
        assert_eq!(name, "onepager.md");
        for h in [
            "# Cache The Feed",
            "**Question:**",
            "## Answer",
            "## Why",
            "   - **codex**, for: Measured p95 at 40 ms.",
            "   - **claude**, against: Faster, but reads go stale.",
            "     - Against: Stale reads.",
            "## Differing opinions",
            "*Overruled.*",
            "## Next step",
        ] {
            assert!(md.contains(h), "missing {h}");
        }
    }

    #[test]
    fn agent_text_cannot_break_the_markdown() {
        let mut p = sample_decision();
        p.reasons[0].point = "# Not a heading | nor a cell".into();
        p.reasons[1].perspectives[0].claims[0].says = "- not a list\n```".into();
        let (_, md) = render(&OnePager::Decision(p), &opts(Format::Md)).unwrap();
        assert!(
            md.contains("\n1. \\# Not a heading \\| nor a cell\n"),
            "{md}"
        );
        assert!(md.contains("For: \\- not a list \\`\\`\\`"), "{md}");
        assert!(
            md.ends_with("\n---\n\n1 January 2027 · codex (gpt), claude\n"),
            "{md}"
        );
    }

    #[test]
    fn the_page_fetches_nothing_and_carries_its_share_menu() {
        let (_, html) = render(&sample(), &opts(Format::Html)).unwrap();
        assert_eq!(crate::share::external_refs(&html), Vec::<String>::new());
        assert!(html.contains("id=\"cadre-bundle\""));
        assert!(html.contains("<meta name=\"cadre-file\" content=\"cache-the-feed\">"));
        let data = &html[html.find("id=\"cadre-bundle\">").unwrap()..];
        assert!(
            data.contains("# Cache The Feed")
                && !data[..data.find("</script>").unwrap()].contains("<s")
        );
    }

    #[test]
    fn template_slots_fill() {
        let t = "<html><title>{{title}}</title><body>{{answer}}<hr>{{section:why}}{{section:differing}}</body></html>";
        assert!(check_template(t).is_ok());
        assert!(check_template("<html></html>").is_err());
        let out = fill_template(t, &sample(), &opts(Format::Html));
        assert!(out.contains("<title>Cache The Feed</title>"));
        assert!(out.contains("id=\"why\""));
        assert!(out.contains("<span class=\"outcome\">Overruled</span>"));
    }
}
