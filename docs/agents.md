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
| `args` placeholders | `{prompt}` (the prompt goes in argv instead of stdin), `{system}`, `{schema}` (inline JSON), `{schema_file}`, `{output_file}`, `{model}`, `{cwd}`. `{extra}` marks where the optional args below go; without it they go at the end. |
| `model_args` | Added when a model is named (`my-agent:<model>`), e.g. `["--model", "{model}"]`. |
| `schema_args` | The agent's native structured-output flag, e.g. `["--json-schema", "{schema}"]`. |
| `system_args` | A system-prompt flag; without one, the system text is prepended to the prompt. |
| `ungrounded_args` / `grounded_args` | Turns tools off for a normal run, or on read-only for `--grounded`. |
| `output` | `format = "text"` (default), `"json"` (with `value`, `text`, `error`, `model` and `usage` as JSON pointers), `"ndjson"` (with `event_type`, `text`, `error_event_type` and `error_text`), or `"file"` (reads `{output_file}`). |
| `env_remove`, `env` | Environment scrubbing and additions for the child. |
| `failures` | `[{ contains = "quota", class = "rate_limited" }]`, mapping error text to a class. |
| `version_args`, `sessions`, `model_detect`, `timeout_secs`, `install_hint`, `signin_hint` | Discovery, most-used ranking, default-model detection, per-agent timeout, and help text. |

Each agent runs in its own process group with `CADRE_DEPTH=1` set. On a timeout or Ctrl-C, the agent and everything it started are killed.

## A model server

```toml
[agents.vllm]
kind = "http"
api = "openai"                 # or "ollama"
base_url = "http://localhost:8000/v1"
requires_model = true          # use as vllm:<model>
api_key_env = "VLLM_KEY"       # optional; keys never go in the config file
native_schema = true           # send response_format json_schema (default for http)
```

## Check it

```
cadre agents test my-agent
```

This runs three small calls: a plain reply (installed, signed in, answers), structured output (native or in the prompt, with or without a repair turn), and a 24 KB prompt. It exits 0 only if all of them pass.
