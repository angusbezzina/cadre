//! The spike one-pager: summary first (verdict, findings, the ask), then the
//! solution, rejected options, risks, open questions, optional freshness and
//! terms, and a short quiz. Rendered as Markdown or HTML, or into the user's
//! own HTML template.

use super::{EmitOpts, Recipe};
use crate::config::Format;
use crate::schema::{arr, boolean, obj, s};
use crate::util::{html_escape, inline_html};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OnePager {
    pub title: String,
    pub summary: Summary,
    pub solution: Solution,
    #[serde(default)]
    pub options_rejected: Vec<Rejected>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub freshness: Vec<Fresh>,
    #[serde(default)]
    pub terms: Vec<Term>,
    #[serde(default)]
    pub quiz: Vec<Question>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Summary {
    pub verdict: String,
    #[serde(default)]
    pub findings: Vec<String>,
    pub ask: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Solution {
    pub problem: String,
    #[serde(default)]
    pub points: Vec<String>,
    #[serde(default)]
    pub details: Vec<Detail>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Detail {
    pub item: String,
    pub detail: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rejected {
    pub option: String,
    pub why: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Fresh {
    pub surface: String,
    pub source: String,
    pub awake: String,
    pub bound: String,
    pub stale: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Term {
    pub term: String,
    pub meaning: String,
    #[serde(default)]
    pub avoid: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Question {
    pub question: String,
    pub choices: Vec<Choice>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Choice {
    pub text: String,
    pub correct: bool,
    pub why: String,
}

pub struct OnePagerRecipe;

const GUIDANCE: &str = "Content rules:
- title: a name of two to four words, not a name plus an explanation.
- summary.verdict: the finding or recommendation in one or two sentences. Put its decisive clause in **bold**, and make that clause name a quantity or a change.
- summary.findings: three to five findings, one sentence each, each carrying its number or value in **bold**. None restates the verdict.
- summary.ask: one named decider, the one thing they decide and by when; or exactly \"No decision needed: for information.\"
- solution.problem: one sentence naming the problem the spike answers.
- solution.points: the changes or evidence, one sentence each, no trailing clauses.
- solution.details: optional rows of supporting detail (item, detail); empty if none.
- options_rejected: the real alternatives considered and why each lost.
- risks: what could go wrong with the recommendation, one sentence each.
- open_questions: what is still unknown, one sentence each.
- freshness: only when the work adds or changes a surface that shows data. One row per surface: where its data comes from (source), what must be running for it to update (awake), how stale it may get (bound), and what the surface says when stale (stale). Otherwise empty.
- terms: words this page names that a reader may not share, one or two sentences each (at most 280 characters), with other words used for the same thing in avoid. Empty if none.
- quiz: three to five questions that check a reader understood the recommendation. Each has exactly one correct choice and a one-sentence why for every choice.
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
        "a spike one-pager"
    }
    fn guidance(&self) -> &'static str {
        GUIDANCE
    }
    fn schema(&self) -> Value {
        obj(vec![
            ("title", s()),
            (
                "summary",
                obj(vec![("verdict", s()), ("findings", arr(s())), ("ask", s())]),
            ),
            (
                "solution",
                obj(vec![
                    ("problem", s()),
                    ("points", arr(s())),
                    ("details", arr(obj(vec![("item", s()), ("detail", s())]))),
                ]),
            ),
            (
                "options_rejected",
                arr(obj(vec![("option", s()), ("why", s())])),
            ),
            ("risks", arr(s())),
            ("open_questions", arr(s())),
            (
                "freshness",
                arr(obj(vec![
                    ("surface", s()),
                    ("source", s()),
                    ("awake", s()),
                    ("bound", s()),
                    ("stale", s()),
                ])),
            ),
            (
                "terms",
                arr(obj(vec![
                    ("term", s()),
                    ("meaning", s()),
                    ("avoid", arr(s())),
                ])),
            ),
            (
                "quiz",
                arr(obj(vec![
                    ("question", s()),
                    (
                        "choices",
                        arr(obj(vec![
                            ("text", s()),
                            ("correct", boolean()),
                            ("why", s()),
                        ])),
                    ),
                ])),
            ),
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
        if p.summary.verdict.trim().is_empty() {
            f.push("the summary has no verdict".into());
        }
        let n = p.summary.findings.len();
        if !(3..=5).contains(&n) {
            f.push(format!("the summary has {n} findings; give three to five"));
        }
        if p.summary.ask.trim().is_empty() {
            f.push("the summary has no ask; name a decider, decision and date, or say \"No decision needed: for information.\"".into());
        }
        if p.solution.problem.trim().is_empty() {
            f.push("the solution does not name the problem".into());
        }
        if p.solution.points.is_empty() {
            f.push("the solution has no points".into());
        }
        let q = p.quiz.len();
        if !(3..=5).contains(&q) {
            f.push(format!("the quiz has {q} questions; give three to five"));
        }
        for (i, question) in p.quiz.iter().enumerate() {
            let correct = question.choices.iter().filter(|c| c.correct).count();
            if correct != 1 {
                f.push(format!(
                    "quiz question {} has {correct} correct choices; it needs exactly one",
                    i + 1
                ));
            }
            if question.choices.len() < 2 {
                f.push(format!(
                    "quiz question {} needs at least two choices",
                    i + 1
                ));
            }
            if question.choices.iter().any(|c| c.why.trim().is_empty()) {
                f.push(format!(
                    "quiz question {} has a choice without a why",
                    i + 1
                ));
            }
        }
        for t in &p.terms {
            if t.meaning.chars().count() > 280 {
                f.push(format!(
                    "the meaning of `{}` is over 280 characters",
                    t.term
                ));
            }
        }
        f
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The verdict answers the brief, and its decisive clause names a quantity or a change.",
            "Each finding is one sentence, carries a value, and does not restate the verdict.",
            "The solution opens with the problem, and every point is one sentence.",
            "The ask names a decider, the decision and a date, or says no decision is needed.",
            "The rejected options are real alternatives and the risks are real risks, not filler.",
            "Every quiz question has exactly one defensible correct answer.",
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
                    agents: vec![],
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

pub fn render(p: &OnePager, opts: &EmitOpts) -> Result<(&'static str, String)> {
    if let Some(t) = &opts.template {
        let template = std::fs::read_to_string(t)
            .with_context(|| format!("reading template {}", t.display()))?;
        return Ok(("spike.html", fill_template(&template, p, opts)));
    }
    Ok(match opts.format {
        Format::Md => ("spike.md", markdown(p, opts)),
        Format::Html => ("spike.html", html_page(p, opts)),
    })
}

/// A user template must give the content somewhere to go.
pub fn check_template(text: &str) -> Result<(), String> {
    if text.contains("{{content}}") || text.contains("{{section:") {
        Ok(())
    } else {
        Err("the template has no {{content}} slot and no {{section:<name>}} slot".into())
    }
}

fn byline(opts: &EmitOpts) -> String {
    format!(
        "Spike as of {}, written by {} with cadre",
        opts.date,
        opts.agents.join(", ")
    )
}

fn markdown(p: &OnePager, opts: &EmitOpts) -> String {
    let by = if opts.agents.is_empty() {
        String::new()
    } else {
        format!("*{}*\n\n", byline(opts))
    };
    let mut m = format!(
        "# {}\n\n{by}## Summary\n\n{}\n\n",
        p.title.trim(),
        p.summary.verdict.trim()
    );
    for (i, f) in p.summary.findings.iter().enumerate() {
        m.push_str(&format!("{}. {}\n", i + 1, f.trim()));
    }
    m.push_str(&format!(
        "\n**Decision:** {}\n\n## Solution\n\n{}\n\n",
        p.summary.ask.trim(),
        p.solution.problem.trim()
    ));
    for pt in &p.solution.points {
        m.push_str(&format!("- {}\n", pt.trim()));
    }
    if !p.solution.details.is_empty() {
        m.push_str("\n| Item | Detail |\n| --- | --- |\n");
        for d in &p.solution.details {
            m.push_str(&format!("| {} | {} |\n", cell(&d.item), cell(&d.detail)));
        }
    }
    if !p.options_rejected.is_empty() {
        m.push_str("\n## Options rejected\n\n");
        for o in &p.options_rejected {
            m.push_str(&format!("- **{}**: {}\n", o.option.trim(), o.why.trim()));
        }
    }
    list_md(&mut m, "Risks", &p.risks);
    list_md(&mut m, "Open questions", &p.open_questions);
    if !p.freshness.is_empty() {
        m.push_str("\n## Source of truth and freshness\n\n| Surface | Source | Must be awake | Can lag by | When stale |\n| --- | --- | --- | --- | --- |\n");
        for f in &p.freshness {
            m.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                cell(&f.surface),
                cell(&f.source),
                cell(&f.awake),
                cell(&f.bound),
                cell(&f.stale)
            ));
        }
    }
    if !p.terms.is_empty() {
        m.push_str("\n## Terms\n\n");
        for t in &p.terms {
            m.push_str(&format!("**{}**: {}", t.term.trim(), t.meaning.trim()));
            if !t.avoid.is_empty() {
                m.push_str(&format!(" *Avoid: {}.*", t.avoid.join(", ")));
            }
            m.push_str("\n\n");
        }
    }
    if !p.quiz.is_empty() {
        m.push_str("\n## Check your understanding\n");
        for (i, q) in p.quiz.iter().enumerate() {
            m.push_str(&format!("\n{}. {}\n", i + 1, q.question.trim()));
            for (j, c) in q.choices.iter().enumerate() {
                m.push_str(&format!("   {}) {}\n", letter(j), c.text.trim()));
            }
            m.push_str("\n   <details><summary>Answer</summary>\n\n");
            for (j, c) in q.choices.iter().enumerate() {
                m.push_str(&format!(
                    "   - {}) {}{}\n",
                    letter(j),
                    if c.correct { "**Correct.** " } else { "" },
                    c.why.trim()
                ));
            }
            m.push_str("\n   </details>\n");
        }
    }
    m
}

fn list_md(m: &mut String, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    m.push_str(&format!("\n## {title}\n\n"));
    for i in items {
        m.push_str(&format!("- {}\n", i.trim()));
    }
}

fn cell(s: &str) -> String {
    s.trim().replace('|', "\\|").replace('\n', " ")
}

fn letter(i: usize) -> char {
    (b'a' + (i % 26) as u8) as char
}

fn sections(p: &OnePager) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let mut s = format!(
        "<section id=\"summary\"><h2>Summary</h2><p class=\"verdict\">{}</p><ol class=\"findings\">",
        inline_html(p.summary.verdict.trim())
    );
    for f in &p.summary.findings {
        s.push_str(&format!("<li>{}</li>", inline_html(f.trim())));
    }
    s.push_str(&format!(
        "</ol><p class=\"ask\"><strong>Decision:</strong> {}</p></section>",
        inline_html(p.summary.ask.trim())
    ));
    out.push(("summary", s));

    let mut s = format!(
        "<section id=\"solution\"><h2>Solution</h2><p>{}</p><ul>",
        inline_html(p.solution.problem.trim())
    );
    for pt in &p.solution.points {
        s.push_str(&format!("<li>{}</li>", inline_html(pt.trim())));
    }
    s.push_str("</ul>");
    if !p.solution.details.is_empty() {
        s.push_str("<details class=\"rows\"><summary>Every row</summary><table><thead><tr><th>Item</th><th>Detail</th></tr></thead><tbody>");
        for d in &p.solution.details {
            s.push_str(&format!(
                "<tr><td>{}</td><td>{}</td></tr>",
                inline_html(&d.item),
                inline_html(&d.detail)
            ));
        }
        s.push_str("</tbody></table></details>");
    }
    s.push_str("</section>");
    out.push(("solution", s));

    if !p.options_rejected.is_empty() {
        let mut s = String::from("<section id=\"options\"><h2>Options rejected</h2><ul>");
        for o in &p.options_rejected {
            s.push_str(&format!(
                "<li><strong>{}</strong>: {}</li>",
                html_escape(o.option.trim()),
                inline_html(o.why.trim())
            ));
        }
        s.push_str("</ul></section>");
        out.push(("options", s));
    }
    for (id, title, items) in [
        ("risks", "Risks", &p.risks),
        ("questions", "Open questions", &p.open_questions),
    ] {
        if items.is_empty() {
            continue;
        }
        let mut s = format!("<section id=\"{id}\"><h2>{title}</h2><ul>");
        for i in items {
            s.push_str(&format!("<li>{}</li>", inline_html(i.trim())));
        }
        s.push_str("</ul></section>");
        out.push((id, s));
    }
    if !p.freshness.is_empty() {
        let mut s =
            String::from("<section id=\"freshness\"><h2>Source of truth and freshness</h2><dl>");
        for f in &p.freshness {
            s.push_str(&format!(
                "<dt>{}</dt><dd><strong>Source:</strong> {}</dd><dd><strong>Must be awake:</strong> {}</dd><dd><strong>Can lag by:</strong> {}</dd><dd><strong>When stale:</strong> {}</dd>",
                html_escape(&f.surface),
                inline_html(&f.source),
                inline_html(&f.awake),
                inline_html(&f.bound),
                inline_html(&f.stale)
            ));
        }
        s.push_str("</dl></section>");
        out.push(("freshness", s));
    }
    if !p.terms.is_empty() {
        let mut s = String::from("<section id=\"terms\"><h2>Terms</h2><dl>");
        for t in &p.terms {
            s.push_str(&format!(
                "<dt>{}</dt><dd>{}</dd>",
                html_escape(&t.term),
                inline_html(&t.meaning)
            ));
            if !t.avoid.is_empty() {
                s.push_str(&format!(
                    "<dd class=\"avoid\">Avoid: {}</dd>",
                    html_escape(&t.avoid.join(", "))
                ));
            }
        }
        s.push_str("</dl></section>");
        out.push(("terms", s));
    }
    if !p.quiz.is_empty() {
        let mut s = String::from("<section id=\"quiz\"><h2>Check your understanding</h2>");
        for (i, q) in p.quiz.iter().enumerate() {
            s.push_str(&format!(
                "<div class=\"q\"><p><strong>{}. {}</strong></p><ol type=\"a\">",
                i + 1,
                inline_html(q.question.trim())
            ));
            for c in &q.choices {
                s.push_str(&format!("<li>{}</li>", inline_html(c.text.trim())));
            }
            s.push_str("</ol><details><summary>Answer</summary><ul>");
            for (j, c) in q.choices.iter().enumerate() {
                s.push_str(&format!(
                    "<li{}>{}) {}{}</li>",
                    if c.correct { " class=\"correct\"" } else { "" },
                    letter(j),
                    if c.correct {
                        "<strong>Correct.</strong> "
                    } else {
                        ""
                    },
                    inline_html(c.why.trim())
                ));
            }
            s.push_str("</ul></details></div>");
        }
        s.push_str("</section>");
        out.push(("quiz", s));
    }
    out
}

const CSS: &str = ":root{--bg:#fbfaf7;--fg:#1c1b19;--muted:#6b6862;--line:#e4e1da;--accent:#c2410c;--card:#ffffff}
@media (prefers-color-scheme:dark){:root{--bg:#141311;--fg:#ecebe7;--muted:#a19d95;--line:#2c2a26;--accent:#fb923c;--card:#1c1b18}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.6 ui-sans-serif,system-ui,-apple-system,'Segoe UI',sans-serif}
main{max-width:760px;margin:0 auto;padding:48px 16px 96px}
h1{font-size:2rem;line-height:1.2;margin:0 0 6px}.byline{color:var(--muted);font-size:.9rem;margin:0 0 32px}
h2{font-size:1.1rem;margin:44px 0 12px;padding-top:18px;border-top:1px solid var(--line)}
.verdict{font-size:1.2rem;line-height:1.5}ol,ul{padding-left:1.3em}li{margin:6px 0}
.ask{border-left:3px solid var(--accent);padding:10px 14px;background:var(--card);border-radius:0 6px 6px 0}
table{border-collapse:collapse;width:100%;font-size:.95rem}td,th{border-bottom:1px solid var(--line);padding:6px 8px;text-align:left;vertical-align:top}
dt{font-weight:600;margin-top:14px}dd{margin:2px 0 0}.avoid{color:var(--muted);font-size:.9rem}
details{border:1px solid var(--line);border-radius:8px;padding:10px 14px;margin:10px 0;background:var(--card)}summary{cursor:pointer;font-weight:600}
.q{margin:18px 0}.correct{color:var(--accent)}code{font-family:ui-monospace,Menlo,monospace;font-size:.9em}";

fn body(p: &OnePager, opts: &EmitOpts) -> String {
    let mut b = format!(
        "<h1>{}</h1><p class=\"byline\">{}</p>",
        html_escape(p.title.trim()),
        html_escape(&byline(opts))
    );
    for (_, s) in sections(p) {
        b.push_str(&s);
    }
    b
}

fn html_page(p: &OnePager, opts: &EmitOpts) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{CSS}</style></head><body><main>{}</main></body></html>\n",
        html_escape(p.title.trim()),
        body(p, opts)
    )
}

fn fill_template(t: &str, p: &OnePager, opts: &EmitOpts) -> String {
    let secs = sections(p);
    let mut out = t
        .replace("{{content}}", &body(p, opts))
        .replace("{{title}}", &html_escape(p.title.trim()))
        .replace("{{summary}}", &inline_html(p.summary.verdict.trim()))
        .replace("{{date}}", &html_escape(&opts.date))
        .replace("{{byline}}", &html_escape(&byline(opts)))
        .replace("{{css}}", CSS);
    for name in [
        "summary",
        "solution",
        "options",
        "risks",
        "questions",
        "freshness",
        "terms",
        "quiz",
    ] {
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
            "summary": {"verdict": "Cache it: **p95 drops to 40 ms**.", "findings": ["a **1**", "b **2**", "c **3**"], "ask": "No decision needed: for information."},
            "solution": {"problem": "The feed is slow.", "points": ["Add a cache."], "details": []},
            "options_rejected": [{"option": "Bigger box", "why": "Costs <more>."}],
            "risks": ["Stale reads."], "open_questions": [], "freshness": [], "terms": [],
            "quiz": [
                {"question": "Q1?", "choices": [{"text": "x", "correct": true, "why": "y"}, {"text": "z", "correct": false, "why": "w"}]},
                {"question": "Q2?", "choices": [{"text": "x", "correct": true, "why": "y"}, {"text": "z", "correct": false, "why": "w"}]},
                {"question": "Q3?", "choices": [{"text": "<script>alert(1)</script>", "correct": true, "why": "y"}, {"text": "z", "correct": false, "why": "w"}]}
            ]
        }))
        .unwrap()
    }

    fn opts(format: Format) -> EmitOpts {
        EmitOpts {
            format,
            template: None,
            date: "1 January 2027".into(),
            agents: vec!["claude".into()],
        }
    }

    #[test]
    fn checks_pass_on_a_good_page() {
        let v = serde_json::to_value(sample()).unwrap();
        assert_eq!(OnePagerRecipe.machine_checks(&v), Vec::<String>::new());
    }

    #[test]
    fn html_escapes_content() {
        let (_, html) = render(&sample(), &opts(Format::Html)).unwrap();
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("<strong>p95 drops to 40 ms</strong>"));
        assert!(html.contains("prefers-color-scheme:dark"));
    }

    #[test]
    fn markdown_has_every_section() {
        let (name, md) = render(&sample(), &opts(Format::Md)).unwrap();
        assert_eq!(name, "spike.md");
        for h in [
            "# Cache The Feed",
            "## Summary",
            "## Solution",
            "## Options rejected",
            "## Risks",
            "## Check your understanding",
        ] {
            assert!(md.contains(h), "missing {h}");
        }
    }

    #[test]
    fn template_slots_fill() {
        let t = "<html><title>{{title}}</title><body>{{section:summary}}<hr>{{section:quiz}}{{section:terms}}</body></html>";
        assert!(check_template(t).is_ok());
        assert!(check_template("<html></html>").is_err());
        let out = fill_template(t, &sample(), &opts(Format::Html));
        assert!(out.contains("<title>Cache The Feed</title>"));
        assert!(out.contains("id=\"summary\""));
        assert!(!out.contains("{{section:terms}}"));
    }
}
