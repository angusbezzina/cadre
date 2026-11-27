//! What is on this machine: installed agents, reachable model servers, their
//! models, recent use, and the conformance test for any one agent.

use crate::agent::{Agent, AgentSpec, Api, Kind, Request};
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

fn http_get(url: &str, key: Option<&str>) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(1500))
        .build();
    let mut r = agent.get(url);
    if let Some(k) = key {
        r = r.set("Authorization", &format!("Bearer {k}"));
    }
    r.call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())
}

pub fn server_models(spec: &AgentSpec) -> Result<Vec<String>, String> {
    let base = spec.base_url.as_deref().unwrap_or("").trim_end_matches('/');
    let key = match &spec.api_key_env {
        Some(var) => Some(std::env::var(var).map_err(|_| format!("set {var}"))?),
        None => None,
    };
    match spec.api.unwrap_or(Api::Openai) {
        Api::Ollama => {
            let v = http_get(&format!("{base}/api/tags"), None)?;
            Ok(v["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m["name"].as_str().map(String::from))
                .collect())
        }
        Api::Openai => {
            let v = http_get(&format!("{base}/models"), key.as_deref())?;
            Ok(v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m["id"].as_str().map(String::from))
                .collect())
        }
    }
}

pub fn status(name: &str, spec: &AgentSpec, with_usage: bool) -> Status {
    let mut st = Status {
        name: name.to_string(),
        kind: spec.kind,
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
    };
    match spec.kind {
        Kind::Exec => {
            let cmd = spec.command.clone().unwrap_or_default();
            match which(&cmd) {
                Some(path) => {
                    st.installed = true;
                    st.usable = true;
                    if !spec.version_args.is_empty() {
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
        Kind::Http => match server_models(spec) {
            Ok(models) => {
                st.installed = true;
                st.usable = !models.is_empty() || !spec.requires_model;
                st.models = models;
                if !st.usable {
                    st.reason = Some("the server is up but has no models".into());
                }
            }
            Err(e) => {
                st.reason = Some(if e.starts_with("set ") {
                    e.clone()
                } else {
                    format!(
                        "not reachable at {}",
                        spec.base_url.as_deref().unwrap_or("?")
                    )
                });
                st.fix = if e.starts_with("set ") {
                    Some(format!(
                        "export {}",
                        spec.api_key_env.clone().unwrap_or_default()
                    ))
                } else {
                    spec.install_hint.clone()
                };
            }
        },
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

pub fn all(cfg: &Config, with_usage: bool) -> Vec<Status> {
    std::thread::scope(|s| {
        let hs: Vec<_> = cfg
            .agents
            .iter()
            .map(|(n, spec)| s.spawn(move || status(n, spec, with_usage)))
            .collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

/// Installed subscription agents, plus a local model when that makes fewer than two.
pub fn auto_roster(cfg: &Config) -> Vec<String> {
    let statuses = all(cfg, false);
    let mut roster: Vec<String> = statuses
        .iter()
        .filter(|s| s.installed && cfg.agents[&s.name].auto)
        .map(|s| s.name.clone())
        .collect();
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
