//! A set of files (a script, a config, an SVG, a small code change). Agents
//! write each file whole, or with `--from` propose edits to files that exist.
//! cadre writes the files only under the run's out/files and `--out`, through
//! `edits::write_under`, and never runs any of them.

use super::{EmitOpts, Recipe};
use crate::config::Format;
use crate::schema::{arr, obj, s};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 50;
const MAX_BYTES: usize = 256 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileSet {
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub files: Vec<FileOut>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileOut {
    pub path: String,
    pub content: String,
    #[serde(default)]
    pub why: String,
    /// The participant letters the file came from.
    #[serde(default, deserialize_with = "crate::debate::letters")]
    pub by: Vec<String>,
}

pub struct FilesRecipe;

const GUIDANCE: &str = "Content rules:
- title: what the files are, in two to six words.
- summary: one or two sentences on what the files do together and how to use them.
- files: every file to write, each complete. path is relative to the folder the files land in (never starting with / and never using ..); content is the whole file exactly as it should be saved; why says in one sentence what the file is for; by lists the letters of the drafts it came from.
- Write only the files the brief needs, and nothing that deletes, downloads or runs anything the brief did not ask for. cadre writes the files; it never runs them.";

fn typed(v: &Value) -> Result<FileSet, String> {
    crate::structured::typed(v)
}

/// A fence longer than any run of backticks in `text`.
fn fence(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

fn language(path: &str) -> &str {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("")
}

/// The files as Markdown: each under its path, in a code block.
pub fn markdown(f: &FileSet, opts: &EmitOpts) -> String {
    use crate::md::{block, inline};
    let mut m = format!("# {}\n", inline(&f.title));
    if !f.summary.trim().is_empty() {
        m.push_str(&format!("\n{}\n", block(&f.summary)));
    }
    for file in &f.files {
        m.push_str(&format!("\n## `{}`\n\n", file.path.replace('`', "'")));
        let mut about = file.why.trim().to_string();
        if !file.by.is_empty() {
            let names: Vec<String> = file.by.iter().map(|l| opts.name_of(l)).collect();
            about.push_str(&format!(" (from {})", names.join(", ")));
        }
        if !about.trim().is_empty() {
            m.push_str(&format!("{}\n\n", inline(about.trim())));
        }
        let f = fence(&file.content);
        m.push_str(&format!(
            "{f}{}\n{}\n{f}\n",
            language(&file.path),
            file.content.trim_end_matches('\n')
        ));
    }
    m.push_str(&opts.unresolved_checks_md());
    m.push_str(&opts.process_md());
    m.push_str(&opts.md_footer());
    m
}

impl Recipe for FilesRecipe {
    fn name(&self) -> &'static str {
        "files"
    }
    fn describe(&self) -> &'static str {
        "a set of files"
    }
    fn guidance(&self) -> &'static str {
        GUIDANCE
    }
    fn synthesis_rules(
        &self,
        _brief: &str,
        _mode: Option<super::onepager::OnePagerMode>,
    ) -> &'static str {
        "Write every file out in full. Never refer back to a draft or leave a placeholder for code a draft had."
    }
    fn schema(&self) -> Value {
        obj(vec![
            ("title", s()),
            ("summary", s()),
            (
                "files",
                arr(obj(vec![
                    ("path", s()),
                    ("content", s()),
                    ("why", s()),
                    ("by", arr(s())),
                ])),
            ),
        ])
    }
    fn validate(&self, v: &Value) -> Result<Value, String> {
        let f = typed(v)?;
        serde_json::to_value(f).map_err(|e| e.to_string())
    }
    fn machine_checks(&self, v: &Value) -> Vec<String> {
        let Ok(set) = typed(v) else {
            return vec!["the content does not match the file set schema".into()];
        };
        let mut f = Vec::new();
        if set.files.is_empty() {
            f.push("there are no files; write each file the brief needs in full".into());
        }
        if set.files.len() > MAX_FILES {
            f.push(format!(
                "there are {} files; keep it to at most {MAX_FILES}",
                set.files.len()
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for file in &set.files {
            match crate::edits::safe_rel(&file.path) {
                Err(e) => f.push(e),
                Ok(p) if !seen.insert(p.clone()) => f.push(format!(
                    "`{}` appears twice; write each file once",
                    p.display()
                )),
                Ok(_) => {}
            }
            if file.content.trim().is_empty() {
                f.push(format!("`{}` is empty", file.path.trim()));
            }
            if file.content.len() > MAX_BYTES {
                f.push(format!(
                    "`{}` is {} KB; keep each file under {} KB",
                    file.path.trim(),
                    file.content.len() / 1024,
                    MAX_BYTES / 1024
                ));
            }
        }
        f
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The files do what the brief asks, completely, with no placeholder or elided code.",
            "The files agree with each other: names, paths, imports and references match.",
            "Nothing in the files deletes, downloads or runs anything the brief did not ask for.",
            "Each file's why is accurate and each path is where the brief needs the file.",
        ]
    }
    fn present(&self, v: &Value) -> String {
        match typed(v) {
            Ok(f) => markdown(&f, &EmitOpts::default()),
            Err(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        }
    }
    fn title(&self, v: &Value) -> String {
        v["title"].as_str().unwrap_or("").trim().to_string()
    }
    fn markdown(&self, v: &Value, opts: &EmitOpts) -> Option<String> {
        Some(markdown(&typed(v).ok()?, opts))
    }
    fn html(&self, v: &Value, opts: &EmitOpts) -> Result<Option<String>> {
        let f = typed(v).map_err(anyhow::Error::msg)?;
        let bundle = crate::bundle::Bundle::from_files(&f, opts, false);
        let local = crate::bundle::local_data_for_collab(opts);
        Ok(Some(crate::bundle::render_viewer(&bundle, local.as_ref())))
    }
    /// The page first, then each file under out/files.
    fn emit(&self, v: &Value, dir: &Path, opts: &EmitOpts) -> Result<Vec<PathBuf>> {
        let set = typed(v).map_err(anyhow::Error::msg)?;
        let mut out = Vec::new();
        let page = if opts.format == Format::Md {
            let p = dir.join("files.md");
            std::fs::write(&p, markdown(&set, opts))?;
            p
        } else {
            let p = dir.join("files.html");
            std::fs::write(&p, self.html(v, opts)?.unwrap_or_default())?;
            p
        };
        out.push(page);
        let root = dir.join("files");
        for file in &set.files {
            match crate::edits::write_under(&root, &file.path, &file.content, &[]) {
                Ok(p) => out.push(p),
                Err(e) => eprintln!("  · skipped {}: {e}", file.path.trim()),
            }
        }
        Ok(out)
    }
    /// `--out` receives the files themselves at their paths; the page stays in
    /// the run.
    fn deliver(
        &self,
        v: &Value,
        files: &[PathBuf],
        _out_dir: &Path,
        dest: &Path,
        protect: &[PathBuf],
    ) -> Result<Vec<PathBuf>> {
        let set = typed(v).map_err(anyhow::Error::msg)?;
        let mut out: Vec<PathBuf> = files.iter().take(1).cloned().collect();
        for file in &set.files {
            let p = crate::edits::write_under(dest, &file.path, &file.content, protect)
                .map_err(|e| crate::exit::exit(crate::exit::USAGE, e))?;
            out.push(p);
        }
        Ok(out)
    }
    fn edits_files(&self) -> bool {
        true
    }
    fn content_from_files(
        &self,
        files: &BTreeMap<String, String>,
        sources: &[String],
        by: &BTreeMap<String, Vec<String>>,
        why: &BTreeMap<String, Vec<String>>,
        title: &str,
    ) -> Value {
        let changed: Vec<FileOut> = by
            .iter()
            .filter_map(|(path, letters)| {
                Some(FileOut {
                    path: path.clone(),
                    content: files.get(path)?.clone(),
                    why: why.get(path).map(|w| w.join(" ")).unwrap_or_default(),
                    by: letters.clone(),
                })
            })
            .collect();
        let created: Vec<&str> = changed
            .iter()
            .filter(|f| !sources.contains(&f.path))
            .map(|f| f.path.as_str())
            .collect();
        let edited: Vec<&str> = changed
            .iter()
            .filter(|f| sources.contains(&f.path))
            .map(|f| f.path.as_str())
            .collect();
        let mut summary = Vec::new();
        if !edited.is_empty() {
            summary.push(format!("Edited {}.", edited.join(", ")));
        }
        if !created.is_empty() {
            summary.push(format!("Created {}.", created.join(", ")));
        }
        if summary.is_empty() {
            summary.push("No edit was accepted; the files are unchanged.".into());
        }
        serde_json::to_value(FileSet {
            title: title.to_string(),
            summary: summary.join(" "),
            files: changed,
        })
        .unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_and_duplicate_paths_fail_the_machine_checks() {
        let v = serde_json::json!({"title": "T", "summary": "", "files": [
            {"path": "/etc/x", "content": "a", "why": "", "by": []},
            {"path": "../x", "content": "a", "why": "", "by": []},
            {"path": "a.txt", "content": "a", "why": "", "by": []},
            {"path": "./a.txt", "content": "a", "why": "", "by": []}
        ]});
        let f = FilesRecipe.machine_checks(&v).join("\n");
        assert!(
            f.contains("absolute") && f.contains("..") && f.contains("twice"),
            "{f}"
        );
    }

    #[test]
    fn markdown_fences_outlast_the_content() {
        let f = FileSet {
            title: "T".into(),
            summary: String::new(),
            files: vec![FileOut {
                path: "README.md".into(),
                content: "```sh\nmake\n```\n".into(),
                why: "Docs.".into(),
                by: vec![],
            }],
        };
        let m = markdown(&f, &EmitOpts::default());
        assert!(m.contains("````md\n```sh"), "{m}");
    }
}
