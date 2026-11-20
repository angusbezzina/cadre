//! Builders for the JSON Schemas sent to agents. Every object lists all of its
//! properties as required and forbids extras, which is what strict structured
//! output (Codex, OpenAI-compatible servers) demands.

use serde_json::{json, Map, Value};

pub fn s() -> Value {
    json!({"type": "string"})
}

pub fn num() -> Value {
    json!({"type": "number"})
}

pub fn int() -> Value {
    json!({"type": "integer"})
}

pub fn boolean() -> Value {
    json!({"type": "boolean"})
}

pub fn arr(item: Value) -> Value {
    json!({"type": "array", "items": item})
}

pub fn en(values: &[&str]) -> Value {
    json!({"type": "string", "enum": values})
}

pub fn obj(props: Vec<(&str, Value)>) -> Value {
    let required: Vec<Value> = props.iter().map(|(k, _)| json!(k)).collect();
    let mut p = Map::new();
    for (k, v) in props {
        p.insert(k.to_string(), v);
    }
    json!({
        "type": "object",
        "properties": p,
        "required": required,
        "additionalProperties": false
    })
}
