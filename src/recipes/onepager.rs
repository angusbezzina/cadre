//! The one-pager: the question, the topline answer, the reasons with the
//! agents' evidence for and against each, the opinions that lost and why, and
//! the next step. Rendered as Markdown, or as HTML through a template (the
//! built-in one, or the user's own).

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
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The answer answers the question directly, and its bold clause names a quantity, a date or a change.",
            "Each reason is one sentence and is backed by what a participant actually argued in the drafts or reviews.",
            "Each claim is attributed to the participant who made it, each gist is a fair one-line summary of that participant's claims, and no dissent is missing or softened.",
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
                    run_dir: None,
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

fn sections(p: &OnePager, opts: &EmitOpts) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();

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

/// The row under the answer, as on a debate's decision: how the panel's
/// views came out, and which agent wrote the answer.
fn outcome_html(p: &OnePager, opts: &EmitOpts) -> String {
    let n = opts.participants.len();
    if n == 0 {
        return String::new();
    }
    let fact = |label: &str, value: String| format!("<div><dt>{label}</dt><dd>{value}</dd></div>");
    let outcome = if p.differing.is_empty() {
        format!("<strong>Agreed</strong>, all {n}")
    } else {
        let count = |o: Outcome| p.differing.iter().filter(|d| d.outcome == o).count();
        let parts: String = [
            (Outcome::Overruled, "overruled", "overruled"),
            (Outcome::Partly, "partly", "partly adopted"),
            (Outcome::Open, "open", "left open"),
        ]
        .into_iter()
        .filter(|(o, _, _)| count(*o) > 0)
        .map(|(o, class, l)| format!("<li class=\"{class}\"><b>{}</b> {l}</li>", count(o)))
        .collect();
        let k = p.differing.len();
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

fn fill_template(t: &str, p: &OnePager, opts: &EmitOpts) -> String {
    let secs = sections(p, opts);
    let title = p.title.trim();
    let content: String = secs.iter().map(|(_, s)| s.as_str()).collect();
    let mut out = t.to_string();
    for (slot, value) in [
        ("{{content}}", content),
        ("{{title}}", html_escape(p.title.trim())),
        ("{{question}}", inline_html(p.question.trim())),
        ("{{full_question}}", super::full_question_html(opts)),
        ("{{answer}}", inline_html(p.answer.trim())),
        ("{{outcome}}", outcome_html(p, opts)),
        ("{{agents}}", super::agents_row(&opts.participants)),
        ("{{date}}", html_escape(&opts.date)),
        ("{{stamp}}", html_escape(&super::stamp(opts))),
        ("{{badge}}", super::badge(opts)),
        ("{{rerun}}", super::rerun_html(opts)),
        ("{{share}}", opts.share_html(title, &markdown(p, opts))),
        ("{{print}}", opts.print_head(title)),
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

    fn sample() -> OnePager {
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
        }
    }

    #[test]
    fn checks_pass_on_a_good_page() {
        let v = serde_json::to_value(sample()).unwrap();
        assert_eq!(OnePagerRecipe.machine_checks(&v), Vec::<String>::new());
    }

    #[test]
    fn the_question_is_one_line() {
        let mut p = sample();
        p.question = "word ".repeat(30);
        let v = serde_json::to_value(p).unwrap();
        assert!(OnePagerRecipe
            .machine_checks(&v)
            .iter()
            .any(|f| f.contains("the question has 30 words")));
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
        let views = p.reasons[0].views();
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
        let mut p = sample();
        p.reasons[0].perspectives[0].gist = String::new();
        p.reasons[1].perspectives[0].gist = "word ".repeat(25);
        let v = serde_json::to_value(p).unwrap();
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
        let mut p = sample();
        p.reasons[0].point = "# Not a heading | nor a cell".into();
        p.reasons[1].perspectives[0].claims[0].says = "- not a list\n```".into();
        let (_, md) = render(&p, &opts(Format::Md)).unwrap();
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
