//! A mock UI: one self-contained HTML file that opens offline.

use super::{EmitOpts, Recipe};
use crate::schema::{obj, s};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Mock {
    pub title: String,
    pub html: String,
    #[serde(default)]
    pub notes: String,
}

pub struct MockRecipe;

const GUIDANCE: &str = "Content rules:
- html: one complete, self-contained HTML document: a doctype, inline <style> and inline <script> only. No external requests of any kind: no CDN scripts or stylesheets, no web fonts, no remote images (draw with CSS or inline SVG).
- Show every screen or state the brief asks for; when there are several, put them side by side or behind tabs in the one page.
- Light and dark themes through prefers-color-scheme, with colours defined once as CSS custom properties.
- Realistic content, never lorem ipsum or placeholder labels.
- Works at phone width (375px) with no horizontal scroll, and at desktop width.
- title: a name of two to four words. notes: one or two sentences on what the mock shows and what it leaves out.";

const MAX_BYTES: usize = 1_000_000;

/// External references that would make the page fetch something.
pub fn external_refs(html: &str) -> Vec<String> {
    let lower = html.to_lowercase();
    let mut found = Vec::new();
    let remote = |rest: &str| {
        let r = rest.trim_start_matches(['"', '\'', ' ']);
        r.starts_with("http://") || r.starts_with("https://") || r.starts_with("//")
    };
    for attr in ["src=", "srcset="] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(attr) {
            let at = from + i + attr.len();
            if remote(&lower[at..]) {
                found.push(snippet(&lower, at));
            }
            from = at;
        }
    }
    let mut from = 0;
    while let Some(i) = lower[from..].find("<link") {
        let start = from + i;
        let end = lower[start..]
            .find('>')
            .map(|e| start + e)
            .unwrap_or(lower.len());
        let tag = &lower[start..end];
        if let Some(h) = tag.find("href=") {
            if remote(&tag[h + 5..]) {
                found.push(snippet(&lower, start));
            }
        }
        from = end.max(start + 5);
    }
    let mut from = 0;
    while let Some(i) = lower[from..].find("url(") {
        let at = from + i + 4;
        if remote(&lower[at..]) {
            found.push(snippet(&lower, at));
        }
        from = at;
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

impl Recipe for MockRecipe {
    fn name(&self) -> &'static str {
        "mock"
    }
    fn describe(&self) -> &'static str {
        "a mock UI as one self-contained HTML file"
    }
    fn guidance(&self) -> &'static str {
        GUIDANCE
    }
    fn schema(&self) -> Value {
        obj(vec![("title", s()), ("html", s()), ("notes", s())])
    }
    fn validate(&self, v: &Value) -> Result<Value, String> {
        let m: Mock = crate::structured::typed(v)?;
        serde_json::to_value(m).map_err(|e| e.to_string())
    }
    fn machine_checks(&self, v: &Value) -> Vec<String> {
        let Ok(m) = serde_json::from_value::<Mock>(v.clone()) else {
            return vec!["the content does not match the mock schema".into()];
        };
        let mut f = Vec::new();
        let lower = m.html.to_lowercase();
        if !lower.contains("<html") || !lower.contains("</html>") {
            f.push("html is not a complete document (needs <html> … </html>)".into());
        }
        if m.html.len() > MAX_BYTES {
            f.push(format!(
                "html is {} bytes; keep it under {MAX_BYTES}",
                m.html.len()
            ));
        }
        let refs = external_refs(&m.html);
        if !refs.is_empty() {
            f.push(format!(
                "html makes external requests ({}); inline everything",
                refs.join("; ")
            ));
        }
        if !lower.contains("prefers-color-scheme") {
            f.push("html has no dark theme (prefers-color-scheme)".into());
        }
        if lower.contains("lorem ipsum") {
            f.push("html contains lorem ipsum; use realistic content".into());
        }
        f
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The mock shows every screen or state the brief asks for.",
            "Content is realistic: no lorem ipsum or placeholder labels.",
            "It is legible and coherent in both light and dark themes.",
            "The layout holds at phone width (375px) without horizontal scroll.",
        ]
    }
    fn present(&self, v: &Value) -> String {
        match serde_json::from_value::<Mock>(v.clone()) {
            Ok(m) => format!("title: {}\nnotes: {}\nhtml:\n{}", m.title, m.notes, m.html),
            Err(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        }
    }
    fn emit(&self, v: &Value, dir: &Path, _opts: &EmitOpts) -> Result<Vec<PathBuf>> {
        let m: Mock = serde_json::from_value(v.clone())?;
        let path = dir.join("mock.html");
        std::fs::write(&path, m.html)?;
        Ok(vec![path])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_external_requests() {
        assert!(external_refs("<script src=\"https://cdn.x/y.js\"></script>").len() == 1);
        assert!(external_refs("<link rel=stylesheet href='//fonts.x/css'>").len() == 1);
        assert!(external_refs("<div style=\"background:url(https://x/y.png)\">").len() == 1);
        assert!(external_refs(
            "<a href=\"https://example.com\">ok</a><img src=\"data:image/png;base64,AA\">"
        )
        .is_empty());
    }
}
