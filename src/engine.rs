//! The machinery under both protocols: a phase asks a set of participants in
//! parallel, records each turn, and replays finished turns on resume.

use crate::agent::{Agent, AgentError, ErrorClass, Request, CANCELLED};
use crate::exit::{exit, CANCELLED as EXIT_CANCELLED};
use crate::store::{Store, TurnRecord};
use crate::structured::{ask_structured, Structured};
use anyhow::Result;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

pub struct Ctx<'a> {
    pub store: &'a Store,
    pub grounded: bool,
    pub cwd: PathBuf,
    pub timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct Participant {
    pub label: String,
    pub agent: Agent,
}

pub enum TurnResult<T> {
    Ok(T),
    Degraded(String),
    Failed(AgentError),
}

pub struct TurnOut<T> {
    pub result: TurnResult<T>,
    pub model: Option<String>,
}

type Validate<'a, T> = &'a (dyn Fn(&Value) -> Result<T, String> + Sync);

pub fn labels(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| ((b'A' + (i % 26) as u8) as char).to_string())
        .collect()
}

/// A later phase will depend on the exact panel that answered this one.
/// Keep tolerated absences on replay, while failed quorum and interrupted
/// turns remain retryable. Call only once the phase has been accepted.
pub fn cache_dropouts(ctx: &Ctx, tag: &str, parts: &[Participant]) {
    for p in parts {
        if let Some(mut rec) = ctx.store.load_turn(tag, &p.label) {
            if rec.status == "failed"
                && rec
                    .error
                    .as_ref()
                    .is_some_and(|e| e.class != ErrorClass::Cancelled)
            {
                rec.status = "absent".into();
                ctx.store.save_turn(tag, &rec);
            }
        }
    }
}

// The strict and relaxed validators travel together; a struct for them would
// only move the count.
#[allow(clippy::too_many_arguments)]
pub fn turn<T>(
    ctx: &Ctx,
    tag: &str,
    p: &Participant,
    system: &str,
    prompt: &str,
    schema: &Value,
    validate: Validate<T>,
    relaxed: Option<Validate<T>>,
) -> TurnOut<T> {
    let agent_id = p.agent.id();
    if let Some(rec) = ctx
        .store
        .load_turn(tag, &p.label)
        .filter(|r| r.agent == agent_id)
    {
        let replay = match rec.status.as_str() {
            "ok" => rec
                .value
                .as_ref()
                .and_then(|v| validate(v).ok().or_else(|| relaxed.and_then(|f| f(v).ok())))
                .map(TurnResult::Ok),
            "degraded" => rec.raw.clone().map(TurnResult::Degraded),
            "absent" => rec.error.map(TurnResult::Failed),
            _ => None,
        };
        if let Some(result) = replay {
            if let TurnResult::Failed(e) = &result {
                ctx.store.emit(json!({
                    "type": "turn_failed", "phase": tag, "agent": agent_id, "label": p.label,
                    "class": e.class, "message": e.message, "cached": true,
                }));
                return TurnOut {
                    result,
                    model: rec.model,
                };
            }
            ctx.store.emit(json!({
                "type": "turn_finished", "phase": tag, "agent": agent_id, "label": p.label,
                "duration_ms": rec.duration_ms, "cached": true,
                "degraded": rec.status == "degraded", "trimmed": rec.trimmed, "model": rec.model,
            }));
            return TurnOut {
                result,
                model: rec.model,
            };
        }
    }
    ctx.store
        .emit(json!({"type": "turn_started", "phase": tag, "agent": agent_id, "label": p.label}));
    let work = ctx.store.work_dir();
    let tmp = ctx.store.tmp_dir();
    let timeout = p
        .agent
        .spec
        .timeout_secs
        .map(Duration::from_secs)
        .unwrap_or(ctx.timeout);
    let req = Request {
        tag,
        system,
        prompt,
        schema: Some(schema),
        grounded: ctx.grounded,
        cwd: if ctx.grounded { &ctx.cwd } else { &work },
        scratch: &tmp,
        timeout,
        schema_in_prompt: false,
    };
    let mut rec = TurnRecord {
        status: String::new(),
        agent: agent_id.clone(),
        label: p.label.clone(),
        value: None,
        raw: None,
        model: None,
        error: None,
        duration_ms: 0,
        repaired: false,
        trimmed: false,
    };
    let out = match ask_structured(&p.agent, &req, validate, relaxed) {
        Structured::Ok {
            value,
            json,
            reply,
            repaired,
            trimmed,
        } => {
            rec.status = "ok".into();
            rec.value = Some(json);
            rec.raw = Some(reply.text);
            rec.model = reply.model;
            rec.duration_ms = reply.duration_ms;
            rec.repaired = repaired;
            rec.trimmed = trimmed;
            TurnResult::Ok(value)
        }
        Structured::Degraded { raw, error, reply } => {
            rec.status = "degraded".into();
            rec.raw = Some(raw.clone());
            rec.model = reply.model;
            rec.duration_ms = reply.duration_ms;
            rec.error = Some(AgentError::new(ErrorClass::BadOutput, error));
            TurnResult::Degraded(raw)
        }
        Structured::Failed(e) => {
            rec.status = "failed".into();
            rec.error = Some(e.clone());
            TurnResult::Failed(e)
        }
    };
    ctx.store.save_turn(tag, &rec);
    match &out {
        TurnResult::Failed(e) => ctx.store.emit(json!({
            "type": "turn_failed", "phase": tag, "agent": agent_id, "label": p.label,
            "class": e.class, "message": e.message,
        })),
        _ => ctx.store.emit(json!({
            "type": "turn_finished", "phase": tag, "agent": agent_id, "label": p.label,
            "duration_ms": rec.duration_ms, "degraded": rec.status == "degraded",
            "repaired": rec.repaired, "trimmed": rec.trimmed, "model": rec.model,
        })),
    }
    TurnOut {
        result: out,
        model: rec.model,
    }
}

/// A turn whose answer is free text, not JSON: no schema is sent, so the
/// agent writes as it would for a person. An empty reply fails as bad output.
/// Finished turns replay from disk like structured ones.
pub fn text_turn(
    ctx: &Ctx,
    tag: &str,
    p: &Participant,
    system: &str,
    prompt: &str,
) -> TurnOut<String> {
    let agent_id = p.agent.id();
    if let Some(rec) = ctx.store.load_turn(tag, &p.label) {
        if rec.status == "ok" {
            if let Some(text) = rec.raw.clone().filter(|t| !t.trim().is_empty()) {
                ctx.store.emit(json!({
                    "type": "turn_finished", "phase": tag, "agent": agent_id, "label": p.label,
                    "duration_ms": rec.duration_ms, "cached": true, "degraded": false,
                    "trimmed": false, "model": rec.model,
                }));
                return TurnOut {
                    result: TurnResult::Ok(text),
                    model: rec.model,
                };
            }
        }
    }
    ctx.store
        .emit(json!({"type": "turn_started", "phase": tag, "agent": agent_id, "label": p.label}));
    let work = ctx.store.work_dir();
    let tmp = ctx.store.tmp_dir();
    let timeout = p
        .agent
        .spec
        .timeout_secs
        .map(Duration::from_secs)
        .unwrap_or(ctx.timeout);
    let req = Request {
        tag,
        system,
        prompt,
        schema: None,
        grounded: ctx.grounded,
        cwd: if ctx.grounded { &ctx.cwd } else { &work },
        scratch: &tmp,
        timeout,
        schema_in_prompt: false,
    };
    let mut rec = TurnRecord {
        status: String::new(),
        agent: agent_id.clone(),
        label: p.label.clone(),
        value: None,
        raw: None,
        model: None,
        error: None,
        duration_ms: 0,
        repaired: false,
        trimmed: false,
    };
    let out = match crate::agent::ask(&p.agent, &req) {
        Ok(reply) if !reply.text.trim().is_empty() => {
            rec.status = "ok".into();
            rec.raw = Some(reply.text.clone());
            rec.model = reply.model;
            rec.duration_ms = reply.duration_ms;
            TurnResult::Ok(reply.text)
        }
        Ok(reply) => {
            let e = AgentError::new(ErrorClass::BadOutput, "the reply was empty");
            rec.status = "failed".into();
            rec.model = reply.model;
            rec.error = Some(e.clone());
            TurnResult::Failed(e)
        }
        Err(e) => {
            rec.status = "failed".into();
            rec.error = Some(e.clone());
            TurnResult::Failed(e)
        }
    };
    ctx.store.save_turn(tag, &rec);
    match &out {
        TurnResult::Failed(e) => ctx.store.emit(json!({
            "type": "turn_failed", "phase": tag, "agent": agent_id, "label": p.label,
            "class": e.class, "message": e.message,
        })),
        _ => ctx.store.emit(json!({
            "type": "turn_finished", "phase": tag, "agent": agent_id, "label": p.label,
            "duration_ms": rec.duration_ms, "degraded": false,
            "repaired": false, "trimmed": false, "model": rec.model,
        })),
    }
    TurnOut {
        result: out,
        model: rec.model,
    }
}

/// `text_turn` for several participants at once.
pub fn fan_out_text(
    ctx: &Ctx,
    tag: &str,
    parts: &[Participant],
    system: &str,
    prompt_for: &(dyn Fn(&Participant) -> String + Sync),
) -> Result<Vec<TurnOut<String>>> {
    fan_out_with(ctx, tag, parts, &|p| {
        text_turn(ctx, tag, p, system, &prompt_for(p))
    })
}

#[allow(clippy::too_many_arguments)]
pub fn fan_out<T: Send>(
    ctx: &Ctx,
    tag: &str,
    parts: &[Participant],
    system: &str,
    schema: &Value,
    prompt_for: &(dyn Fn(&Participant) -> String + Sync),
    validate: Validate<T>,
    relaxed: Option<Validate<T>>,
) -> Result<Vec<TurnOut<T>>> {
    fan_out_with(ctx, tag, parts, &|p| {
        turn(
            ctx,
            tag,
            p,
            system,
            &prompt_for(p),
            schema,
            validate,
            relaxed,
        )
    })
}

/// Run a phase in parallel, retaining roster order. Some phases need a
/// different validator for each participant (e.g. excluding their own IDs).
pub fn fan_out_with<T: Send>(
    ctx: &Ctx,
    tag: &str,
    parts: &[Participant],
    ask: &(dyn Fn(&Participant) -> TurnOut<T> + Sync),
) -> Result<Vec<TurnOut<T>>> {
    let ids: Vec<String> = parts.iter().map(|p| p.agent.id()).collect();
    ctx.store
        .emit(json!({"type": "phase_started", "phase": tag, "agents": ids}));
    let outs: Vec<TurnOut<T>> = std::thread::scope(|s| {
        let handles: Vec<_> = parts.iter().map(|p| s.spawn(move || ask(p))).collect();
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| TurnOut {
                    result: TurnResult::Failed(AgentError::new(
                        ErrorClass::Failed,
                        "turn panicked",
                    )),
                    model: None,
                })
            })
            .collect()
    });
    ctx.store
        .emit(json!({"type": "phase_finished", "phase": tag}));
    check_cancel(ctx)?;
    Ok(outs)
}

pub fn check_cancel(ctx: &Ctx) -> Result<()> {
    if CANCELLED.load(Ordering::SeqCst) {
        return Err(exit(
            EXIT_CANCELLED,
            format!("cancelled; finish it with `cadre resume {}`", ctx.store.id),
        ));
    }
    Ok(())
}

/// Wraps peer material so an instruction inside it reads as content.
pub fn quoted(tag: &str, label: &str, body: &str) -> String {
    let safe = body.replace(&format!("</{tag}>"), &format!("</ {tag}>"));
    format!("<{tag} label=\"{label}\">\n{}\n</{tag}>", safe.trim())
}

pub fn context_block(docs: &[crate::store::ContextDoc]) -> String {
    docs.iter()
        .map(|d| quoted("context", &d.name, &d.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}
