use super::*;
use crate::config::Config;
use crate::engine::{check_cancel, labels};
use crate::exit::{exit, CHECKS_FAILED, USAGE};
use crate::store::{RunInputs, Store, SCHEMA_VERSION};
use crate::{guard_depth, print, resolve_roster, RerunArgs};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

#[derive(clap::Args)]
pub struct Args {
    /// Work to review (or stdin). With --from or --run, this is the review focus
    pub brief: Option<String>,
    #[command(flatten)]
    pub common: crate::Common,
    /// File to review (repeatable). Use - once to read a subject from stdin
    #[arg(long, conflicts_with = "run")]
    pub from: Vec<PathBuf>,
    /// Review the finished artifact or decision from a saved run (ID, prefix or last)
    #[arg(long)]
    pub run: Option<String>,
    /// Choose the criteria or infer them from the subject
    #[arg(long = "type", default_value = "auto")]
    pub review_type: ReviewType,
    /// Who consolidates the review (default first in the roster)
    #[arg(long)]
    pub lead: Option<String>,
    /// Maximum peer challenge rounds, 0 to 3. Independent report checks always run
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(0..=3))]
    pub rounds: u32,
    /// Detail in the terminal and report (default configured length or page)
    #[arg(long)]
    pub length: Option<Length>,
    /// Format of the saved report
    #[arg(long, default_value = "html")]
    pub format: Format,
    /// Also write critique.html or critique.md in this directory
    #[arg(long)]
    pub out: Option<PathBuf>,
}

pub fn start(a: Args, json: bool) -> Result<i32> {
    guard_depth()?;
    let cfg = Config::load()?;
    let inputs = input::capture(a, &cfg)?;
    create(&cfg, inputs, json)
}

fn create(cfg: &Config, mut i: CritiqueInputs, json: bool) -> Result<i32> {
    // Resolve model defaults once. Two aliases of the same agent cannot check
    // their own work, and a resumed turn must use the original participant.
    i.lead = cfg.agent(&i.lead)?.id();
    let mut unique = std::collections::BTreeSet::new();
    for id in &mut i.agents {
        *id = cfg.agent(id)?.id();
        if !unique.insert(id.clone()) {
            return Err(exit(
                USAGE,
                format!("duplicate reviewer {id}. Give each agent only once"),
            ));
        }
    }
    if !i.agents.contains(&i.lead) {
        return Err(exit(
            USAGE,
            format!("--lead {} must be one of {}", i.lead, i.agents.join(", ")),
        ));
    }
    if i.agents.len() > 26 {
        return Err(exit(
            USAGE,
            "critique supports up to 26 distinct reviewer labels",
        ));
    }
    if i.rounds > 3 {
        return Err(exit(USAGE, "--rounds must be between 0 and 3 for critique"));
    }
    if i.grounded && !i.cwd.is_dir() {
        return Err(exit(
            USAGE,
            "the original directory is missing. Rerun with --ungrounded",
        ));
    }
    if let Some(out) = &i.out {
        input::guard_output(&i, out, i.format)?;
    }
    let store = Store::create(&RunInputs::Critique(i.clone()), json)?;
    finish(cfg, &store, &i, json)
}

pub fn rerun(cfg: &Config, a: RerunArgs, mut i: CritiqueInputs, json: bool) -> Result<i32> {
    if a.mode.is_some() || a.substitute || a.judge.is_some() || !a.limits.is_empty() {
        return Err(exit(
            USAGE,
            "a critique rerun takes --agents, --lead, --rounds, --length, --grounded, --ungrounded and --timeout",
        ));
    }
    if !a.agents.is_empty() {
        let (roster, source) = resolve_roster(cfg, &a.agents)?;
        i.agents = roster;
        i.roster_source = source.into();
        if !i
            .agents
            .iter()
            .any(|id| cfg.agent(id).is_ok_and(|a| a.id() == i.lead))
        {
            i.lead = i.agents[0].clone();
        }
    }
    if let Some(lead) = a.lead {
        i.lead = lead;
    }
    if a.grounded || a.ungrounded {
        i.grounded = a.grounded;
    }
    i.timeout_secs = a.timeout.unwrap_or(i.timeout_secs);
    i.rounds = a.rounds.unwrap_or(i.rounds);
    i.length = a.length.unwrap_or(i.length);
    i.out = None;
    create(cfg, i, json)
}

pub fn finish(cfg: &Config, store: &Store, inp: &CritiqueInputs, json: bool) -> Result<i32> {
    let ctx = Ctx {
        store,
        grounded: inp.grounded,
        cwd: inp.cwd.clone(),
        timeout: Duration::from_secs(inp.timeout_secs),
    };
    let parts = labels(inp.agents.len())
        .into_iter()
        .zip(&inp.agents)
        .map(|(label, id)| {
            Ok(Participant {
                label,
                agent: cfg.agent(id)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    store.emit(json!({"type":"run_started","kind":"critique","roster":inp.agents,"roster_source":inp.roster_source,
        "lead":inp.lead,"max_rounds":inp.rounds,"review_type":inp.review_type,"source_run":inp.source_run}));
    let mut coverage = inp.coverage.clone();
    if inp.grounded {
        coverage.push("Grounded review uses the live working directory. Its contents may change between calls.".into());
        let limited = parts
            .iter()
            .filter(|p| {
                p.agent.spec.kind != crate::agent::Kind::Exec
                    || p.agent.spec.supports_grounding == Some(false)
            })
            .map(|p| p.label.as_str())
            .collect::<Vec<_>>();
        if !limited.is_empty() {
            coverage.push(format!(
                "Reviewers {} cannot inspect the directory and see only the supplied text.",
                limited.join(", ")
            ));
        }
    }
    let mut result = CritiqueResult {
        schema_version: SCHEMA_VERSION,
        run: store.id.clone(),
        kind: "critique".into(),
        brief: inp.brief.clone(),
        sources: inp
            .sources
            .iter()
            .map(|s| SourceInfo {
                id: s.id.clone(),
                name: s.name.clone(),
                context: s.context,
                truncated: s.truncated,
            })
            .collect(),
        source_run: inp.source_run.clone(),
        review_type: inp.review_type,
        criteria: inp.criteria.clone(),
        grounded: inp.grounded,
        coverage,
        roster: inp.agents.clone(),
        roster_source: inp.roster_source.clone(),
        participants: vec![],
        findings: vec![],
        rounds_used: 0,
        max_rounds: inp.rounds,
        stop_reason: String::new(),
        lead: inp.lead.clone(),
        report: Report::default(),
        judges: vec![],
        checks: vec![],
        revisions: 0,
        check_stop_reason: String::new(),
        remaining_failures: vec![],
        files: vec![],
        run_dir: store.dir.display().to_string(),
    };
    let usable = review::collect(&ctx, inp, &parts, &mut result)?;
    synthesis::consolidate(&ctx, inp, &usable, &mut result)?;
    check_cancel(&ctx)?;
    let path = write(&result, inp, &store.out_dir(), inp.length, inp.format)?;
    result.files.push(path.display().to_string());
    // Keep a recoverable result even when the requested copy cannot be made.
    store.save_result(&serde_json::to_value(&result)?)?;
    if let Some(out) = &inp.out {
        let path = write(&result, inp, out, inp.length, inp.format)?;
        result.files = vec![path.display().to_string()];
        store.save_result(&serde_json::to_value(&result)?)?;
    }
    store.emit(json!({"type":"run_finished","kind":"critique","rounds_used":result.rounds_used,
        "stop_reason":result.stop_reason,"revisions":result.revisions,"check_stop_reason":result.check_stop_reason,
        "remaining_failures":result.remaining_failures.len(),"files":result.files}));
    display(&result, inp.length, json)
}

pub fn write(
    result: &CritiqueResult,
    inp: &CritiqueInputs,
    dest: &Path,
    length: Length,
    format: Format,
) -> Result<PathBuf> {
    input::guard_output(inp, dest, format)?;
    std::fs::create_dir_all(dest)?;
    let path = input::guard_output(inp, dest, format)?;
    let content = match format {
        Format::Html => render::html(result, inp, length)?,
        Format::Md => render::markdown(result, inp, length),
    };
    std::fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

pub fn show(
    dir: &Path,
    v: Value,
    length: Option<Length>,
    format: Option<Format>,
    out: Option<PathBuf>,
    json: bool,
) -> Result<i32> {
    let mut result: CritiqueResult = serde_json::from_value(v)?;
    let saved: Value = serde_json::from_slice(&std::fs::read(dir.join("run.json"))?)?;
    let inp: CritiqueInputs = serde_json::from_value(saved["inputs"].clone())?;
    if length.is_some() || format.is_some() || out.is_some() {
        let dest = out.unwrap_or_else(|| dir.join("out"));
        let path = write(
            &result,
            &inp,
            &dest,
            length.unwrap_or(inp.length),
            format.unwrap_or(inp.format),
        )?;
        result.files = vec![path.display().to_string()];
    }
    display(&result, length.unwrap_or(inp.length), json)
}

fn display(result: &CritiqueResult, length: Length, json: bool) -> Result<i32> {
    print(&serde_json::to_value(result)?, json, || {
        println!("{}", render::terminal(result, length));
    });
    Ok(if result.remaining_failures.is_empty() {
        0
    } else {
        CHECKS_FAILED
    })
}
