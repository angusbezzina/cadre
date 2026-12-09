//! A recipe is one kind of artifact: the content schema agents fill, the
//! guidance they draft against, the checks it must pass, and how it is written
//! to disk. Agents only ever produce content; rendering is cadre's.

pub mod epic;
pub mod mock;
pub mod onepager;

use crate::config::Format;
use anyhow::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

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
        }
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
        crate::store::RunInputs::Debate(_) => None,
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
}

pub fn get(name: &str) -> Option<&'static dyn Recipe> {
    match name {
        "onepager" | "spike" => Some(&onepager::OnePagerRecipe),
        "mock" => Some(&mock::MockRecipe),
        "epic" => Some(&epic::EpicRecipe),
        _ => None,
    }
}

/// The built-in HTML template a recipe renders into, if it has one.
pub fn builtin_template(recipe: &str) -> Option<&'static str> {
    match recipe {
        "onepager" => Some(onepager::TEMPLATE),
        "mock" => Some(mock::TEMPLATE),
        _ => None,
    }
}

/// Whether a user template has the slots the recipe needs.
pub fn check_template(recipe: &str, text: &str) -> Result<(), String> {
    match recipe {
        "onepager" => onepager::check_template(text),
        "mock" => mock::check_template(text),
        other => Err(format!("{other} has no HTML template")),
    }
}

pub const TEMPLATES: [&str; 2] = ["onepager", "mock"];

pub const NAMES: [&str; 3] = ["onepager", "mock", "epic"];
