//! One way to ask any agent a question. An agent is data (`AgentSpec`); the
//! three kinds are a command-line agent (`exec`), a model server (`http`) and
//! scripted replies for tests (`fake`).

use crate::util::{expand_home, extract_json, hex, tail, which};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub static CANCELLED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    if CANCELLED.swap(true, Ordering::SeqCst) {
        // A second Ctrl-C means now.
        unsafe { libc::_exit(130) };
    }
}

pub fn install_signal_handlers() {
    let h = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGINT, h);
        libc::signal(libc::SIGTERM, h);
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Exec,
    Http,
    Fake,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Api {
    Ollama,
    Openai,
    Anthropic,
}

/// The Messages API version cadre writes requests for.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";

/// One way to recognise a server, for presets that share a default port.
/// Any one rule that matches is enough.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Identify {
    /// `owned_by` of a model in the model list.
    pub owned_by: Option<String>,
    /// Text in the `Server` response header.
    pub header: Option<String>,
    /// A path on the same host that answers 200 only on this server.
    pub path: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutFormat {
    #[default]
    Text,
    Json,
    Ndjson,
    File,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct OutputSpec {
    #[serde(default)]
    pub format: OutFormat,
    /// JSON pointer to the structured value.
    pub value: Option<String>,
    /// JSON pointer to the reply text (in ndjson: within each `event_type` event).
    pub text: Option<String>,
    /// JSON pointer whose truthy value means the turn failed.
    pub error: Option<String>,
    /// JSON pointer to the model name (a string, or an object keyed by model).
    pub model: Option<String>,
    /// JSON pointer to a session/conversation id in the reply, used to expand `{id}` in `model_file`.
    pub model_file_id: Option<String>,
    /// Path template (may start with `~/` and hold `{id}`) to a JSON or JSONL file naming the model.
    pub model_file: Option<String>,
    /// JSON pointer within `model_file` (or within each JSONL line) to the model name (default `/model`).
    pub model_file_pointer: Option<String>,
    pub usage: Option<String>,
    pub event_type: Option<String>,
    /// The field `event_type` and `error_event_type` are matched against (default `type`).
    pub type_key: Option<String>,
    pub error_event_type: Option<String>,
    pub error_text: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorClass {
    NotInstalled,
    NotSignedIn,
    RateLimited,
    Timeout,
    BadOutput,
    Cancelled,
    Failed,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct FailureRule {
    pub contains: String,
    pub class: ErrorClass,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct ModelDetect {
    /// A TOML settings file whose top-level `key` names the model (codex).
    pub toml_file: Option<String>,
    /// A JSON settings file whose top-level `key` names the model (agy).
    pub json_file: Option<String>,
    pub key: String,
    /// The file holds the model's display name, such as `Gemini 4 Neon
    /// (High)`; record it as the id the CLI's model flag takes,
    /// `gemini-4-neon-high`.
    #[serde(default)]
    pub slug: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct AgentSpec {
    pub kind: Kind,
    #[serde(default)]
    pub description: String,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub model_args: Vec<String>,
    #[serde(default)]
    pub schema_args: Vec<String>,
    #[serde(default)]
    pub system_args: Vec<String>,
    #[serde(default)]
    pub grounded_args: Vec<String>,
    /// Set false for CLI adapters that have no read-only file tools.
    pub supports_grounding: Option<bool>,
    #[serde(default)]
    pub ungrounded_args: Vec<String>,
    #[serde(default)]
    pub version_args: Vec<String>,
    #[serde(default)]
    pub output: OutputSpec,
    #[serde(default)]
    pub env_remove: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Files written for each call into a fresh folder, `{files}` in args and
    /// env: a path relative to it, then its text (which may use `{system}`).
    /// For CLIs that take their system prompt or tool settings only from a file.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub failures: Vec<FailureRule>,
    pub api: Option<Api>,
    pub base_url: Option<String>,
    pub api_key_env: Option<String>,
    /// A command whose output is the key, for short-lived tokens
    /// (`["gcloud", "auth", "print-access-token"]`). Never logged.
    pub api_key_command: Option<Vec<String>>,
    /// The reply budget sent with each request (the Anthropic API requires one).
    pub max_tokens: Option<u64>,
    /// False when the server has no model list to probe.
    pub list_models: Option<bool>,
    #[serde(default)]
    pub identify: Vec<Identify>,
    pub native_schema: Option<bool>,
    pub model: Option<String>,
    pub model_detect: Option<ModelDetect>,
    #[serde(default)]
    pub requires_model: bool,
    #[serde(default)]
    pub sessions: Vec<String>,
    pub timeout_secs: Option<u64>,
    /// Include in the roster when none is configured.
    #[serde(default)]
    pub auto: bool,
    /// False for a preset written from documentation and not yet run.
    #[serde(default = "yes")]
    pub verified: bool,
    pub install_hint: Option<String>,
    pub signin_hint: Option<String>,
    pub fixtures: Option<String>,
    pub responses: Option<Value>,
}

fn yes() -> bool {
    true
}

/// How a user gets an agent working: install a CLI, run a server, or hold a key.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Cli,
    Local,
    Hosted,
    Test,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Cli => "Agent CLIs (your subscription)",
            Group::Local => "Local model servers",
            Group::Hosted => "Hosted APIs (need a key)",
            Group::Test => "Scripted agents",
        }
    }
}

impl AgentSpec {
    pub fn group(&self) -> Group {
        match self.kind {
            Kind::Exec => Group::Cli,
            Kind::Fake => Group::Test,
            Kind::Http => {
                let remote = self
                    .base_url
                    .as_deref()
                    .is_some_and(|u| u.starts_with("https://"));
                if self.api_key_env.is_some() || self.api_key_command.is_some() || remote {
                    Group::Hosted
                } else {
                    Group::Local
                }
            }
        }
    }
}

/// Replaces `{env:VAR}` and `{env:VAR:-default}` in `s`. An unset variable
/// with no default is an error naming it.
pub fn expand_env(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("{env:") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 5..];
        let j = after
            .find('}')
            .ok_or_else(|| format!("unclosed {{env:...}} in {s}"))?;
        let inner = &after[..j];
        let (var, default) = match inner.split_once(":-") {
            Some((v, d)) => (v, Some(d)),
            None => (inner, None),
        };
        match std::env::var(var).ok().filter(|v| !v.is_empty()) {
            Some(v) => out.push_str(&v),
            None => match default {
                Some(d) => out.push_str(d),
                None => return Err(format!("set {var}")),
            },
        }
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

impl AgentSpec {
    /// `base_url` with its placeholders filled and no trailing slash.
    pub fn base(&self, name: &str) -> Result<String, AgentError> {
        let raw = self.base_url.as_deref().ok_or_else(|| {
            AgentError::new(ErrorClass::Failed, format!("agent {name} has no base_url"))
        })?;
        let b = expand_env(raw)
            .map_err(|e| AgentError::new(ErrorClass::NotSignedIn, format!("{e} to use {name}")))?;
        Ok(b.trim_end_matches('/').to_string())
    }

    /// The key from `api_key_env`, else from `api_key_command`; None when neither is set.
    pub fn key(&self, name: &str) -> Result<Option<String>, AgentError> {
        if let Some(var) = &self.api_key_env {
            if let Some(k) = std::env::var(var).ok().filter(|k| !k.trim().is_empty()) {
                return Ok(Some(k.trim().to_string()));
            }
            if self.api_key_command.is_none() {
                return Err(AgentError::new(
                    ErrorClass::NotSignedIn,
                    format!(
                        "set {var} to use {name}{}",
                        self.signin_hint
                            .as_ref()
                            .map(|h| format!(" ({h})"))
                            .unwrap_or_default()
                    ),
                ));
            }
        }
        match &self.api_key_command {
            Some(cmd) => command_key(name, cmd, self.signin_hint.as_deref()).map(Some),
            None => Ok(None),
        }
    }
}

/// Keys from commands, kept for this process: (key, when it was fetched).
type KeyCache = HashMap<Vec<String>, (String, Instant)>;
static COMMAND_KEYS: Mutex<Option<KeyCache>> = Mutex::new(None);

/// Tokens from such commands typically live an hour; fetch again well before that.
const COMMAND_KEY_TTL: Duration = Duration::from_secs(40 * 60);

fn command_key(name: &str, cmd: &[String], hint: Option<&str>) -> Result<String, AgentError> {
    let fail = |why: String| {
        AgentError::new(
            ErrorClass::NotSignedIn,
            format!(
                "`{}` did not give a key for {name}: {why}{}",
                cmd.join(" "),
                hint.map(|h| format!(" ({h})")).unwrap_or_default()
            ),
        )
    };
    {
        let guard = COMMAND_KEYS.lock().unwrap();
        if let Some((k, at)) = guard.as_ref().and_then(|m| m.get(cmd)) {
            if at.elapsed() < COMMAND_KEY_TTL {
                return Ok(k.clone());
            }
        }
    }
    let (prog, args) = cmd
        .split_first()
        .ok_or_else(|| fail("the command is empty".into()))?;
    let path = which(prog).ok_or_else(|| fail(format!("`{prog}` is not on PATH")))?;
    let out = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| fail(e.to_string()))?;
    let key = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || key.is_empty() {
        // stderr only: stdout may hold part of a token.
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(fail(if why.is_empty() {
            format!("exited with {}", out.status)
        } else {
            tail(&why, 300)
        }));
    }
    COMMAND_KEYS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(cmd.to_vec(), (key.clone(), Instant::now()));
    Ok(key)
}

/// Model names from a model list: `data[].id` (OpenAI, Anthropic), `models[].name`
/// (Ollama, Fireworks) or a bare array (Together).
pub fn model_ids(v: &Value) -> Vec<String> {
    let list = v
        .get("data")
        .or_else(|| v.get("models"))
        .unwrap_or(v)
        .as_array()
        .cloned()
        .unwrap_or_default();
    list.iter()
        .filter_map(|m| {
            m.as_str()
                .or_else(|| m.get("id").and_then(Value::as_str))
                .or_else(|| m.get("name").and_then(Value::as_str))
        })
        .map(|id| id.strip_prefix("models/").unwrap_or(id).to_string())
        .collect()
}

/// The headers that carry a key in each API format.
pub fn auth_headers(api: Api, key: Option<&str>) -> Vec<(&'static str, String)> {
    let mut h = Vec::new();
    match api {
        Api::Anthropic => {
            h.push(("anthropic-version", ANTHROPIC_VERSION.to_string()));
            if let Some(k) = key {
                h.push(("x-api-key", k.to_string()));
            }
        }
        Api::Openai | Api::Ollama => {
            if let Some(k) = key {
                h.push(("Authorization", format!("Bearer {k}")));
            }
        }
    }
    h
}

#[derive(Clone, Debug)]
pub struct Agent {
    pub name: String,
    pub model: Option<String>,
    pub spec: AgentSpec,
}

impl Agent {
    pub fn id(&self) -> String {
        match &self.model {
            Some(m) => format!("{}:{}", self.name, m),
            None => self.name.clone(),
        }
    }

    pub fn native_schema(&self) -> bool {
        if let Some(n) = self.spec.native_schema {
            return n;
        }
        match self.spec.kind {
            Kind::Exec => !self.spec.schema_args.is_empty(),
            Kind::Http | Kind::Fake => true,
        }
    }

    /// The model this agent runs: the one named, else the one its settings
    /// name. For an agent that fails before it replies.
    pub fn known_model(&self) -> Option<String> {
        self.model.clone().or_else(|| detect_model(&self.spec))
    }

    /// Plain-language explanation when `model` is still unknown for a participant.
    pub fn model_unknown_reason(&self, failed: bool) -> String {
        if failed {
            if self.spec.model_detect.is_some() {
                return "turn failed before replying; no default model set in agent settings"
                    .into();
            }
            return "turn failed before replying; no model configured".into();
        }
        if let Some(d) = &self.spec.model_detect {
            if let Some(file) = d.toml_file.as_deref().or(d.json_file.as_deref()) {
                let path = expand_home(file);
                if !path.exists() {
                    return format!("agent output did not report its model; {file} was not found");
                }
                return format!(
                    "agent output did not report its model; `{}` is not set in {file}",
                    d.key
                );
            }
        }
        "agent output did not report which model answered".into()
    }

    /// The same agent and model as `other`, treating an unnamed model as a match.
    pub fn same_as(&self, other: &Agent) -> bool {
        self.name == other.name
            && match (&self.model, &other.model) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }
}

#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub tag: &'a str,
    pub system: &'a str,
    pub prompt: &'a str,
    pub schema: Option<&'a Value>,
    pub grounded: bool,
    pub cwd: &'a Path,
    pub scratch: &'a Path,
    pub timeout: Duration,
    /// Put the schema in the prompt even when the agent has a native schema option.
    pub schema_in_prompt: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub text: String,
    pub value: Option<Value>,
    pub model: Option<String>,
    pub usage: Option<Value>,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentError {
    pub class: ErrorClass,
    pub message: String,
}

impl AgentError {
    pub fn new(class: ErrorClass, message: impl Into<String>) -> Self {
        AgentError {
            class,
            message: message.into(),
        }
    }
}

pub fn with_schema_instructions(prompt: &str, schema: &Value) -> String {
    format!(
        "{prompt}\n\nRespond with one JSON object and nothing else. It must match this JSON Schema:\n```json\n{}\n```",
        serde_json::to_string(schema).unwrap_or_default()
    )
}

pub fn ask(agent: &Agent, req: &Request) -> Result<Reply, AgentError> {
    if CANCELLED.load(Ordering::SeqCst) {
        return Err(AgentError::new(ErrorClass::Cancelled, "cancelled"));
    }
    let start = Instant::now();
    let mut r = match agent.spec.kind {
        Kind::Exec => ask_exec(agent, req),
        Kind::Http => ask_http(agent, req),
        Kind::Fake => ask_fake(agent, req),
    }?;
    r.duration_ms = start.elapsed().as_millis() as u64;
    if r.model.is_none() {
        r.model = agent.known_model();
    }
    Ok(r)
}

/// The model a CLI is set to use when none is named, read from its settings
/// file, for CLIs whose output does not say which model answered.
pub fn detect_model(spec: &AgentSpec) -> Option<String> {
    let d = spec.model_detect.as_ref()?;
    let read = |f: &String| std::fs::read_to_string(expand_home(f)).ok();
    let name = if let Some(text) = d.toml_file.as_ref().and_then(read) {
        let table: toml::Table = toml::from_str(&text).ok()?;
        table.get(&d.key)?.as_str()?.to_string()
    } else {
        let text = d.json_file.as_ref().and_then(read)?;
        let v: Value = serde_json::from_str(&text).ok()?;
        v.get(&d.key)?.as_str()?.to_string()
    };
    let name = if d.slug { slug(&name) } else { name };
    Some(name).filter(|n| !n.trim().is_empty())
}

/// `Gemini 4 Neon (High)` as `gemini-4-neon-high`: lower case, with each run
/// of anything but letters, digits and dots as one hyphen.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() || c == '.' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn classify(spec: &AgentSpec, msg: &str, default: ErrorClass) -> ErrorClass {
    let m = msg.to_lowercase();
    for rule in &spec.failures {
        if m.contains(&rule.contains.to_lowercase()) {
            return rule.class;
        }
    }
    const RATE: [&str; 6] = [
        "rate limit",
        "rate_limit",
        "429",
        "too many requests",
        "usage limit",
        "quota",
    ];
    const AUTH: [&str; 8] = [
        "not logged in",
        "please log in",
        "/login",
        "login required",
        "authenticat",
        "unauthorized",
        "invalid api key",
        "401",
    ];
    if RATE.iter().any(|p| m.contains(p)) {
        ErrorClass::RateLimited
    } else if AUTH.iter().any(|p| m.contains(p)) {
        ErrorClass::NotSignedIn
    } else {
        default
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(_) => true,
        Value::Number(_) => true,
    }
}

fn model_at(v: &Value, pointer: &str) -> Option<String> {
    match v.pointer(pointer)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Object(m) => m.keys().next().cloned(),
        _ => None,
    }
}

/// Reads the model that answered a turn from a companion JSON or JSONL file
/// (such as agy's per-conversation transcript) when the CLI's own stdout omits it.
fn model_from_file(o: &OutputSpec, v: &Value) -> Option<String> {
    let template = o.model_file.as_deref()?;
    let path_str = if template.contains("{id}") {
        let id_ptr = o.model_file_id.as_deref()?;
        let id = v.pointer(id_ptr)?.as_str()?.trim();
        if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
            return None;
        }
        template.replace("{id}", id)
    } else {
        template.to_string()
    };
    let text = std::fs::read_to_string(expand_home(&path_str)).ok()?;
    let ptr = o.model_file_pointer.as_deref().unwrap_or("/model");
    if let Ok(doc) = serde_json::from_str::<Value>(&text) {
        if let Some(m) = model_at(&doc, ptr) {
            return Some(m);
        }
    }
    for line in text.lines().rev() {
        let Ok(item) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if let Some(m) = model_at(&item, ptr) {
            return Some(m);
        }
    }
    None
}

fn failure_message(stdout: &str, stderr: &str) -> String {
    for line in stdout.lines().rev() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
        if ty.contains("error") || ty.contains("fail") {
            for p in ["/message", "/error/message", "/error"] {
                if let Some(s) = v.pointer(p).and_then(Value::as_str) {
                    return s.to_string();
                }
            }
        }
        if v.get("is_error") == Some(&Value::Bool(true)) {
            for p in ["/error/message", "/error", "/result"] {
                if let Some(s) = v
                    .pointer(p)
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    return s.to_string();
                }
            }
        }
    }
    let e = stderr.trim();
    if !e.is_empty() {
        return tail(e, 600);
    }
    tail(stdout.trim(), 600)
}

struct Cleanup(Vec<std::path::PathBuf>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for p in &self.0 {
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(p);
            } else {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

fn kill_group(pid: u32) {
    unsafe {
        libc::kill(-(pid as i32), libc::SIGKILL);
    }
}

fn ask_exec(agent: &Agent, req: &Request) -> Result<Reply, AgentError> {
    let spec = &agent.spec;
    let cmd = spec.command.as_deref().ok_or_else(|| {
        AgentError::new(
            ErrorClass::Failed,
            format!("agent {} has no command", agent.name),
        )
    })?;
    let path = which(cmd).ok_or_else(|| {
        AgentError::new(
            ErrorClass::NotInstalled,
            format!(
                "`{cmd}` is not on PATH{}",
                spec.install_hint
                    .as_ref()
                    .map(|h| format!("; {h}"))
                    .unwrap_or_default()
            ),
        )
    })?;

    let native = req.schema.is_some() && !spec.schema_args.is_empty() && !req.schema_in_prompt;
    let system_native =
        !spec.system_args.is_empty() || spec.files.values().any(|t| t.contains("{system}"));
    let mut prompt = String::new();
    if !system_native && !req.system.is_empty() {
        prompt.push_str(req.system);
        prompt.push_str("\n\n");
    }
    prompt.push_str(req.prompt);
    if let (Some(schema), false) = (req.schema, native) {
        prompt = with_schema_instructions(&prompt, schema);
    }

    let id = hex(8);
    let schema_file = req.scratch.join(format!("{id}.schema.json"));
    let output_file = req.scratch.join(format!("{id}.out"));
    let files_dir = req.scratch.join(format!("{id}.files"));
    // Whatever way this call ends, its files go.
    let _cleanup = Cleanup(vec![
        schema_file.clone(),
        output_file.clone(),
        files_dir.clone(),
    ]);
    let schema_text = req
        .schema
        .map(|s| serde_json::to_string(s).unwrap_or_default())
        .unwrap_or_default();
    if native {
        std::fs::write(&schema_file, &schema_text).map_err(|e| {
            AgentError::new(ErrorClass::Failed, format!("writing schema file: {e}"))
        })?;
    }
    let model = agent.model.clone().unwrap_or_default();
    let schema_path = schema_file.to_string_lossy().to_string();
    let output_path = output_file.to_string_lossy().to_string();
    let cwd = req.cwd.to_string_lossy().to_string();
    let files_path = files_dir.to_string_lossy().to_string();
    let vars: [(&str, &str); 8] = [
        ("prompt", &prompt),
        ("system", req.system),
        ("schema", &schema_text),
        ("schema_file", &schema_path),
        ("output_file", &output_path),
        ("model", &model),
        ("cwd", &cwd),
        ("files", &files_path),
    ];
    for (rel, text) in &spec.files {
        let path = files_dir.join(rel);
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, crate::util::subst(text, &vars)));
        if let Err(e) = written {
            return Err(AgentError::new(
                ErrorClass::Failed,
                format!("writing {}: {e}", path.display()),
            ));
        }
    }

    let mut extra: Vec<&String> = Vec::new();
    if agent.model.is_some() {
        extra.extend(&spec.model_args);
    }
    if native {
        extra.extend(&spec.schema_args);
    }
    if system_native {
        extra.extend(&spec.system_args);
    }
    extra.extend(if req.grounded {
        &spec.grounded_args
    } else {
        &spec.ungrounded_args
    });

    let mut args: Vec<String> = Vec::new();
    let mut placed = false;
    for a in &spec.args {
        if a == "{extra}" {
            args.extend(extra.iter().map(|x| crate::util::subst(x, &vars)));
            placed = true;
        } else {
            args.push(crate::util::subst(a, &vars));
        }
    }
    if !placed {
        args.extend(extra.iter().map(|x| crate::util::subst(x, &vars)));
    }
    let prompt_in_args = spec
        .args
        .iter()
        .chain(extra.iter().copied())
        .any(|a| a.contains("{prompt}"));

    let mut c = Command::new(&path);
    c.args(&args)
        .current_dir(req.cwd)
        .stdin(if prompt_in_args {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for k in &spec.env_remove {
        c.env_remove(k);
    }
    for (k, v) in &spec.env {
        c.env(k, crate::util::subst(v, &vars));
    }
    c.env("CADRE_DEPTH", "1");
    {
        use std::os::unix::process::CommandExt;
        // Its own process group, so a timeout or cancel kills the agent and
        // everything it started.
        c.process_group(0);
    }
    let mut child = c
        .spawn()
        .map_err(|e| AgentError::new(ErrorClass::Failed, format!("starting {cmd}: {e}")))?;
    let pid = child.id();
    if let Some(mut sin) = child.stdin.take() {
        let p = prompt.clone();
        std::thread::spawn(move || {
            let _ = sin.write_all(p.as_bytes());
        });
    }
    let mut so = child.stdout.take().expect("piped stdout");
    let mut se = child.stderr.take().expect("piped stderr");
    let out_h = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let err_h = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if CANCELLED.load(Ordering::SeqCst) {
                    kill_group(pid);
                    let _ = child.wait();
                    return Err(AgentError::new(ErrorClass::Cancelled, "cancelled"));
                }
                if start.elapsed() > req.timeout {
                    kill_group(pid);
                    let _ = child.wait();
                    return Err(AgentError::new(
                        ErrorClass::Timeout,
                        format!("no answer within {}s", req.timeout.as_secs()),
                    ));
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => {
                return Err(AgentError::new(
                    ErrorClass::Failed,
                    format!("waiting for {cmd}: {e}"),
                ))
            }
        }
    };
    // Descendants that outlive the agent would hold the pipes open.
    kill_group(pid);
    let stdout = String::from_utf8_lossy(&out_h.join().unwrap_or_default()).to_string();
    let stderr = String::from_utf8_lossy(&err_h.join().unwrap_or_default()).to_string();
    let file_text = if spec.output.format == OutFormat::File {
        std::fs::read_to_string(&output_file).ok()
    } else {
        None
    };

    if !status.success() {
        let msg = failure_message(&stdout, &stderr);
        let msg = if msg.is_empty() {
            format!("{cmd} exited with {status}")
        } else {
            msg
        };
        return Err(AgentError::new(
            classify(spec, &msg, ErrorClass::Failed),
            msg,
        ));
    }
    parse_output(spec, &stdout, file_text, native).map_err(|mut e| {
        // An agent that exits 0 with nothing to say usually explains why on
        // stderr (a denied tool, a refused permission); keep that reason.
        let why = stderr.trim();
        if e.class == ErrorClass::BadOutput && e.message == "empty reply" && !why.is_empty() {
            e.message = format!("empty reply: {}", tail(why, 600));
        }
        e
    })
}

fn parse_output(
    spec: &AgentSpec,
    stdout: &str,
    file_text: Option<String>,
    native: bool,
) -> Result<Reply, AgentError> {
    let o = &spec.output;
    let mut reply = Reply::default();
    match o.format {
        OutFormat::Text | OutFormat::File => {
            let t = file_text.unwrap_or_else(|| stdout.to_string());
            reply.text = t.trim().to_string();
            if native {
                reply.value = extract_json(&reply.text);
            }
        }
        OutFormat::Json => {
            let v: Value = serde_json::from_str(stdout.trim())
                .ok()
                .or_else(|| extract_json(stdout))
                .ok_or_else(|| {
                    AgentError::new(
                        ErrorClass::BadOutput,
                        format!("expected JSON, got: {}", tail(stdout.trim(), 300)),
                    )
                })?;
            let text = o.text.as_ref().and_then(|p| v.pointer(p)).map(|t| {
                t.as_str()
                    .map(String::from)
                    .unwrap_or_else(|| t.to_string())
            });
            if let Some(e) = o.error.as_ref().and_then(|p| v.pointer(p)) {
                if truthy(e) {
                    let msg = e
                        .as_str()
                        .map(String::from)
                        .or_else(|| {
                            e.pointer("/message")
                                .and_then(Value::as_str)
                                .map(String::from)
                        })
                        .or(text.clone())
                        .unwrap_or_else(|| e.to_string());
                    return Err(AgentError::new(
                        classify(spec, &msg, ErrorClass::Failed),
                        msg,
                    ));
                }
            }
            reply.text = text.unwrap_or_else(|| stdout.trim().to_string());
            reply.value = o
                .value
                .as_ref()
                .and_then(|p| v.pointer(p))
                .filter(|x| !x.is_null())
                .cloned();
            reply.model = o
                .model
                .as_ref()
                .and_then(|p| model_at(&v, p))
                .or_else(|| model_from_file(o, &v));
            reply.usage = o.usage.as_ref().and_then(|p| v.pointer(p)).cloned();
        }
        OutFormat::Ndjson => {
            let mut text = String::new();
            let key = o.type_key.as_deref().unwrap_or("type");
            for line in stdout.lines() {
                let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
                    continue;
                };
                let ty = v.get(key).and_then(Value::as_str).unwrap_or("");
                if o.error_event_type.as_deref() == Some(ty) {
                    let msg = o
                        .error_text
                        .as_ref()
                        .and_then(|p| v.pointer(p))
                        .and_then(Value::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| v.to_string());
                    return Err(AgentError::new(
                        classify(spec, &msg, ErrorClass::Failed),
                        msg,
                    ));
                }
                if o.event_type.as_deref() == Some(ty) {
                    // A result event may carry its own failure flag (`error`),
                    // with the reason at `error_text`.
                    if let Some(e) = o.error.as_ref().and_then(|p| v.pointer(p)) {
                        if truthy(e) {
                            let msg = o
                                .error_text
                                .as_ref()
                                .and_then(|p| v.pointer(p))
                                .map(|m| {
                                    m.as_str()
                                        .map(String::from)
                                        .or_else(|| {
                                            m.pointer("/message")
                                                .and_then(Value::as_str)
                                                .map(String::from)
                                        })
                                        .unwrap_or_else(|| m.to_string())
                                })
                                .unwrap_or_else(|| v.to_string());
                            return Err(AgentError::new(
                                classify(spec, &msg, ErrorClass::Failed),
                                msg,
                            ));
                        }
                    }
                    if let Some(t) = o
                        .text
                        .as_ref()
                        .and_then(|p| v.pointer(p))
                        .and_then(Value::as_str)
                    {
                        text.push_str(t);
                    }
                    if let Some(x) = o
                        .value
                        .as_ref()
                        .and_then(|p| v.pointer(p))
                        .filter(|x| !x.is_null())
                    {
                        reply.value = Some(x.clone());
                    }
                    if let Some(u) = o.usage.as_ref().and_then(|p| v.pointer(p)) {
                        reply.usage = Some(u.clone());
                    }
                }
                if let Some(m) = o.model.as_ref().and_then(|p| model_at(&v, p)) {
                    reply.model = Some(m);
                }
            }
            reply.text = text.trim().to_string();
            if native && reply.value.is_none() {
                reply.value = extract_json(&reply.text);
            }
        }
    }
    if reply.text.is_empty() && reply.value.is_none() {
        return Err(AgentError::new(ErrorClass::BadOutput, "empty reply"));
    }
    Ok(reply)
}

fn ask_http(agent: &Agent, req: &Request) -> Result<Reply, AgentError> {
    let native = req.schema.is_some() && agent.native_schema() && !req.schema_in_prompt;
    match http_once(agent, req, native) {
        // A server or model that rejects the schema option still answers with
        // the schema stated in the prompt.
        Err((_, Some(400))) if native => http_once(agent, req, false).map_err(|(e, _)| e),
        r => r.map_err(|(e, _)| e),
    }
}

fn http_once(
    agent: &Agent,
    req: &Request,
    native: bool,
) -> Result<Reply, (AgentError, Option<u16>)> {
    let spec = &agent.spec;
    let base = spec.base(&agent.name).map_err(|e| (e, None))?;
    let model = agent.model.clone().ok_or_else(|| {
        (
            AgentError::new(
                ErrorClass::Failed,
                format!("{0} needs a model: use {0}:<model>", agent.name),
            ),
            None,
        )
    })?;
    let key = spec.key(&agent.name).map_err(|e| (e, None))?;
    let mut user = req.prompt.to_string();
    if let (Some(schema), false) = (req.schema, native) {
        user = with_schema_instructions(&user, schema);
    }
    let messages = json!([
        {"role": "system", "content": req.system},
        {"role": "user", "content": user}
    ]);
    let api = spec.api.unwrap_or(Api::Openai);
    let schema = req.schema.filter(|_| native);
    let (url, body) = match api {
        Api::Ollama => {
            let mut b = json!({"model": model, "stream": false, "messages": messages});
            if let Some(s) = schema {
                b["format"] = s.clone();
            }
            if let Some(n) = spec.max_tokens {
                b["options"] = json!({"num_predict": n});
            }
            (format!("{base}/api/chat"), b)
        }
        Api::Openai => {
            let mut b = json!({"model": model, "messages": messages});
            if let Some(s) = schema {
                b["response_format"] = json!({
                    "type": "json_schema",
                    "json_schema": {"name": "reply", "strict": true, "schema": s}
                });
            }
            if let Some(n) = spec.max_tokens {
                b["max_tokens"] = json!(n);
            }
            (format!("{base}/chat/completions"), b)
        }
        Api::Anthropic => {
            let mut b = json!({
                "model": model,
                "max_tokens": spec.max_tokens.unwrap_or(16000),
                "messages": [{"role": "user", "content": user}]
            });
            if !req.system.is_empty() {
                b["system"] = json!(req.system);
            }
            if let Some(s) = schema {
                b["output_config"] = json!({"format": {"type": "json_schema", "schema": s}});
            }
            (format!("{base}/v1/messages"), b)
        }
    };
    let http = ureq::AgentBuilder::new().timeout(req.timeout).build();
    let mut r = http.post(&url);
    for (k, v) in auth_headers(api, key.as_deref()) {
        r = r.set(k, &v);
    }
    let resp = match r.send_json(body) {
        Ok(x) => x,
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            let detail = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| {
                    v.pointer("/error/message")
                        .or_else(|| v.get("error"))
                        .or_else(|| v.get("message"))
                        .and_then(Value::as_str)
                        .map(String::from)
                })
                .unwrap_or_else(|| body.trim().to_string());
            let msg = format!("HTTP {code} from {url}: {}", tail(&detail, 400));
            let class = match code {
                // 529 is the Anthropic API's "overloaded".
                429 | 529 => ErrorClass::RateLimited,
                401 | 403 => ErrorClass::NotSignedIn,
                _ => classify(spec, &msg, ErrorClass::Failed),
            };
            return Err((AgentError::new(class, msg), Some(code)));
        }
        Err(ureq::Error::Transport(t)) => {
            let msg = t.to_string();
            let class = match t.kind() {
                ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Dns => {
                    ErrorClass::NotInstalled
                }
                _ if msg.contains("timed out") => ErrorClass::Timeout,
                _ => ErrorClass::Failed,
            };
            return Err((AgentError::new(class, format!("{url}: {msg}")), None));
        }
    };
    let v: Value = resp.into_json().map_err(|e| {
        (
            AgentError::new(ErrorClass::BadOutput, format!("{url}: {e}")),
            None,
        )
    })?;
    let (text, model_out, usage) = match api {
        Api::Ollama => (
            v.pointer("/message/content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            v.get("model").and_then(Value::as_str).map(String::from),
            Some(json!({
                "input_tokens": v.get("prompt_eval_count"),
                "output_tokens": v.get("eval_count")
            })),
        ),
        Api::Openai => (
            // Reasoning models on some servers (LM Studio) put constrained
            // output in reasoning_content and leave content empty.
            [
                "/choices/0/message/content",
                "/choices/0/message/reasoning_content",
            ]
            .iter()
            .filter_map(|p| v.pointer(p).and_then(Value::as_str))
            .find(|t| !t.trim().is_empty())
            .unwrap_or("")
            .to_string(),
            v.get("model").and_then(Value::as_str).map(String::from),
            v.get("usage").cloned(),
        ),
        Api::Anthropic => {
            if v.get("stop_reason").and_then(Value::as_str) == Some("refusal") {
                return Err((
                    AgentError::new(
                        ErrorClass::Failed,
                        format!("{model} declined to answer (stop_reason: refusal)"),
                    ),
                    None,
                ));
            }
            (
                v.get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join(""),
                v.get("model").and_then(Value::as_str).map(String::from),
                v.get("usage").map(|u| {
                    json!({
                        "input_tokens": u.get("input_tokens"),
                        "output_tokens": u.get("output_tokens")
                    })
                }),
            )
        }
    };
    if text.trim().is_empty() {
        return Err((
            AgentError::new(ErrorClass::BadOutput, format!("empty reply from {url}")),
            None,
        ));
    }
    Ok(Reply {
        value: if native { extract_json(&text) } else { None },
        text,
        model: model_out,
        usage,
        duration_ms: 0,
    })
}

static FAKE_CALLS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);

fn ask_fake(agent: &Agent, req: &Request) -> Result<Reply, AgentError> {
    let fixtures: Value = if let Some(r) = &agent.spec.responses {
        r.clone()
    } else if let Some(p) = &agent.spec.fixtures {
        let text = std::fs::read_to_string(expand_home(p))
            .map_err(|e| AgentError::new(ErrorClass::Failed, format!("fixtures {p}: {e}")))?;
        serde_json::from_str(&text)
            .map_err(|e| AgentError::new(ErrorClass::Failed, format!("fixtures {p}: {e}")))?
    } else {
        json!({})
    };
    let base = req.tag.split('.').next().unwrap_or(req.tag);
    let mut entry = fixtures
        .get(req.tag)
        .or_else(|| fixtures.get(base))
        .or_else(|| fixtures.get("default"))
        .cloned()
        .ok_or_else(|| {
            AgentError::new(
                ErrorClass::Failed,
                format!("fake agent {} has no reply for {}", agent.name, req.tag),
            )
        })?;
    if let Value::Array(seq) = &entry {
        // A list is a sequence: the nth call gets the nth reply, the last repeats.
        let key = format!("{}|{}", agent.id(), req.tag);
        let mut guard = FAKE_CALLS.lock().unwrap();
        let calls = guard.get_or_insert_with(HashMap::new);
        let n = calls.entry(key).or_insert(0);
        let pick = seq.get(*n).or(seq.last()).cloned().unwrap_or(Value::Null);
        *n += 1;
        entry = pick;
    }
    if let Some(obj) = entry.as_object() {
        if let Some(ms) = obj.get("delay_ms").and_then(Value::as_u64) {
            let d = Duration::from_millis(ms);
            if d > req.timeout {
                std::thread::sleep(req.timeout);
                return Err(AgentError::new(
                    ErrorClass::Timeout,
                    format!("no answer within {}s", req.timeout.as_secs()),
                ));
            }
            std::thread::sleep(d);
        }
        if let Some(c) = obj.get("error") {
            let class: ErrorClass = serde_json::from_value(c.clone()).unwrap_or(ErrorClass::Failed);
            let msg = obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("scripted failure");
            return Err(AgentError::new(class, msg));
        }
        if let Some(r) = obj.get("reply") {
            entry = r.clone();
        }
    }
    let (text, value) = match entry {
        Value::String(s) => {
            let v = extract_json(&s);
            (s, v)
        }
        other => (other.to_string(), Some(other)),
    };
    Ok(Reply {
        text,
        value,
        model: Some(agent.model.clone().unwrap_or_else(|| "fake".into())),
        usage: None,
        duration_ms: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_placeholders_expand_or_name_the_missing_variable() {
        std::env::set_var("CADRE_T_REGION", "eu-west-1");
        std::env::remove_var("CADRE_T_UNSET");
        assert_eq!(
            expand_env("https://x.{env:CADRE_T_REGION}.aws/v1").unwrap(),
            "https://x.eu-west-1.aws/v1"
        );
        assert_eq!(
            expand_env("https://x.{env:CADRE_T_UNSET:-us-east-1}.aws").unwrap(),
            "https://x.us-east-1.aws"
        );
        assert_eq!(
            expand_env("p/{env:CADRE_T_UNSET}/q").unwrap_err(),
            "set CADRE_T_UNSET"
        );
        assert_eq!(expand_env("no placeholders").unwrap(), "no placeholders");
        assert!(expand_env("{env:OPEN").is_err());
    }

    #[test]
    fn a_default_model_comes_from_a_toml_or_json_settings_file() {
        let dir = std::env::temp_dir().join(format!("cadre-detect-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let toml_file = dir.join("config.toml");
        let json_file = dir.join("settings.json");
        std::fs::write(&toml_file, "model = \"gpt-6.2-astra\"\n").unwrap();
        std::fs::write(&json_file, r#"{"model": "Gemini 4 Neon (High)"}"#).unwrap();
        let spec = |detect: String| -> AgentSpec {
            toml::from_str(&format!(
                "kind = \"exec\"\ncommand = \"x\"\nmodel_detect = {{ {detect} }}"
            ))
            .unwrap()
        };
        let toml_spec = spec(format!("toml_file = {:?}, key = \"model\"", toml_file));
        assert_eq!(detect_model(&toml_spec).as_deref(), Some("gpt-6.2-astra"));
        let shown = spec(format!("json_file = {:?}, key = \"model\"", json_file));
        assert_eq!(
            detect_model(&shown).as_deref(),
            Some("Gemini 4 Neon (High)")
        );
        let id = spec(format!(
            "json_file = {:?}, key = \"model\", slug = true",
            json_file
        ));
        assert_eq!(detect_model(&id).as_deref(), Some("gemini-4-neon-high"));
        let missing = spec("json_file = \"/nonexistent/settings.json\", key = \"model\"".into());
        assert_eq!(detect_model(&missing), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn display_names_slug_to_model_ids() {
        assert_eq!(slug("Gemini 3.8 Flash (High)"), "gemini-3.8-flash-high");
        assert_eq!(slug("  Gemini 4 Neon (XHigh) "), "gemini-4-neon-xhigh");
        assert_eq!(slug("gemini-4-neon-high"), "gemini-4-neon-high");
    }

    fn http_spec(extra: &str) -> AgentSpec {
        toml::from_str(&format!(
            "kind = \"http\"\napi = \"openai\"\nbase_url = \"http://x\"\n{extra}"
        ))
        .unwrap()
    }

    #[test]
    fn a_key_comes_from_the_environment_then_a_command() {
        std::env::remove_var("CADRE_T_KEY");
        let spec = http_spec("api_key_env = \"CADRE_T_KEY\"\nsignin_hint = \"get one\"");
        let e = spec.key("x").unwrap_err();
        assert_eq!(e.class, ErrorClass::NotSignedIn);
        assert_eq!(e.message, "set CADRE_T_KEY to use x (get one)");

        let spec = http_spec("api_key_command = [\"sh\", \"-c\", \"printf ' tok-1 \\\\n'\"]");
        assert_eq!(spec.key("x").unwrap().as_deref(), Some("tok-1"));

        let spec = http_spec(
            "api_key_command = [\"sh\", \"-c\", \"echo $((6*7))-secret; echo 'not logged in' >&2; exit 1\"]",
        );
        let e = spec.key("x").unwrap_err();
        assert_eq!(e.class, ErrorClass::NotSignedIn);
        assert!(e.message.contains("not logged in"), "{}", e.message);
        assert!(!e.message.contains("42-secret"));

        let spec = http_spec("api_key_command = [\"cadre-no-such-command\"]");
        assert!(spec.key("x").unwrap_err().message.contains("not on PATH"));
    }

    #[test]
    fn model_lists_in_every_shape() {
        let ids = |v: Value| model_ids(&v);
        assert_eq!(ids(json!({"data": [{"id": "a"}, {"id": "b"}]})), ["a", "b"]);
        assert_eq!(ids(json!({"models": [{"name": "qwen3:8b"}]})), ["qwen3:8b"]);
        assert_eq!(ids(json!([{"id": "t/m"}])), ["t/m"]);
        assert_eq!(
            ids(json!({"data": [{"id": "models/gemini-x"}]})),
            ["gemini-x"]
        );
        assert!(ids(json!({"error": "x"})).is_empty());
    }

    #[test]
    fn model_is_read_from_a_companion_transcript_file() {
        let dir = std::env::temp_dir().join(format!("cadre-modelfile-{}", std::process::id()));
        let conv = dir.join("conv-123");
        std::fs::create_dir_all(&conv).unwrap();
        let transcript = conv.join("transcript.jsonl");
        std::fs::write(
            &transcript,
            "{\"step_index\":0,\"type\":\"USER_INPUT\"}\n{\"step_index\":1,\"type\":\"PLANNER_RESPONSE\",\"model\":\"gemini-4-neon-high\"}\n",
        )
        .unwrap();
        let spec: AgentSpec = toml::from_str(&format!(
            "kind = \"exec\"\ncommand = \"agy\"\n[output]\nformat = \"json\"\ntext = \"/response\"\nmodel_file_id = \"/conversation_id\"\nmodel_file = {:?}\nmodel_file_pointer = \"/model\"\n",
            dir.join("{id}").join("transcript.jsonl")
        ))
        .unwrap();
        let stdout = r#"{"conversation_id":"conv-123","response":"ok"}"#;
        let reply = parse_output(&spec, stdout, None, false).unwrap();
        assert_eq!(reply.model.as_deref(), Some("gemini-4-neon-high"));

        // Path traversal in conversation_id is ignored safely.
        let bad = r#"{"conversation_id":"../conv-123","response":"ok"}"#;
        let reply_bad = parse_output(&spec, bad, None, false).unwrap();
        assert_eq!(reply_bad.model, None);

        let agent = Agent {
            name: "agy".into(),
            model: None,
            spec,
        };
        assert!(!agent.model_unknown_reason(false).is_empty());
        assert!(agent.model_unknown_reason(true).contains("failed"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
