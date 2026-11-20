//! Which agent the user relies on most: session files modified in the last 30
//! days in each agent's session store. Only file metadata is read; no session
//! file is ever opened.

use crate::config::Config;
use crate::util::{expand_home, which};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub fn recent_sessions(dirs: &[String], days: u64) -> u64 {
    let cutoff = SystemTime::now() - Duration::from_secs(days * 86_400);
    let mut n = 0;
    let mut budget = 500_000usize;
    for d in dirs {
        walk(&expand_home(d), cutoff, &mut n, &mut budget, 0);
    }
    n
}

fn walk(dir: &Path, cutoff: SystemTime, n: &mut u64, budget: &mut usize, depth: u32) {
    if depth > 8 || *budget == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(&e.path(), cutoff, n, budget, depth + 1);
        } else if ft.is_file() {
            if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                if t >= cutoff {
                    *n += 1;
                }
            }
        }
    }
}

/// Installed agents with any recent sessions, most used first.
pub fn rank(cfg: &Config) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = cfg
        .agents
        .iter()
        .filter(|(_, spec)| !spec.sessions.is_empty())
        .filter(|(_, spec)| {
            spec.command
                .as_deref()
                .map(|c| which(c).is_some())
                .unwrap_or(true)
        })
        .map(|(name, spec)| (name.clone(), recent_sessions(&spec.sessions, 30)))
        .filter(|(_, n)| *n > 0)
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// The judge: flag, then config, then the most-used agent, then the first in the roster.
pub fn resolve_judge(cfg: &Config, flag: Option<String>, roster: &[String]) -> (String, String) {
    if let Some(j) = flag {
        return (j, "chosen with --judge".into());
    }
    if let Some(j) = &cfg.judge {
        return (j.clone(), "your configured judge".into());
    }
    if let Some((name, n)) = rank(cfg).first() {
        let id = roster
            .iter()
            .find(|x| x.split(':').next() == Some(name.as_str()))
            .cloned()
            .unwrap_or_else(|| name.clone());
        return (
            id,
            format!("your most-used agent ({n} sessions in the last 30 days)"),
        );
    }
    (
        roster[0].clone(),
        "first in the roster (no session history found)".into(),
    )
}
