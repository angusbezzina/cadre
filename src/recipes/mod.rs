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
}

/// The run badge for a page, or nothing outside a run.
pub fn badge(opts: &EmitOpts) -> String {
    if opts.run.is_empty() {
        return String::new();
    }
    let when = opts.run_dir.as_deref().and_then(crate::report::run_when);
    crate::report::badge(&opts.run, when.as_ref(), opts.elapsed_secs, false)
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

pub trait Recipe: Sync {
    fn name(&self) -> &'static str;
    /// What is being made, as a noun phrase ("a spike one-pager").
    fn describe(&self) -> &'static str;
    fn guidance(&self) -> &'static str;
    fn schema(&self) -> Value;
    /// Shape check: the content deserialises into the recipe's type.
    fn validate(&self, v: &Value) -> Result<Value, String>;
    /// Rule checks cadre runs itself; each failure is one sentence.
    fn machine_checks(&self, v: &Value) -> Vec<String>;
    /// Checks the reviewing agents judge.
    fn agent_checks(&self) -> Vec<&'static str>;
    fn present(&self, v: &Value) -> String {
        serde_json::to_string_pretty(v).unwrap_or_default()
    }
    fn emit(&self, v: &Value, dir: &Path, opts: &EmitOpts) -> Result<Vec<PathBuf>>;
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
