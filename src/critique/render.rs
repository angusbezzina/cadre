//! A single reading order for the terminal, Markdown and the offline viewer.
//! Only this projection is exported. In particular, a brief can itself be the
//! entire subject, and diagnostics can contain raw vendor responses.
use super::*;
use crate::bundle::{self, Bundle, LocalData};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Page {
    pub length: Length,
    pub assessment: String,
    pub sections: Vec<Section>,
    pub history: Vec<Section>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Section {
    title: String,
    numbered: bool,
    items: Vec<Item>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Item {
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
}

impl Item {
    fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Default::default()
        }
    }

    fn note(&mut self, label: &str, value: &str) {
        if !value.trim().is_empty() {
            self.notes.push(format!("{label} {value}"));
        }
    }
}

fn section(dest: &mut Vec<Section>, title: &str, numbered: bool, items: Vec<Item>) {
    if !items.is_empty() {
        dest.push(Section {
            title: title.into(),
            numbered,
            items,
        });
    }
}

fn observation(item: &mut Item, o: &Observation) {
    let anchor = [o.source.as_str(), &o.location, &o.evidence]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    item.notes.push(format!(
        "{} · {} impact · {} confidence · {}",
        o.kind, o.severity, o.confidence, o.basis
    ));
    item.note("Evidence —", &anchor);
    item.note("Impact —", &o.impact);
    item.note("Suggested change —", &o.change);
}

fn history(r: &CritiqueResult) -> Vec<Section> {
    let mut history = vec![];
    let mut scope = vec![Item::new(format!("Criteria — {}", r.criteria.join(", ")))];
    if let Some(run) = &r.source_run {
        scope.push(Item::new(format!("Reviewed run {run}")));
    }
    for source in &r.sources {
        let role = if source.context { "context" } else { "subject" };
        let limit = if source.truncated { ", truncated" } else { "" };
        scope.push(Item::new(format!(
            "{} · {} ({role}{limit})",
            source.id, source.name
        )));
    }
    scope.push(Item::new(format!(
        "{} of {} challenge rounds · {}",
        r.rounds_used,
        r.max_rounds,
        r.stop_reason.replace('_', " ")
    )));
    for p in &r.participants {
        let mut item = Item::new(format!("{} · {}", p.label, p.agent));
        if r.lead == p.agent {
            item.text.push_str(" · lead");
        }
        if p.failed.is_some() {
            item.text.push_str(" · review unavailable");
        }
        scope.push(item);
    }
    section(&mut history, "Review scope and participants", false, scope);
    let support = r
        .report
        .takeaways
        .iter()
        .map(|t| {
            let mut item = Item::new(format!("{} · {}", t.id, t.point));
            item.note("Findings —", &t.findings.join(", "));
            let a = &t.agreement;
            for (label, people) in [
                ("Supported by", &a.supporters),
                ("Disputed by", &a.dissenters),
                ("Uncertain —", &a.uncertain),
                ("No response —", &a.missing),
            ] {
                item.note(label, &people.join(", "));
            }
            item
        })
        .collect();
    section(&mut history, "Support and dissent", false, support);
    let findings = r
        .findings
        .iter()
        .map(|f| {
            let mut item = Item::new(format!("{} · {} — {}", f.id, f.label, f.original.point));
            observation(&mut item, &f.original);
            for reply in &f.responses {
                item.notes.push(format!(
                    "Round {} · {} · {} — {}",
                    reply.round, reply.label, reply.stance, reply.reason
                ));
                if let Some(rev) = &reply.revision {
                    item.note("Revision —", &rev.point);
                    observation(&mut item, rev);
                }
            }
            for d in r.report.dispositions.iter().filter(|d| d.finding == f.id) {
                item.notes
                    .push(format!("Outcome · {} — {}", d.outcome, d.reason));
            }
            item
        })
        .collect();
    section(&mut history, "Findings and responses", false, findings);
    let mut checks: Vec<_> = r
        .checks
        .iter()
        .map(|check| {
            let status = if check.failures.is_empty() {
                "passed"
            } else {
                "failed"
            };
            let mut item = Item::new(format!("Check {} · {} · {status}", check.attempt, check.by));
            item.notes.clone_from(&check.failures);
            item
        })
        .collect();
    checks.push(Item::new(format!(
        "Revisions — {} · {}",
        r.revisions,
        r.check_stop_reason.replace('_', " ")
    )));
    section(&mut history, "Report checks", false, checks);
    history
}

impl Page {
    fn new(r: &CritiqueResult, length: Length) -> Self {
        let report = &r.report;
        let short = length == Length::Short;
        let mut sections = vec![];
        let mut more = vec![];
        section(
            if short { &mut more } else { &mut sections },
            "What works",
            false,
            report.strengths.iter().map(Item::new).collect(),
        );

        let mut visible = vec![];
        let mut takeaways = vec![];
        let mut others = vec![];
        for (i, t) in report.takeaways.iter().enumerate() {
            let a = &t.agreement;
            let mut item = Item::new(format!("{} · {}", t.id, t.point));
            item.notes.push(format!(
                "{} impact · {} confidence · {} (support from {} of {} reviewers)",
                t.severity,
                t.confidence,
                a.status,
                a.supporters.len(),
                r.participants.len()
            ));
            item.note("Why it matters —", &t.impact);
            item.note("Evidence —", &t.evidence);
            item.note("Dissent —", &t.dissent);
            if !short
                || i == 0
                || matches!(t.severity.as_str(), "critical" | "high")
                || !t.dissent.is_empty()
                || !a.dissenters.is_empty()
            {
                visible.push(t.id.as_str());
                takeaways.push(item);
            } else {
                others.push(item);
            }
        }
        section(&mut sections, "Key takeaways", false, takeaways);
        section(&mut more, "Other takeaways", false, others);
        let mut changes = vec![];
        let mut others = vec![];
        for a in &report.actions {
            let mut item = Item::new(format!("{} · {}", a.takeaway, a.change));
            item.note("Verify —", &a.verify);
            if short && !visible.contains(&a.takeaway.as_str()) && !changes.is_empty() {
                others.push(item);
            } else {
                changes.push(item);
            }
        }
        section(&mut sections, "Recommended changes", false, changes);
        section(&mut more, "Other changes", false, others);
        let questions = report
            .questions
            .iter()
            .map(|q| {
                let mut item = Item::new(&q.question);
                item.note("To decide —", &q.resolve);
                item
            })
            .collect();
        section(&mut sections, "Open questions", false, questions);
        let steps = report.next_steps.iter().map(Item::new).collect();
        section(
            if short { &mut more } else { &mut sections },
            "Next steps",
            true,
            steps,
        );
        let coverage = r.coverage.iter().map(Item::new).collect();
        section(&mut sections, "Review limits", false, coverage);
        more.extend(history(r));
        Self {
            length,
            assessment: report.assessment.clone(),
            sections,
            history: more,
        }
    }

    // Share/download never receives the raw run or turns. Also remove paths
    // that a reviewer may have quoted back to us inside the report itself.
    pub fn public(r: &CritiqueResult, inp: &CritiqueInputs, length: Length) -> (Self, Vec<String>) {
        let mut page = Self::new(r, length);
        let mut failures = r.remaining_failures.clone();
        let scrub = scrubber(r, inp);
        scrub(&mut page.assessment);
        failures.iter_mut().for_each(&scrub);
        for sec in page.sections.iter_mut().chain(&mut page.history) {
            for item in &mut sec.items {
                scrub(&mut item.text);
                item.notes.iter_mut().for_each(&scrub);
            }
        }
        (page, failures)
    }

    pub fn text(&self, title: &str, failures: &[String], md: bool) -> String {
        let line = |s: &str| {
            let s = s
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace(char::is_control, "");
            if md {
                // An evidence excerpt may contain code, links, images or raw HTML.
                crate::md::inline(
                    &s.replace('\\', "\\\\")
                        .replace('[', "\\[")
                        .replace('<', "&lt;"),
                )
            } else {
                s
            }
        };
        let heading = if md { "## " } else { "" };
        let mut out = format!("{}{}\n", if md { "# " } else { "" }, title);
        if !failures.is_empty() {
            out.push_str(&format!("\n{heading}Unresolved check failures\n\n"));
            for failure in failures {
                out.push_str(&format!("- {}\n", line(failure)));
            }
        }
        out.push_str(&format!(
            "\n{heading}Overall assessment\n\n{}\n",
            line(&self.assessment)
        ));
        let mut sections = self.sections.iter().collect::<Vec<_>>();
        if self.length == Length::Full {
            sections.extend(&self.history);
        }
        for sec in sections {
            out.push_str(&format!("\n{heading}{}\n\n", sec.title));
            for (index, item) in sec.items.iter().enumerate() {
                let bullet = if sec.numbered {
                    format!("{}. ", index + 1)
                } else {
                    "- ".into()
                };
                out.push_str(&format!("{bullet}{}\n", line(&item.text)));
                for note in &item.notes {
                    out.push_str(&format!("{}- {}\n", " ".repeat(bullet.len()), line(note)));
                }
            }
        }
        out
    }
}

/// Apply the same path policy to excerpts, warnings and agent/model names.
/// Longest first preserves the filename of a source within the workspace.
pub fn scrubber(r: &CritiqueResult, inp: &CritiqueInputs) -> impl Fn(&mut String) {
    let mut paths = vec![
        (inp.cwd.clone(), "[workspace]".to_owned()),
        (PathBuf::from(&r.run_dir), "[run]".to_owned()),
    ];
    for p in &inp.source_paths {
        if let Some(name) = p.file_name() {
            paths.push((p.clone(), name.to_string_lossy().into_owned()));
        }
    }
    paths.retain(|(p, _)| p.is_absolute() && p.parent().is_some());
    paths.sort_by_key(|(p, _)| std::cmp::Reverse(p.as_os_str().len()));
    move |text| {
        for (path, to) in &paths {
            let from = path.to_string_lossy();
            let mut start = 0;
            while let Some(offset) = text[start..].find(from.as_ref()) {
                let at = start + offset;
                let end = at + from.len();
                // A directory named /example must not change https://example.org.
                if text[..at].ends_with(":/") {
                    start = end;
                    continue;
                }
                text.replace_range(at..end, to);
                start = at + to.len();
            }
        }
    }
}

pub fn title(r: &CritiqueResult) -> String {
    format!("{:?} critique", r.review_type)
}

pub fn terminal(r: &CritiqueResult, length: Length) -> String {
    let mut out = Page::new(r, length).text(&title(r), &r.remaining_failures, false);
    for path in &r.files {
        out.push_str(&format!(
            "\nReport · {}\n",
            path.replace(char::is_control, "")
        ));
    }
    out
}

pub fn markdown(r: &CritiqueResult, inp: &CritiqueInputs, length: Length) -> String {
    let (page, failures) = Page::public(r, inp, length);
    page.text(&title(r), &failures, true)
}

pub fn html(r: &CritiqueResult, inp: &CritiqueInputs, length: Length) -> anyhow::Result<String> {
    let bundle = Bundle::from_critique(r, inp, Path::new(&r.run_dir), length, false);
    let local = LocalData::Critique {
        run: r.run.clone(),
        agents: inp.agents.clone(),
        lead: inp.lead.clone(),
        rounds: inp.rounds,
        grounded: inp.grounded,
        length: inp.length,
    };
    Ok(bundle::render_viewer(&bundle, Some(&local)))
}
