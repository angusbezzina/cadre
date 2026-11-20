//! A beads epic: epic, features and tasks with acceptance and dependencies.
//! `cadre apply` creates it with `bd`; nothing is created without --yes.

use super::{EmitOpts, Recipe};
use crate::schema::{arr, int, obj, s};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Epic {
    pub epic: Item,
    pub features: Vec<Feature>,
    pub tasks: Vec<Task>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub design: String,
    pub acceptance: String,
    #[serde(default = "two")]
    pub priority: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Feature {
    pub key: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub design: String,
    pub acceptance: String,
    #[serde(default = "two")]
    pub priority: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Task {
    pub key: String,
    pub feature: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub design: String,
    pub acceptance: String,
    #[serde(default = "two")]
    pub priority: i64,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

fn two() -> i64 {
    2
}

pub struct EpicRecipe;

const GUIDANCE: &str = "Content rules:
- epic: the outcome in its title; a description of why it exists and what done means; design for the decisions that shape it; acceptance as observable checks.
- features: the epic's parts, each with a short unique key (f1, f2, …), a description, design and acceptance.
- tasks: each belongs to one feature (feature = its key), has a short unique key (t1, t2, …), and is self-contained: an engineer on another machine, without this conversation, can do it from its description and design alone. Name files, commands and interfaces where they are known.
- acceptance: observable checks a reviewer can run or see, never \"works well\".
- depends_on: keys of tasks that must finish first. No cycles.
- priority: 0 (critical) to 4 (backlog).
Order features and tasks in the order they should be built. Prefer fewer, larger tasks over many trivial ones, but split anything that would not fit in one focused session.";

impl Recipe for EpicRecipe {
    fn name(&self) -> &'static str {
        "epic"
    }
    fn describe(&self) -> &'static str {
        "a fully specified beads epic (epic, features, tasks)"
    }
    fn guidance(&self) -> &'static str {
        GUIDANCE
    }
    fn schema(&self) -> Value {
        let item = |extra: Vec<(&'static str, Value)>| {
            let mut v = vec![
                ("title", s()),
                ("description", s()),
                ("design", s()),
                ("acceptance", s()),
                ("priority", int()),
            ];
            v.extend(extra);
            obj(v)
        };
        obj(vec![
            ("epic", item(vec![])),
            ("features", arr(item(vec![("key", s())]))),
            (
                "tasks",
                arr(item(vec![
                    ("key", s()),
                    ("feature", s()),
                    ("depends_on", arr(s())),
                ])),
            ),
        ])
    }
    fn validate(&self, v: &Value) -> Result<Value, String> {
        let e: Epic = crate::structured::typed(v)?;
        serde_json::to_value(e).map_err(|e| e.to_string())
    }
    fn machine_checks(&self, v: &Value) -> Vec<String> {
        match serde_json::from_value::<Epic>(v.clone()) {
            Ok(e) => problems(&e),
            Err(_) => vec!["the content does not match the epic schema".into()],
        }
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The features together deliver the brief; nothing the brief needs is missing.",
            "Every task is self-contained: it can be done from its description and design alone.",
            "Every acceptance is an observable check, not an aspiration.",
            "Dependencies are real and the order is buildable.",
        ]
    }
    fn present(&self, v: &Value) -> String {
        match serde_json::from_value::<Epic>(v.clone()) {
            Ok(e) => markdown(&e),
            Err(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        }
    }
    fn emit(&self, v: &Value, dir: &Path, _opts: &EmitOpts) -> Result<Vec<PathBuf>> {
        let e: Epic = serde_json::from_value(v.clone())?;
        let json_path = dir.join("epic.json");
        std::fs::write(&json_path, serde_json::to_string_pretty(&e)?)?;
        let md_path = dir.join("epic.md");
        std::fs::write(&md_path, markdown(&e))?;
        let sh_path = dir.join("apply.sh");
        std::fs::write(&sh_path, script(&e))?;
        Ok(vec![json_path, md_path, sh_path])
    }
}

pub fn problems(e: &Epic) -> Vec<String> {
    let mut f = Vec::new();
    if e.features.is_empty() {
        f.push("the epic has no features".into());
    }
    if e.tasks.is_empty() {
        f.push("the epic has no tasks".into());
    }
    let mut keys = BTreeSet::new();
    for k in e
        .features
        .iter()
        .map(|x| &x.key)
        .chain(e.tasks.iter().map(|t| &t.key))
    {
        if !keys.insert(k.clone()) {
            f.push(format!("key `{k}` is used twice"));
        }
    }
    let features: BTreeSet<&String> = e.features.iter().map(|x| &x.key).collect();
    let tasks: BTreeSet<&String> = e.tasks.iter().map(|t| &t.key).collect();
    let empty = |s: &str| s.trim().is_empty();
    if empty(&e.epic.acceptance) || empty(&e.epic.description) {
        f.push("the epic needs a description and acceptance".into());
    }
    for x in &e.features {
        if empty(&x.acceptance) || empty(&x.description) {
            f.push(format!(
                "feature `{}` needs a description and acceptance",
                x.key
            ));
        }
    }
    for t in &e.tasks {
        if !features.contains(&t.feature) {
            f.push(format!(
                "task `{}` names feature `{}`, which does not exist",
                t.key, t.feature
            ));
        }
        if empty(&t.acceptance) || empty(&t.description) {
            f.push(format!(
                "task `{}` needs a description and acceptance",
                t.key
            ));
        }
        for d in &t.depends_on {
            if !tasks.contains(d) {
                f.push(format!(
                    "task `{}` depends on `{d}`, which is not a task",
                    t.key
                ));
            }
        }
    }
    for p in std::iter::once(e.epic.priority)
        .chain(e.features.iter().map(|x| x.priority))
        .chain(e.tasks.iter().map(|t| t.priority))
    {
        if !(0..=4).contains(&p) {
            f.push(format!("priority {p} is outside 0 to 4"));
            break;
        }
    }
    if let Some(cycle) = find_cycle(e) {
        f.push(format!("the dependencies form a cycle through `{cycle}`"));
    }
    f
}

fn find_cycle(e: &Epic) -> Option<String> {
    let deps: BTreeMap<&str, Vec<&str>> = e
        .tasks
        .iter()
        .map(|t| {
            (
                t.key.as_str(),
                t.depends_on.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    fn visit<'a>(
        k: &'a str,
        deps: &BTreeMap<&'a str, Vec<&'a str>>,
        state: &mut BTreeMap<&'a str, u8>,
    ) -> Option<String> {
        match state.get(k) {
            Some(1) => return Some(k.to_string()),
            Some(2) => return None,
            _ => {}
        }
        state.insert(k, 1);
        for d in deps.get(k).into_iter().flatten() {
            if let Some(c) = visit(d, deps, state) {
                return Some(c);
            }
        }
        state.insert(k, 2);
        None
    }
    let mut state = BTreeMap::new();
    deps.keys().find_map(|k| visit(k, &deps, &mut state))
}

fn markdown(e: &Epic) -> String {
    let mut m = format!(
        "# {} (P{})\n\n{}\n\n**Acceptance:** {}\n",
        e.epic.title,
        e.epic.priority,
        e.epic.description.trim(),
        e.epic.acceptance.trim()
    );
    for f in &e.features {
        m.push_str(&format!(
            "\n## {} · {} (P{})\n\n{}\n\n**Acceptance:** {}\n",
            f.key,
            f.title,
            f.priority,
            f.description.trim(),
            f.acceptance.trim()
        ));
        for t in e.tasks.iter().filter(|t| t.feature == f.key) {
            let deps = if t.depends_on.is_empty() {
                String::new()
            } else {
                format!(" — after {}", t.depends_on.join(", "))
            };
            m.push_str(&format!(
                "\n### {} · {} (P{}){deps}\n\n{}\n",
                t.key,
                t.title,
                t.priority,
                t.description.trim()
            ));
            if !t.design.trim().is_empty() {
                m.push_str(&format!("\n**Design:** {}\n", t.design.trim()));
            }
            m.push_str(&format!("\n**Acceptance:** {}\n", t.acceptance.trim()));
        }
    }
    m
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn var(key: &str) -> String {
    let v: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("ID_{v}")
}

fn script(e: &Epic) -> String {
    let mut s = String::from("#!/usr/bin/env bash\n# Creates this epic with bd in the current beads workspace. `cadre apply <run> --yes` does the same.\nset -euo pipefail\n\n");
    let create = |title: &str,
                  ty: &str,
                  p: i64,
                  d: &str,
                  ds: &str,
                  a: &str,
                  parent: Option<&str>| {
        let mut c = format!(
            "bd create --silent --type {ty} --priority {p} --title {} --description {} --acceptance {}",
            sh_quote(title),
            sh_quote(d),
            sh_quote(a)
        );
        if !ds.trim().is_empty() {
            c.push_str(&format!(" --design {}", sh_quote(ds)));
        }
        if let Some(p) = parent {
            c.push_str(&format!(" --parent \"${p}\""));
        }
        c
    };
    s.push_str(&format!(
        "ID_EPIC=$({})\n",
        create(
            &e.epic.title,
            "epic",
            e.epic.priority,
            &e.epic.description,
            &e.epic.design,
            &e.epic.acceptance,
            None
        )
    ));
    for f in &e.features {
        s.push_str(&format!(
            "{}=$({})\n",
            var(&f.key),
            create(
                &f.title,
                "feature",
                f.priority,
                &f.description,
                &f.design,
                &f.acceptance,
                Some("ID_EPIC")
            )
        ));
    }
    for t in &e.tasks {
        let parent = var(&t.feature);
        s.push_str(&format!(
            "{}=$({})\n",
            var(&t.key),
            create(
                &t.title,
                "task",
                t.priority,
                &t.description,
                &t.design,
                &t.acceptance,
                Some(&parent)
            )
        ));
    }
    for t in &e.tasks {
        for d in &t.depends_on {
            s.push_str(&format!(
                "bd dep add \"${}\" \"${}\"\n",
                var(&t.key),
                var(d)
            ));
        }
    }
    s.push_str("echo \"$ID_EPIC\"\n");
    s
}

fn bd(args: &[String], cwd: &Path) -> Result<String> {
    let out = Command::new("bd")
        .args(args)
        .current_dir(cwd)
        .output()
        .context("running bd")?;
    if !out.status.success() {
        bail!(
            "bd {} failed: {}",
            args.first().map(String::as_str).unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .trim()
        .lines()
        .last()
        .unwrap_or("")
        .trim()
        .to_string())
}

pub fn apply(run_dir: &Path, yes: bool, cwd: &Path) -> Result<Value> {
    let path = run_dir.join("out").join("content.json");
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("no epic content at {}", path.display()))?;
    let e: Epic = serde_json::from_str(&text)?;
    let probs = problems(&e);
    if !probs.is_empty() {
        bail!(
            "the epic has problems and was not applied:\n  {}",
            probs.join("\n  ")
        );
    }
    let deps: usize = e.tasks.iter().map(|t| t.depends_on.len()).sum();
    let mut plan = json!({
        "schemaVersion": crate::store::SCHEMA_VERSION,
        "dry_run": !yes,
        "epic": e.epic.title,
        "features": e.features.len(),
        "tasks": e.tasks.len(),
        "dependencies": deps,
        "cwd": cwd.display().to_string(),
    });
    if !yes {
        return Ok(plan);
    }
    if crate::util::which("bd").is_none() {
        bail!("`bd` is not on PATH");
    }
    let create = |title: &str,
                  ty: &str,
                  p: i64,
                  d: &str,
                  ds: &str,
                  a: &str,
                  parent: Option<&str>|
     -> Result<String> {
        let mut args: Vec<String> = [
            "create",
            "--silent",
            "--type",
            ty,
            "--priority",
            &p.to_string(),
            "--title",
            title,
            "--description",
            d,
            "--acceptance",
            a,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        if !ds.trim().is_empty() {
            args.extend(["--design".to_string(), ds.to_string()]);
        }
        if let Some(p) = parent {
            args.extend(["--parent".to_string(), p.to_string()]);
        }
        bd(&args, cwd)
    };
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    let epic_id = create(
        &e.epic.title,
        "epic",
        e.epic.priority,
        &e.epic.description,
        &e.epic.design,
        &e.epic.acceptance,
        None,
    )?;
    for f in &e.features {
        let id = create(
            &f.title,
            "feature",
            f.priority,
            &f.description,
            &f.design,
            &f.acceptance,
            Some(&epic_id),
        )?;
        ids.insert(f.key.clone(), id);
    }
    for t in &e.tasks {
        let id = create(
            &t.title,
            "task",
            t.priority,
            &t.description,
            &t.design,
            &t.acceptance,
            Some(&ids[&t.feature]),
        )?;
        ids.insert(t.key.clone(), id);
    }
    for t in &e.tasks {
        for d in &t.depends_on {
            bd(
                &[
                    "dep".into(),
                    "add".into(),
                    ids[&t.key].clone(),
                    ids[d].clone(),
                ],
                cwd,
            )?;
        }
    }
    plan["epic_id"] = json!(epic_id);
    plan["ids"] = json!(ids);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn epic(deps: &[(&str, &[&str])]) -> Epic {
        Epic {
            epic: Item {
                title: "E".into(),
                description: "d".into(),
                design: "".into(),
                acceptance: "a".into(),
                priority: 1,
            },
            features: vec![Feature {
                key: "f1".into(),
                title: "F".into(),
                description: "d".into(),
                design: "".into(),
                acceptance: "a".into(),
                priority: 2,
            }],
            tasks: deps
                .iter()
                .map(|(k, d)| Task {
                    key: k.to_string(),
                    feature: "f1".into(),
                    title: "T".into(),
                    description: "d".into(),
                    design: "".into(),
                    acceptance: "a".into(),
                    priority: 2,
                    depends_on: d.iter().map(|x| x.to_string()).collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn accepts_a_dag_and_refuses_a_cycle() {
        assert!(problems(&epic(&[("t1", &[]), ("t2", &["t1"])])).is_empty());
        let p = problems(&epic(&[("t1", &["t2"]), ("t2", &["t1"])]));
        assert!(p.iter().any(|x| x.contains("cycle")), "{p:?}");
        let p = problems(&epic(&[("t1", &["t9"])]));
        assert!(p.iter().any(|x| x.contains("not a task")));
    }

    #[test]
    fn script_quotes_single_quotes() {
        let mut e = epic(&[("t1", &[])]);
        e.tasks[0].title = "it's".into();
        assert!(script(&e).contains("'it'\\''s'"));
    }
}
