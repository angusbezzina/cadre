//! Model servers over HTTP, against a local stub: the request each API format
//! sends, the reply it reads, discovery, and how failures are classed.

mod common;

use common::{events, stdout_json, Env, Reply, Req, Stub};
use serde_json::{json, Value};

/// One answer that satisfies every debate phase's schema.
fn any_phase(p: &str) -> Value {
    json!({"position": p, "claims": [], "confidence": 0.5, "strongest_objection": "o", "response": "r", "stance": "hold", "moved_by": "", "outcome": "winner", "winner": "A", "question_summary": "q", "decision": "A is right", "detail": "d", "arguments": [{"point": "l", "by": ["A"]}], "counterarguments": [{"point": "d", "by": ["B"], "response": "r", "status": "answered"}], "conceded": [], "scores": [{"participant": "A", "evidence": 9, "logic": 9, "objection": 9, "practicality": 9, "reason": "r"}, {"participant": "B", "evidence": 1, "logic": 1, "objection": 1, "practicality": 1, "reason": "r"}]})
}

/// The text a conformance-test prompt asks for, else a debate answer.
fn answer_for(prompt: &str, model: &str) -> String {
    if prompt.contains("pineapple") {
        "pineapple".into()
    } else if prompt.contains("MARMALADE") {
        "MARMALADE".into()
    } else if prompt.contains("17 + 25") {
        json!({"answer": "forty-two", "sum": 42}).to_string()
    } else {
        any_phase(&format!("{model} says so")).to_string()
    }
}

fn user_text(req: &Req) -> String {
    req.body["messages"]
        .as_array()
        .and_then(|m| m.last())
        .map(|m| m["content"].as_str().unwrap_or("").to_string())
        .unwrap_or_default()
}

/// An OpenAI-compatible server with two models.
fn openai(req: &Req) -> Reply {
    match req.path.as_str() {
        "/v1/models" => Reply::json(
            200,
            json!({"object": "list", "data": [{"id": "m1", "owned_by": "stub"}, {"id": "m2", "owned_by": "stub"}]}),
        ),
        "/v1/chat/completions" => {
            let model = req.body["model"].as_str().unwrap_or("").to_string();
            Reply::json(
                200,
                json!({"model": model, "choices": [{"message": {"role": "assistant", "content": answer_for(&user_text(req), &model)}}], "usage": {"prompt_tokens": 10, "completion_tokens": 5}}),
            )
        }
        _ => Reply::json(404, json!({"error": "not found"})),
    }
}

fn ollama(req: &Req) -> Reply {
    match req.path.as_str() {
        "/api/tags" => Reply::json(
            200,
            json!({"models": [{"name": "qwen3:8b"}, {"name": "nomic-embed-text:latest"}]}),
        ),
        "/api/chat" => {
            let model = req.body["model"].as_str().unwrap_or("").to_string();
            Reply::json(
                200,
                json!({"model": model, "message": {"role": "assistant", "content": answer_for(&user_text(req), &model)}, "done": true, "prompt_eval_count": 10, "eval_count": 5}),
            )
        }
        _ => Reply::json(404, json!({"error": "not found"})),
    }
}

#[test]
fn a_debate_runs_through_an_openai_compatible_server() {
    let stub = Stub::start(openai);
    let mut env = Env::new("http-openai");
    env.var("STUB_KEY", "sk-test-secret-123");
    env.config(&format!(
        "timeout_secs = 10\n\n[agents.srv]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{}/v1\"\napi_key_env = \"STUB_KEY\"\nrequires_model = true\n",
        stub.url()
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Tabs or spaces?",
        "--agents",
        "srv:m1,srv:m2",
        "--judge",
        "srv:m1",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let v = stdout_json(&o);
    assert_eq!(v["winner"]["agent"], "srv:m1");
    assert_eq!(v["winner"]["model"], "m1");

    let chats = stub.to("/v1/chat/completions");
    assert!(chats.len() >= 5, "{} chat calls", chats.len());
    for r in &chats {
        assert_eq!(r.method, "POST");
        assert_eq!(r.headers["authorization"], "Bearer sk-test-secret-123");
        assert_eq!(r.body["response_format"]["type"], "json_schema");
        assert_eq!(r.body["response_format"]["json_schema"]["strict"], true);
        assert_eq!(r.body["messages"][0]["role"], "system");
    }
    // The key is sent, never kept.
    assert!(!env.state_text().contains("sk-test-secret-123"));
    assert!(!String::from_utf8_lossy(&o.stderr).contains("sk-test-secret-123"));
}

#[test]
fn a_schema_goes_in_the_prompt_when_the_server_has_no_native_schema() {
    let stub = Stub::start(openai);
    let env = Env::new("http-noschema");
    env.config(&format!(
        "[agents.srv]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{}/v1\"\nnative_schema = false\nrequires_model = true\n",
        stub.url()
    ));
    let o = env.cadre(&["--json", "agents", "test", "srv:m1"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    let chats = stub.to("/v1/chat/completions");
    assert!(chats
        .iter()
        .all(|r| r.body.get("response_format").is_none()));
    assert!(chats
        .iter()
        .any(|r| user_text(r).contains("It must match this JSON Schema")));
    // No key configured, so none is sent.
    assert!(chats
        .iter()
        .all(|r| !r.headers.contains_key("authorization")));
}

#[test]
fn ollama_lists_its_models_and_takes_the_schema_as_format() {
    let stub = Stub::start(ollama);
    let env = Env::new("http-ollama");
    env.config(&format!(
        "roster = [\"oll:qwen3:8b\", \"oll:qwen3:8b\"]\n\n[agents.oll]\nkind = \"http\"\napi = \"ollama\"\nbase_url = \"{}\"\nrequires_model = true\n",
        stub.url()
    ));
    let o = env.cadre(&["--json", "agents"]);
    let v = stdout_json(&o);
    let oll = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "oll")
        .unwrap()
        .clone();
    assert_eq!(oll["usable"], true);
    assert_eq!(
        oll["models"],
        json!(["qwen3:8b", "nomic-embed-text:latest"])
    );

    let o = env.cadre(&["--json", "agents", "test", "oll:qwen3:8b"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    let chats = stub.to("/api/chat");
    assert!(chats.iter().all(|r| r.body["stream"] == false));
    assert!(chats.iter().all(|r| r.body["model"] == "qwen3:8b"));
    assert!(chats.iter().any(|r| r.body["format"]["type"] == "object"));
}

#[test]
fn http_failures_are_classed_from_the_status_code() {
    let stub = Stub::start(|req: &Req| {
        let model = req.body["model"].as_str().unwrap_or("");
        match model {
            "busy" => Reply::json(429, json!({"error": {"message": "slow down"}})),
            "nokey" => Reply::json(401, json!({"error": {"message": "bad key"}})),
            _ => Reply::json(500, json!({"error": {"message": "boom"}})),
        }
    });
    let env = Env::new("http-fail");
    env.config(&format!(
        "timeout_secs = 5\n\n[agents.srv]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{}/v1\"\nrequires_model = true\n",
        stub.url()
    ));
    let o = env.cadre(&[
        "--json",
        "debate",
        "Q?",
        "--agents",
        "srv:busy,srv:nokey,srv:other",
        "--judge",
        "srv:other",
    ]);
    let ev = events(&o);
    let class = |agent: &str| {
        ev.iter()
            .find(|e| e["type"] == "turn_failed" && e["agent"] == agent)
            .map(|e| e["class"].clone())
            .unwrap_or(Value::Null)
    };
    assert_eq!(class("srv:busy"), "rate_limited");
    assert_eq!(class("srv:nokey"), "not_signed_in");
    assert_eq!(class("srv:other"), "failed");
}

fn anthropic(req: &Req) -> Reply {
    if req.headers.get("x-api-key").map(String::as_str) != Some("ak-secret") {
        return Reply::json(
            401,
            json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}),
        );
    }
    match req.path.as_str() {
        "/v1/models" => Reply::json(
            200,
            json!({"data": [{"id": "claude-x", "type": "model"}], "has_more": false}),
        ),
        "/v1/messages" => {
            let model = req.body["model"].as_str().unwrap_or("").to_string();
            match model.as_str() {
                "busy" => Reply::json(
                    429,
                    json!({"type": "error", "error": {"type": "rate_limit_error", "message": "slow down"}}),
                ),
                "over" => Reply::json(
                    529,
                    json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}),
                ),
                _ => {
                    let text = req.body["messages"][0]["content"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    Reply::json(
                        200,
                        json!({"type": "message", "model": model, "stop_reason": "end_turn",
                               "content": [{"type": "thinking", "thinking": ""}, {"type": "text", "text": answer_for(&text, &model)}],
                               "usage": {"input_tokens": 12, "output_tokens": 3}}),
                    )
                }
            }
        }
        _ => Reply::json(404, json!({})),
    }
}

fn anthropic_env(stub: &Stub, name: &str) -> Env {
    let mut env = Env::new(name);
    env.var("STUB_ANTHROPIC_KEY", "ak-secret");
    env.config(&format!(
        "timeout_secs = 5\n\n[agents.ant]\nkind = \"http\"\napi = \"anthropic\"\nbase_url = \"{}\"\napi_key_env = \"STUB_ANTHROPIC_KEY\"\nrequires_model = true\nmax_tokens = 2000\n",
        stub.url()
    ));
    env
}

#[test]
fn the_anthropic_format_sends_its_headers_and_reads_text_blocks() {
    let stub = Stub::start(anthropic);
    let env = anthropic_env(&stub, "http-anthropic");
    let o = env.cadre(&["--json", "agents", "test", "ant:claude-x"]);
    let v = stdout_json(&o);
    assert_eq!(v["passed"], true, "{v}");
    assert_eq!(v["model"], "claude-x");

    let msgs = stub.to("/v1/messages");
    assert_eq!(msgs.len(), 3);
    for r in &msgs {
        assert_eq!(r.headers["x-api-key"], "ak-secret");
        assert_eq!(r.headers["anthropic-version"], "2026-10-21");
        assert!(!r.headers.contains_key("authorization"));
        assert_eq!(r.body["max_tokens"], 2000);
        assert!(r.body["system"].as_str().unwrap().contains("harness"));
        assert_eq!(r.body["messages"].as_array().unwrap().len(), 1);
    }
    let structured: Vec<&Req> = msgs
        .iter()
        .filter(|r| r.body.get("output_config").is_some())
        .collect();
    assert_eq!(structured.len(), 1);
    assert_eq!(
        structured[0].body["output_config"]["format"]["type"],
        "json_schema"
    );

    let o = env.cadre(&["--json", "agents"]);
    let v = stdout_json(&o);
    let ant = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "ant")
        .unwrap()
        .clone();
    assert_eq!(ant["models"], json!(["claude-x"]));
    assert_eq!(ant["group"], "hosted");
    assert_eq!(stub.to("/v1/models")[0].headers["x-api-key"], "ak-secret");
}

#[test]
fn anthropic_failures_are_classed() {
    let stub = Stub::start(anthropic);
    let mut env = anthropic_env(&stub, "http-anthropic-fail");
    let class = |o: &std::process::Output| {
        stdout_json(o)["checks"][1]["detail"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let o = env.cadre(&["--json", "agents", "test", "ant:busy"]);
    assert!(class(&o).starts_with("RateLimited"), "{}", class(&o));
    let o = env.cadre(&["--json", "agents", "test", "ant:over"]);
    assert!(class(&o).starts_with("RateLimited"), "{}", class(&o));
    env.vars.clear();
    env.var("STUB_ANTHROPIC_KEY", "wrong");
    // A refused key fails the first check, before any model call.
    let v = stdout_json(&env.cadre(&["--json", "agents", "test", "ant:claude-x"]));
    assert_eq!(v["checks"][0]["pass"], false);
    assert!(
        v["checks"][0]["detail"]
            .as_str()
            .unwrap()
            .contains("the key was refused"),
        "{v}"
    );
    assert!(stub
        .to("/v1/messages")
        .iter()
        .all(|r| r.body["model"] != "claude-x"));
}

#[test]
fn an_ollama_agent_with_a_key_sends_it_on_every_request() {
    let stub = Stub::start(ollama);
    let mut env = Env::new("http-ollama-key");
    env.var("STUB_OLLAMA_KEY", "ol-secret");
    env.config(&format!(
        "[agents.cloud]\nkind = \"http\"\napi = \"ollama\"\nbase_url = \"{}\"\napi_key_env = \"STUB_OLLAMA_KEY\"\nrequires_model = true\n",
        stub.url()
    ));
    let o = env.cadre(&["--json", "agents", "test", "cloud:qwen3:8b"]);
    assert_eq!(stdout_json(&o)["passed"], true);
    env.cadre(&["--json", "agents"]);
    let tags = stub.to("/api/tags");
    let chats = stub.to("/api/chat");
    assert!(!tags.is_empty() && !chats.is_empty());
    for r in tags.iter().chain(&chats) {
        assert_eq!(r.headers["authorization"], "Bearer ol-secret");
    }
}

#[test]
fn a_key_from_a_command_and_a_url_from_the_environment() {
    let stub = Stub::start(openai);
    let mut env = Env::new("http-command-key");
    env.var("STUB_PORT", &stub.port.to_string());
    env.config(
        "timeout_secs = 10\n\n[agents.cloud]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"http://127.0.0.1:{env:STUB_PORT}/v1\"\napi_key_command = [\"sh\", \"-c\", \"echo tok-$((40+2))-xyz\"]\nlist_models = false\nrequires_model = true\n",
    );
    let o = env.cadre(&[
        "--json",
        "debate",
        "Q?",
        "--agents",
        "cloud:m1,cloud:m2",
        "--judge",
        "cloud:m1",
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let chats = stub.to("/v1/chat/completions");
    assert!(!chats.is_empty());
    assert!(chats
        .iter()
        .all(|r| r.headers["authorization"] == "Bearer tok-42-xyz"));
    assert!(!env.state_text().contains("tok-42-xyz"));
    assert!(!String::from_utf8_lossy(&o.stderr).contains("tok-42-xyz"));
    // Listing agents runs no command and makes no request.
    let before = stub.requests().len();
    let v = stdout_json(&env.cadre(&["--json", "agents"]));
    assert_eq!(stub.requests().len(), before);
    let cloud = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "cloud")
        .unwrap()
        .clone();
    assert_eq!(cloud["usable"], true);

    // An unset placeholder names the variable.
    env.vars.clear();
    let v = stdout_json(&env.cadre(&["--json", "agents"]));
    let cloud = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "cloud")
        .unwrap()
        .clone();
    assert_eq!(cloud["usable"], false);
    assert_eq!(cloud["reason"], "set STUB_PORT");
}

#[test]
fn a_server_that_rejects_the_schema_gets_it_in_the_prompt() {
    let stub = Stub::start(|req: &Req| {
        if req.body.get("response_format").is_some() {
            return Reply::json(
                400,
                json!({"error": {"message": "response_format json_schema is not supported for this model"}}),
            );
        }
        openai(req)
    });
    let env = Env::new("http-400");
    env.config(&format!(
        "[agents.srv]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{}/v1\"\nrequires_model = true\n",
        stub.url()
    ));
    let v = stdout_json(&env.cadre(&["--json", "agents", "test", "srv:m1"]));
    assert_eq!(v["passed"], true, "{v}");
    let chats = stub.to("/v1/chat/completions");
    assert!(chats
        .iter()
        .any(|r| r.body.get("response_format").is_some()));
    assert!(chats
        .iter()
        .any(|r| user_text(r).contains("It must match this JSON Schema")));
}

#[test]
fn presets_sharing_a_port_are_told_apart() {
    let stub = Stub::start(|req: &Req| match req.path.as_str() {
        "/v1/models" => Reply {
            status: 200,
            body: json!({"data": [{"id": "m", "owned_by": "llamacpp"}]}).to_string(),
            headers: vec![("Server".into(), "llama.cpp".into())],
        },
        "/readyz" => Reply::json(404, json!({})),
        _ => Reply::json(404, json!({})),
    });
    let env = Env::new("http-shared");
    let base = format!("{}/v1", stub.url());
    env.config(&format!(
        "[agents.a]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{base}\"\nrequires_model = true\nidentify = [{{ owned_by = \"llamacpp\" }}]\n\n[agents.b]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{base}\"\nrequires_model = true\nidentify = [{{ path = \"/readyz\" }}]\n\n[agents.c]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{base}\"\nrequires_model = true\n"
    ));
    let v = stdout_json(&env.cadre(&["--json", "agents"]));
    let get = |n: &str| {
        v["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == n)
            .unwrap()
            .clone()
    };
    assert_eq!(get("a")["usable"], true);
    assert_eq!(get("b")["usable"], false);
    assert_eq!(get("c")["usable"], false);
    assert!(get("b")["reason"].as_str().unwrap().contains("is a, not b"));

    // When no preset recognises the server, the port is reported as shared.
    let env = Env::new("http-shared-unknown");
    env.config(&format!(
        "[agents.b]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{base}\"\nrequires_model = true\n\n[agents.c]\nkind = \"http\"\napi = \"openai\"\nbase_url = \"{base}\"\nrequires_model = true\n"
    ));
    let v = stdout_json(&env.cadre(&["--json", "agents"]));
    let b = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "b")
        .unwrap()
        .clone();
    assert!(
        b["reason"].as_str().unwrap().contains("cannot tell which"),
        "{b}"
    );
}

#[test]
fn cadre_agents_lists_what_is_set_up_and_all_lists_every_preset() {
    let env = Env::new("agents-view");
    let fx = env.fixture("x", json!({"default": "hi"}));
    env.config(&format!(
        "[agents.one]\nkind = \"fake\"\nfixtures = \"{fx}\"\n\n[agents.two]\nkind = \"fake\"\nfixtures = \"{fx}\"\n"
    ));
    let o = env.cadre(&["agents"]);
    let short = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(short.contains("one") && short.contains("two"), "{short}");
    assert!(!short.contains("cerebras"), "{short}");
    assert!(short.contains("more built in"), "{short}");
    let o = env.cadre(&["agents", "--all"]);
    let all = String::from_utf8_lossy(&o.stdout).to_string();
    for want in [
        "Agent CLIs",
        "Local model servers",
        "Hosted APIs",
        "cerebras",
        "set CEREBRAS_API_KEY",
        "[unverified preset]",
    ] {
        assert!(all.contains(want), "missing {want}:\n{all}");
    }
    let o = env.cadre(&["doctor"]);
    let doc = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(doc.contains("Not set up here"), "{doc}");
    assert!(
        !doc.contains("fix: create a key at https://cloud.cerebras.ai"),
        "{doc}"
    );
    let o = env.cadre(&["doctor", "--all"]);
    let doc = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(
        doc.contains("fix: create a key at https://cloud.cerebras.ai"),
        "{doc}"
    );
}
