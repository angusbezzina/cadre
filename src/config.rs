//! Configuration: built-in presets, then ~/.config/cadre/config.toml, then
//! ./.cadre.toml, then environment, then flags.

use crate::agent::{Agent, AgentSpec};
use crate::exit::{exit, USAGE};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const PRESETS: &str = include_str!("presets.toml");
pub const DEFAULT_VIEWER_URL: &str = "https://angusbezzina.github.io/cadre/view/";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Md,
    #[default]
    Html,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    roster: Option<Vec<String>>,
    judge: Option<String>,
    lead: Option<String>,
    rounds: Option<u32>,
    collab_rounds: Option<u32>,
    timeout_secs: Option<u64>,
    format: Option<Format>,
    template: Option<String>,
    templates_dir: Option<String>,
    length: Option<crate::limits::Length>,
    #[serde(default)]
    limits: BTreeMap<String, usize>,
    #[serde(default)]
    agents: BTreeMap<String, toml::Table>,
    share: Option<ShareConfig>,
}

/// `[share]`: where `cadre share` uploads instead of a secret GitHub gist,
/// and the hosted viewer base URL for gist links.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ShareConfig {
    command: Option<String>,
    remove_command: Option<String>,
    viewer_url: Option<String>,
}

pub struct Config {
    pub roster: Option<Vec<String>>,
    pub judge: Option<String>,
    pub lead: Option<String>,
    pub rounds: u32,
    /// The most fix rounds after a collab's checks (`collab_rounds`).
    pub collab_rounds: Option<u32>,
    pub timeout_secs: u64,
    pub format: Format,
    pub template: Option<PathBuf>,
    /// A folder of templates named after their recipe (onepager.html, mock.html).
    pub templates_dir: Option<PathBuf>,
    /// How much of a debate's result to show (`length`).
    pub length: crate::limits::Length,
    /// Word and item limits for debate answers (`[limits]`).
    pub limits: crate::limits::Limits,
    pub agents: BTreeMap<String, AgentSpec>,
    /// Agents defined or changed in a config file rather than only built in.
    pub user_defined: BTreeSet<String>,
    pub user_path: PathBuf,
    /// `[share] command`: uploads `{md}`, `{json}`, `{html}` and prints the link.
    pub share_command: Option<String>,
    /// `[share] remove_command`: takes `{url}` down again.
    pub share_remove_command: Option<String>,
    /// `[share] viewer_url`: base URL of the interactive viewer wrapping gist links
    /// (empty string disables wrapping and returns the raw gist URL).
    pub share_viewer_url: Option<String>,
}

pub fn user_config_path() -> PathBuf {
    if let Some(p) = std::env::var_os("CADRE_CONFIG") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::util::home().join(".config"));
    base.join("cadre").join("config.toml")
}

fn parse_file(path: &Path) -> Result<FileConfig> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).map_err(|e| exit(USAGE, format!("{}: {e}", path.display())))
}

impl Config {
    pub fn load() -> Result<Config> {
        let presets: FileConfig = toml::from_str(PRESETS).context("built-in presets")?;
        let mut tables = presets.agents;
        let user_path = user_config_path();
        let mut layers = Vec::new();
        if user_path.exists() {
            layers.push((user_path.clone(), parse_file(&user_path)?));
        }
        let project = std::env::current_dir()
            .unwrap_or_default()
            .join(".cadre.toml");
        if project.exists() && project != user_path {
            layers.push((project.clone(), parse_file(&project)?));
        }
        let mut cfg = Config {
            roster: None,
            judge: None,
            lead: None,
            rounds: 1,
            collab_rounds: None,
            timeout_secs: 600,
            format: Format::Html,
            template: None,
            templates_dir: None,
            length: crate::limits::Length::default(),
            limits: crate::limits::Limits::default(),
            agents: BTreeMap::new(),
            user_defined: BTreeSet::new(),
            user_path,
            share_command: None,
            share_remove_command: None,
            share_viewer_url: Some(DEFAULT_VIEWER_URL.into()),
        };
        for (path, l) in layers {
            if l.roster.is_some() {
                cfg.roster = l.roster;
            }
            if l.judge.is_some() {
                cfg.judge = l.judge;
            }
            if l.lead.is_some() {
                cfg.lead = l.lead;
            }
            if let Some(r) = l.rounds {
                cfg.rounds = r;
            }
            if let Some(r) = l.collab_rounds {
                if r > crate::collab::MAX_ROUNDS {
                    return Err(exit(
                        USAGE,
                        format!(
                            "{}: collab_rounds is {r}; the most is {}",
                            path.display(),
                            crate::collab::MAX_ROUNDS
                        ),
                    ));
                }
                cfg.collab_rounds = Some(r);
            }
            if let Some(t) = l.timeout_secs {
                cfg.timeout_secs = t;
            }
            if let Some(f) = l.format {
                cfg.format = f;
            }
            if let Some(t) = l.template {
                cfg.template = Some(crate::util::expand_home(&t));
            }
            if let Some(t) = l.templates_dir {
                cfg.templates_dir = Some(crate::util::expand_home(&t));
            }
            if let Some(len) = l.length {
                cfg.length = len;
            }
            if let Some(sh) = l.share {
                if sh.command.is_some() {
                    cfg.share_command = sh.command;
                }
                if sh.remove_command.is_some() {
                    cfg.share_remove_command = sh.remove_command;
                }
                if let Some(vu) = sh.viewer_url {
                    let trimmed = vu.trim();
                    cfg.share_viewer_url = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    };
                }
            }
            for (k, n) in l.limits {
                cfg.limits
                    .set(&k, n)
                    .map_err(|e| exit(USAGE, format!("{}: [limits] {e}", path.display())))?;
            }
            for (name, t) in l.agents {
                cfg.user_defined.insert(name.clone());
                let e = tables.entry(name).or_default();
                for (k, v) in t {
                    e.insert(k, v);
                }
            }
        }
        if let Ok(a) = std::env::var("CADRE_AGENTS") {
            cfg.roster = Some(split_list(&a));
        }
        if let Ok(j) = std::env::var("CADRE_JUDGE") {
            cfg.judge = Some(j);
        }
        for (name, t) in tables {
            let spec: AgentSpec = toml::Value::Table(t)
                .try_into()
                .map_err(|e| exit(USAGE, format!("agent `{name}`: {e}")))?;
            cfg.agents.insert(name, spec);
        }
        Ok(cfg)
    }

    /// Resolves `name` or `name:model` (the model may itself contain colons).
    pub fn agent(&self, id: &str) -> Result<Agent> {
        let (name, model) = match id.split_once(':') {
            Some((n, m)) if !m.is_empty() => (n, Some(m.to_string())),
            Some((n, _)) => (n, None),
            None => (id, None),
        };
        let spec = self.agents.get(name).ok_or_else(|| {
            exit(
                USAGE,
                format!(
                    "unknown agent `{name}`. Known: {}. Define it under [agents.{name}] in {}",
                    self.agents.keys().cloned().collect::<Vec<_>>().join(", "),
                    self.user_path.display()
                ),
            )
        })?;
        let model = model.or_else(|| spec.model.clone());
        if spec.requires_model && model.is_none() {
            return Err(exit(
                USAGE,
                format!("`{name}` needs a model: use {name}:<model> (see `cadre agents`)"),
            ));
        }
        Ok(Agent {
            name: name.to_string(),
            model,
            spec: spec.clone(),
        })
    }
}

pub fn split_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

/// Sets a top-level `key = value` line, keeping the rest of the file and its comments.
pub fn set_top_level(path: &Path, key: &str, value: &str) -> Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let section = lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len());
    let line = format!("{key} = {value}");
    let existing = lines[..section].iter().position(|l| {
        let t = l.trim_start();
        t.strip_prefix(key)
            .map(|r| r.trim_start().starts_with('='))
            .unwrap_or(false)
    });
    match existing {
        Some(i) => lines[i] = line,
        None => {
            let mut at = section;
            while at > 0 && lines[at - 1].trim().is_empty() {
                at -= 1;
            }
            lines.insert(at, line);
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(path, out).with_context(|| format!("writing {}", path.display()))
}

pub fn toml_list(items: &[String]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|i| toml::Value::String(i.clone()).to_string())
        .collect();
    format!("[{}]", quoted.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in preset parses and carries what `cadre agents` and
    /// `cadre doctor` need to explain it; unverified ones are documented.
    #[test]
    fn presets_are_complete_and_consistent() {
        use crate::agent::{Group, Kind};
        let presets: FileConfig = toml::from_str(PRESETS).unwrap();
        let adapters = include_str!("../docs/adapters.md");
        let presets_doc = include_str!("../docs/presets.md");
        assert!(presets.agents.len() >= 10);
        for (name, t) in presets.agents {
            let spec: AgentSpec = toml::Value::Table(t)
                .try_into()
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(
                !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{name}: preset names are lower-case letters, digits and dashes"
            );
            assert!(!spec.description.is_empty(), "{name}: no description");
            let tick = format!("`{name}`");
            assert!(
                presets_doc.contains(&tick),
                "{name} is missing from docs/presets.md"
            );
            if let Some(var) = &spec.api_key_env {
                assert!(
                    presets_doc.contains(var.as_str()),
                    "docs/presets.md does not name {var}"
                );
            }
            match spec.kind {
                Kind::Exec => {
                    assert!(spec.command.is_some(), "{name}: no command");
                    assert!(spec.install_hint.is_some(), "{name}: no install_hint");
                    assert!(!spec.version_args.is_empty(), "{name}: no version_args");
                }
                Kind::Http => {
                    assert!(spec.base_url.is_some(), "{name}: no base_url");
                    assert!(spec.api.is_some(), "{name}: name the api format");
                    assert!(
                        !spec.auto,
                        "{name}: servers do not join the roster by themselves"
                    );
                }
                Kind::Fake => panic!("{name}: fake agents are for tests"),
            }
            match spec.group() {
                Group::Hosted => {
                    assert!(
                        spec.api_key_env.is_some() || spec.api_key_command.is_some(),
                        "{name}: a hosted API needs api_key_env or api_key_command"
                    );
                    assert!(spec.signin_hint.is_some(), "{name}: say where to get a key");
                }
                Group::Local => {
                    assert!(spec.install_hint.is_some(), "{name}: say how to start it");
                }
                _ => {}
            }
            if !spec.verified {
                assert!(
                    adapters.contains(&format!("`{name}`")),
                    "{name} is unverified, so docs/adapters.md must say so"
                );
                assert!(
                    !spec.auto,
                    "{name}: an unverified preset is never in the default roster"
                );
            }
        }
    }

    #[test]
    fn set_top_level_replaces_and_inserts() {
        let dir = std::env::temp_dir().join(format!("cadre-cfg-{}", crate::util::hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("c.toml");
        std::fs::write(&p, "# hi\njudge = \"a\"\n\n[agents.x]\nkind = \"fake\"\n").unwrap();
        set_top_level(&p, "judge", "\"b\"").unwrap();
        set_top_level(&p, "roster", "[\"x\"]").unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("judge = \"b\""));
        assert!(t.find("roster").unwrap() < t.find("[agents.x]").unwrap());
        assert!(t.contains("# hi"));
    }
}
