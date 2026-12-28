//! A single reading order for the terminal, Markdown and the offline viewer.
//! Only this projection is exported. In particular, a brief can itself be the
//! entire subject, and diagnostics can contain raw vendor responses.
use super::*;
use crate::bundle::{self, Bundle, LocalData};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Page {
    pub length: Length,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subject: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub recommendation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rationale: String,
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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    reference: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    issue: Option<Box<Issue>>,
}

// Keep the plain text and notes readable by older bundle viewers. The HTML
// viewer can place each field without parsing labels or matching parallel lists.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Issue {
    id: String,
    headline: String,
    severity: String,
    confidence: String,
    support: usize,
    disputed: usize,
    earlier: usize,
    refinements: usize,
    impact: String,
    dissent: String,
    evidence: String,
    findings: Vec<String>,
    actions: Vec<Action>,
}

enum Position {
    Earlier,
    Refined,
    Uncertain,
}

fn unconfirmed(t: &Takeaway, findings: &[Finding], label: &str) -> Position {
    let mut earlier = false;
    let mut refined = false;
    for f in findings.iter().filter(|f| t.findings.contains(&f.id)) {
        if let Some(vote) = f.responses.iter().rev().find(|v| v.label == label) {
            if f.superseded(vote) {
                earlier = true;
            } else if vote.stance == "refine" {
                refined = true;
            } else {
                return Position::Uncertain;
            }
        }
    }
    if refined {
        Position::Refined
    } else if earlier {
        Position::Earlier
    } else {
        Position::Uncertain
    }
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
            item.reference.clone_from(&t.id);
            item.note("Findings —", &t.findings.join(", "));
            let a = &t.agreement;
            for (label, people) in [
                ("Supported by", &a.supporters),
                ("Disputed by", &a.dissenters),
                ("No response —", &a.missing),
            ] {
                item.note(label, &people.join(", "));
            }
            for label in &a.uncertain {
                let reason = match unconfirmed(t, &r.findings, label) {
                    Position::Earlier => "Reviewed an earlier version —",
                    Position::Refined => "Suggested refinements —",
                    Position::Uncertain => "Uncertain —",
                };
                item.note(reason, label);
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
            item.reference.clone_from(&f.id);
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

        let mut takeaways = vec![];
        let mut others = vec![];
        for (i, t) in report.takeaways.iter().enumerate() {
            let a = &t.agreement;
            let mut item = Item::new(&t.point);
            let actions: Vec<_> = report
                .actions
                .iter()
                .filter(|action| action.takeaway == t.id)
                .cloned()
                .collect();
            let mut earlier = 0;
            let mut refinements = 0;
            for label in &a.uncertain {
                match unconfirmed(t, &r.findings, label) {
                    Position::Earlier => earlier += 1,
                    Position::Refined => refinements += 1,
                    _ => (),
                }
            }
            item.notes.push(format!(
                "{} impact · {} confidence · {} (support from {} of {} reviewers)",
                t.severity,
                t.confidence,
                a.status,
                a.supporters.len(),
                r.participants.len()
            ));
            item.note("Why it matters —", &t.impact);
            for action in &actions {
                item.note("Change —", &action.change);
                item.note("Verify —", &action.verify);
            }
            item.note("Caveat —", &t.dissent);
            item.note("Evidence —", &t.evidence);
            item.issue = Some(Box::new(Issue {
                id: t.id.clone(),
                headline: t.headline.clone(),
                severity: t.severity.clone(),
                confidence: t.confidence.clone(),
                support: a.supporters.len(),
                disputed: a.dissenters.len(),
                earlier,
                refinements,
                impact: t.impact.clone(),
                dissent: t.dissent.clone(),
                evidence: t.evidence.clone(),
                findings: t.findings.clone(),
                actions,
            }));
            if !short
                || i == 0
                || matches!(t.severity.as_str(), "critical" | "high")
                || !t.dissent.is_empty()
                || !a.dissenters.is_empty()
            {
                takeaways.push(item);
            } else {
                others.push(item);
            }
        }
        section(&mut sections, "Key takeaways", true, takeaways);
        section(&mut more, "Other takeaways", true, others);
        // Failed checks can leave an orphaned action. Preserve it without
        // silently attributing it to a different issue.
        let changes = report
            .actions
            .iter()
            .filter(|a| !report.takeaways.iter().any(|t| t.id == a.takeaway))
            .map(|a| {
                let mut item = Item::new(format!("{} · {}", a.takeaway, a.change));
                item.note("Verify —", &a.verify);
                item
            })
            .collect();
        section(&mut sections, "Unlinked changes", false, changes);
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
        let mut subjects = r.sources.iter().filter(|s| !s.context);
        let subject = match (subjects.next(), subjects.next()) {
            (Some(s), None) if !matches!(s.name.as_str(), "stdin" | "inline") => Path::new(&s.name)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            _ => String::new(),
        };
        Self {
            length,
            subject,
            recommendation: report.recommendation.clone(),
            rationale: report.rationale.clone(),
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
        scrub(&mut page.subject);
        scrub(&mut page.recommendation);
        scrub(&mut page.rationale);
        scrub(&mut page.assessment);
        failures.iter_mut().for_each(&scrub);
        for sec in page.sections.iter_mut().chain(&mut page.history) {
            for item in &mut sec.items {
                scrub(&mut item.text);
                scrub(&mut item.reference);
                item.notes.iter_mut().for_each(&scrub);
                if let Some(i) = &mut item.issue {
                    for field in [
                        &mut i.id,
                        &mut i.headline,
                        &mut i.severity,
                        &mut i.confidence,
                        &mut i.impact,
                        &mut i.dissent,
                        &mut i.evidence,
                    ] {
                        scrub(field);
                    }
                    i.findings.iter_mut().for_each(&scrub);
                    for a in &mut i.actions {
                        scrub(&mut a.takeaway);
                        scrub(&mut a.change);
                        scrub(&mut a.verify);
                    }
                }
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
        if !self.recommendation.trim().is_empty() {
            out.push_str(&format!(
                "\n{heading}What to change first\n\n{}\n",
                line(&self.recommendation)
            ));
            if !self.rationale.trim().is_empty() {
                out.push_str(&format!("\n{}\n", line(&self.rationale)));
            }
        }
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
