//! The debate report: one self-contained HTML page embedding the unified JSON
//! viewer (`viewer/index.html`) with the run's `cadre.json` bundle inlined,
//! plus Markdown export. Built from the verdict and turn records so a finished
//! run can be re-rendered without new calls.

use crate::bundle::{local_data_for_debate, render_viewer, Bundle};
use crate::debate::{judged_line, shown, AgentRef, Outcome, Status, Verdict};
use crate::limits::{words, Length};
use crate::recipes::{display_name, Who};
use crate::util::{html_escape, long_date, truncate};
use anyhow::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const FILE: &str = "debate.html";

/// A question this short is its own summary.
const SHORT_QUESTION: usize = 25;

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

fn secs(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 60 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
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

/// The yellow run badge used by custom HTML templates: when the run started,
/// with an optional re-run button.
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
    who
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

    let movement = crate::bundle::derive_movement(run_dir, v);
    if !movement.participants.is_empty()
        && (v.rounds_run > 0
            || movement
                .participants
                .iter()
                .any(|p| p.failed.is_some() || !p.steps.is_empty()))
    {
        m.push_str(
            "\n## How the panel moved\n\n| Agent | Score | Stance | Shift |\n|---|---:|---|---|\n",
        );
        for p in &movement.participants {
            let score = match p.total_score {
                Some(sc) if (sc - sc.round()).abs() < 0.005 => format!("{sc:.0}"),
                Some(sc) => format!("{sc:.1}"),
                None => "—".to_string(),
            };
            let stance = match p.final_stance.as_str() {
                "hold" => "held",
                "revise" => "revised",
                "concede" => "conceded",
                "opened" => "opened",
                "dropped" => "dropped",
                other => other,
            };
            m.push_str(&format!(
                "| {} [{}] | {} | {} | {} |\n",
                inline(&p.display_name),
                inline(&p.label),
                score,
                stance,
                inline(&p.summary_note),
            ));
        }
    }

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

/// Renders the self-contained offline HTML report embedding the unified JSON
/// viewer and this run's bundle.
pub fn render(run_dir: &Path, v: &Verdict, elapsed_secs: Option<u64>) -> String {
    let bundle = Bundle::from_debate(run_dir, v, elapsed_secs, false);
    let local = local_data_for_debate(run_dir, &v.run);
    render_viewer(&bundle, local.as_ref())
}
