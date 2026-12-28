# Adding an agent

An agent is a table in `~/.config/cadre/config.toml` (or `./.cadre.toml` for a project). The built-in agents are the same tables, in `src/presets.toml`, and a user table overrides a preset key by key; a nested table such as `output` is replaced whole.

## A command-line agent

The minimum contract is **prompt on stdin, answer on stdout, exit 0**.

```toml
[agents.my-agent]
kind = "exec"
command = "my-agent"          # on PATH, or an absolute path
args = ["--print"]
```

That is enough: cadre states the JSON schema in the prompt, extracts the JSON object from the reply, and asks once more if the reply is unusable.

Optional keys:

| Key | Meaning |
| --- | --- |
| `args` placeholders | `{prompt}` (the prompt goes in argv instead of stdin), `{system}`, `{schema}` (inline JSON), `{schema_file}`, `{output_file}`, `{model}`, `{cwd}`, `{files}`. `{extra}` marks where the optional args below go; without it they go at the end. |
| `model_args` | Added when a model is named (`my-agent:<model>`), e.g. `["--model", "{model}"]`. |
| `schema_args` | The agent's native structured-output flag, e.g. `["--json-schema", "{schema}"]`. |
| `system_args` | A system-prompt flag; without one, the system text is prepended to the prompt. |
| `supports_grounding` | Set to `false` when a CLI cannot read project files in read-only mode. Critique reports the coverage gap. |
| `ungrounded_args` / `grounded_args` | Turns tools off for a normal run, or on read-only for `--grounded`. |
| `output` | `format = "text"` (default), `"json"` (with `value`, `text`, `error`, `model` and `usage` as JSON pointers), `"ndjson"` (events whose `type` is `event_type` give `text`, and may give `value`, `usage` and a truthy `error` with its reason at `error_text`; an `error_event_type` event fails the turn; `type_key` matches another field than `type`), or `"file"` (reads `{output_file}`). |
| `files` | Files written for each call into a fresh folder that `{files}` names, and removed after: `[agents.x.files] "agent.md" = "---\ntools: []\n---\n{system}\n"`. For CLIs that take their system prompt or tool settings only from a file. A template that uses `{system}` counts as a system-prompt flag. |
| `env_remove`, `env` | Environment scrubbing and additions for the child; `env` values may use the placeholders, e.g. `{ TOOL_CONFIG = "{files}/config" }`. |
| `failures` | `[{ contains = "quota", class = "rate_limited" }]`, mapping error text to a class. |
| `model_detect` | Where to find the model a CLI is set to use when its output doesn't say which model answered: `{ toml_file = "~/.codex/config.toml", key = "model" }` or `{ json_file = "...", key = "model" }`. Add `slug = true` when the file holds a display name, so `Gemini 4 Neon (High)` is recorded as `gemini-4-neon-high`. Pages show "default model" for an agent with neither. |
| `version_args`, `sessions`, `timeout_secs`, `install_hint`, `signin_hint` | Discovery, most-used ranking, per-agent timeout, and help text. |

Each agent runs in its own process group with `CADRE_DEPTH=1` set. On a timeout or Ctrl-C, the agent and everything it started are killed.

## A model server

```toml
[agents.vllm]
kind = "http"
api = "openai"                 # "openai", "ollama" or "anthropic"
base_url = "http://localhost:8000/v1"
requires_model = true          # use as vllm:<model>
api_key_env = "VLLM_KEY"       # optional; keys never go in the config file
native_schema = true           # send the schema as the API's structured-output option (default)
```

| Key | Meaning |
| --- | --- |
| `api` | `openai`: `POST {base_url}/chat/completions`, `response_format` `json_schema`, models from `{base_url}/models`. `ollama`: `POST {base_url}/api/chat`, `format`, models from `/api/tags`. `anthropic`: `POST {base_url}/v1/messages` with `x-api-key` and `anthropic-version`, `output_config.format`, models from `/v1/models`. |
| `api_key_env` | The variable holding the key. It is read at call time and sent as `Authorization: Bearer` (`x-api-key` for `anthropic`), on model lists too. |
| `api_key_command` | A command whose output is the key, for short-lived tokens: `["gcloud", "auth", "print-access-token"]`. Run once and kept in memory for 40 minutes; its output is never logged or saved, and a failure is `not_signed_in`. `api_key_env`, when set, wins. `cadre agents` does not run it, only checks that it is installed. |
| `base_url` placeholders | `{env:VAR}` and `{env:VAR:-default}`, filled at call time: `https://bedrock-mantle.{env:AWS_REGION:-us-east-1}.api.aws/v1`. An unset variable with no default is reported as "set VAR". |
| `native_schema` | `false` puts the schema in the prompt instead. A server that answers 400 to the schema option gets it in the prompt on the same turn anyway. |
| `max_tokens` | The reply budget sent with each request. Required by the Anthropic API (default 16000 there); sent to the others only when set. |
| `list_models` | `false` for a server with no model list; it is then shown as usable once its key or login is there. |
| `identify` | For servers that share a default port: rules, any one of which recognises this server. `{ owned_by = "llamacpp" }` (a model list entry), `{ header = "llama.cpp" }` (the `Server` header) or `{ path = "/props" }` (answers 200). |

## Check it

```
cadre agents test my-agent
```

This runs three small calls: a plain reply (installed, signed in, answers), structured output (native or in the prompt, with or without a repair turn), and a 24 KB prompt. It exits 0 only if all of them pass.
