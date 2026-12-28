//! Snapshot the exact material in scope before allocating a run (especially
//! for --run last). Only the user-facing artifact crosses the run boundary.
use super::*;
use crate::config::Config;
use crate::exit::{exit, USAGE};
use crate::recipes::{epic::Epic, files::FileSet, mock::Mock, onepager::OnePager};
use crate::{read_input, read_verbatim, resolve_roster, store};
use anyhow::{Context, Result};
use serde_json::Value;
use std::fs;
use std::path::Path;

const BYTES: usize = 100_000;

#[derive(Default)]
struct Snapshot {
    sources: Vec<Source>,
    paths: Vec<PathBuf>,
    coverage: Vec<String>,
}

impl Snapshot {
    fn add(&mut self, name: String, mut text: String, context: bool) -> Result<()> {
        let ordinal = 1 + self.sources.iter().filter(|s| s.context == context).count();
        let id = format!("{}{ordinal}", if context { "C" } else { "S" });
        let truncated = text.len() > BYTES;
        if truncated {
            let size = text.len();
            let mut end = BYTES;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            self.coverage.push(format!(
                "{id} ({name}) truncated to the first {end} of {size} bytes."
            ));
        }
        if text.trim().is_empty() {
            if !context {
                return Err(exit(USAGE, format!("review subject {name} is empty")));
            }
            self.coverage
                .push(format!("{id} ({name}) contains no supporting text."));
        }
        self.sources.push(Source {
            id,
            name,
            text,
            context,
            truncated,
        });
        Ok(())
    }

    fn file(&mut self, path: &Path, cwd: &Path, context: bool) -> Result<()> {
        if path == Path::new("-") {
            return self.add(
                "stdin".into(),
                read_verbatim(None, "review subject")?,
                context,
            );
        }
        let text = fs::read_to_string(path).map_err(|e| {
            exit(
                USAGE,
                format!("cannot read {} as UTF-8 text: {e}", path.display()),
            )
        })?;
        let real = fs::canonicalize(path)?;
        let name = real
            .strip_prefix(cwd)
            .unwrap_or_else(|_| Path::new(path.file_name().unwrap_or_default()));
        let name = name.to_string_lossy().into_owned();
        self.paths.push(real);
        self.add(name, text, context)
    }

    fn saved(&mut self, run: &str) -> Result<String> {
        let dir = store::resolve(run)?;
        let id = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let bytes = fs::read(dir.join("result.json")).map_err(|_| {
            exit(
                USAGE,
                format!("run {id} has no readable result. Finish it with `cadre resume {id}`"),
            )
        })?;
        let decode = || -> Result<Value> {
            let result: Value = serde_json::from_slice(&bytes)?;
            anyhow::ensure!(result["run"] == id, "the result belongs to another run");
            Ok(result)
        };
        let invalid = |e: anyhow::Error| {
            exit(
                USAGE,
                format!("cannot review run {id}: {e:#}. Choose a finished collab or debate run"),
            )
        };
        let result = decode().map_err(invalid)?;
        self.paths.push(fs::canonicalize(&dir)?);
        self.extract(result, &dir).map_err(invalid)?;
        if self.sources.is_empty() {
            return Err(exit(USAGE, format!("run {id} contains no reviewable work")));
        }
        Ok(id)
    }

    fn extract(&mut self, mut result: Value, dir: &Path) -> Result<()> {
        if result["kind"] == "debate" {
            let decision = result["decision"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .context("missing decision")?;
            let mut lines = vec![decision.to_string()];
            for k in ["question_summary", "detail"] {
                if let Some(s) = result[k].as_str() {
                    lines.push(s.into());
                }
            }
            for k in ["arguments", "counterarguments"] {
                for a in result[k].as_array().context("missing debate reasoning")? {
                    let point = a["point"].as_str().context("missing argument")?;
                    lines.push(format!("{k}: {point}"));
                    if let Some(r) = a["response"].as_str() {
                        lines.push(format!(
                            "{}: {r}",
                            a["status"].as_str().unwrap_or("Response")
                        ));
                    }
                }
            }
            return self.add("Decision".into(), lines.join("\n"), false);
        }
        anyhow::ensure!(result["kind"] == "collab", "unsupported result kind");
        let content = if result["content"].is_null() {
            serde_json::from_slice(
                &fs::read(dir.join("out/content.json")).context("missing artifact")?,
            )?
        } else {
            result["content"].take()
        };
        if result["remaining_failures"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        {
            self.coverage
                .push("The original artifact had unresolved checks.".into());
        }
        match result["recipe"].as_str().context("missing recipe")? {
            "files" => {
                let set: FileSet = serde_json::from_value(content)?;
                self.coverage
                    .push("Review covers the saved file contents. No files were run.".into());
                for file in set.files {
                    crate::edits::safe_rel(&file.path).map_err(anyhow::Error::msg)?;
                    self.add(file.path, file.content, false)?;
                }
            }
            "mock" => {
                let mock: Mock = serde_json::from_value(content)?;
                self.coverage.push("Review covers screen descriptions and HTML only. The interface was neither rendered nor tested.".into());
                for screen in mock.screens {
                    self.add(
                        format!("{} / {}", mock.title, screen.name),
                        format!("{}\n{}\n{}", screen.path, screen.state, screen.html),
                        false,
                    )?;
                }
            }
            "epic" => {
                let epic: Epic = serde_json::from_value(content)?;
                self.add("Epic".into(), serde_json::to_string_pretty(&epic)?, false)?;
            }
            _ => match serde_json::from_value::<OnePager>(content)
                .context("unrecognised document format")?
            {
                OnePager::Artifact(doc) => {
                    if !doc.text.is_empty() {
                        self.add(doc.source, doc.text, false)?;
                    } else {
                        let mut lines = vec![doc.headline, doc.subhead];
                        for s in doc.sections {
                            lines.extend([s.heading, s.body]);
                        }
                        self.add(doc.title, lines.join("\n\n"), false)?;
                    }
                }
                OnePager::Decision(doc) => {
                    let mut lines = vec![doc.question, doc.answer];
                    for reason in doc.reasons {
                        lines.push(reason.point.clone());
                        for view in reason.views() {
                            lines.push(view.gist);
                            for claim in view.claims {
                                lines.push(format!("{:?}: {}", claim.stance, claim.says));
                            }
                        }
                    }
                    for alternative in doc.differing {
                        lines.push(format!(
                            "{} ({:?}): {}",
                            alternative.view, alternative.outcome, alternative.why
                        ));
                    }
                    lines.push(doc.next_step);
                    self.add(doc.title, lines.join("\n"), false)?;
                }
            },
        }
        Ok(())
    }
}

pub(super) fn capture(a: Args, cfg: &Config) -> Result<CritiqueInputs> {
    let cwd = std::env::current_dir()?;
    let mut snap = Snapshot::default();
    let stdin_count = a.from.iter().filter(|p| p.as_os_str() == "-").count()
        + usize::from(a.brief.as_deref() == Some("-"));
    if stdin_count > 1 || a.common.context.iter().any(|p| p.as_os_str() == "-") {
        return Err(exit(
            USAGE,
            "use stdin once, as the subject or the focus. --context requires a file",
        ));
    }
    let source_run = a.run.as_deref().map(|run| snap.saved(run)).transpose()?;
    let mut brief = if a.common.grounded && a.from.is_empty() && source_run.is_none() {
        "Review the project scope described by the subject. Use the working directory only where permitted and flag unavailable evidence."
    } else {
        "Review the supplied work and prioritise any changes that matter."
    }.to_string();
    if a.from.is_empty() && source_run.is_none() {
        let name = match a.brief.as_deref() {
            None | Some("-") => "stdin",
            _ => "inline",
        };
        snap.add(
            name.into(),
            read_verbatim(a.brief, "review subject")?,
            false,
        )?;
    } else {
        if a.brief.is_some() {
            brief = read_input(a.brief, "review focus")?;
        }
        for path in &a.from {
            snap.file(path, &cwd, false)?;
        }
    }
    for path in &a.common.context {
        snap.file(path, &cwd, true)?;
    }
    let (review_type, criteria) = review::criteria(a.review_type, &snap.sources);
    let (agents, source) = resolve_roster(cfg, &a.common.agents)?;
    let lead = a.lead.unwrap_or_else(|| agents[0].clone());
    Ok(CritiqueInputs {
        brief,
        sources: snap.sources,
        source_paths: snap.paths,
        source_run,
        requested_type: a.review_type,
        review_type,
        criteria,
        coverage: snap.coverage,
        agents,
        roster_source: source.into(),
        lead,
        rounds: a.rounds,
        grounded: a.common.grounded,
        timeout_secs: a.common.timeout.unwrap_or(cfg.timeout_secs),
        format: a.format,
        length: a.length.unwrap_or(cfg.length),
        out: a.out.map(|p| cwd.join(p)),
        cwd,
    })
}

pub fn guard_path(inp: &CritiqueInputs, path: &Path) -> Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| {
        let parent = path.parent().unwrap_or(Path::new("."));
        fs::canonicalize(parent)
            .unwrap_or_else(|_| parent.into())
            .join(path.file_name().unwrap_or_default())
    });
    for src in &inp.source_paths {
        if target.starts_with(src) || same_file(path, src) {
            return Err(exit(
                USAGE,
                format!(
                    "{} would overwrite review material. Choose another output directory",
                    path.display()
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((fs::metadata(a),fs::metadata(b)),(Ok(a),Ok(b)) if a.dev()==b.dev() && a.ino()==b.ino())
}

#[cfg(not(unix))]
fn same_file(_: &Path, _: &Path) -> bool {
    false
}

pub(super) fn guard_output(inp: &CritiqueInputs, dest: &Path, format: Format) -> Result<PathBuf> {
    let path = dest.join(match format {
        Format::Html => "critique.html",
        Format::Md => "critique.md",
    });
    guard_path(inp, &path)?;
    Ok(path)
}
