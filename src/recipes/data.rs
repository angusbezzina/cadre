//! Recipes as data. A folder holding `recipe.toml` (and optionally an HTML
//! template) defines a kind of document: what it is, how to write it, the
//! checklist reviewers judge it by, the sections it must have and its word
//! limits. Folders are found in `<config dir>/recipes/<name>` (next to
//! config.toml) and `./.cadre/recipes/<name>`; a project recipe overrides a
//! user one of the same name. A run keeps its own copy of the recipe in
//! run.json, so resume, rerun and show do not depend on the folder.

use super::doc::{self, DocRecipe};
use crate::exit::{exit, USAGE};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE: &str = "recipe.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeToml {
    describe: String,
    guidance: String,
    #[serde(default)]
    checks: Vec<String>,
    #[serde(default)]
    sections: Vec<String>,
    max_words: Option<usize>,
    section_max_words: Option<usize>,
    title_max_words: Option<usize>,
    template: Option<String>,
}

/// A user recipe, as loaded and validated.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecipeDef {
    pub name: String,
    pub describe: String,
    pub guidance: String,
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub sections: Vec<String>,
    #[serde(default)]
    pub max_words: Option<usize>,
    #[serde(default)]
    pub section_max_words: Option<usize>,
    #[serde(default)]
    pub title_max_words: Option<usize>,
    /// The template's HTML, read when the recipe was loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// The folder it came from.
    pub source: PathBuf,
    /// `user` or `project`.
    pub scope: String,
}

static LEAKED: Mutex<Option<HashMap<String, &'static DocRecipe>>> = Mutex::new(None);

fn leak_str(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

impl RecipeDef {
    /// The guidance agents draft against: the recipe's own, then the
    /// document rules and the recipe's sections and limits.
    pub fn full_guidance(&self) -> String {
        let mut g = format!("{}\n\n{}", self.guidance.trim(), doc::GUIDANCE);
        if !self.sections.is_empty() {
            g.push_str(&format!(
                "\n- sections must include sections headed exactly, in this order: {}.",
                self.sections.join("; ")
            ));
        }
        let mut limits = Vec::new();
        if let Some(n) = self.title_max_words {
            limits.push(format!("a title of at most {n} words"));
        }
        if let Some(n) = self.max_words {
            limits.push(format!("at most {n} words in all"));
        }
        if let Some(n) = self.section_max_words {
            limits.push(format!("at most {n} words in any section"));
        }
        if !limits.is_empty() {
            g.push_str(&format!("\n- Length: {}.", limits.join(", ")));
        }
        g
    }

    /// The recipe as one the pipeline runs. Made once per definition for the
    /// life of the process.
    pub fn leak(&self) -> &'static DocRecipe {
        let key = serde_json::to_string(self).unwrap_or_default();
        let mut guard = LEAKED.lock().unwrap_or_else(|e| e.into_inner());
        let map = guard.get_or_insert_with(HashMap::new);
        if let Some(r) = map.get(&key) {
            return r;
        }
        let checks: Vec<&'static str> = if self.checks.is_empty() {
            doc::CHECKS.to_vec()
        } else {
            self.checks.iter().cloned().map(leak_str).collect()
        };
        let sections: Vec<&'static str> = self.sections.iter().cloned().map(leak_str).collect();
        let r: &'static DocRecipe = Box::leak(Box::new(DocRecipe {
            name: leak_str(self.name.clone()),
            describe: leak_str(self.describe.trim().to_string()),
            guidance: leak_str(self.full_guidance()),
            checks: Box::leak(checks.into_boxed_slice()),
            sections: Box::leak(sections.into_boxed_slice()),
            max_words: self.max_words,
            section_max_words: self.section_max_words,
            title_max_words: self.title_max_words,
            template: self.template.clone().map(leak_str),
        }));
        map.insert(key, r);
        r
    }
}

/// Where recipes are looked for, lowest precedence first.
pub fn dirs() -> Vec<(PathBuf, &'static str)> {
    let mut d = Vec::new();
    if let Some(parent) = crate::config::user_config_path().parent() {
        d.push((parent.join("recipes"), "user"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        d.push((cwd.join(".cadre").join("recipes"), "project"));
    }
    d
}

/// Whether `s` could name a recipe folder (so a brief is never mistaken
/// for a path).
pub fn looks_like_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn valid_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 40
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || name.starts_with('-')
    {
        return Err(format!(
            "`{name}` is not a recipe name; use lowercase letters, digits and dashes"
        ));
    }
    if super::RESERVED.contains(&name) {
        return Err(format!(
            "`{name}` is a built-in recipe or command; give the folder another name"
        ));
    }
    Ok(())
}

/// Loads and validates the recipe in `dir` (its folder name is its name).
pub fn load_dir(dir: &Path, scope: &str) -> Result<RecipeDef, String> {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let at = |e: String| format!("{}: {e}", dir.join(FILE).display());
    valid_name(&name).map_err(at)?;
    let text = std::fs::read_to_string(dir.join(FILE)).map_err(|e| at(e.to_string()))?;
    let t: RecipeToml = toml::from_str(&text).map_err(|e| at(e.to_string()))?;
    if t.describe.trim().is_empty() {
        return Err(at(
            "describe is empty; say what the recipe makes, as a noun phrase".into(),
        ));
    }
    if t.guidance.trim().is_empty() {
        return Err(at("guidance is empty; say how to write it".into()));
    }
    if t.checks.iter().any(|c| c.trim().is_empty()) {
        return Err(at("a check is empty".into()));
    }
    if t.sections.iter().any(|c| c.trim().is_empty()) {
        return Err(at("a section heading is empty".into()));
    }
    for (k, v) in [
        ("max_words", t.max_words),
        ("section_max_words", t.section_max_words),
        ("title_max_words", t.title_max_words),
    ] {
        if v == Some(0) {
            return Err(at(format!("{k} is 0; leave it out for no limit")));
        }
    }
    let template = match &t.template {
        None => None,
        Some(rel) => {
            let rel = crate::edits::safe_rel(rel).map_err(|e| at(format!("template: {e}")))?;
            let html = std::fs::read_to_string(dir.join(&rel))
                .map_err(|e| at(format!("template {}: {e}", rel.display())))?;
            super::onepager::check_template(&html)
                .map_err(|e| at(format!("template {}: {e}", rel.display())))?;
            Some(html)
        }
    };
    Ok(RecipeDef {
        name,
        describe: t.describe.trim().to_string(),
        guidance: t.guidance.trim().to_string(),
        checks: t.checks.iter().map(|c| c.trim().to_string()).collect(),
        sections: t.sections.iter().map(|c| c.trim().to_string()).collect(),
        max_words: t.max_words,
        section_max_words: t.section_max_words,
        title_max_words: t.title_max_words,
        template,
        source: dir.to_path_buf(),
        scope: scope.into(),
    })
}

/// The user recipe called `name`, if there is one; a malformed one is a usage
/// error.
pub fn find(name: &str) -> Result<Option<RecipeDef>> {
    let mut found = None;
    for (root, scope) in dirs() {
        let dir = root.join(name);
        if dir.join(FILE).is_file() {
            found = Some(load_dir(&dir, scope).map_err(|e| exit(USAGE, e))?);
        }
    }
    Ok(found)
}

/// Every user recipe found, project ones overriding user ones; folders that
/// fail to load are reported with their error.
pub fn list() -> (Vec<RecipeDef>, Vec<String>) {
    let mut by_name: std::collections::BTreeMap<String, RecipeDef> = Default::default();
    let mut errors = Vec::new();
    for (root, scope) in dirs() {
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for dir in entries {
            if !dir.join(FILE).is_file() {
                continue;
            }
            match load_dir(&dir, scope) {
                Ok(def) => {
                    by_name.insert(def.name.clone(), def);
                }
                Err(e) => errors.push(e),
            }
        }
    }
    (by_name.into_values().collect(), errors)
}

fn toml_str(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

/// Writes a recipe folder called `name` under `root`, starting from the
/// built-in doc recipe: recipe.toml and the page template it may use.
pub fn export(root: &Path, name: &str, force: bool) -> Result<Vec<PathBuf>> {
    valid_name(name).map_err(|e| exit(USAGE, e))?;
    let dir = root.join(name);
    let recipe = dir.join(FILE);
    let template = dir.join("template.html");
    for p in [&recipe, &template] {
        if p.exists() && !force {
            return Err(exit(
                USAGE,
                format!("{} exists; pass --force to overwrite it", p.display()),
            ));
        }
    }
    std::fs::create_dir_all(&dir)?;
    let checks: Vec<String> = doc::CHECKS
        .iter()
        .map(|c| format!("  {},", toml_str(c)))
        .collect();
    let body = format!(
        r#"# A cadre recipe: run it with `cadre collab {name} "<brief>"`.
# The folder's name is the recipe's name. See docs/recipes.md.

# What it makes, as a noun phrase.
describe = "a finished document"

# How to write it. cadre adds the document rules (title, sections, notes,
# differing) after this, so say only what is particular to this kind.
guidance = '''
Write for the reader the brief names. Lead with what matters most.
'''

# What the reviewing agents judge the result by, one sentence each.
checks = [
{checks}
]

# Section headings the result must have, in this order (optional).
# sections = ["Summary", "Details"]

# Word limits cadre checks itself (optional).
# max_words = 800
# section_max_words = 250
# title_max_words = 6

# Render through your own HTML (the one-pager template's slots) instead of
# the built-in page (optional).
# template = "template.html"
"#,
        checks = checks.join("\n")
    );
    std::fs::write(&recipe, body)?;
    std::fs::write(&template, super::onepager::TEMPLATE)?;
    Ok(vec![recipe, template])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cadre-recipe-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_exported_recipe_loads_and_runs_as_a_document() {
        let root = scratch("export");
        export(&root, "notes", false).unwrap();
        assert!(export(&root, "notes", false).is_err());
        let def = load_dir(&root.join("notes"), "project").unwrap();
        assert_eq!(def.name, "notes");
        assert_eq!(def.checks.len(), doc::CHECKS.len());
        let r = def.leak();
        assert_eq!(super::super::Recipe::name(r), "notes");
        assert!(super::super::Recipe::guidance(r).contains("Content rules"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn malformed_recipes_say_what_is_wrong() {
        let root = scratch("bad");
        let write = |name: &str, body: &str| {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(root.join(name).join(FILE), body).unwrap();
            load_dir(&root.join(name), "user").unwrap_err()
        };
        assert!(write("a", "describe = \"x\"").contains("guidance"));
        assert!(
            write("b", "describe = \"x\"\nguidance = \"y\"\nmystery = 1").contains("unknown field")
        );
        assert!(write("c", "describe = \"\"\nguidance = \"y\"").contains("describe is empty"));
        assert!(
            write("d", "describe = \"x\"\nguidance = \"y\"\nmax_words = 0")
                .contains("max_words is 0")
        );
        assert!(write(
            "e",
            "describe = \"x\"\nguidance = \"y\"\ntemplate = \"../t.html\""
        )
        .contains(".."));
        assert!(write("mock", "describe = \"x\"\nguidance = \"y\"").contains("built-in"));
        assert!(
            write("Bad_Name", "describe = \"x\"\nguidance = \"y\"").contains("not a recipe name")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
