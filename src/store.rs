//! A run on disk: run.json (inputs), events.ndjson, turns/, the result and its
//! files. Another program (the Claude mod, an agent) can tail events.ndjson.

use crate::agent::AgentError;
use crate::exit::{exit, USAGE};
use crate::util::{iso_now, run_id};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 4: `cadre agents --json` gives each agent a `group` (cli, local, hosted, test).
/// 5: one-pager content groups each reason's evidence by participant
/// (`perspectives`, each with a one-line `gist` and its `claims`); content
/// written before 5 still renders.
/// 7: `onepager` supports artifact mode (`sections`, `headline`, `subhead`,
/// `notes`) alongside decision memos; collab results include `content`,
/// `content_file`, `roster`, `roster_source`, `usable`, `outside_roster`,
/// `fix_attempted`, participant `draft_file`/`retried`/`substituted_for`/
/// `model_reason`; `run_started` reports `roster`, `usable`, `outside_roster`;
/// `doctor --json` marks which usable agents are in the roster; exit code 7
/// indicates remaining check failures.
/// 8: collab drafts are written freely and the lead's merge is converted to
/// the schema (`convert` phase); reviews judge each checklist item and rank
/// the drafts, and the lead fuses the top-ranked ones (`rankings`,
/// `standings`, `overruled`, `judges` in the result); capped fix rounds
/// (`--rounds`, `rounds_used`, `max_rounds`, `stop_reason`); new recipes
/// `doc` (the default when no recipe is named) and `files`, and user recipes
/// loaded from recipe folders (`recipe` is any name); `--from` edits existing
/// files (`propose`, `review`, `decide` phases; `edits`, `from` in the
/// result); `collab revise` makes a new run linked to its `parent_run`; pages
/// carry how they were made (bundle `process`, kinds `doc` and `files`);
/// one-pagers default to HTML.
/// 9: independent critique runs, finding history, consolidated report and checks.
pub const SCHEMA_VERSION: u32 = 9;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ContextDoc {
    pub name: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DebateInputs {
    pub question: String,
    #[serde(default)]
    pub context: Vec<ContextDoc>,
    pub agents: Vec<String>,
    pub rounds: u32,
    pub judge: String,
    pub judge_source: String,
    pub grounded: bool,
    pub cwd: PathBuf,
    pub timeout_secs: u64,
    /// Where to copy the HTML report, besides the run's out/.
    #[serde(default)]
    pub out: Option<PathBuf>,
    /// How much of the result to show.
    #[serde(default)]
    pub length: crate::limits::Length,
    /// The limits the run was asked under; resume keeps them.
    #[serde(default)]
    pub limits: crate::limits::Limits,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CollabInputs {
    pub recipe: String,
    pub brief: String,
    #[serde(default)]
    pub context: Vec<ContextDoc>,
    pub agents: Vec<String>,
    pub lead: String,
    pub grounded: bool,
    pub cwd: PathBuf,
    pub timeout_secs: u64,
    pub format: crate::config::Format,
    pub template: Option<PathBuf>,
    pub out: Option<PathBuf>,
    /// One-pager mode: auto (default), decision, or artifact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<crate::recipes::onepager::OnePagerMode>,
    /// Allow substituting another usable agent outside the roster when a draft fails.
    #[serde(default)]
    pub substitute: bool,
    /// Where the roster came from (`--agents`, `configured roster`, `detected`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roster_source: Option<String>,
    /// The most fix rounds after the checks (`--rounds`); none means one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<u32>,
    /// Files to start from (`--from`): each file's name and text when the
    /// run started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<ContextDoc>,
    /// Where those files are, so the run never writes over them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_paths: Vec<PathBuf>,
    /// A revision (`collab revise`): the run it revises.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The feedback the revision answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// The revised run's content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Value>,
    /// The revised run's letters (agent to letter), kept where the agents are
    /// the same so attributions in its content still name the right agent.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parent_labels: std::collections::BTreeMap<String, String>,
    /// A user recipe's definition, copied in when the run started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<crate::recipes::data::RecipeDef>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum RunInputs {
    Debate(DebateInputs),
    Critique(crate::critique::CritiqueInputs),
    Collab(CollabInputs),
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TurnRecord {
    pub status: String,
    pub agent: String,
    pub label: String,
    pub value: Option<Value>,
    pub raw: Option<String>,
    pub model: Option<String>,
    pub error: Option<AgentError>,
    pub duration_ms: u64,
    pub repaired: bool,
    /// Still over a length limit after the repair turn, so cadre cut it.
    #[serde(default)]
    pub trimmed: bool,
}

pub struct Store {
    pub dir: PathBuf,
    pub id: String,
    json: bool,
    events: Mutex<File>,
}

pub fn root() -> PathBuf {
    if let Some(p) = std::env::var_os("CADRE_HOME") {
        return PathBuf::from(p);
    }
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::util::home().join(".local").join("state"))
        .join("cadre")
}

pub fn runs_dir() -> PathBuf {
    root().join("runs")
}

pub fn resolve(id: &str) -> Result<PathBuf> {
    let p = Path::new(id);
    if p.is_absolute() && p.join("run.json").exists() {
        return Ok(p.to_path_buf());
    }
    let mut ids: Vec<String> = std::fs::read_dir(runs_dir())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    let found = if id == "last" {
        latest(&ids)
    } else {
        let m: Vec<&String> = ids.iter().filter(|x| x.starts_with(id)).collect();
        match m.len() {
            1 => Some(m[0].clone()),
            0 => None,
            _ => {
                return Err(exit(
                    USAGE,
                    format!("`{id}` matches {} runs; give more of the id", m.len()),
                ))
            }
        }
    };
    found
        .map(|f| runs_dir().join(f))
        .ok_or_else(|| exit(USAGE, format!("no run `{id}` in {}", runs_dir().display())))
}

/// The newest run. An id carries its second and then a random suffix, so two
/// runs started in the same second are told apart by run.json's `created`,
/// which has milliseconds.
fn latest(ids: &[String]) -> Option<String> {
    let second = |id: &str| {
        id.rsplit_once('-')
            .map_or(id.to_string(), |(t, _)| t.to_string())
    };
    let top = second(ids.last()?);
    let created = |id: &String| {
        std::fs::read_to_string(runs_dir().join(id).join("run.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["created"].as_str().map(String::from))
            .unwrap_or_default()
    };
    ids.iter()
        .filter(|id| second(id) == top)
        .max_by_key(|id| (created(id), (*id).clone()))
        .cloned()
}

impl Store {
    pub fn create(inputs: &RunInputs, json: bool) -> Result<Store> {
        let id = run_id();
        let dir = runs_dir().join(&id);
        for sub in ["turns", "work", "tmp", "out"] {
            std::fs::create_dir_all(dir.join(sub))
                .with_context(|| format!("creating {}", dir.display()))?;
        }
        let run = json!({
            "schemaVersion": SCHEMA_VERSION,
            "id": id,
            "created": iso_now(),
            "cadre": env!("CARGO_PKG_VERSION"),
            "inputs": inputs,
        });
        std::fs::write(dir.join("run.json"), serde_json::to_string_pretty(&run)?)?;
        Self::open_dir(dir, json)
    }

    pub fn open(id: &str, json: bool) -> Result<Store> {
        Self::open_dir(resolve(id)?, json)
    }

    fn open_dir(dir: PathBuf, json: bool) -> Result<Store> {
        let id = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        for sub in ["turns", "work", "tmp", "out"] {
            std::fs::create_dir_all(dir.join(sub))?;
        }
        let events = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("events.ndjson"))?;
        Ok(Store {
            dir,
            id,
            json,
            events: Mutex::new(events),
        })
    }

    pub fn inputs(&self) -> Result<RunInputs> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(self.dir.join("run.json"))?)?;
        Ok(serde_json::from_value(v["inputs"].clone())?)
    }

    pub fn work_dir(&self) -> PathBuf {
        self.dir.join("work")
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.dir.join("tmp")
    }

    pub fn out_dir(&self) -> PathBuf {
        self.dir.join("out")
    }

    pub fn emit(&self, mut ev: Value) {
        ev["schemaVersion"] = json!(SCHEMA_VERSION);
        ev["run"] = json!(self.id);
        ev["ts"] = json!(iso_now());
        let line = ev.to_string();
        if let Ok(mut f) = self.events.lock() {
            let _ = writeln!(f, "{line}");
        }
        if self.json {
            eprintln!("{line}");
        } else {
            human(&ev);
        }
    }

    pub fn note(&self, message: impl Into<String>) {
        self.emit(json!({"type": "note", "message": message.into()}));
    }

    fn turn_path(&self, tag: &str, label: &str) -> PathBuf {
        self.dir.join("turns").join(format!("{tag}-{label}.json"))
    }

    pub fn load_turn(&self, tag: &str, label: &str) -> Option<TurnRecord> {
        serde_json::from_str(&std::fs::read_to_string(self.turn_path(tag, label)).ok()?).ok()
    }

    pub fn save_turn(&self, tag: &str, rec: &TurnRecord) {
        if let Ok(s) = serde_json::to_string_pretty(rec) {
            let _ = std::fs::write(self.turn_path(tag, &rec.label), s);
        }
    }

    pub fn save_result(&self, v: &Value) -> Result<()> {
        std::fs::write(
            self.dir.join("result.json"),
            serde_json::to_string_pretty(v)?,
        )?;
        Ok(())
    }
}

fn human(ev: &Value) {
    let s = |k: &str| ev.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    match ev["type"].as_str().unwrap_or("") {
        "run_started" => {
            eprintln!("cadre {} · run {}", s("kind"), s("run"));
            let list = |k: &str| -> Vec<&str> {
                ev[k]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect()
            };
            let roster = list("roster");
            let agents = if !roster.is_empty() {
                roster
            } else {
                list("agents")
            };
            if !agents.is_empty() {
                let src = s("roster_source");
                if src.is_empty() {
                    eprintln!("  roster ({}): {}", agents.len(), agents.join(", "));
                } else {
                    eprintln!("  roster ({}, {src}): {}", agents.len(), agents.join(", "));
                }
            }
            let outside = list("outside_roster");
            if !outside.is_empty() {
                eprintln!("  outside roster (usable): {}", outside.join(", "));
            }
        }
        "phase_started" => eprintln!("▸ {}", s("phase")),
        "turn_finished" => {
            let secs = ev["duration_ms"].as_u64().unwrap_or(0) as f64 / 1000.0;
            let mut flags = String::new();
            for (k, word) in [
                ("cached", " (cached)"),
                ("repaired", " (repaired)"),
                ("trimmed", " (trimmed to its limits)"),
                ("degraded", " (degraded: raw text kept)"),
            ] {
                if ev[k].as_bool() == Some(true) {
                    flags.push_str(word);
                }
            }
            eprintln!("  ✓ {} [{}] {:.1}s{}", s("agent"), s("label"), secs, flags);
        }
        "turn_failed" => eprintln!(
            "  ✗ {} [{}] {}: {}",
            s("agent"),
            s("label"),
            s("class"),
            crate::util::truncate(&s("message"), 300)
        ),
        "note" => eprintln!("  · {}", s("message")),
        _ => {}
    }
}
