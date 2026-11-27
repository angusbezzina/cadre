//! cadre's agent skill, embedded so the skill an agent reads always matches
//! the binary it drives. `cadre skill install` writes it where each agent on
//! this machine looks for skills.

use crate::util::{expand_home, which};
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::PathBuf;

pub const SKILL: &str = include_str!("../skills/cadre/SKILL.md");

/// Where each agent loads personal skills from, as measured (docs/adapters.md).
/// Codex reads the shared ~/.agents/skills, so it gets no copy of its own:
/// a second copy would show it the skill twice.
const TARGETS: [(&str, &str, Option<&str>); 3] = [
    ("shared", "~/.agents/skills", None),
    ("claude", "~/.claude/skills", Some("claude")),
    ("agy", "~/.gemini/config/skills", Some("agy")),
];

pub const NAMES: &str = "shared (Codex and other agents that read ~/.agents/skills), claude, agy";

#[derive(Serialize)]
pub struct Installed {
    pub agent: String,
    pub path: PathBuf,
    /// written, updated, unchanged, or with --dry-run: would write, would update.
    pub status: String,
}

fn target(name: &str) -> Option<&'static str> {
    let name = if name == "codex" { "shared" } else { name };
    TARGETS.iter().find(|t| t.0 == name).map(|t| t.0)
}

/// Writes the skill for `only` (agent names), else for the shared folder and
/// every agent installed here. Rewrites nothing that already matches.
pub fn install(only: &[String], dry_run: bool) -> Result<Vec<Installed>, String> {
    let mut chosen: Vec<&str> = Vec::new();
    for n in only {
        let t =
            target(n).ok_or_else(|| format!("no skill folder known for `{n}`. Known: {NAMES}"))?;
        if !chosen.contains(&t) {
            chosen.push(t);
        }
    }
    let mut out = Vec::new();
    for (agent, dir, command) in TARGETS {
        let wanted = if only.is_empty() {
            command.map_or(true, |c| which(c).is_some())
        } else {
            chosen.contains(&agent)
        };
        if !wanted {
            continue;
        }
        let path = expand_home(dir).join("cadre").join("SKILL.md");
        let current = std::fs::read_to_string(&path).ok();
        let status = match (&current, dry_run) {
            (Some(c), _) if c == SKILL => "unchanged",
            (Some(_), true) => "would update",
            (None, true) => "would write",
            (Some(_), false) => "updated",
            (None, false) => "written",
        };
        if !dry_run && status != "unchanged" {
            write(&path).map_err(|e| format!("{e:#}"))?;
        }
        out.push(Installed {
            agent: agent.to_string(),
            path,
            status: status.to_string(),
        });
    }
    Ok(out)
}

fn write(path: &PathBuf) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(path, SKILL).with_context(|| format!("writing {}", path.display()))
}
