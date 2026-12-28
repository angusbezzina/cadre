//! Sharing a run's page. Every page carries a Share menu (copy the Markdown,
//! download a clean copy, save a PDF) that works from the saved file alone.
//! A link is the one thing that needs an upload, so it is a command of its
//! own, `cadre share` (with `--dry-run` to preview files and warnings first).

use crate::config::{Config, Format};
use crate::critique::{self, CritiqueResult};
use crate::debate::Verdict;
use crate::exit::{exit, FAILED, USAGE};
use crate::recipes::{self, display_name, EmitOpts, Who};
use crate::store::{RunInputs, SCHEMA_VERSION};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The Share menu a page carries in its `{{share}}` slot.
const PARTIAL: &str = include_str!("../templates/share.html");
/// Where a run keeps the links made for it.
pub const SHARES: &str = "shares.json";

/// A file name for the page: its title in lower case, words joined by
/// hyphens.
pub fn slug(title: &str, run: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    let mut s = s.trim_end_matches('-').to_string();
    if s.len() > 60 {
        let cut = s[..60].rfind('-').unwrap_or(60);
        s.truncate(cut);
    }
    match (s.is_empty(), run.is_empty()) {
        (false, _) => s,
        (true, false) => format!("cadre-{run}"),
        (true, true) => "cadre".into(),
    }
}

/// The Share menu, with the page's Markdown and, once it has one, its link.
pub fn menu_html(title: &str, run: &str, md: &str, link: Option<&str>) -> String {
    let data = json!({
        "title": title,
        "file": slug(title, run),
        "run": run,
        "md": md,
        "link": link,
    });
    // Inside a <script> element, "</" would end it early.
    PARTIAL.replace("{{share_data}}", &data.to_string().replace('<', "\\u003c"))
}

/// What a page's `{{print}}` slot holds: the name a saved PDF takes, and a
/// footer on every printed sheet with the run and the page number.
pub fn print_head(title: &str, run: &str, footer: &str) -> String {
    let css = |s: &str| {
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace(['\n', '\r'], " ")
            .replace('<', "\\3c ")
    };
    format!(
        "<meta name=\"cadre-file\" content=\"{}\">\n<style>@page {{ @bottom-left {{ content: \"{}\"; font: 7.5pt/1.2 system-ui, sans-serif; color: #6b6b6b; }} @bottom-right {{ content: counter(page) \" / \" counter(pages); font: 7.5pt/1.2 system-ui, sans-serif; color: #6b6b6b; }} }}</style>",
        crate::util::html_escape(&slug(title, run)),
        css(footer)
    )
}

/// The one-line footer every page's Markdown ends with: the run, its date,
/// who took part and, once shared, the link.
pub fn md_footer(run: &str, date: &str, people: &[Who], link: Option<&str>) -> String {
    let mut parts = Vec::new();
    if !run.is_empty() {
        parts.push(format!("cadre run {run}"));
    }
    if !date.is_empty() {
        parts.push(date.to_string());
    }
    let names: Vec<String> = people.iter().map(agent_text).collect();
    if !names.is_empty() {
        parts.push(names.join(", "));
    }
    if let Some(l) = link {
        parts.push(l.to_string());
    }
    if parts.is_empty() {
        return String::new();
    }
    format!("\n---\n\n{}\n", crate::md::inline(&parts.join(" · ")))
}

/// "claude (claude-opus-4-5)", as the page names an agent.
pub fn agent_text(w: &Who) -> String {
    let name = display_name(w);
    match w.model.as_deref() {
        Some(m) if !name.ends_with(m) => format!("{name} ({m})"),
        _ => name,
    }
}

/// The page with everything that only works on this machine taken out:
/// each element marked `data-local` (the re-run button and dialog, the
/// "Get a link" item), as the page's own Download does in the browser.
pub fn strip_local(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some((start, name)) = next_local(rest) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let end = element_end(tail, &name).unwrap_or(tail.len());
        rest = &tail[end..];
        // The line the element sat on goes with it.
        if out.ends_with('\n') && rest.starts_with('\n') {
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// The next opening tag with a `data-local` attribute: where it starts and
/// its tag name.
fn next_local(s: &str) -> Option<(usize, String)> {
    let mut from = 0;
    while let Some(i) = s[from..].find(" data-local") {
        let at = from + i;
        let after = s[at + " data-local".len()..].chars().next();
        from = at + 1;
        if !matches!(after, Some(' ' | '>' | '=' | '/')) {
            continue;
        }
        let Some(open) = s[..at].rfind('<') else {
            continue;
        };
        if s[open..at].contains('>') {
            continue;
        }
        let name: String = s[open + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !name.is_empty() {
            return Some((open, name.to_ascii_lowercase()));
        }
    }
    None
}

/// Where the element opening at the start of `s` ends, past its closing tag.
fn element_end(s: &str, name: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    let open = format!("<{name}");
    let close = format!("</{name}>");
    if matches!(name, "script" | "style") {
        return lower.find(&close).map(|i| i + close.len());
    }
    let mut depth = 0usize;
    let mut i = 0;
    loop {
        let o = lower[i..].find(&open).map(|x| x + i);
        let c = lower[i..].find(&close).map(|x| x + i)?;
        match o {
            Some(o) if o < c => {
                let next = lower[o + open.len()..].chars().next();
                if matches!(next, Some(' ' | '>' | '\n' | '\t' | '/')) {
                    depth += 1;
                }
                i = o + open.len();
            }
            _ => {
                depth = depth.saturating_sub(1);
                i = c + close.len();
                if depth == 0 {
                    return Some(i);
                }
            }
        }
    }
}

/// External references that would make the page fetch something from the
/// network: a source, a stylesheet, a background. Links a reader clicks are
/// fine.
pub fn external_refs(html: &str) -> Vec<String> {
    let lower = html.to_lowercase();
    let mut found = Vec::new();
    let remote = |rest: &str| {
        let r = rest.trim_start_matches(['"', '\'', ' ']);
        r.starts_with("http://") || r.starts_with("https://") || r.starts_with("//")
    };
    for attr in ["src=", "srcset=", "href=", "url("] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(attr) {
            let at = from + i + attr.len();
            let is_anchor = attr == "href=" && {
                let tag_start = lower[..at].rfind('<').unwrap_or(0);
                lower[tag_start..].starts_with("<a ")
            };
            if remote(&lower[at..]) && !is_anchor {
                found.push(snippet(&lower, at));
            }
            from = at;
        }
    }
    if lower.contains("@import") {
        found.push("@import".into());
    }
    found
}

fn snippet(s: &str, at: usize) -> String {
    let mut end = (at + 60).min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[at..end].to_string()
}

/// A link made for a run.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Share {
    pub url: String,
    /// The raw GitHub gist URL when shared via `gist` (distinct from `url` when wrapped in the viewer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gist_url: Option<String>,
    /// The GitHub gist owner, when parsed from `gh gist create`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// `gist`, or `command` for the one in `[share]`.
    pub target: String,
    /// The gist's id, for taking it down.
    #[serde(default)]
    pub id: Option<String>,
    pub files: Vec<String>,
    pub created: String,
}

pub fn load(run_dir: &Path) -> Vec<Share> {
    std::fs::read_to_string(run_dir.join(SHARES))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save(run_dir: &Path, shares: &[Share]) -> Result<()> {
    let path = run_dir.join(SHARES);
    if shares.is_empty() {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    std::fs::write(path, serde_json::to_string_pretty(shares)? + "\n")?;
    Ok(())
}

/// The run's newest link, if it has been shared.
pub fn link(run_dir: Option<&Path>) -> Option<String> {
    load(run_dir?).last().map(|s| s.url.clone())
}

/// The run's newest raw gist URL, if it was shared via gist.
pub fn gist_link(run_dir: Option<&Path>) -> Option<String> {
    let s = load(run_dir?).pop()?;
    if let Some(g) = s.gist_url {
        return Some(g);
    }
    if s.target == "gist" && s.url.contains("gist.github.com/") {
        return Some(s.url);
    }
    None
}

/// A run's shareable artifacts, rendered from what the run kept.
pub struct Rendered {
    pub title: String,
    pub md: String,
    /// Versioned `cadre.json` bundle stripped of local-only paths and rerun data.
    pub json: String,
    /// Clean offline HTML (written only when a custom `[share] command` uses `{html}`).
    pub html: Option<String>,
    /// Agent text the page is made from, for the check for secrets.
    pub source: String,
}

fn read_json(p: &Path) -> Result<Value> {
    let t = std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
    Ok(serde_json::from_str(&t)?)
}

pub fn render_run(dir: &Path, need_html: bool) -> Result<Rendered> {
    let result = read_json(&dir.join("result.json")).map_err(|_| {
        exit(
            USAGE,
            format!(
                "run {} has no result yet; `cadre resume` finishes it",
                dir.display()
            ),
        )
    })?;
    let bundle = crate::bundle::Bundle::for_share(dir)?;
    let bundle_json = serde_json::to_string_pretty(&bundle)?;
    if result["kind"] == "critique" {
        return Ok(Rendered {
            html: need_html.then(|| crate::bundle::render_viewer(&bundle, None)),
            title: bundle.title,
            md: bundle.markdown,
            json: bundle_json,
            source: String::new(), // the bundle includes all disclosed review material
        });
    }
    if result["kind"] == "debate" {
        let v: Verdict = serde_json::from_value(result.clone()).map_err(|e| {
            exit(
                USAGE,
                format!("run {} was made by an older cadre: {e}", dir.display()),
            )
        })?;
        let html = if need_html {
            Some(strip_local(&crate::bundle::render_viewer(&bundle, None)))
        } else {
            None
        };
        return Ok(Rendered {
            title: crate::report::title(&v),
            md: crate::report::markdown(Some(dir), &v),
            json: bundle_json,
            html,
            source: result.to_string(),
        });
    }
    let name = result["recipe"].as_str().unwrap_or("");
    let recipe = recipes::for_run(dir, name)
        .ok_or_else(|| exit(USAGE, format!("run {} has no page", dir.display())))?;
    let content = read_json(&dir.join("out").join("content.json"))?;
    let opts = EmitOpts::for_run(dir, &result, Format::Html, None);
    let Some(md) = recipe.markdown(&content, &opts) else {
        return Err(exit(
            USAGE,
            format!("{name} runs have no page to share; `cadre apply` files an epic"),
        ));
    };
    let html = if need_html {
        Some(strip_local(&crate::bundle::render_viewer(&bundle, None)))
    } else {
        None
    };
    Ok(Rendered {
        title: recipe.title(&content),
        md,
        json: bundle_json,
        html,
        source: content.to_string(),
    })
}

/// Writes the run's pages again where it keeps them (its out/ and the --out
/// folder it was given), so each knows its link. Only pages already there
/// are written.
pub fn rerender(dir: &Path) -> Result<Vec<PathBuf>> {
    let result = read_json(&dir.join("result.json"))?;
    let inputs: Option<RunInputs> = read_json(&dir.join("run.json"))
        .ok()
        .and_then(|r| serde_json::from_value(r["inputs"].clone()).ok());
    let mut dests = vec![dir.join("out")];
    let extra = match &inputs {
        Some(RunInputs::Debate(i)) => i.out.clone(),
        Some(RunInputs::Collab(i)) => i.out.clone(),
        Some(RunInputs::Critique(i)) => i.out.clone(),
        None => None,
    };
    if let Some(o) = extra {
        let o = if o.is_absolute() {
            o
        } else {
            match &inputs {
                Some(RunInputs::Debate(i)) => i.cwd.join(o),
                Some(RunInputs::Collab(i)) => i.cwd.join(o),
                Some(RunInputs::Critique(i)) => i.cwd.join(o),
                None => o,
            }
        };
        if o != dir.join("out") {
            dests.push(o);
        }
    }
    let mut written = Vec::new();
    if let Some(RunInputs::Critique(i)) = &inputs {
        let r: CritiqueResult = serde_json::from_value(result)?;
        for d in dests {
            // The link changes the local HTML share menu only. A later
            // critique may have reused the same external output directory.
            let page = d.join("critique.html");
            if !page.exists() {
                continue;
            }
            critique::guard_path(i, &page)?;
            let html = std::fs::read_to_string(&page)?;
            let saved = html
                .split_once(r#"id="cadre-bundle">"#)
                .and_then(|(_, body)| body.split_once("</script>"))
                .and_then(|(body, _)| serde_json::from_str::<Value>(body).ok());
            if let Some(saved) = saved.filter(|b| b["run"] == r.run) {
                let length =
                    serde_json::from_value(saved["critique"]["length"].clone()).unwrap_or(i.length);
                written.push(critique::write(&r, i, &d, length, Format::Html)?);
            }
        }
        return Ok(written);
    }
    if result["kind"] == "debate" {
        let Ok(v) = serde_json::from_value::<Verdict>(result) else {
            return Ok(written);
        };
        for d in dests {
            if d.join(crate::report::FILE).exists() {
                written.push(crate::report::write(dir, &v, &d, None)?);
            }
        }
        return Ok(written);
    }
    let name = result["recipe"].as_str().unwrap_or("");
    let Some(recipe) = recipes::for_run(dir, name) else {
        return Ok(written);
    };
    let Ok(content) = read_json(&dir.join("out").join("content.json")) else {
        return Ok(written);
    };
    let template = match &inputs {
        Some(RunInputs::Collab(i)) => i.template.clone().filter(|t| t.exists()),
        _ => None,
    };
    for d in dests {
        for format in [Format::Html, Format::Md] {
            let file = d.join(format!(
                "{name}.{}",
                if format == Format::Html { "html" } else { "md" }
            ));
            if !file.exists() {
                continue;
            }
            let template = if format == Format::Html {
                template.clone()
            } else {
                None
            };
            let opts = EmitOpts::for_run(dir, &result, format, template);
            if format == Format::Md {
                if let Some(md) = recipe.markdown(&content, &opts) {
                    std::fs::write(&file, md)?;
                    written.push(file);
                }
            } else {
                written.extend(recipe.emit(&content, &d, &opts)?);
            }
        }
    }
    Ok(written)
}

/// What looks like a credential in the text: a short description of each
/// kind found, with its start, so the person can find it.
pub fn secrets(text: &str) -> Vec<String> {
    const KINDS: [(&str, usize, &str); 12] = [
        ("sk-", 20, "an API key"),
        ("ghp_", 30, "a GitHub token"),
        ("gho_", 30, "a GitHub token"),
        ("ghs_", 30, "a GitHub token"),
        ("ghu_", 30, "a GitHub token"),
        ("github_pat_", 30, "a GitHub token"),
        ("glpat-", 20, "a GitLab token"),
        ("AKIA", 16, "an AWS access key"),
        ("AIza", 30, "a Google API key"),
        ("xoxb-", 20, "a Slack token"),
        ("xoxp-", 20, "a Slack token"),
        ("-----BEGIN ", 0, "a private key"),
    ];
    let mut found: Vec<String> = Vec::new();
    for (prefix, min, what) in KINDS {
        let mut from = 0;
        while let Some(i) = text[from..].find(prefix) {
            let at = from + i;
            from = at + prefix.len();
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric()) {
                continue;
            }
            let token: String = text[at + prefix.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            let hit = if min == 0 {
                text[at..].contains("PRIVATE KEY")
            } else {
                token.len() >= min
            };
            if hit {
                let line = if min == 0 {
                    format!("{what} (-----BEGIN …)")
                } else {
                    format!("{what} ({prefix}{}…)", &token[..4.min(token.len())])
                };
                if !found.contains(&line) {
                    found.push(line);
                }
            }
        }
    }
    found
}

pub struct Args {
    pub run: String,
    pub dry_run: bool,
    pub remove: bool,
    pub json: bool,
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@,+=".contains(c))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn kb(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else {
        format!("{:.0} KB", n as f64 / 1024.0)
    }
}

/// Runs a program and returns its stdout; a failure carries its stderr.
fn run(c: &mut Command, what: &str) -> Result<String> {
    let o = c
        .output()
        .map_err(|e| exit(FAILED, format!("{what} could not start: {e}")))?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let out = String::from_utf8_lossy(&o.stdout);
        let msg = if err.trim().is_empty() { out } else { err };
        return Err(exit(
            FAILED,
            format!("{what} failed: {}", crate::util::truncate(msg.trim(), 800)),
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).to_string())
}

/// The last web address a program printed.
fn url_in(out: &str) -> Option<String> {
    out.split_whitespace()
        .rev()
        .find(|w| w.starts_with("https://") || w.starts_with("http://"))
        .map(|w| w.trim_end_matches(['.', ',', ')', '"', '\'']).to_string())
}

/// Parses `(owner, id)` from a GitHub gist URL such as
/// `https://gist.github.com/<owner>/<id>` or `https://gist.github.com/<id>`.
pub fn parse_gist_url(url: &str) -> (Option<String>, Option<String>) {
    let trimmed = url.trim().trim_end_matches('/');
    let after_host = trimmed
        .split_once("gist.github.com/")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let parts: Vec<&str> = after_host.split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [owner, id, ..] => (Some((*owner).to_string()), Some((*id).to_string())),
        [id] => (None, Some((*id).to_string())),
        _ => (None, None),
    }
}

/// Builds the live interactive viewer URL for a GitHub gist, or falls back to
/// the raw gist URL when `viewer_url` is disabled (`None`) or no gist id exists.
pub fn viewer_link(
    viewer_url: Option<&str>,
    gist_url: &str,
    owner: Option<&str>,
    id: Option<&str>,
) -> String {
    let (Some(base), Some(id)) = (viewer_url.map(str::trim).filter(|s| !s.is_empty()), id) else {
        return gist_url.to_string();
    };
    let normalized = if base.ends_with('/') || base.ends_with(".html") || base.contains('#') {
        base.to_string()
    } else {
        format!("{base}/")
    };
    match owner {
        Some(o) if !o.is_empty() => format!("{normalized}#g={o}/{id}"),
        _ => format!("{normalized}#g={id}"),
    }
}

fn gh() -> Result<PathBuf> {
    crate::util::which("gh").ok_or_else(|| {
        exit(
            USAGE,
            "cadre share uploads with the GitHub CLI, and `gh` is not installed. Install it and run `gh auth login`, or set `[share] command` in your config to upload somewhere else",
        )
    })
}

pub fn cmd(a: Args, cfg: &Config) -> Result<i32> {
    let dir = crate::store::resolve(&a.run)?;
    let run_id = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let inputs: Option<RunInputs> = read_json(&dir.join("run.json"))
        .ok()
        .and_then(|r| serde_json::from_value(r["inputs"].clone()).ok());
    if let Some(RunInputs::Critique(i)) = &inputs {
        critique::guard_path(i, &dir.join(SHARES))?;
    }
    if a.remove {
        return remove(&dir, &run_id, cfg, a.json);
    }
    let need_html = cfg
        .share_command
        .as_deref()
        .is_some_and(|c| c.contains("{html}"));
    let page = render_run(&dir, need_html)?;
    let slug = slug(&page.title, &run_id);
    let out = dir.join("share");
    std::fs::create_dir_all(&out)?;
    // The Markdown first: a gist lists its files by name, and opens on the first.
    let md_path = out.join(format!("{slug}.md"));
    let json_path = out.join("cadre.json");
    let html_path = out.join(format!("{slug}.page.html"));
    let mut files: Vec<(PathBuf, String)> = vec![
        (md_path.clone(), page.md.clone()),
        (json_path.clone(), page.json.clone()),
    ];
    if let Some(html) = &page.html {
        files.push((html_path.clone(), html.clone()));
    }
    if let Some(RunInputs::Critique(i)) = &inputs {
        for (p, _) in &files {
            critique::guard_path(i, p)?;
        }
    }
    for (p, body) in &files {
        std::fs::write(p, body)?;
    }

    let target = match &cfg.share_command {
        Some(c) => format!("the command in your config ({c})"),
        None => "a secret GitHub gist".to_string(),
    };
    let mut warnings = Vec::new();
    let (grounded, cwd, context) = match &inputs {
        Some(RunInputs::Debate(i)) => (i.grounded, i.cwd.clone(), i.context.clone()),
        Some(RunInputs::Collab(i)) => (i.grounded, i.cwd.clone(), i.context.clone()),
        Some(RunInputs::Critique(i)) => {
            warnings.push("the critique includes review history and potentially sensitive evidence excerpts from the subject or context. Inspect both the Markdown and cadre.json before sharing".into());
            (i.grounded, i.cwd.clone(), vec![])
        }
        None => (false, PathBuf::new(), vec![]),
    };
    if grounded {
        warnings.push(format!(
            "the agents could read {} during this run, so the page may quote files from it",
            cwd.display()
        ));
    }
    if !context.is_empty() {
        let names: Vec<&str> = context.iter().map(|c| c.name.as_str()).collect();
        warnings.push(format!(
            "the run was given {} ({}), so the page may quote it",
            if names.len() == 1 {
                "a file".to_string()
            } else {
                format!("{} files", names.len())
            },
            names.join(", ")
        ));
    }
    for s in secrets(&format!("{}\n{}\n{}", page.md, page.json, page.source)) {
        warnings.push(format!(
            "the page contains what looks like {s}; check it before you share"
        ));
    }

    let names: Vec<String> = files.iter().map(|(p, _)| p.display().to_string()).collect();
    if a.dry_run {
        let v = json!({
            "schemaVersion": SCHEMA_VERSION, "run": run_id, "dry_run": true,
            "target": if cfg.share_command.is_some() { "command" } else { "gist" },
            "files": names, "warnings": warnings, "url": null, "gist_url": null,
        });
        if a.json {
            println!("{}", serde_json::to_string_pretty(&v)?);
        } else {
            println!("Would upload to {target}:");
            for (p, body) in &files {
                println!("  {:<10} {}", kb(body.len()), p.display());
            }
            for w in &warnings {
                println!("Warning: {w}.");
            }
            println!("Nothing was uploaded. `cadre share {run_id}` uploads it.");
        }
        return Ok(0);
    }

    if !a.json {
        for w in &warnings {
            eprintln!("Warning: {w}.");
        }
    }

    let (url, gist_url, owner, id, target_name) = match &cfg.share_command {
        Some(c) => {
            let line = crate::util::subst(
                c,
                &[
                    ("md", &shell_quote(&md_path.display().to_string())),
                    ("json", &shell_quote(&json_path.display().to_string())),
                    ("html", &shell_quote(&html_path.display().to_string())),
                    ("title", &shell_quote(&page.title)),
                    ("run", &shell_quote(&run_id)),
                ],
            );
            let out = run(
                Command::new("sh").arg("-c").arg(&line),
                "the [share] command",
            )?;
            let url = url_in(&out).ok_or_else(|| {
                exit(
                    FAILED,
                    "the [share] command printed no link; it should print the page's URL",
                )
            })?;
            (url, None, None, None, "command")
        }
        None => {
            let gh = gh()?;
            let desc = format!("{} (cadre run {run_id})", page.title);
            let out = run(
                Command::new(gh)
                    .args(["gist", "create", "--desc", &desc])
                    .arg(&md_path)
                    .arg(&json_path),
                "gh gist create",
            )?;
            let gist_url =
                url_in(&out).ok_or_else(|| exit(FAILED, "gh gist create printed no link"))?;
            let (owner, id) = parse_gist_url(&gist_url);
            let url = viewer_link(
                cfg.share_viewer_url.as_deref(),
                &gist_url,
                owner.as_deref(),
                id.as_deref(),
            );
            (url, Some(gist_url), owner, id, "gist")
        }
    };
    let mut shares = load(&dir);
    shares.push(Share {
        url: url.clone(),
        gist_url: gist_url.clone(),
        owner,
        target: target_name.into(),
        id,
        files: files
            .iter()
            .filter_map(|(p, _)| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .collect(),
        created: crate::util::iso_now(),
    });
    save(&dir, &shares)?;
    let pages = rerender(&dir)?;
    let v = json!({
        "schemaVersion": SCHEMA_VERSION, "run": run_id, "url": url,
        "gist_url": gist_url,
        "target": target_name, "files": names, "warnings": warnings,
        "pages": pages,
    });
    if a.json {
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!("{url}");
        if let Some(g) = &gist_url {
            if g != &url {
                println!("Gist: {g}");
            }
        }
        if target_name == "gist" {
            println!("A secret gist: anyone with the link can read it.");
        }
        if !pages.is_empty() {
            println!("The page's Share menu now copies this link.");
        }
        println!("Take it down: cadre share {run_id} --remove");
    }
    Ok(0)
}

fn remove(dir: &Path, run_id: &str, cfg: &Config, json: bool) -> Result<i32> {
    let mut shares = load(dir);
    let Some(last) = shares.pop() else {
        return Err(exit(
            USAGE,
            format!("run {run_id} has not been shared; there is nothing to remove"),
        ));
    };
    match last.target.as_str() {
        "gist" => {
            let gh = gh()?;
            let id = last.id.clone().unwrap_or_else(|| last.url.clone());
            // Newer gh asks to confirm unless told --yes; older gh has no --yes.
            let first = run(
                Command::new(&gh).args(["gist", "delete", &id, "--yes"]),
                "gh gist delete",
            );
            if let Err(e) = first {
                if !format!("{e}").contains("unknown flag") {
                    return Err(e);
                }
                run(
                    Command::new(&gh).args(["gist", "delete", &id]),
                    "gh gist delete",
                )?;
            }
        }
        _ => {
            let Some(c) = &cfg.share_remove_command else {
                return Err(exit(
                    USAGE,
                    format!(
                        "{} was uploaded with your [share] command; set `[share] remove_command` to take it down, or remove it by hand",
                        last.url
                    ),
                ));
            };
            let line = crate::util::subst(
                c,
                &[
                    ("url", &shell_quote(&last.url)),
                    ("run", &shell_quote(run_id)),
                ],
            );
            run(
                Command::new("sh").arg("-c").arg(&line),
                "the [share] remove_command",
            )?;
        }
    }
    save(dir, &shares)?;
    let pages = rerender(dir)?;
    let v = json!({
        "schemaVersion": SCHEMA_VERSION, "run": run_id, "removed": last.url,
        "pages": pages,
    });
    if json {
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!("Removed {}", last.url);
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Cache The Feed", "r1"), "cache-the-feed");
        assert_eq!(
            slug("Debate: Should we use **SQLite**?", "r1"),
            "debate-should-we-use-sqlite"
        );
        assert_eq!(slug("…", "r1"), "cadre-r1");
        assert!(slug(&"word ".repeat(30), "r").len() <= 60);
    }

    #[test]
    fn local_elements_are_stripped() {
        let html = "<div class=\"run\"><time>x</time><button type=\"button\" class=\"rerun\" data-local hidden><svg></svg></button></div>\n<ul><li>keep</li><li role=\"none\" data-local><button>go</button></li></ul>\n<dialog id=\"d\" data-local><form><dialog>n</dialog></form></dialog>\n<script type=\"application/json\" id=\"run-data\" data-local>{\"a\":\"</div>\"}</script>\n<p>end</p><script>q(\"[data-local]\")</script>";
        let out = strip_local(html);
        assert_eq!(
            out,
            "<div class=\"run\"><time>x</time></div>\n<ul><li>keep</li></ul>\n<p>end</p><script>q(\"[data-local]\")</script>"
        );
    }

    #[test]
    fn finds_external_requests() {
        assert_eq!(external_refs("<img src=\"https://cdn.x/y.png\">").len(), 1);
        assert_eq!(
            external_refs("<link rel=stylesheet href='//fonts.x/css'>").len(),
            1
        );
        assert_eq!(
            external_refs("<div style=\"background:url(https://x/y.png)\">").len(),
            1
        );
        assert!(external_refs(
            "<a href=\"https://example.com\">ok</a><img src=\"data:image/png;base64,AA\">"
        )
        .is_empty());
    }

    #[test]
    fn parses_gist_urls_and_builds_viewer_links() {
        assert_eq!(
            parse_gist_url("https://gist.github.com/angusbezzina/abc123def/"),
            (Some("angusbezzina".into()), Some("abc123def".into()))
        );
        assert_eq!(
            parse_gist_url("https://gist.github.com/abc123def"),
            (None, Some("abc123def".into()))
        );
        assert_eq!(
            viewer_link(
                Some("https://angusbezzina.github.io/cadre/view"),
                "https://gist.github.com/angusbezzina/abc123def",
                Some("angusbezzina"),
                Some("abc123def")
            ),
            "https://angusbezzina.github.io/cadre/view/#g=angusbezzina/abc123def"
        );
        assert_eq!(
            viewer_link(
                Some("https://angusbezzina.github.io/cadre/view/"),
                "https://gist.github.com/abc123def",
                None,
                Some("abc123def")
            ),
            "https://angusbezzina.github.io/cadre/view/#g=abc123def"
        );
        assert_eq!(
            viewer_link(
                None,
                "https://gist.github.com/angusbezzina/abc123def",
                Some("angusbezzina"),
                Some("abc123def")
            ),
            "https://gist.github.com/angusbezzina/abc123def"
        );
    }

    #[test]
    fn finds_likely_secrets() {
        let s = secrets(
            "key sk-ant-REDACTEDREDACTEDREDACTED1234 and AKIAABCDEFGHIJKLMNOP; desk-top is fine",
        );
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(s[0].starts_with("an API key (sk-ant"));
        assert!(secrets("ask-the-team, sk-short").is_empty());
        assert_eq!(secrets("-----BEGIN OPENSSH PRIVATE KEY-----").len(), 1);
    }

    #[test]
    fn the_footer_names_the_run_and_its_agents() {
        let who = Who {
            label: "A".into(),
            agent: "codex".into(),
            model: Some("gpt-5".into()),
            lead: false,
        };
        let f = md_footer("r1", "1 January 2027", &[who], Some("https://g/x"));
        assert_eq!(
            f,
            "\n---\n\ncadre run r1 · 1 January 2027 · codex (gpt-5) · https://g/x\n"
        );
        assert_eq!(md_footer("", "", &[], None), "");
    }

    #[test]
    fn print_head_escapes_into_css() {
        let h = print_head("A \"quoted\" title", "r1", "cadre run r1 · \"x\"</style>");
        assert!(h.contains("content=\"a-quoted-title\""));
        assert!(h.contains("\\\"x\\\"\\3c /style>"));
        assert!(!h.contains("</style>\""));
    }
}
