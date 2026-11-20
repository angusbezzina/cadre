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
    pub agents: Vec<String>,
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

pub const NAMES: [&str; 3] = ["onepager", "mock", "epic"];
