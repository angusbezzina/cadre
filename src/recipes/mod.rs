//! A recipe is one kind of artifact: the content schema agents fill, the
//! guidance they draft against, the checks it must pass, and how it is written
//! to disk. Agents only ever produce content; rendering is cadre's.

pub mod data;
pub mod doc;
pub mod epic;
pub mod files;
pub mod mock;
pub mod onepager;

use crate::config::Format;
use crate::store::CollabInputs;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where one part of the artifact came from: participant letters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ProcessSource {
    pub element: String,
    #[serde(default)]
    pub by: Vec<String>,
}

/// One draft's place in the anonymous ranking.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ProcessStanding {
    pub label: String,
    pub score: u32,
    pub rank: u32,
    pub fused: bool,
}

/// A view the lead did not take, who held it and why it lost.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ProcessOverruled {
    pub view: String,
    #[serde(default)]
    pub by: Vec<String>,
    #[serde(default)]
    pub why: String,
}

/// One proposed edit to an existing file and what became of it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ProcessEdit {
    pub id: String,
    pub by: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub why: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ProcessRounds {
    pub used: u32,
    pub max: u32,
    pub stop: String,
}

/// How a collab artifact was made: where its parts came from, how the drafts
/// ranked, the views the lead overruled, the edits that landed, the fix
/// rounds. Empty for runs made before cadre recorded it; pages then show
/// nothing of it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Process {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provenance: Vec<ProcessSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standings: Vec<ProcessStanding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overruled: Vec<ProcessOverruled>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<ProcessEdit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<ProcessRounds>,
    /// The run this one revises.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
}

impl Process {
    /// Read from a collab result.json; fields it lacks stay empty.
    pub fn from_result(r: &Value) -> Process {
        let strs = |v: &Value| -> Vec<String> {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        };
        let text = |v: &Value| v.as_str().unwrap_or("").trim().to_string();
        let list = |k: &str| r[k].as_array().cloned().unwrap_or_default();
        Process {
            provenance: list("provenance")
                .iter()
                .filter(|p| !strs(&p["labels"]).is_empty())
                .map(|p| ProcessSource {
                    element: text(&p["element"]),
                    by: strs(&p["labels"]),
                })
                .collect(),
            standings: list("standings")
                .iter()
                .map(|s| ProcessStanding {
                    label: text(&s["label"]),
                    score: s["score"].as_u64().unwrap_or(0) as u32,
                    rank: s["rank"].as_u64().unwrap_or(0) as u32,
                    fused: s["fused"].as_bool().unwrap_or(false),
                })
                .collect(),
            overruled: list("overruled")
                .iter()
                .map(|o| ProcessOverruled {
                    view: text(&o["view"]),
                    by: strs(&o["labels"]),
                    why: text(&o["why"]),
                })
                .collect(),
            edits: list("edits")
                .iter()
                .map(|e| ProcessEdit {
                    id: text(&e["id"]),
                    by: text(&e["label"]),
                    file: text(&e["file"]),
                    why: text(&e["why"]),
                    status: text(&e["status"]),
                    reason: text(&e["reason"]),
                })
                .collect(),
            rounds: r["max_rounds"].as_u64().map(|max| ProcessRounds {
                used: r["rounds_used"].as_u64().unwrap_or(0) as u32,
                max: max as u32,
                stop: text(&r["stop_reason"]),
            }),
            parent: r["parent_run"].as_str().map(String::from),
            feedback: r["feedback"].as_str().map(String::from),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.provenance.is_empty()
            && self.standings.is_empty()
            && self.overruled.is_empty()
            && self.edits.is_empty()
            && self.parent.is_none()
    }
}

/// Why the fix rounds stopped, in words.
pub fn stop_words(stop: &str) -> &'static str {
    match stop {
        "passed" => "every check passed",
        "cap" => "the round limit was reached",
        "unchanged" => "a fix changed nothing",
        "fix_failed" => "the fix failed",
        "no_rounds" => "no fix rounds were allowed",
        _ => "it finished",
    }
}

#[derive(Default)]
pub struct EmitOpts {
    pub format: Format,
    pub template: Option<PathBuf>,
    pub date: String,
    pub run: String,
    /// How long the run took, when known.
    pub elapsed_secs: Option<u64>,
    /// The participants whose drafts survived, in letter order.
    pub participants: Vec<Who>,
    /// The run's directory, for when it started; None outside a run.
    pub run_dir: Option<PathBuf>,
    /// Any checks that remained failing after the fix pass.
    pub remaining_failures: Vec<String>,
    /// How the artifact was made, for the page's provenance and dissent.
    pub process: Process,
}

impl EmitOpts {
    /// The options a finished collab run's page renders with again, from its
    /// result.json: the participants whose drafts survived, and its lead.
    pub fn for_run(
        dir: &Path,
        result: &Value,
        format: Format,
        template: Option<PathBuf>,
    ) -> EmitOpts {
        let lead = result["lead"]["label"].as_str().unwrap_or("");
        let participants: Vec<Who> = result["participants"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| !p["draft"].as_str().unwrap_or("").starts_with("failed"))
            .filter_map(|p| {
                Some(Who {
                    label: p["label"].as_str()?.to_string(),
                    agent: p["agent"].as_str()?.to_string(),
                    model: p["model"].as_str().map(String::from),
                    lead: p["label"].as_str() == Some(lead),
                })
            })
            .collect();
        let remaining_failures: Vec<String> = result["remaining_failures"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        EmitOpts {
            format,
            template,
            date: crate::report::run_when(dir)
                .map(|w| w.long)
                .unwrap_or_else(crate::util::long_date),
            run: result["run"].as_str().unwrap_or("").to_string(),
            elapsed_secs: None,
            participants,
            run_dir: Some(dir.to_path_buf()),
            remaining_failures,
            process: Process::from_result(result),
        }
    }

    /// The name a participant letter shows as on the page.
    pub fn name_of(&self, letter: &str) -> String {
        let l = letter.trim();
        self.participants
            .iter()
            .find(|w| w.label == l)
            .map(display_name)
            .unwrap_or_else(|| format!("participant {l}"))
    }

    fn names_of(&self, letters: &[String]) -> String {
        letters
            .iter()
            .map(|l| self.name_of(l))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The page's "How it was made" section in Markdown, or empty for a run
    /// that recorded none of it.
    pub fn process_md(&self) -> String {
        use crate::md::inline;
        let p = &self.process;
        if p.is_empty() {
            return String::new();
        }
        let mut s = String::from("\n## How it was made\n\n");
        if let Some(parent) = &p.parent {
            s.push_str(&format!("- A revision of run {}", inline(parent)));
            if let Some(f) = p.feedback.as_deref().filter(|f| !f.trim().is_empty()) {
                s.push_str(&format!(", for this feedback: {}", inline(f)));
            }
            s.push_str(".\n");
        }
        if !p.standings.is_empty() {
            let ranked: Vec<String> = p
                .standings
                .iter()
                .map(|st| {
                    format!(
                        "{} ({} point{})",
                        self.name_of(&st.label),
                        st.score,
                        if st.score == 1 { "" } else { "s" }
                    )
                })
                .collect();
            let fused: Vec<String> = p
                .standings
                .iter()
                .filter(|st| st.fused)
                .map(|st| self.name_of(&st.label))
                .collect();
            s.push_str(&format!(
                "- Drafts ranked anonymously by the other agents: {}. The lead merged {}.\n",
                inline(&ranked.join(", ")),
                inline(&fused.join(", "))
            ));
        }
        if let Some(r) = &p.rounds {
            if r.used > 0 {
                s.push_str(&format!(
                    "- Fix rounds: {} of at most {}; stopped because {}.\n",
                    r.used,
                    r.max,
                    stop_words(&r.stop)
                ));
            }
        }
        if !p.provenance.is_empty() {
            s.push_str("\n### Where it came from\n\n");
            for src in &p.provenance {
                s.push_str(&format!(
                    "- {}: {}\n",
                    inline(&src.element),
                    inline(&self.names_of(&src.by))
                ));
            }
        }
        if !p.overruled.is_empty() {
            s.push_str("\n### Overruled by the lead\n\n");
            for o in &p.overruled {
                let who = if o.by.is_empty() {
                    String::new()
                } else {
                    format!("**{}:** ", inline(&self.names_of(&o.by)))
                };
                s.push_str(&format!("- {who}{} {}\n", inline(&o.view), inline(&o.why)));
            }
        }
        if !p.edits.is_empty() {
            s.push_str("\n### Edits\n\n");
            for e in &p.edits {
                let file = if e.file.is_empty() {
                    String::new()
                } else {
                    format!(" to `{}`", e.file.replace('`', "'"))
                };
                let reason = if e.reason.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", inline(&e.reason))
                };
                s.push_str(&format!(
                    "- {} {}{file}, by {}: {}{reason}\n",
                    edit_status_word(&e.status),
                    inline(&e.id),
                    inline(&self.name_of(&e.by)),
                    inline(&e.why),
                ));
            }
        }
        s
    }

    /// The same section as HTML, for user templates' `{{process}}` slot.
    pub fn process_html(&self) -> String {
        use crate::util::{html_escape, inline_html};
        let p = &self.process;
        if p.is_empty() {
            return String::new();
        }
        let mut s = String::from("<details class=\"panel-notes process\" id=\"process\"><summary>How it was made</summary>");
        if let Some(parent) = &p.parent {
            s.push_str(&format!("<p>A revision of run {}", html_escape(parent)));
            if let Some(f) = p.feedback.as_deref().filter(|f| !f.trim().is_empty()) {
                s.push_str(&format!(", for this feedback: {}", inline_html(f.trim())));
            }
            s.push_str(".</p>");
        }
        if !p.standings.is_empty() {
            s.push_str("<h3>Ranking</h3><ol class=\"standings\">");
            for st in &p.standings {
                s.push_str(&format!(
                    "<li>{} <span class=\"score\">{} point{}</span>{}</li>",
                    html_escape(&self.name_of(&st.label)),
                    st.score,
                    if st.score == 1 { "" } else { "s" },
                    if st.fused {
                        " <span class=\"fused\">merged</span>"
                    } else {
                        ""
                    }
                ));
            }
            s.push_str("</ol>");
        }
        if !p.provenance.is_empty() {
            s.push_str("<h3>Where it came from</h3><ul>");
            for src in &p.provenance {
                s.push_str(&format!(
                    "<li>{}: {}</li>",
                    inline_html(&src.element),
                    html_escape(&self.names_of(&src.by))
                ));
            }
            s.push_str("</ul>");
        }
        if !p.overruled.is_empty() {
            s.push_str("<h3>Overruled by the lead</h3><ul>");
            for o in &p.overruled {
                s.push_str(&format!(
                    "<li><strong>{}</strong> {} {}</li>",
                    html_escape(&self.names_of(&o.by)),
                    inline_html(&o.view),
                    inline_html(&o.why)
                ));
            }
            s.push_str("</ul>");
        }
        if !p.edits.is_empty() {
            s.push_str("<h3>Edits</h3><ul>");
            for e in &p.edits {
                s.push_str(&format!(
                    "<li>{} {} by {}: {}{}</li>",
                    edit_status_word(&e.status),
                    html_escape(&e.id),
                    html_escape(&self.name_of(&e.by)),
                    inline_html(&e.why),
                    if e.reason.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", inline_html(&e.reason))
                    }
                ));
            }
            s.push_str("</ul>");
        }
        s.push_str("</details>");
        s
    }

    /// Markdown section listing unresolved check failures, or empty when all passed.
    pub fn unresolved_checks_md(&self) -> String {
        if self.remaining_failures.is_empty() {
            return String::new();
        }
        let mut s = String::from("\n## Unresolved check failures\n\n");
        for f in &self.remaining_failures {
            s.push_str(&format!("- {}\n", crate::md::inline(f)));
        }
        s
    }

    /// HTML warning callout listing unresolved check failures, or empty when all passed.
    pub fn unresolved_checks_html(&self) -> String {
        if self.remaining_failures.is_empty() {
            return String::new();
        }
        let items: String = self
            .remaining_failures
            .iter()
            .map(|f| format!("<li>{}</li>", crate::util::inline_html(f.trim())))
            .collect();
        format!(
            "<section class=\"checks-warning\" id=\"checks-warning\" role=\"alert\"><h2>Unresolved check failures</h2><ul>{items}</ul></section>"
        )
    }

    /// The run's link, once `cadre share` has made one.
    pub fn link(&self) -> Option<String> {
        crate::share::link(self.run_dir.as_deref())
    }

    /// The Markdown's last line: the run, its date, its agents and its link.
    pub fn md_footer(&self) -> String {
        crate::share::md_footer(
            &self.run,
            &self.date,
            &self.participants,
            self.link().as_deref(),
        )
    }

    /// The Share menu for a page with this title and Markdown.
    pub fn share_html(&self, title: &str, md: &str) -> String {
        crate::share::menu_html(title, &self.run, md, self.link().as_deref())
    }

    /// The `{{print}}` slot: the PDF's name and the printed footer.
    pub fn print_head(&self, title: &str) -> String {
        let mut footer = vec![title.to_string()];
        if !self.run.is_empty() {
            footer.push(format!("cadre run {}", self.run));
        }
        if !self.date.is_empty() {
            footer.push(self.date.clone());
        }
        crate::share::print_head(title, &self.run, &footer.join(" · "))
    }
}

fn edit_status_word(status: &str) -> &'static str {
    match status {
        "applied" => "Applied",
        "rejected" => "Rejected",
        "conflict" => "Conflict:",
        _ => "Could not apply",
    }
}

/// The re-run dialog a page carries in its `{{rerun}}` slot.
const RERUN: &str = include_str!("../../templates/rerun.html");

/// What the re-run dialog starts from: the run's agents, lead and folder
/// access, read from its run.json. None outside a collab run.
fn rerun_data(opts: &EmitOpts) -> Option<serde_json::Value> {
    let dir = opts.run_dir.as_deref()?;
    let run: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("run.json")).ok()?).ok()?;
    match serde_json::from_value(run["inputs"].clone()).ok()? {
        crate::store::RunInputs::Collab(i) => Some(serde_json::json!({
            "run": opts.run,
            "agents": i.agents,
            "lead": i.lead,
            "grounded": i.grounded,
        })),
        crate::store::RunInputs::Debate(_) | crate::store::RunInputs::Critique(_) => None,
    }
}

/// The brief the run was given, read from its run.json. None outside a
/// collab run.
fn run_brief(opts: &EmitOpts) -> Option<String> {
    let dir = opts.run_dir.as_deref()?;
    let run: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("run.json")).ok()?).ok()?;
    run["inputs"]["brief"]
        .as_str()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(String::from)
}

/// The brief as asked, behind a disclosure under the page's one-line
/// question; nothing outside a run. Its lines keep their breaks, and a
/// Markdown heading shows as a bold line.
pub fn full_question_html(opts: &EmitOpts) -> String {
    let Some(brief) = run_brief(opts) else {
        return String::new();
    };
    let body: Vec<String> = brief
        .lines()
        .map(|l| match l.trim_start().strip_prefix('#') {
            Some(h) => format!(
                "<strong>{}</strong>",
                crate::util::inline_html(h.trim_start_matches('#').trim())
            ),
            None => crate::util::inline_html(l),
        })
        .collect();
    format!(
        "<details class=\"full-question\"><summary><span class=\"when-closed\">Show the full brief</span><span class=\"when-open\">Hide the full brief</span></summary><p class=\"question\">{}</p></details>",
        body.join("\n")
    )
}

/// The run badge for a page, with its re-run button when the run can be
/// re-run; nothing outside a run.
pub fn badge(opts: &EmitOpts) -> String {
    if opts.run.is_empty() {
        return String::new();
    }
    let when = opts.run_dir.as_deref().and_then(crate::report::run_when);
    let rerun = rerun_data(opts).is_some();
    crate::report::badge(&opts.run, when.as_ref(), opts.elapsed_secs, rerun)
}

/// The re-run dialog with the run's settings, or nothing when there are none.
pub fn rerun_html(opts: &EmitOpts) -> String {
    match rerun_data(opts) {
        // Inside a <script> element, "</" would end it early.
        Some(d) => RERUN.replace("{{run_data}}", &d.to_string().replace('<', "\\u003c")),
        None => String::new(),
    }
}

/// A row of overlapping agent avatars, each naming its agent on hover or
/// focus and always to screen readers. Items are (colour slot, name, tip).
pub fn faces(items: &[(usize, String, String)], label: &str) -> String {
    let lis: String = items
        .iter()
        .map(|(n, name, tip)| {
            format!(
                "<li class=\"face\" data-agent=\"{n}\" tabindex=\"0\">{}<span class=\"tip\">{}</span></li>",
                crate::icons::html(name),
                crate::util::html_escape(tip)
            )
        })
        .collect();
    format!(
        "<ul class=\"faces\" aria-label=\"{}\">{lis}</ul>",
        crate::util::html_escape(label)
    )
}

#[derive(Clone, Debug)]
pub struct Who {
    pub label: String,
    pub agent: String,
    pub model: Option<String>,
    pub lead: bool,
}

/// The wall's stamp: the run, how long it took and the date, in tabular figures.
pub fn stamp(opts: &EmitOpts) -> String {
    let mut parts = Vec::new();
    if !opts.run.is_empty() {
        parts.push(format!("cadre run {}", opts.run));
    }
    if let Some(s) = opts.elapsed_secs {
        parts.push(if s >= 60 {
            format!("{} min {} s", s / 60, s % 60)
        } else {
            format!("{s} s")
        });
    }
    if !opts.date.is_empty() {
        parts.push(opts.date.clone());
    }
    // Each part stays on one line; only the separators break.
    parts
        .iter()
        .map(|p| p.replace(' ', "\u{a0}"))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The agent's name without the model it already shows separately.
pub fn display_name(w: &Who) -> String {
    w.model
        .as_deref()
        .and_then(|m| w.agent.strip_suffix(&format!(":{m}")))
        .unwrap_or(&w.agent)
        .to_string()
}

/// The model beside an agent's name. An agent whose output and settings never
/// say which model answered ran on its own default, and the page says so
/// rather than leave a gap.
pub fn model_html(w: &Who) -> String {
    match w.model.as_deref() {
        Some(m) if display_name(w).ends_with(m) => String::new(),
        Some(m) => format!(
            " <span class=\"model\">({})</span>",
            crate::util::html_escape(m)
        ),
        None => " <span class=\"model\" title=\"The agent did not report which model answered\">(default model)</span>".into(),
    }
}

/// The page's row of agents: the lead first, its logo badged with a crown
/// that says "Lead" on hover or focus, then the rest in panel order. Each keeps its
/// panel colour.
pub fn agents_row(people: &[Who]) -> String {
    if people.is_empty() {
        return String::new();
    }
    let mut order: Vec<(usize, &Who)> = people.iter().enumerate().collect();
    order.sort_by_key(|(_, w)| !w.lead);
    let mut s = String::from("<ul class=\"agents\">");
    for (i, w) in order {
        let name = display_name(w);
        let icon = crate::icons::html(&name);
        // The lead's logo wears a crown in a bubble at its top right.
        let icon = if w.lead {
            format!(
                "<span class=\"lead-icon\">{icon}<span class=\"lead-mark\" tabindex=\"0\" aria-label=\"Lead\">{}<span class=\"tip\" aria-hidden=\"true\">Lead</span></span></span>",
                crate::icons::CROWN
            )
        } else {
            icon
        };
        s.push_str(&format!(
            "<li data-agent=\"{}\">{icon}<span class=\"name\">{}</span>{}</li>",
            i % 6 + 1,
            crate::util::html_escape(&name),
            model_html(w),
        ));
    }
    s.push_str("</ul>");
    s
}

pub trait Recipe: Sync {
    fn name(&self) -> &'static str;
    /// What is being made, as a noun phrase ("a spike one-pager").
    fn describe(&self) -> &'static str;
    fn describe_for(&self, _brief: &str, _mode: Option<onepager::OnePagerMode>) -> &'static str {
        self.describe()
    }
    fn guidance(&self) -> &'static str;
    fn guidance_for(&self, _brief: &str, _mode: Option<onepager::OnePagerMode>) -> &'static str {
        self.guidance()
    }
    /// Extra instructions added during synthesis (e.g. preserving verbatim copy).
    fn synthesis_rules(&self, _brief: &str, _mode: Option<onepager::OnePagerMode>) -> &'static str {
        ""
    }
    fn schema(&self) -> Value;
    fn schema_for(&self, _brief: &str, _mode: Option<onepager::OnePagerMode>) -> Value {
        self.schema()
    }
    /// Shape check: the content deserialises into the recipe's type.
    fn validate(&self, v: &Value) -> Result<Value, String>;
    /// Rule checks cadre runs itself; each failure is one sentence.
    fn machine_checks(&self, v: &Value) -> Vec<String>;
    /// Checks the reviewing agents judge.
    fn agent_checks(&self) -> Vec<&'static str>;
    fn agent_checks_for(
        &self,
        _v: &Value,
        _brief: &str,
        _mode: Option<onepager::OnePagerMode>,
    ) -> Vec<&'static str> {
        self.agent_checks()
    }
    fn present(&self, v: &Value) -> String {
        serde_json::to_string_pretty(v).unwrap_or_default()
    }
    fn emit(&self, v: &Value, dir: &Path, opts: &EmitOpts) -> Result<Vec<PathBuf>>;
    /// The page's title, for its file name and the Share menu.
    fn title(&self, v: &Value) -> String {
        v["title"].as_str().unwrap_or("").trim().to_string()
    }
    /// The artifact as Markdown, when it is a page.
    fn markdown(&self, _v: &Value, _opts: &EmitOpts) -> Option<String> {
        None
    }
    /// The artifact as its HTML page (the built-in template, or the one in
    /// `opts`), when it is a page.
    fn html(&self, _v: &Value, _opts: &EmitOpts) -> Result<Option<String>> {
        Ok(None)
    }
    /// Whether agents can start from existing files (`--from`): they then
    /// propose edits, and the content is built from the edited files.
    fn edits_files(&self) -> bool {
        false
    }
    /// The content for files that were edited (`--from`): `files` holds every
    /// file after the edits, `sources` the names of the files given, and
    /// `by`/`why` the letters and reasons behind each changed file.
    fn content_from_files(
        &self,
        _files: &BTreeMap<String, String>,
        _sources: &[String],
        _by: &BTreeMap<String, Vec<String>>,
        _why: &BTreeMap<String, Vec<String>>,
        _title: &str,
    ) -> Value {
        Value::Null
    }
    /// Copies what `emit` wrote into `dest` (`--out`), keeping each file's
    /// path under the run's out/, never writing over a file in `protect`.
    fn deliver(
        &self,
        _v: &Value,
        files: &[PathBuf],
        out_dir: &Path,
        dest: &Path,
        protect: &[PathBuf],
    ) -> Result<Vec<PathBuf>> {
        let mut copied = Vec::new();
        for f in files {
            let rel = f
                .strip_prefix(out_dir)
                .map(|r| r.to_string_lossy().to_string())
                .unwrap_or_else(|_| {
                    f.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                });
            let text = std::fs::read_to_string(f)?;
            let to = crate::edits::write_under(dest, &rel, &text, protect)
                .map_err(|e| crate::exit::exit(crate::exit::USAGE, e))?;
            copied.push(to);
        }
        Ok(copied)
    }
    /// The page's file name without its extension (`doc` for doc.html).
    fn stem(&self) -> String {
        self.name().to_string()
    }
}

/// A built-in recipe by name.
pub fn get(name: &str) -> Option<&'static dyn Recipe> {
    match name {
        "doc" => Some(&doc::DOC),
        "onepager" | "spike" => Some(&onepager::OnePagerRecipe),
        "mock" => Some(&mock::MockRecipe),
        "epic" => Some(&epic::EpicRecipe),
        "files" => Some(&files::FilesRecipe),
        _ => None,
    }
}

/// The recipe a run uses: its own copy of a user recipe, else a built-in.
pub fn for_inputs(inp: &CollabInputs) -> Option<&'static dyn Recipe> {
    match &inp.custom {
        Some(def) => Some(def.leak()),
        None => get(&inp.recipe),
    }
}

/// The recipe of a finished run, read from its run.json when it is a user
/// recipe.
pub fn for_run(dir: &Path, name: &str) -> Option<&'static dyn Recipe> {
    if let Some(r) = get(name) {
        return Some(r);
    }
    let run: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("run.json")).ok()?).ok()?;
    match serde_json::from_value(run["inputs"].clone()).ok()? {
        crate::store::RunInputs::Collab(i) => for_inputs(&i),
        crate::store::RunInputs::Debate(_) | crate::store::RunInputs::Critique(_) => None,
    }
}

/// The built-in HTML template a recipe renders into, if it has one.
pub fn builtin_template(recipe: &str) -> Option<&'static str> {
    match recipe {
        "onepager" | "doc" => Some(onepager::TEMPLATE),
        "mock" => Some(mock::TEMPLATE),
        _ => None,
    }
}

/// Whether a user template has the slots the recipe needs. Documents (doc
/// and user recipes) use the one-pager's slots.
pub fn check_template(recipe: &str, text: &str) -> Result<(), String> {
    match recipe {
        "onepager" | "doc" => onepager::check_template(text),
        "mock" => mock::check_template(text),
        "epic" | "files" => Err(format!("{recipe} has no HTML template")),
        _ => onepager::check_template(text),
    }
}

pub const TEMPLATES: [&str; 2] = ["onepager", "mock"];

pub const NAMES: [&str; 5] = ["doc", "onepager", "mock", "epic", "files"];

/// Words a user recipe may not be named: the built-ins and `revise`.
pub const RESERVED: [&str; 7] = [
    "doc", "onepager", "spike", "mock", "epic", "files", "revise",
];
