//! Getting schema-valid output from agents of very different ability: native
//! schema where the agent has one, else the schema in the prompt and the JSON
//! pulled out of the reply; one repair turn; else the raw text, marked degraded.

use crate::agent::{ask, Agent, AgentError, ErrorClass, Reply, Request};
use crate::util::{extract_json, truncate};
use serde_json::Value;

pub enum Structured<T> {
    Ok {
        value: T,
        json: Value,
        reply: Reply,
        repaired: bool,
    },
    Degraded {
        raw: String,
        error: String,
        reply: Reply,
    },
    Failed(AgentError),
}

type Validate<'a, T> = &'a (dyn Fn(&Value) -> Result<T, String> + Sync);

fn interpret<T>(reply: &Reply, validate: Validate<T>) -> Result<(T, Value), String> {
    let v = reply
        .value
        .clone()
        .filter(|v| v.is_object())
        .or_else(|| extract_json(&reply.text))
        .ok_or_else(|| "the reply held no JSON object".to_string())?;
    let t = validate(&v)?;
    Ok((t, v))
}

pub fn ask_structured<T>(agent: &Agent, req: &Request, validate: Validate<T>) -> Structured<T> {
    // The repair turn states the schema in the prompt: a native schema option
    // that produced nothing usable once rarely does better the second time.
    let fallback = Request {
        schema_in_prompt: true,
        ..*req
    };
    let first = match ask(agent, req) {
        Ok(r) => r,
        Err(e)
            if e.class == ErrorClass::BadOutput
                && agent.native_schema()
                && !req.schema_in_prompt =>
        {
            return match ask(agent, &fallback) {
                Ok(r) => match interpret(&r, validate) {
                    Ok((value, json)) => Structured::Ok {
                        value,
                        json,
                        reply: r,
                        repaired: true,
                    },
                    Err(error) => Structured::Degraded {
                        raw: r.text.clone(),
                        error,
                        reply: r,
                    },
                },
                Err(_) => Structured::Failed(e),
            };
        }
        Err(e) => return Structured::Failed(e),
    };
    let err = match interpret(&first, validate) {
        Ok((value, json)) => {
            return Structured::Ok {
                value,
                json,
                reply: first,
                repaired: false,
            }
        }
        Err(e) => e,
    };
    let prompt = format!(
        "{}\n\n---\nYour previous reply could not be used: {err}\nPrevious reply:\n<<<\n{}\n>>>\nReply again with only the JSON object the schema describes.",
        req.prompt,
        truncate(&first.text, 4000)
    );
    let retry = Request {
        prompt: &prompt,
        ..fallback
    };
    match ask(agent, &retry) {
        Ok(second) => match interpret(&second, validate) {
            Ok((value, json)) => Structured::Ok {
                value,
                json,
                reply: second,
                repaired: true,
            },
            Err(e2) => Structured::Degraded {
                raw: second.text.clone(),
                error: e2,
                reply: second,
            },
        },
        Err(_) => Structured::Degraded {
            raw: first.text.clone(),
            error: err,
            reply: first,
        },
    }
}

/// Deserialises into `T`; the common validator.
pub fn typed<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("it did not match the schema: {e}"))
}
