//! What is on this machine: installed agents, reachable model servers, their
//! models, recent use, and the conformance test for any one agent.

use crate::agent::{Agent, AgentSpec, Api, Group, Kind, Request};
use crate::config::Config;
use crate::schema::{int, obj, s};
use crate::structured::{ask_structured, Structured};
use crate::util::which;
use serde::Serialize;
use serde_json::Value;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug)]
pub struct Status {
    pub name: String,
    pub kind: Kind,
    pub group: Group,
    pub description: String,
    pub installed: bool,
    pub usable: bool,
    pub version: Option<String>,
    pub models: Vec<String>,
    pub needs_model: bool,
    pub verified_preset: bool,
    pub recent_sessions: Option<u64>,
    pub reason: Option<String>,
    pub fix: Option<String>,
    #[serde(skip)]
    pub probe: Option<Probe>,
}

pub fn run_quick(path: &Path, args: &[String], timeout: Duration) -> Option<String> {
    let mut child = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return None,
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    out.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(String::from)
}

/// What a model list answered: the JSON and the `Server` header.
#[derive(Clone, Debug)]
pub struct Probe {
    pub body: Value,
    pub server: Option<String>,
}

fn http_get(url: &str, headers: &[(&'static str, String)]) -> Result<Probe, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(1500))
        .build();
    let mut r = agent.get(url);
    for (k, v) in headers {
        r = r.set(k, v);
    }
    let resp = r.call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("HTTP {code}"),
        other => other.to_string(),
    })?;
    let server = resp.header("server").map(String::from);
    let body = resp.into_json().map_err(|e| e.to_string())?;
    Ok(Probe { body, server })
}

fn models_url(spec: &AgentSpec, base: &str) -> String {
    match spec.api.unwrap_or(Api::Openai) {
        Api::Ollama => format!("{base}/api/tags"),
        Api::Openai => format!("{base}/models"),
        Api::Anthropic => format!("{base}/v1/models"),
    }
}

/// The model list. An error starting with "set " names what the user must set.
pub fn server_probe(name: &str, spec: &AgentSpec) -> Result<Probe, String> {
    let base = spec.base(name).map_err(|e| short_reason(&e.message))?;
    let key = spec.key(name).map_err(|e| short_reason(&e.message))?;
    let headers = crate::agent::auth_headers(spec.api.unwrap_or(Api::Openai), key.as_deref());
    http_get(&models_url(spec, &base), &headers)
}

fn short_reason(msg: &str) -> String {
    // "set VAR to use x (hint)" -> "set VAR"
    match msg.strip_prefix("set ") {
        Some(rest) => format!("set {}", rest.split_whitespace().next().unwrap_or("")),
        None => msg.to_string(),
    }
}

pub fn status(name: &str, spec: &AgentSpec, with_usage: bool) -> Status {
    status_opts(name, spec, with_usage, true)
}

fn status_opts(name: &str, spec: &AgentSpec, with_usage: bool, with_version: bool) -> Status {
    let mut st = Status {
        name: name.to_string(),
        kind: spec.kind,
        group: spec.group(),
        description: spec.description.clone(),
        installed: false,
        usable: false,
        version: None,
        models: vec![],
        needs_model: spec.requires_model,
        verified_preset: spec.verified,
        recent_sessions: None,
        reason: None,
        fix: None,
        probe: None,
    };
    match spec.kind {
        Kind::Exec => {
            let cmd = spec.command.clone().unwrap_or_default();
            match which(&cmd) {
                Some(path) => {
                    st.installed = true;
                    st.usable = true;
                    if with_version && !spec.version_args.is_empty() {
                        st.version = run_quick(&path, &spec.version_args, Duration::from_secs(5));
                    }
                    if !spec.verified {
                        st.reason = Some("preset written from the vendor's docs; run `cadre agents test` to confirm".into());
                    }
                }
                None => {
                    st.reason = Some(format!("`{cmd}` is not installed"));
                    st.fix = spec.install_hint.clone();
                }
            }
        }
        Kind::Http => http_status(name, spec, &mut st),
        Kind::Fake => {
            st.installed = true;
            st.usable = true;
        }
    }
    if with_usage && st.installed && !spec.sessions.is_empty() {
        st.recent_sessions = Some(crate::usage::recent_sessions(&spec.sessions, 30));
    }
    st
}

fn http_status(name: &str, spec: &AgentSpec, st: &mut Status) {
    let set_fix = |var: &str| {
        Some(
            spec.signin_hint
                .clone()
                .unwrap_or_else(|| format!("export {var}=...")),
        )
    };
    // A key that comes from a command (a cloud login) is not fetched just to
    // list agents, and some servers have no model list: both are reported
    // usable once their prerequisites are there.
    let from_command = spec.api_key_command.is_some()
        && spec.api_key_env.as_ref().map_or(true, |v| {
            std::env::var(v)
                .map(|k| k.trim().is_empty())
                .unwrap_or(true)
        });
    if from_command || spec.list_models == Some(false) {
        if let Err(e) = spec.base(name) {
            st.reason = Some(short_reason(&e.message));
            st.fix = set_fix(
                st.reason
                    .as_deref()
                    .unwrap_or("")
                    .trim_start_matches("set "),
            );
            return;
        }
        if let Some(cmd) = spec.api_key_command.as_ref().filter(|_| from_command) {
            let prog = cmd.first().cloned().unwrap_or_default();
            if which(&prog).is_none() {
                st.reason = Some(format!("`{prog}` is not installed"));
                st.fix = spec.install_hint.clone().or(spec.signin_hint.clone());
                return;
            }
        } else if let Err(e) = spec.key(name) {
            st.reason = Some(short_reason(&e.message));
            st.fix = set_fix(spec.api_key_env.as_deref().unwrap_or(""));
            return;
        }
        st.installed = true;
        st.usable = true;
        if !spec.verified {
            st.reason = Some(
                "preset written from the vendor's docs; run `cadre agents test` to confirm".into(),
            );
        }
        return;
    }
    match server_probe(name, spec) {
        Ok(p) => {
            st.installed = true;
            st.models = crate::agent::model_ids(&p.body);
            st.usable = !st.models.is_empty() || !spec.requires_model;
            st.probe = Some(p);
            if !st.usable {
                st.reason = Some("the server is up but has no models".into());
            } else if !spec.verified {
                st.reason = Some(
                    "preset written from the vendor's docs; run `cadre agents test` to confirm"
                        .into(),
                );
            }
        }
        Err(e) if e.starts_with("set ") => {
            st.fix = set_fix(e.trim_start_matches("set "));
            st.reason = Some(e);
        }
        Err(e) if e.starts_with("HTTP 404") || e.starts_with("HTTP 405") => {
            // Up, but with no model list at this path: the model has to be named.
            st.installed = true;
            st.usable = true;
            st.reason = Some(format!("no model list here; name one: {name}:<model>"));
        }
        Err(e) if e.starts_with("HTTP 401") || e.starts_with("HTTP 403") => {
            st.reason = Some(format!("the key was refused ({e})"));
            st.fix = spec.signin_hint.clone();
        }
        Err(_) => {
            st.reason = Some(format!(
                "not reachable at {}",
                spec.base(name)
                    .unwrap_or_else(|_| spec.base_url.clone().unwrap_or_default())
            ));
            st.fix = spec.install_hint.clone();
        }
    }
}

fn origin(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = rest.split('/').next().unwrap_or("");
    host.replace("localhost", "127.0.0.1")
}

fn matches(rule: &crate::agent::Identify, base: &str, p: &Probe) -> bool {
    if let Some(o) = &rule.owned_by {
        let list = p
            .body
            .get("data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if list
            .iter()
            .any(|m| m.get("owned_by").and_then(Value::as_str) == Some(o.as_str()))
        {
            return true;
        }
    }
    if let (Some(h), Some(server)) = (&rule.header, &p.server) {
        if server.to_lowercase().contains(&h.to_lowercase()) {
            return true;
        }
    }
    if let Some(path) = &rule.path {
        let root = base
            .split_once("://")
            .map_or(base.to_string(), |(scheme, r)| {
                format!("{scheme}://{}", r.split('/').next().unwrap_or(""))
            });
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(1500))
            .build();
        if agent
            .get(&format!("{root}{path}"))
            .call()
            .is_ok_and(|r| r.status() == 200)
        {
            return true;
        }
    }
    false
}

/// Local servers that share a default port (llama.cpp's old one, LocalAI and
/// mlx_lm.server all use 8080) would each look reachable when any one of them
/// runs. Keep the presets that recognise the server; if none does, say the port
/// is shared rather than claim several servers.
fn resolve_shared_ports(cfg: &Config, st: &mut [Status]) {
    let mut by_origin: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (i, s) in st.iter().enumerate() {
        if s.installed && s.kind == Kind::Http && s.probe.is_some() {
            let spec = &cfg.agents[&s.name];
            if let Ok(base) = spec.base(&s.name) {
                by_origin.entry(origin(&base)).or_default().push(i);
            }
        }
    }
    for (port, idx) in by_origin.into_iter().filter(|(_, v)| v.len() > 1) {
        let hits: Vec<bool> = idx
            .iter()
            .map(|&i| {
                let spec = &cfg.agents[&st[i].name];
                let base = spec.base(&st[i].name).unwrap_or_default();
                let p = st[i].probe.as_ref().expect("probed");
                spec.identify.iter().any(|r| matches(r, &base, p))
            })
            .collect();
        let names: Vec<String> = idx.iter().map(|&i| st[i].name.clone()).collect();
        let found: Vec<String> = idx
            .iter()
            .zip(&hits)
            .filter(|(_, h)| **h)
            .map(|(&i, _)| st[i].name.clone())
            .collect();
        for (&i, hit) in idx.iter().zip(&hits) {
            if found.is_empty() {
                st[i].reason = Some(format!(
                    "one server answers on {port} for {}; cadre cannot tell which it is",
                    names.join(", ")
                ));
            } else if !hit {
                st[i].installed = false;
                st[i].usable = false;
                st[i].models.clear();
                st[i].reason = Some(format!("{port} is {}, not {}", found.join("/"), st[i].name));
                st[i].fix = cfg.agents[&st[i].name].install_hint.clone();
            }
        }
    }
}

pub fn all(cfg: &Config, with_usage: bool) -> Vec<Status> {
    some(cfg, |_| true, with_usage)
}

/// Fast usability probe for run startup: skips spawning `--version` subprocesses.
pub fn usable_fast(cfg: &Config) -> Vec<Status> {
    std::thread::scope(|s| {
        let hs: Vec<_> = cfg
            .agents
            .iter()
            .map(|(n, spec)| s.spawn(move || status_opts(n, spec, false, false)))
            .collect();
        let mut st: Vec<Status> = hs.into_iter().filter_map(|h| h.join().ok()).collect();
        resolve_shared_ports(cfg, &mut st);
        st.retain(|x| x.usable);
        st.sort_by_key(|x| (!x.verified_preset, x.name.clone()));
        st
    })
}

/// Whether `agent_name` (base name) is present in `roster` (matching `name` or `name:model`).
pub fn in_roster(agent_name: &str, roster: &[String]) -> bool {
    roster
        .iter()
        .any(|r| r.split(':').next() == Some(agent_name))
}

/// Usable agents that can be invoked right away and are outside `roster`.
/// Verified agents come first, then alphabetical.
pub fn outside_roster(usable: &[Status], roster: &[String]) -> Vec<String> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for s in usable {
        if !s.usable || in_roster(&s.name, roster) {
            continue;
        }
        if s.needs_model {
            if let Some(m) = s.models.iter().find(|m| !m.contains("embed")) {
                out.push((!s.verified_preset, format!("{}:{m}", s.name)));
            }
        } else {
            out.push((!s.verified_preset, s.name.clone()));
        }
    }
    out.sort();
    out.into_iter().map(|(_, id)| id).collect()
}

/// Why a usable agent is not in the active roster (None when it is in the roster).
pub fn roster_exclusion_reason(cfg: &Config, s: &Status, roster: &[String]) -> Option<String> {
    if in_roster(&s.name, roster) {
        return None;
    }
    if cfg.roster.is_some() {
        return Some("not in configured roster".into());
    }
    if !s.verified_preset {
        return Some(
            "unverified preset; not in default roster (add with --agents or `cadre agents use`)"
                .into(),
        );
    }
    if !cfg.agents.get(&s.name).is_some_and(|a| a.auto) {
        return Some("not in default roster (add with --agents or `cadre agents use`)".into());
    }
    Some(format!(
        "default roster caps at {AUTO_ROSTER_MAX} agents (add with --agents or `cadre agents use`)"
    ))
}

/// The status of each agent that `pick` accepts, probed in parallel.
pub fn some(cfg: &Config, pick: impl Fn(&str) -> bool, with_usage: bool) -> Vec<Status> {
    std::thread::scope(|s| {
        let hs: Vec<_> = cfg
            .agents
            .iter()
            .filter(|(n, _)| pick(n))
            .map(|(n, spec)| s.spawn(move || status(n, spec, with_usage)))
            .collect();
        let mut st: Vec<Status> = hs.into_iter().filter_map(|h| h.join().ok()).collect();
        resolve_shared_ports(cfg, &mut st);
        st
    })
}

/// Installed subscription agents, plus a local model when that makes fewer than two.
pub fn auto_roster(cfg: &Config) -> Vec<String> {
    let st = some(cfg, |n| cfg.agents[n].auto || n == "ollama", false);
    auto_roster_from(cfg, &st)
}

/// At most this many agents debate when no roster is configured: each one
/// adds a turn per round and time to every run.
pub const AUTO_ROSTER_MAX: usize = 4;

/// The order installed agents join the detected roster in; others follow by name.
const AUTO_ORDER: [&str; 3] = ["claude", "codex", "agy"];

/// The same, from statuses already probed.
pub fn auto_roster_from(cfg: &Config, statuses: &[Status]) -> Vec<String> {
    let mut roster: Vec<String> = statuses
        .iter()
        .filter(|s| s.installed && cfg.agents.get(&s.name).is_some_and(|a| a.auto))
        .map(|s| s.name.clone())
        .collect();
    roster.sort_by_key(|n| {
        (
            AUTO_ORDER
                .iter()
                .position(|a| a == n)
                .unwrap_or(AUTO_ORDER.len()),
            n.clone(),
        )
    });
    roster.truncate(AUTO_ROSTER_MAX);
    if roster.len() < 2 {
        if let Some(ollama) = statuses.iter().find(|s| s.name == "ollama" && s.usable) {
            if let Some(m) = ollama.models.iter().find(|m| !m.contains("embed")) {
                roster.push(format!("ollama:{m}"));
            }
        }
    }
    roster
}

#[derive(Serialize)]
pub struct CheckRow {
    pub name: &'static str,
    pub pass: bool,
    pub detail: String,
    pub duration_ms: u64,
}

#[derive(Serialize)]
pub struct TestReport {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    pub agent: String,
    pub version: Option<String>,
    pub model: Option<String>,
    pub native_schema: bool,
    pub passed: bool,
    pub checks: Vec<CheckRow>,
}

/// The conformance suite: what anyone adding an agent runs to know it will work.
pub fn test(agent: &Agent, timeout: Duration, scratch: &Path) -> TestReport {
    let st = status(&agent.name, &agent.spec, false);
    let mut checks = vec![CheckRow {
        name: "installed",
        pass: st.installed,
        detail: st
            .reason
            .clone()
            .unwrap_or_else(|| st.version.clone().unwrap_or_else(|| "found".into())),
        duration_ms: 0,
    }];
    let mut model = None;
    if st.installed {
        let _ = std::fs::create_dir_all(scratch);
        let req = |prompt: &'static str| Request {
            tag: "test",
            system: "You are being tested by a harness. Follow the instruction exactly.",
            prompt,
            schema: None,
            grounded: false,
            cwd: scratch,
            scratch,
            timeout,
            schema_in_prompt: false,
        };
        let t = Instant::now();
        let r = crate::agent::ask(agent, &req("Reply with exactly one word: pineapple"));
        let (pass, detail) = match &r {
            Ok(rep) => {
                model = rep.model.clone();
                (
                    rep.text.to_lowercase().contains("pineapple"),
                    crate::util::truncate(rep.text.trim(), 120),
                )
            }
            Err(e) => (
                false,
                format!("{:?}: {}", e.class, crate::util::truncate(&e.message, 300)),
            ),
        };
        checks.push(CheckRow {
            name: "plain reply (signed in, answers)",
            pass,
            detail,
            duration_ms: t.elapsed().as_millis() as u64,
        });

        let schema = obj(vec![("answer", s()), ("sum", int())]);
        let t = Instant::now();
        let mut sreq = req("What is 17 + 25? Put the number in sum and the number written in English words in answer.");
        sreq.schema = Some(&schema);
        let validate = |v: &Value| -> Result<i64, String> {
            v["sum"]
                .as_i64()
                .ok_or_else(|| "sum is not an integer".to_string())
        };
        let (pass, detail) = match ask_structured(agent, &sreq, &validate, None) {
            Structured::Ok {
                value, repaired, ..
            } => (
                value == 42,
                format!(
                    "sum={value}{}{}",
                    if agent.native_schema() {
                        " (native schema)"
                    } else {
                        " (schema in prompt)"
                    },
                    if repaired {
                        ", needed a repair turn"
                    } else {
                        ""
                    }
                ),
            ),
            Structured::Degraded { error, .. } => {
                (false, format!("no valid JSON after a repair turn: {error}"))
            }
            Structured::Failed(e) => (
                false,
                format!("{:?}: {}", e.class, crate::util::truncate(&e.message, 300)),
            ),
        };
        checks.push(CheckRow {
            name: "structured output",
            pass,
            detail,
            duration_ms: t.elapsed().as_millis() as u64,
        });

        let mut long = String::from(
            "Below is filler text. Ignore it, then follow the instruction at the end.\n",
        );
        while long.len() < 24_000 {
            long.push_str("The quick brown fox jumps over the lazy dog while the committee reviews the quarterly figures. ");
        }
        long.push_str("\nInstruction: the code word is MARMALADE. Reply with the code word only.");
        let t = Instant::now();
        let mut lreq = req("");
        lreq.prompt = &long;
        let (pass, detail) = match crate::agent::ask(agent, &lreq) {
            Ok(rep) => (
                rep.text.to_uppercase().contains("MARMALADE"),
                crate::util::truncate(rep.text.trim(), 120),
            ),
            Err(e) => (
                false,
                format!("{:?}: {}", e.class, crate::util::truncate(&e.message, 300)),
            ),
        };
        checks.push(CheckRow {
            name: "long prompt (24 KB)",
            pass,
            detail,
            duration_ms: t.elapsed().as_millis() as u64,
        });
    }
    TestReport {
        schema_version: crate::store::SCHEMA_VERSION,
        agent: agent.id(),
        version: st.version,
        model,
        native_schema: agent.native_schema(),
        passed: checks.iter().all(|c| c.pass),
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(name: &str) -> Status {
        Status {
            name: name.into(),
            kind: Kind::Exec,
            group: Group::Cli,
            description: String::new(),
            installed: true,
            usable: true,
            version: None,
            models: vec![],
            needs_model: false,
            verified_preset: true,
            recent_sessions: None,
            reason: None,
            fix: None,
            probe: None,
        }
    }

    #[test]
    fn the_detected_roster_is_capped_and_ordered() {
        // Built-in presets only, not this machine's config.
        std::env::set_var("CADRE_CONFIG", "/nonexistent/cadre-test-config.toml");
        let mut cfg = Config::load().unwrap();
        let names = ["zeta", "claude", "alpha", "agy", "codex", "beta"];
        for n in names {
            let spec: AgentSpec =
                toml::from_str("kind = \"exec\"\ncommand = \"x\"\nauto = true").unwrap();
            cfg.agents.insert(n.into(), spec);
        }
        let st: Vec<Status> = names.iter().map(|n| installed(n)).collect();
        assert_eq!(
            auto_roster_from(&cfg, &st),
            ["claude", "codex", "agy", "alpha"]
        );
        // Installed but not marked auto: not in the roster.
        let st = vec![installed("copilot"), installed("claude")];
        assert_eq!(auto_roster_from(&cfg, &st), ["claude"]);
    }
}
