//! The debate report: one self-contained HTML page with the verdict first and
//! the whole exchange below it (every turn of every round, and each judge's
//! ballot). Built from the verdict and the run's turn records, so a finished
//! run can be re-rendered without new calls.

use crate::debate::{
    judged_line, shown, AgentRef, ArgumentOut, CounterOut, Outcome, Status, Verdict,
};
use crate::limits::{words, Length};
use crate::recipes::{display_name, Who};
use crate::store::{RunInputs, TurnRecord};
use crate::util::{html_escape, inline_html, long_date, truncate};
use anyhow::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const TEMPLATE: &str = include_str!("../templates/debate.html");
pub const FILE: &str = "debate.html";

/// Writes `debate.html` into `dest` and returns its path.
pub fn write(
    run_dir: &Path,
    v: &Verdict,
    dest: &Path,
    elapsed_secs: Option<u64>,
) -> Result<PathBuf> {
    std::fs::create_dir_all(dest)?;
    let path = dest.join(FILE);
    std::fs::write(&path, render(run_dir, v, elapsed_secs))?;
    Ok(path)
}

struct People {
    who: Vec<Who>,
}

impl People {
    fn of(v: &Verdict) -> People {
        let mut who: Vec<Who> = v
            .participants
            .iter()
            .map(|p| Who {
                label: p.label.clone(),
                agent: p.agent.clone(),
                model: p.model.clone(),
                lead: false,
            })
            .collect();
        who.sort_by(|a, b| a.label.cmp(&b.label));
        People { who }
    }

    /// Colour slot (1-based; 0 for someone outside the debate), name, model.
    fn get(&self, letter: &str) -> (usize, String, Option<String>) {
        let l = letter.trim().trim_start_matches("Participant ").trim();
        match self.who.iter().position(|w| w.label == l) {
            Some(i) => (
                i % 6 + 1,
                display_name(&self.who[i]),
                self.who[i].model.clone(),
            ),
            None => (0, format!("participant {l}"), None),
        }
    }

    /// The agent's icon and name. Its letter shows only on transcript
    /// turns, where the agents' own text refers to "participant B".
    fn html(&self, letter: &str) -> String {
        let (n, name, _) = self.get(letter);
        who_span(n, &name, "")
    }
}

fn who_span(n: usize, name: &str, letter: &str) -> String {
    let attr = if n > 0 {
        format!(" data-agent=\"{n}\"")
    } else {
        String::new()
    };
    let badge = if letter.is_empty() {
        String::new()
    } else {
        format!(" <span class=\"letter\">{}</span>", html_escape(letter))
    };
    format!(
        "<span class=\"who\"{attr}>{}{}{badge}</span>",
        crate::icons::html(name),
        html_escape(name)
    )
}

fn load(run_dir: &Path, tag: &str, label: &str) -> Option<TurnRecord> {
    let p = run_dir.join("turns").join(format!("{tag}-{label}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

fn text(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn list(v: &Value, k: &str) -> Vec<String> {
    v.get(k)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| {
                    x.as_str()
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| x.to_string())
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Agents often number list items themselves ("1. …"); the list already does.
fn unnumbered(s: &str) -> &str {
    let t = s.trim_start();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && digits < 3 {
        if let Some(rest) = t[digits..]
            .strip_prefix(". ")
            .or_else(|| t[digits..].strip_prefix(") "))
        {
            return rest;
        }
    }
    t
}

fn items(tag: &str, cls: &str, xs: &[String]) -> String {
    let mut s = format!("<{tag} class=\"{cls}\">");
    for x in xs {
        s.push_str(&format!("<li>{}</li>", inline_html(unnumbered(x))));
    }
    s.push_str(&format!("</{tag}>"));
    s
}

fn secs(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 60 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
}

/// The answer in one sentence, the paragraph under it, then how it came out.
fn head_html(v: &Verdict, people: &People) -> String {
    let detail = match v.detail.trim() {
        "" => String::new(),
        d => format!("<p class=\"detail\">{}</p>", inline_html(d)),
    };
    format!(
        "<p class=\"decision\">{}</p>{detail}{}",
        inline_html(&v.decision),
        outcome_html(v, people)
    )
}

/// How the debate came out, as two labelled facts: the outcome, and whose
/// answer it was, with that agent's colour and model.
fn outcome_html(v: &Verdict, people: &People) -> String {
    let total = v.participants.len();
    let alive = v.participants.iter().filter(|p| p.failed.is_none()).count();
    let dropped = if alive < total {
        format!(" <span class=\"of\">({} dropped out)</span>", total - alive)
    } else {
        String::new()
    };
    let fact = |label: &str, value: String| format!("<div><dt>{label}</dt><dd>{value}</dd></div>");
    let agent = |w: &AgentRef| {
        let model = match w.model.as_deref().filter(|m| !w.agent.ends_with(m)) {
            Some(m) => format!(" <span class=\"model\">({})</span>", html_escape(m)),
            None => String::new(),
        };
        format!("{}{model}", people.html(&w.label))
    };
    let facts = match (&v.outcome, &v.winner) {
        (Outcome::Consensus, Some(w)) => [
            fact(
                "Outcome",
                format!("<strong>Consensus</strong>, all {alive} agreed{dropped}"),
            ),
            fact("Best stated by", agent(w)),
        ]
        .concat(),
        (Outcome::Winner, Some(w)) => [
            fact(
                "Outcome",
                format!("<strong>Decided</strong> by the judges{dropped}"),
            ),
            fact("Won by", agent(w)),
        ]
        .concat(),
        _ => fact(
            "Outcome",
            format!("<strong>Tie</strong>: no single answer won{dropped}"),
        ),
    };
    format!("<dl class=\"outcome-line\">{facts}</dl>")
}

/// A question this short is its own summary.
const SHORT_QUESTION: usize = 25;

/// The question in one line, with the question as asked behind a disclosure.
/// A short question shows as it is; a long one with no summary (an older run)
/// shows whole, in body type.
fn question_html(v: &Verdict) -> String {
    let q = v.question.trim();
    let summary = v.question_summary.trim();
    if words(q) <= SHORT_QUESTION {
        return format!("<p class=\"asked\">{}</p>", inline_html(q));
    }
    if summary.is_empty() {
        return format!("<p class=\"question\">{}</p>", inline_html(q));
    }
    format!(
        "<p class=\"asked\">{}</p><details class=\"full-question\"><summary><span class=\"when-closed\">Show the full question</span><span class=\"when-open\">Hide the full question</span></summary><p class=\"question\">{}</p></details>",
        inline_html(summary),
        inline_html(q)
    )
}

fn by_html(people: &People, refs: &[AgentRef], lead: &str) -> String {
    if refs.is_empty() {
        return String::new();
    }
    let spans: Vec<String> = refs.iter().map(|r| people.html(&r.label)).collect();
    format!("<span class=\"by\">{lead}{}</span>", spans.join(""))
}

fn args_html(people: &People, args: &[ArgumentOut]) -> String {
    let mut s = String::from("<ol class=\"args\">");
    for a in args {
        s.push_str(&format!(
            "<li><p>{} {}</p></li>",
            inline_html(unnumbered(&a.point)),
            by_html(people, &a.by, "")
        ));
    }
    s.push_str("</ol>");
    s
}

fn counters_html(people: &People, cs: &[CounterOut]) -> String {
    let mut s = String::from("<ul class=\"counters\">");
    for c in cs {
        let (cls, tag) = match c.status {
            Status::Answered => ("answered", "Answered"),
            Status::Open => ("open", "Still open"),
        };
        let response = if c.response.is_empty() {
            String::new()
        } else {
            format!(
                "<p class=\"response\"><span class=\"status {cls}\">{tag}</span> {}</p>",
                inline_html(&c.response)
            )
        };
        s.push_str(&format!(
            "<li><p>{} {}</p>{response}</li>",
            inline_html(unnumbered(&c.point)),
            by_html(people, &c.by, "")
        ));
    }
    s.push_str("</ul>");
    s
}

fn scores_table(rows: &[(String, [f64; 4], f64, Vec<String>)], people: &People) -> String {
    let mut s = String::from(
        "<table class=\"scores\"><thead><tr><th scope=\"col\">Participant</th><th scope=\"col\">Evidence</th><th scope=\"col\">Logic</th><th scope=\"col\">Objection</th><th scope=\"col\">Practicality</th><th scope=\"col\">Total <span class=\"sr\">out of 40</span></th></tr></thead><tbody>",
    );
    let fmt = |x: f64| {
        if (x - x.round()).abs() < 0.005 {
            format!("{x:.0}")
        } else {
            format!("{x:.2}").trim_end_matches('0').to_string()
        }
    };
    for (label, parts, total, reasons) in rows {
        let cls = if reasons.is_empty() {
            ""
        } else {
            " class=\"has-reason\""
        };
        s.push_str(&format!(
            "<tr{cls}><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"total\">{}</td></tr>",
            people.html(label),
            fmt(parts[0]),
            fmt(parts[1]),
            fmt(parts[2]),
            fmt(parts[3]),
            fmt(*total)
        ));
        if !reasons.is_empty() {
            let ps: String = reasons
                .iter()
                .map(|r| format!("<p>{}</p>", inline_html(r)))
                .collect();
            s.push_str(&format!(
                "<tr class=\"reason\"><td colspan=\"6\">{ps}</td></tr>"
            ));
        }
    }
    s.push_str("</tbody></table>");
    s
}

fn verdict_sections(v: &Verdict, people: &People) -> String {
    let (args, counters) = shown(v, v.length);
    let mut s = String::new();
    if !args.is_empty() {
        s.push_str("<section id=\"why\"><h2>Why</h2>");
        s.push_str(&args_html(people, args));
        s.push_str("</section>");
    }
    if !counters.is_empty() {
        s.push_str(&format!(
            "<section id=\"against\"><h2>{}</h2>",
            // A soft hyphen: the name breaks only where its column is narrow (print).
            if counters.len() == 1 {
                "Counter&shy;argument"
            } else {
                "Counter&shy;arguments"
            }
        ));
        s.push_str(&counters_html(people, counters));
        s.push_str("</section>");
    }
    let full = v.length == Length::Full;
    if full && !v.conceded.is_empty() {
        s.push_str("<section id=\"conceded\"><h2>Conceded</h2>");
        s.push_str(&items("ul", "plain", &v.conceded));
        s.push_str("</section>");
    }
    if v.length == Length::Short {
        s.push_str("<section id=\"scores\" class=\"quiet\">");
    } else {
        let rows: Vec<_> = v
            .scores
            .iter()
            .map(|sc| {
                (
                    sc.label.clone(),
                    [sc.evidence, sc.logic, sc.objection, sc.practicality],
                    sc.total,
                    if full {
                        sc.reason
                            .split(" / ")
                            .map(str::trim)
                            .filter(|r| !r.is_empty())
                            .map(String::from)
                            .collect()
                    } else {
                        vec![]
                    },
                )
            })
            .collect();
        s.push_str("<section id=\"scores\"><h2>Scores</h2>");
        s.push_str(&scores_table(&rows, people));
    }
    let mut judge = judged_line(v);
    if v.judge.mode == "panel" {
        judge.push_str("; each score is the average of the others' scores");
    }
    judge.push('.');
    // A flag such as `--judge` reads as code and never breaks at its hyphens.
    let judge = html_escape(&judge)
        .split(' ')
        .map(|w| match w.strip_prefix("--") {
            Some(_) => {
                let end = w.trim_end_matches([')', ';', ',', '.']).len();
                format!("<code>{}</code>{}", &w[..end], &w[end..])
            }
            None => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    s.push_str(&format!(
        "<aside class=\"notes\"><p class=\"judged\">{judge}</p>"
    ));
    for p in &v.participants {
        if let Some(f) = &p.failed {
            s.push_str(&format!(
                "<p class=\"dropped\">{} dropped out: {}</p>",
                people.html(&p.label),
                html_escape(&truncate(f, 400))
            ));
        }
    }
    if !full {
        let next = if v.length == Length::Short {
            "page"
        } else {
            "full"
        };
        let what = if v.length == Length::Short {
            "every argument, counterargument and score"
        } else {
            "what was conceded, the judges' reasons and every turn"
        };
        s.push_str(&format!(
            "<p class=\"more\">For {what}: <code>cadre show {} --length {next}</code></p>",
            html_escape(&v.run)
        ));
    }
    s.push_str("</aside></section>");
    s
}

fn turn_head(
    people: &People,
    label: &str,
    rec: Option<&TurnRecord>,
    extra: &str,
    badge: &str,
    failed: bool,
) -> String {
    let (n, name, model) = match rec {
        Some(r) if people.get(label).0 == 0 => (0, r.agent.clone(), r.model.clone()),
        _ => people.get(label),
    };
    let model = rec.and_then(|r| r.model.clone()).or(model);
    let mut meta = Vec::new();
    if let Some(m) = model.filter(|m| !name.ends_with(m.as_str())) {
        meta.push(html_escape(&m));
    }
    if let Some(r) = rec.filter(|r| r.duration_ms > 0) {
        meta.push(secs(r.duration_ms));
    }
    if rec.is_some_and(|r| r.repaired) {
        meta.push("repaired once".into());
    }
    if rec.is_some_and(|r| r.trimmed) {
        meta.push("cut to fit the limits".into());
    }
    let cls = if failed { "badge failed" } else { "badge" };
    let badge = if badge.is_empty() {
        String::new()
    } else {
        format!("<span class=\"{cls}\">{}</span>", html_escape(badge))
    };
    format!(
        "<header class=\"turn-head\">{}<span class=\"meta\">{}</span>{extra}{badge}</header>",
        who_span(n, &name, label),
        meta.join(" · ")
    )
}

fn failed_turn(people: &People, label: &str, rec: &TurnRecord) -> String {
    let n = people.get(label).0;
    let why = rec
        .error
        .as_ref()
        .map(|e| format!("{:?}: {}", e.class, e.message))
        .unwrap_or_else(|| "no answer".into());
    let raw = rec
        .raw
        .as_deref()
        .filter(|r| !r.trim().is_empty())
        .map(|r| {
            format!(
                "<details><summary>What it wrote</summary><p class=\"raw\">{}</p></details>",
                html_escape(&truncate(r.trim(), 6000))
            )
        })
        .unwrap_or_default();
    let badge = if rec.status == "degraded" {
        "unstructured"
    } else {
        "failed"
    };
    format!(
        "<li class=\"turn\" data-agent=\"{n}\">{}<p class=\"error\">{}</p>{raw}</li>",
        turn_head(people, label, Some(rec), "", badge, true),
        html_escape(&truncate(&why, 800))
    )
}

fn claims_html(v: &Value) -> String {
    let claims = list(v, "claims");
    if claims.is_empty() {
        return String::new();
    }
    let conf = v
        .get("confidence")
        .and_then(Value::as_f64)
        .map(|c| format!(" · confidence {c:.2}"))
        .unwrap_or_default();
    format!(
        "<details open><summary>{} claim{}{conf}</summary>{}</details>",
        claims.len(),
        if claims.len() == 1 { "" } else { "s" },
        items("ul", "claims", &claims)
    )
}

fn opening_turn(people: &People, label: &str, rec: &TurnRecord) -> String {
    let Some(v) = rec.value.as_ref().filter(|_| rec.status == "ok") else {
        return failed_turn(people, label, rec);
    };
    format!(
        "<li class=\"turn\" data-agent=\"{}\">{}<p class=\"label\">Position</p><p>{}</p>{}</li>",
        people.get(label).0,
        turn_head(people, label, Some(rec), "", "", false),
        inline_html(&text(v, "position")),
        claims_html(v)
    )
}

fn rebuttal_turn(people: &People, label: &str, rec: &TurnRecord) -> String {
    let Some(v) = rec.value.as_ref().filter(|_| rec.status == "ok") else {
        return failed_turn(people, label, rec);
    };
    let stance = text(v, "stance");
    let moved = text(v, "moved_by");
    let moved = if moved.is_empty() {
        String::new()
    } else {
        format!("<p class=\"moved\">Moved by {}</p>", inline_html(&moved))
    };
    format!(
        "<li class=\"turn\" data-agent=\"{}\">{}<p class=\"label\">Strongest objection it faced</p><p>{}</p><p class=\"label\">Its response</p><p>{}</p>{moved}<p class=\"label\">Position now</p><p>{}</p>{}</li>",
        people.get(label).0,
        turn_head(people, label, Some(rec), "", &stance, false),
        inline_html(&text(v, "strongest_objection")),
        inline_html(&text(v, "response")),
        inline_html(&text(v, "position")),
        claims_html(v)
    )
}

fn ballot(people: &People, label: &str, rec: &TurnRecord) -> String {
    let Some(v) = rec.value.as_ref().filter(|_| rec.status == "ok") else {
        return failed_turn(people, label, rec);
    };
    let outcome = text(v, "outcome");
    let winner = text(v, "winner");
    let pick = if winner.is_empty() {
        String::new()
    } else {
        format!("<span class=\"meta\">picks {}</span>", people.html(&winner))
    };
    let rows: Vec<_> = v
        .get("scores")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|sc| text(sc, "participant") != label)
        .map(|sc| {
            let f = |k: &str| sc.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            let parts = [f("evidence"), f("logic"), f("objection"), f("practicality")];
            let reason = text(sc, "reason");
            (
                text(sc, "participant"),
                parts,
                parts.iter().sum(),
                if reason.is_empty() {
                    vec![]
                } else {
                    vec![reason]
                },
            )
        })
        .collect();
    let points = |k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|x| {
                let r = text(x, "response");
                if r.is_empty() {
                    text(x, "point")
                } else {
                    format!("{} — {}: {r}", text(x, "point"), text(x, "status"))
                }
            })
            .filter(|p| !p.is_empty())
            .collect()
    };
    let mut more = String::new();
    for (k, title, tag, cls) in [
        ("arguments", "Its arguments", "ol", "logic"),
        ("counterarguments", "Its counterarguments", "ul", "plain"),
    ] {
        let xs = points(k);
        if !xs.is_empty() {
            more.push_str(&format!(
                "<details><summary>{title}</summary>{}</details>",
                items(tag, cls, &xs)
            ));
        }
    }
    let conceded = list(v, "conceded");
    if !conceded.is_empty() {
        more.push_str(&format!(
            "<details><summary>What it saw conceded</summary>{}</details>",
            items("ul", "plain", &conceded)
        ));
    }
    format!(
        "<li class=\"turn\" data-agent=\"{}\">{}<p class=\"label\">Its decision</p><p><strong>{}</strong>{}</p>{}{more}</li>",
        people.get(label).0,
        turn_head(people, label, Some(rec), &pick, &outcome, false),
        inline_html(&text(v, "decision")),
        match text(v, "detail") {
            d if d.is_empty() => d,
            d => format!(" {}", inline_html(&d)),
        },
        scores_table(&rows, people)
    )
}

fn agents_html(people: &People) -> String {
    let mut s = String::from("<ul class=\"agents\">");
    for (i, w) in people.who.iter().enumerate() {
        s.push_str(&format!(
            "<li data-agent=\"{}\">{}<span class=\"name\">{}</span>{}</li>",
            i % 6 + 1,
            crate::icons::html(&display_name(w)),
            html_escape(&display_name(w)),
            crate::recipes::model_html(w)
        ));
    }
    s.push_str("</ul>");
    s
}

/// When a run started, read from its run.json.
pub(crate) struct When {
    /// 2026-11-27T18:16:08Z, for the page's script to show in local time.
    pub iso: String,
    /// 27 Nov 2026 · 18:16 UTC
    pub short: String,
    /// 27 November 2026
    pub long: String,
}

pub(crate) fn run_when(run_dir: &Path) -> Option<When> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let run: Value =
        serde_json::from_str(&std::fs::read_to_string(run_dir.join("run.json")).ok()?).ok()?;
    let c = run["created"].as_str()?;
    let (year, day, hour, minute) = (c.get(0..4)?, c.get(8..10)?, c.get(11..13)?, c.get(14..16)?);
    let month = MONTHS.get(c.get(5..7)?.parse::<usize>().ok()?.checked_sub(1)?)?;
    let day = day.trim_start_matches('0');
    Some(When {
        iso: format!("{}Z", c.get(0..19)?),
        short: format!("{day} {} {year} · {hour}:{minute} UTC", &month[..3]),
        long: format!("{day} {month} {year}"),
    })
}

const RERUN_ICON: &str = "<svg viewBox=\"0 0 16 16\" aria-hidden=\"true\"><path d=\"M13.5 8a5.5 5.5 0 1 1-1.6-3.9\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.6\" stroke-linecap=\"round\"/><path d=\"M13.6 2.2v3.4h-3.4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>";

/// The run badge: when the debate ran, and a button that opens the re-run
/// dialog. The page's script shows the button only when it can work.
fn run_badge(v: &Verdict, when: Option<&When>, elapsed_secs: Option<u64>) -> String {
    badge(&v.run, when, elapsed_secs, true)
}

/// The blue run badge every page shares: when the run started, shown in the
/// reader's own time by the page's script, with the run and its length on
/// hover; and, where the page can re-run it, the button for that.
pub(crate) fn badge(
    run: &str,
    when: Option<&When>,
    elapsed_secs: Option<u64>,
    rerun: bool,
) -> String {
    let mut tip = format!("cadre run {run}");
    if let Some(s) = elapsed_secs {
        tip.push_str(&format!(", took {}", secs(s * 1000)));
    }
    let time = match when {
        Some(w) => format!(
            "<time class=\"when\" datetime=\"{}\" title=\"{}\">{}</time>",
            w.iso,
            html_escape(&tip),
            html_escape(&w.short)
        ),
        None => format!(
            "<span class=\"when\" title=\"{}\">{}</span>",
            html_escape(&tip),
            html_escape(&long_date())
        ),
    };
    let button = if rerun {
        format!("<button type=\"button\" class=\"rerun\" aria-haspopup=\"dialog\" aria-controls=\"rerun\" aria-label=\"Run this debate again\" title=\"Run this debate again\" data-local hidden>{RERUN_ICON}</button>")
    } else {
        String::new()
    };
    format!("<div class=\"run\">{time}{button}</div>")
}

/// The settings the re-run dialog starts from, as JSON for the page's script;
/// `null` when the run's inputs cannot be read.
fn run_data(run_dir: &Path, v: &Verdict) -> String {
    let inputs = std::fs::read_to_string(run_dir.join("run.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|r| serde_json::from_value::<RunInputs>(r["inputs"].clone()).ok());
    let data = match inputs {
        Some(RunInputs::Debate(i)) => serde_json::json!({
            "run": v.run,
            "agents": i.agents,
            "rounds": i.rounds,
            "judge": i.judge,
            "grounded": i.grounded,
            "length": i.length,
            "context": i.context.len(),
        }),
        _ => Value::Null,
    };
    // Inside a <script> element, "</" would end it early.
    data.to_string().replace('<', "\\u003c")
}

/// The page's title: "Debate: " and the question in one line.
pub fn title(v: &Verdict) -> String {
    let t = match v.question_summary.trim() {
        "" => truncate(v.question.trim().lines().next().unwrap_or(""), 80),
        s => truncate(s, 120),
    };
    format!("Debate: {t}")
}

/// The debate's people as the pages name them: label, agent, model.
fn people_of(v: &Verdict) -> Vec<Who> {
    People::of(v).who
}

/// The result as Markdown, at the verdict's length: the decision and its
/// detail, how it came out, the arguments and counterarguments with who
/// made them, then (at page and full) the scores, and (at full) what was
/// conceded, the judges' reasons and each final position.
pub fn markdown(run_dir: Option<&Path>, v: &Verdict) -> String {
    use crate::debate::names;
    use crate::md::{block, inline};
    let who = |a: &AgentRef| {
        crate::share::agent_text(&Who {
            label: a.label.clone(),
            agent: a.agent.clone(),
            model: a.model.clone(),
            lead: false,
        })
    };
    let mut m = format!("# {}\n\n", inline(&title(v)));
    let q = v.question.trim();
    let summary = v.question_summary.trim();
    if words(q) <= SHORT_QUESTION || summary.is_empty() {
        m.push_str(&format!("**Question:** {}\n\n", inline(q)));
    } else {
        m.push_str(&format!("**Question:** {}\n\n", inline(summary)));
        if v.length != Length::Short {
            for p in block(q).split("\n\n") {
                m.push_str(&format!("> {p}\n>\n"));
            }
            m.truncate(m.len() - 2);
            m.push('\n');
        }
    }
    m.push_str(&format!("**Decision:** {}\n\n", inline(&v.decision)));
    if !v.detail.trim().is_empty() {
        m.push_str(&format!("{}\n\n", block(&v.detail)));
    }
    let alive = v.participants.iter().filter(|p| p.failed.is_none()).count();
    let dropped = v.participants.len() - alive;
    let dropped = if dropped > 0 {
        format!(" ({dropped} dropped out)")
    } else {
        String::new()
    };
    let outcome = match (&v.outcome, &v.winner) {
        (Outcome::Consensus, Some(w)) => {
            format!(
                "Consensus, all {alive} agreed{dropped}. Best stated by {}.",
                who(w)
            )
        }
        (Outcome::Winner, Some(w)) => format!("Decided by the judges{dropped}. Won by {}.", who(w)),
        _ => format!("Tie: no single answer won{dropped}."),
    };
    m.push_str(&format!("*{}*\n", inline(&outcome)));
    let by = |refs: &[AgentRef]| match names(refs) {
        n if n.is_empty() => String::new(),
        n => format!(" ({})", inline(&n)),
    };
    let (args, counters) = shown(v, v.length);
    if !args.is_empty() {
        m.push_str("\n## Why\n\n");
        for (i, a) in args.iter().enumerate() {
            m.push_str(&format!(
                "{}. {}{}\n",
                i + 1,
                inline(unnumbered(&a.point)),
                by(&a.by)
            ));
        }
    }
    if !counters.is_empty() {
        m.push_str(if counters.len() == 1 {
            "\n## Counterargument\n\n"
        } else {
            "\n## Counterarguments\n\n"
        });
        for c in counters {
            m.push_str(&format!(
                "- {}{}\n",
                inline(unnumbered(&c.point)),
                by(&c.by)
            ));
            if !c.response.trim().is_empty() {
                let tag = match c.status {
                    Status::Answered => "Answered",
                    Status::Open => "Still open",
                };
                m.push_str(&format!("  *{tag}:* {}\n", inline(&c.response)));
            }
        }
    }
    let full = v.length == Length::Full;
    if v.length != Length::Short && !v.scores.is_empty() {
        m.push_str("\n## Scores\n\n| Agent | Evidence | Logic | Objection | Practicality | Total (of 40) |\n|---|---:|---:|---:|---:|---:|\n");
        let f = |x: f64| {
            if (x - x.round()).abs() < 0.005 {
                format!("{x:.0}")
            } else {
                format!("{x:.1}")
            }
        };
        for sc in &v.scores {
            let name = who(&AgentRef {
                agent: sc.agent.clone(),
                model: sc.model.clone(),
                label: sc.label.clone(),
            });
            m.push_str(&format!(
                "| {} | {} | {} | {} | {} | **{}** |\n",
                inline(&name),
                f(sc.evidence),
                f(sc.logic),
                f(sc.objection),
                f(sc.practicality),
                f(sc.total)
            ));
        }
    }
    if full && !v.conceded.is_empty() {
        m.push_str("\n## Conceded\n\n");
        for c in &v.conceded {
            m.push_str(&format!("- {}\n", inline(c)));
        }
    }
    if full {
        let reasons: Vec<_> = v
            .scores
            .iter()
            .filter(|s| !s.reason.trim().is_empty())
            .collect();
        if !reasons.is_empty() {
            m.push_str("\n## Why the scores\n\n");
            for sc in reasons {
                for r in sc.reason.split(" / ").filter(|r| !r.trim().is_empty()) {
                    m.push_str(&format!(
                        "- **{}:** {}\n",
                        inline(&display_name(&Who {
                            label: sc.label.clone(),
                            agent: sc.agent.clone(),
                            model: sc.model.clone(),
                            lead: false,
                        })),
                        inline(r)
                    ));
                }
            }
        }
        let finals: Vec<_> = v
            .participants
            .iter()
            .filter(|p| p.failed.is_none())
            .collect();
        if !finals.is_empty() {
            m.push_str("\n## Final positions\n\n");
            for p in finals {
                let stance = p
                    .final_stance
                    .map(|st| format!(" ({st:?})").to_lowercase())
                    .unwrap_or_default();
                let name = display_name(&Who {
                    label: p.label.clone(),
                    agent: p.agent.clone(),
                    model: p.model.clone(),
                    lead: false,
                });
                m.push_str(&format!(
                    "- **{}**{stance}: {}\n",
                    inline(&name),
                    inline(&p.final_position)
                ));
            }
        }
    }
    let mut judge = judged_line(v);
    judge.push('.');
    m.push_str(&format!("\n{}\n", inline(&judge)));
    for p in &v.participants {
        if let Some(f) = &p.failed {
            m.push_str(&format!(
                "\n{} dropped out: {}\n",
                inline(&who(&AgentRef {
                    agent: p.agent.clone(),
                    model: p.model.clone(),
                    label: p.label.clone(),
                })),
                inline(&truncate(f, 300))
            ));
        }
    }
    let date = run_dir
        .and_then(run_when)
        .map(|w| w.long)
        .unwrap_or_default();
    m.push_str(&crate::share::md_footer(
        &v.run,
        &date,
        &people_of(v),
        crate::share::link(run_dir).as_deref(),
    ));
    m
}

/// Writes `debate.md` into `dest` and returns its path.
pub fn write_md(run_dir: &Path, v: &Verdict, dest: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dest)?;
    let path = dest.join("debate.md");
    std::fs::write(&path, markdown(Some(run_dir), v))?;
    Ok(path)
}

pub fn render(run_dir: &Path, v: &Verdict, elapsed_secs: Option<u64>) -> String {
    let people = People::of(v);
    let labels: Vec<String> = people.who.iter().map(|w| w.label.clone()).collect();
    let mut toc: Vec<(String, String)> = vec![
        ("why".into(), "Why".into()),
        ("against".into(), "Counterarguments".into()),
        ("scores".into(), "Scores".into()),
    ];
    let mut content = verdict_sections(v, &people);
    let full = v.length == Length::Full;
    let mut phase = |id: String, title: String, intro: &str, body: String| {
        if body.is_empty() || !full {
            return;
        }
        content.push_str(&format!(
            "<section id=\"{id}\"><h2>{}</h2><p>{intro}</p><ul class=\"turns\">{body}</ul></section>",
            html_escape(&title)
        ));
        toc.push((id, title));
    };

    let opening: String = labels
        .iter()
        .filter_map(|l| load(run_dir, "opening", l).map(|r| opening_turn(&people, l, &r)))
        .collect();
    phase(
        "opening".into(),
        "Opening".into(),
        "Each agent answered on its own, before seeing anyone else.",
        opening,
    );
    let mut round = 1;
    loop {
        let tag = format!("rebuttal.{round}");
        let body: String = labels
            .iter()
            .filter_map(|l| load(run_dir, &tag, l).map(|r| rebuttal_turn(&people, l, &r)))
            .collect();
        if body.is_empty() {
            break;
        }
        phase(
            format!("round-{round}"),
            format!("Rebuttal round {round}"),
            "Each agent saw the others' current positions by letter only, answered the strongest point against its own, and held, revised or conceded.",
            body,
        );
        round += 1;
    }
    let mut ballots: String = labels
        .iter()
        .filter_map(|l| load(run_dir, "panel", l).map(|r| ballot(&people, l, &r)))
        .collect();
    for i in 1..=8 {
        let l = format!("J{i}");
        if let Some(r) = load(run_dir, "judge", &l) {
            ballots.push_str(&ballot(&people, &l, &r));
        }
    }
    phase(
        "judging".into(),
        "Judging".into(),
        "Each ballot as the judge returned it, with the scores it gave.",
        ballots,
    );

    let toc_html = if full {
        format!(
            "<nav class=\"toc\" aria-label=\"Sections\">{}</nav>",
            toc.iter()
                .map(|(id, t)| format!("<a href=\"#{id}\">{}</a>", html_escape(t)))
                .collect::<String>()
        )
    } else {
        String::new()
    };
    let when = run_when(run_dir);
    let title = title(v);
    let md = markdown(Some(run_dir), v);
    let link = crate::share::link(Some(run_dir));
    let date = when.as_ref().map(|w| w.long.clone()).unwrap_or_default();
    let footer = [title.clone(), format!("cadre run {}", v.run), date]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let mut out = TEMPLATE.to_string();
    for (slot, value) in [
        ("{{content}}", content),
        ("{{decision}}", head_html(v, &people)),
        ("{{toc}}", toc_html),
        ("{{question}}", question_html(v)),
        ("{{agents}}", agents_html(&people)),
        ("{{stamp}}", run_badge(v, when.as_ref(), elapsed_secs)),
        ("{{run_data}}", run_data(run_dir, v)),
        (
            "{{share}}",
            crate::share::menu_html(&title, &v.run, &md, link.as_deref()),
        ),
        (
            "{{print}}",
            crate::share::print_head(&title, &v.run, &footer),
        ),
        ("{{title}}", html_escape(&title)),
    ] {
        out = out.replace(slot, &value);
    }
    out
}
