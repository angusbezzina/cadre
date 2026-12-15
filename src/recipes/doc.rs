//! A document of any kind (README, RFC, email, release notes): a title and
//! free-form sections. It is the one-pager's artifact mode, generalised: the
//! same content, checks, page and Markdown, without the one-page framing.
//! User recipes (`recipes::data`) are documents too, with their own guidance,
//! checks, required sections and word limits.

use super::onepager::{self, ArtifactOnePager, ArtifactSection, OnePager};
use super::{EmitOpts, Recipe};
use crate::config::Format;
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const GUIDANCE: &str = "Content rules:
- Write the finished document itself, complete and ready to use as-is. Do NOT write a plan, an outline, or commentary about the document.
- title: the document's name in two to six words, for the page title and file name.
- headline: its top heading as the reader should see it (or empty when the document opens straight into sections[0]).
- subhead: the line or paragraph directly under the headline (or empty).
- sections: the whole document in reading order. heading is the section heading (or empty for an unheaded block); body is the section's complete text, word for word. Separate paragraphs with blank lines; use `- ` or `1.` lists, `### ` subheadings, `**bold**`, `code` and [text](https://…) where the document calls for them.
- notes: only for extra deliverables the brief asks for beside the document (for example alternative subject lines with why the first wins). topic, decision, and by (participant letters). Usually empty.
- differing: each view a participant held that the document does not take. by is the letters that held it, view is the view in one sentence, outcome is overruled, partly (some of it was adopted) or open (still unresolved), why says in one sentence what decided it. Empty only when every participant agreed throughout.
Honour every fact, audience, tone rule and constraint in the brief. Never invent facts.";

pub const CHECKS: [&str; 4] = [
    "The document is the finished thing the brief asks for, complete and ready to use, not a plan or a report about it.",
    "It honours every fact, audience and constraint in the brief and invents nothing.",
    "Its order, headings and length suit its kind and its reader; nothing needed is missing and nothing is padding.",
    "Every substantial suggestion or disagreement not adopted appears under differing opinions with an honest reason.",
];

/// A document recipe: the built-in `doc`, or a user recipe made into one.
pub struct DocRecipe {
    pub name: &'static str,
    pub describe: &'static str,
    pub guidance: &'static str,
    pub checks: &'static [&'static str],
    /// Section headings the document must have, in this order.
    pub sections: &'static [&'static str],
    pub max_words: Option<usize>,
    pub section_max_words: Option<usize>,
    pub title_max_words: Option<usize>,
    /// The recipe's own HTML template (the one-pager's slots), if it has one.
    pub template: Option<&'static str>,
}

pub static DOC: DocRecipe = DocRecipe {
    name: "doc",
    describe: "a finished document",
    guidance: GUIDANCE,
    checks: &CHECKS,
    sections: &[],
    max_words: None,
    section_max_words: None,
    title_max_words: None,
    template: None,
};

fn words(s: &str) -> usize {
    s.split_whitespace().count()
}

impl DocRecipe {
    fn typed(v: &Value) -> Result<ArtifactOnePager, String> {
        crate::structured::typed(v)
    }

    fn extra_checks(&self, d: &ArtifactOnePager) -> Vec<String> {
        let mut f = Vec::new();
        if let Some(max) = self.title_max_words {
            let n = words(&d.title);
            if n > max {
                f.push(format!("the title has {n} words; use at most {max}"));
            }
        }
        if !self.sections.is_empty() {
            let have: Vec<String> = d
                .sections
                .iter()
                .map(|s| s.heading.trim().to_lowercase())
                .collect();
            let mut from = 0;
            for want in self.sections {
                let w = want.trim().to_lowercase();
                match have[from..].iter().position(|h| *h == w) {
                    Some(i) => from += i + 1,
                    None if have.contains(&w) => f.push(format!(
                        "the section \"{want}\" is out of order; follow the recipe's order"
                    )),
                    None => f.push(format!("the document has no \"{want}\" section")),
                }
            }
        }
        if let Some(max) = self.max_words {
            let n = words(&d.headline)
                + words(&d.subhead)
                + d.sections
                    .iter()
                    .map(|s| words(&s.heading) + words(&s.body))
                    .sum::<usize>();
            if n > max {
                f.push(format!(
                    "the document has {n} words; cut it to at most {max}"
                ));
            }
        }
        if let Some(max) = self.section_max_words {
            for (i, s) in d.sections.iter().enumerate() {
                let n = words(&s.body);
                if n > max {
                    let name = if s.heading.trim().is_empty() {
                        format!("section {}", i + 1)
                    } else {
                        format!("the \"{}\" section", s.heading.trim())
                    };
                    f.push(format!("{name} has {n} words; cut it to at most {max}"));
                }
            }
        }
        f
    }

    /// The page, through a template (the user's, or the recipe's own) or the
    /// viewer.
    fn page(&self, d: &ArtifactOnePager, opts: &EmitOpts) -> Result<String> {
        let p = OnePager::Artifact(d.clone());
        if let Some(t) = &opts.template {
            let template = std::fs::read_to_string(t)
                .with_context(|| format!("reading template {}", t.display()))?;
            return Ok(onepager::fill_template(&template, &p, opts));
        }
        if let Some(t) = self.template {
            return Ok(onepager::fill_template(t, &p, opts));
        }
        let bundle = crate::bundle::Bundle::from_doc(d, opts, false);
        let local = crate::bundle::local_data_for_collab(opts);
        Ok(crate::bundle::render_viewer(&bundle, local.as_ref()))
    }
}

/// The document as Markdown: an edited file as it now reads, else the
/// sections; then the panel's notes, how it was made and the footer.
pub fn markdown(d: &ArtifactOnePager, opts: &EmitOpts) -> String {
    if d.text.is_empty() {
        return onepager::markdown_for(&OnePager::Artifact(d.clone()), opts);
    }
    let mut m = d.text.trim_end().to_string();
    m.push_str("\n\n---\n");
    m.push_str(&opts.unresolved_checks_md());
    m.push_str(&opts.process_md());
    m.push_str(&opts.md_footer());
    m
}

/// A document read from a file's text: its first `# ` heading is the
/// headline, each `## ` heading starts a section, and text before the first
/// one is an unheaded section. Headings inside code fences are text.
pub fn from_text(name: &str, text: &str) -> ArtifactOnePager {
    let mut headline = String::new();
    let mut sections: Vec<ArtifactSection> = Vec::new();
    let mut cur = ArtifactSection {
        heading: String::new(),
        body: String::new(),
    };
    let mut fence = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
        }
        if !fence {
            if let Some(h) = line.strip_prefix("# ").filter(|_| headline.is_empty()) {
                headline = h.trim().to_string();
                continue;
            }
            if let Some(h) = line.strip_prefix("## ") {
                if !cur.heading.is_empty() || !cur.body.trim().is_empty() {
                    sections.push(cur);
                }
                cur = ArtifactSection {
                    heading: h.trim().to_string(),
                    body: String::new(),
                };
                continue;
            }
        }
        cur.body.push_str(line);
        cur.body.push('\n');
    }
    if !cur.heading.is_empty() || !cur.body.trim().is_empty() {
        sections.push(cur);
    }
    for s in &mut sections {
        s.body = s.body.trim_matches('\n').to_string();
    }
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let title = if (1..=6).contains(&words(&headline)) {
        headline.clone()
    } else {
        stem
    };
    ArtifactOnePager {
        title,
        headline,
        subhead: String::new(),
        sections,
        notes: vec![],
        differing: vec![],
        source: name.to_string(),
        text: text.to_string(),
    }
}

impl Recipe for DocRecipe {
    fn name(&self) -> &'static str {
        self.name
    }
    fn describe(&self) -> &'static str {
        self.describe
    }
    fn guidance(&self) -> &'static str {
        self.guidance
    }
    fn synthesis_rules(&self, _brief: &str, _mode: Option<onepager::OnePagerMode>) -> &'static str {
        onepager::ARTIFACT_SYNTHESIS_RULES
    }
    fn schema(&self) -> Value {
        onepager::OnePagerRecipe::artifact_schema()
    }
    fn validate(&self, v: &Value) -> Result<Value, String> {
        let d = Self::typed(v)?;
        serde_json::to_value(d).map_err(|e| e.to_string())
    }
    fn machine_checks(&self, v: &Value) -> Vec<String> {
        let Ok(d) = Self::typed(v) else {
            return vec!["the content does not match the document schema".into()];
        };
        let mut f = onepager::artifact_machine_checks(&d);
        f.extend(self.extra_checks(&d));
        f
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        self.checks.to_vec()
    }
    fn present(&self, v: &Value) -> String {
        match Self::typed(v) {
            Ok(d) if !d.text.is_empty() => d.text,
            Ok(d) => markdown(&d, &EmitOpts::default()),
            Err(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        }
    }
    fn markdown(&self, v: &Value, opts: &EmitOpts) -> Option<String> {
        Some(markdown(&Self::typed(v).ok()?, opts))
    }
    fn html(&self, v: &Value, opts: &EmitOpts) -> Result<Option<String>> {
        let d = Self::typed(v).map_err(anyhow::Error::msg)?;
        Ok(Some(self.page(&d, opts)?))
    }
    fn emit(&self, v: &Value, dir: &Path, opts: &EmitOpts) -> Result<Vec<PathBuf>> {
        let d = Self::typed(v).map_err(anyhow::Error::msg)?;
        let mut files = Vec::new();
        // An edited file is the deliverable: written as it now reads, under
        // its own name.
        if !d.source.is_empty() {
            let name = Path::new(&d.source)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "document.md".into());
            let path = dir.join(name);
            std::fs::write(&path, &d.text)?;
            files.push(path);
        }
        if opts.format == Format::Html || opts.template.is_some() {
            let path = dir.join(format!("{}.html", self.name));
            std::fs::write(&path, self.page(&d, opts)?)?;
            files.push(path);
        } else if d.source.is_empty() {
            let path = dir.join(format!("{}.md", self.name));
            std::fs::write(&path, markdown(&d, opts))?;
            files.push(path);
        }
        Ok(files)
    }
    fn edits_files(&self) -> bool {
        true
    }
    fn content_from_files(
        &self,
        files: &BTreeMap<String, String>,
        sources: &[String],
        _by: &BTreeMap<String, Vec<String>>,
        _why: &BTreeMap<String, Vec<String>>,
        _title: &str,
    ) -> Value {
        let name = sources.first().cloned().unwrap_or_default();
        let text = files.get(&name).cloned().unwrap_or_default();
        serde_json::to_value(from_text(&name, &text)).unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_markdown_file_reads_as_headline_and_sections() {
        let d = from_text(
            "README.md",
            "# Photo Sorter\n\nSorts photos.\n\n## Install\n\n```sh\n## not a heading\nmake\n```\n\n## Use\n\nRun it.\n",
        );
        assert_eq!(d.title, "Photo Sorter");
        assert_eq!(d.sections.len(), 3);
        assert_eq!(d.sections[0].heading, "");
        assert_eq!(d.sections[1].heading, "Install");
        assert!(d.sections[1].body.contains("## not a heading"));
        assert_eq!(d.sections[2].body, "Run it.");
        assert!(d.text.starts_with("# Photo Sorter"));
    }

    #[test]
    fn required_sections_and_word_limits_are_checked() {
        let r = DocRecipe {
            name: "notes",
            describe: "release notes",
            guidance: "",
            checks: &[],
            sections: &["Highlights", "Fixes"],
            max_words: Some(5),
            section_max_words: Some(3),
            title_max_words: Some(2),
            template: None,
        };
        let v = serde_json::json!({
            "title": "Release notes for 2.0", "headline": "", "subhead": "",
            "sections": [{"heading": "Fixes", "body": "one two three four"}, {"heading": "Highlights", "body": "x"}],
            "notes": [], "differing": []
        });
        let f = r.machine_checks(&v).join("\n");
        assert!(f.contains("title has 4 words"), "{f}");
        assert!(f.contains("\"Fixes\" is out of order"), "{f}");
        assert!(f.contains("cut it to at most 5"), "{f}");
        assert!(f.contains("\"Fixes\" section has 4 words"), "{f}");
    }
}
