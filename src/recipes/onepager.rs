//! The one-pager: the question, the topline answer, the reasons with the
//! agents' evidence for and against each, the opinions that lost and why, and
//! the next step. Rendered as Markdown, or as HTML through a template (the
//! built-in one, or the user's own).

use super::{display_name, EmitOpts, Recipe, Who};
use crate::config::Format;
use crate::schema::{arr, en, obj, s};
use crate::util::{html_escape, inline_html};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const TEMPLATE: &str = include_str!("../../templates/onepager.html");

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OnePager {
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
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Evidence {
    /// The participant's letter.
    pub by: String,
    pub stance: Stance,
    pub says: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Stance {
    Supports,
    Dissents,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Differing {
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
- question: the question the brief asks, restated as one plain question a reader who never saw the brief understands.
- answer: the topline answer in one or two sentences, at most 40 words; it is set as a headline. It answers the question directly (yes, no, which, how much) and its decisive clause is in **bold**, naming a quantity, a date or a change.
- reasons: three to five, strongest first. point is one sentence a reader could repeat. evidence lists what the participants said about that point in the drafts and reviews: by is the participant's letter, stance is supports or dissents, says is the claim in one sentence, quoted or closely paraphrased, with its number or source when it had one. Every reason has at least one supporting item; include a dissent wherever a participant argued against the point.
- differing: every view a participant held that the answer does not take. by is the letters that held it, view is the view in one sentence, outcome is overruled, partly (some of it was adopted) or open (still unresolved), and why says in one sentence what decided it. Empty only when every participant agreed throughout.
- next_step: one named decider, the decision and a date; or exactly \"No decision needed: for information.\"
- Markdown: **bold** for emphasis, `code` for identifiers, [text](https://…) for sources. Nothing else.
Write plainly. No filler, no hedging boilerplate.";

impl OnePagerRecipe {
    fn typed(v: &Value) -> Result<OnePager, String> {
        crate::structured::typed(v)
    }
}

impl Recipe for OnePagerRecipe {
    fn name(&self) -> &'static str {
        "onepager"
    }
    fn describe(&self) -> &'static str {
        "a one-pager that answers a question with the participants' evidence"
    }
    fn guidance(&self) -> &'static str {
        GUIDANCE
    }
    fn schema(&self) -> Value {
        obj(vec![
            ("title", s()),
            ("question", s()),
            ("answer", s()),
            (
                "reasons",
                arr(obj(vec![
                    ("point", s()),
                    (
                        "evidence",
                        arr(obj(vec![
                            ("by", s()),
                            ("stance", en(&["supports", "dissents"])),
                            ("says", s()),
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
    fn validate(&self, v: &Value) -> Result<Value, String> {
        let p = Self::typed(v)?;
        serde_json::to_value(p).map_err(|e| e.to_string())
    }
    fn machine_checks(&self, v: &Value) -> Vec<String> {
        let Ok(p) = Self::typed(v) else {
            return vec!["the content does not match the one-pager schema".into()];
        };
        let mut f = Vec::new();
        let words = p.title.split_whitespace().count();
        if !(1..=6).contains(&words) {
            f.push(format!("the title has {words} words; use two to four"));
        }
        if p.question.trim().is_empty() {
            f.push("the one-pager does not state the question".into());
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
            if !r.evidence.iter().any(|e| e.stance == Stance::Supports) {
                f.push(format!(
                    "reason {} has no supporting evidence from a participant",
                    i + 1
                ));
            }
            for e in &r.evidence {
                if !is_letter(&e.by) {
                    f.push(format!(
                        "evidence on reason {} is attributed to `{}`; use a participant's letter",
                        i + 1,
                        e.by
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
            .flat_map(|r| &r.evidence)
            .any(|e| e.stance == Stance::Dissents);
        if dissents && p.differing.is_empty() {
            f.push("a reason records a dissent but there are no differing opinions".into());
        }
        if p.next_step.trim().is_empty() {
            f.push("there is no next step; name a decider, decision and date, or say \"No decision needed: for information.\"".into());
        }
        f
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The answer answers the question directly, and its bold clause names a quantity, a date or a change.",
            "Each reason is one sentence and is backed by what a participant actually argued in the drafts or reviews.",
            "Evidence is attributed to the participant who made it, and no participant's dissent is missing or softened.",
            "Every view the answer does not take appears under differing opinions with an honest reason it lost.",
            "The next step names a decider, the decision and a date, or says no decision is needed.",
        ]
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
                },
            ),
            Err(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        }
    }
    fn emit(&self, v: &Value, dir: &Path, opts: &EmitOpts) -> Result<Vec<PathBuf>> {
        let p: OnePager = serde_json::from_value(v.clone())?;
        let (name, body) = render(&p, opts)?;
        let path = dir.join(name);
        std::fs::write(&path, body)?;
        Ok(vec![path])
    }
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
        Format::Html => ("onepager.html", fill_template(TEMPLATE, p, opts)),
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
            i + 1,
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

fn markdown(p: &OnePager, opts: &EmitOpts) -> String {
    let mut m = format!("# {}\n\n", p.title.trim());
    if !opts.participants.is_empty() {
        m.push_str(&format!("*{}*\n\n", byline(opts)));
    }
    m.push_str(&format!(
        "**Question:** {}\n\n## Answer\n\n{}\n\n## Why\n",
        p.question.trim(),
        p.answer.trim()
    ));
    for (i, r) in p.reasons.iter().enumerate() {
        m.push_str(&format!("\n{}. {}\n", i + 1, r.point.trim()));
        for e in &r.evidence {
            let verb = match e.stance {
                Stance::Supports => "supports",
                Stance::Dissents => "dissents",
            };
            m.push_str(&format!(
                "   - *{} {verb}:* {}\n",
                who(opts, &e.by).1,
                e.says.trim()
            ));
        }
    }
    if !p.differing.is_empty() {
        m.push_str("\n## Differing opinions\n\n");
        for d in &p.differing {
            m.push_str(&format!(
                "- **{}:** {} *{}.* {}\n",
                names(opts, &d.by),
                d.view.trim(),
                d.outcome.label(),
                d.why.trim()
            ));
        }
    }
    m.push_str(&format!("\n## Next step\n\n{}\n", p.next_step.trim()));
    m
}

fn who_html(opts: &EmitOpts, letter: &str) -> String {
    let (n, name, w) = who(opts, letter);
    let model = w
        .and_then(|w| w.model.as_deref())
        .map(|m| format!(" title=\"{}\"", html_escape(m)))
        .unwrap_or_default();
    format!(
        "<span class=\"who\" data-agent=\"{n}\"{model}>{}</span>",
        html_escape(&name)
    )
}

fn sections(p: &OnePager, opts: &EmitOpts) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();

    let mut s =
        String::from("<section class=\"why\" id=\"why\"><h2>Why</h2><ol class=\"reasons\">");
    for r in &p.reasons {
        s.push_str(&format!(
            "<li class=\"reason\"><p class=\"point\"><span>{}</span></p>",
            inline_html(r.point.trim())
        ));
        if !r.evidence.is_empty() {
            s.push_str("<ul class=\"evidence\">");
            for e in &r.evidence {
                let (n, _, _) = who(opts, &e.by);
                let (cls, verb) = match e.stance {
                    Stance::Supports => ("supports", "supports"),
                    Stance::Dissents => ("dissents", "dissents"),
                };
                s.push_str(&format!(
                    "<li class=\"note {cls}\" data-agent=\"{n}\"><p class=\"note-head\">{} <span class=\"stance\">{verb}</span></p><p class=\"says\">{}</p></li>",
                    who_html(opts, &e.by),
                    inline_html(e.says.trim())
                ));
            }
            s.push_str("</ul>");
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
            let first = d.by.first().map(String::as_str).unwrap_or("");
            let (n, _, _) = who(opts, first);
            let held: Vec<String> = d.by.iter().map(|b| who_html(opts, b)).collect();
            s.push_str(&format!(
                "<li class=\"view {}\"><p class=\"outcome\"><strong>{}.</strong> {}</p><div class=\"note dissents\" data-agent=\"{n}\"><p class=\"note-head\">{} <span class=\"stance\">held</span></p><p class=\"says\">{}</p></div></li>",
                match d.outcome {
                    Outcome::Overruled => "overruled",
                    Outcome::Partly => "partly",
                    Outcome::Open => "open",
                },
                d.outcome.label(),
                inline_html(d.why.trim()),
                held.join(" "),
                inline_html(d.view.trim())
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

fn agents_html(opts: &EmitOpts) -> String {
    if opts.participants.is_empty() {
        return String::new();
    }
    let mut s = String::from("<ul class=\"agents\">");
    for (i, w) in opts.participants.iter().enumerate() {
        s.push_str(&format!(
            "<li data-agent=\"{}\"><span class=\"swatch\"></span><span class=\"name\">{}</span>{}{}</li>",
            i + 1,
            html_escape(&display_name(w)),
            w.model
                .as_deref()
                .map(|m| format!(" <span class=\"model\">{}</span>", html_escape(m)))
                .unwrap_or_default(),
            if w.lead {
                " <span class=\"role\">lead</span>"
            } else {
                ""
            }
        ));
    }
    s.push_str("</ul>");
    s
}

fn fill_template(t: &str, p: &OnePager, opts: &EmitOpts) -> String {
    let secs = sections(p, opts);
    let content: String = secs.iter().map(|(_, s)| s.as_str()).collect();
    let mut out = t.to_string();
    for (slot, value) in [
        ("{{content}}", content),
        ("{{title}}", html_escape(p.title.trim())),
        ("{{question}}", inline_html(p.question.trim())),
        ("{{answer}}", inline_html(p.answer.trim())),
        ("{{agents}}", agents_html(opts)),
        ("{{date}}", html_escape(&opts.date)),
        ("{{stamp}}", html_escape(&super::stamp(opts))),
        ("{{byline}}", html_escape(&byline(opts))),
    ] {
        out = out.replace(slot, &value);
    }
    for name in ["why", "differing", "next"] {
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

    fn sample() -> OnePager {
        serde_json::from_value(serde_json::json!({
            "title": "Cache The Feed",
            "question": "Should we cache the feed?",
            "answer": "Yes: **p95 drops to 40 ms**.",
            "reasons": [
                {"point": "It is faster.", "evidence": [{"by": "A", "stance": "supports", "says": "p95 40 ms <measured>."}, {"by": "B", "stance": "dissents", "says": "Stale reads."}]},
                {"point": "It is cheap.", "evidence": [{"by": "B", "stance": "supports", "says": "One box."}]},
                {"point": "It is simple.", "evidence": [{"by": "A", "stance": "supports", "says": "<script>alert(1)</script>"}]}
            ],
            "differing": [{"by": ["B"], "view": "Stale reads matter.", "outcome": "overruled", "why": "TTL is 5 s."}],
            "next_step": "No decision needed: for information."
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
        }
    }

    #[test]
    fn checks_pass_on_a_good_page() {
        let v = serde_json::to_value(sample()).unwrap();
        assert_eq!(OnePagerRecipe.machine_checks(&v), Vec::<String>::new());
    }

    #[test]
    fn a_dissent_needs_a_differing_opinion() {
        let mut p = sample();
        p.differing.clear();
        let v = serde_json::to_value(p).unwrap();
        assert!(OnePagerRecipe
            .machine_checks(&v)
            .iter()
            .any(|f| f.contains("no differing opinions")));
    }

    #[test]
    fn html_escapes_and_attributes() {
        let (name, html) = render(&sample(), &opts(Format::Html)).unwrap();
        assert_eq!(name, "onepager.html");
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("<strong>p95 drops to 40 ms</strong>"));
        assert!(html.contains("data-agent=\"2\""));
        assert!(html.contains(">claude</span>"));
        assert!(!html.contains("{{"));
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
            "*codex supports:*",
            "*claude dissents:*",
            "## Differing opinions",
            "*Overruled.*",
            "## Next step",
        ] {
            assert!(md.contains(h), "missing {h}");
        }
    }

    #[test]
    fn template_slots_fill() {
        let t = "<html><title>{{title}}</title><body>{{answer}}<hr>{{section:why}}{{section:differing}}</body></html>";
        assert!(check_template(t).is_ok());
        assert!(check_template("<html></html>").is_err());
        let out = fill_template(t, &sample(), &opts(Format::Html));
        assert!(out.contains("<title>Cache The Feed</title>"));
        assert!(out.contains("id=\"why\""));
        assert!(out.contains("Overruled."));
    }
}
