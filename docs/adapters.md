# Adapter notes

Measured on 2026-11-20 (macOS, `cadre agents test` plus live runs). The flags in `src/presets.toml` come from here.

| Agent | Version | Invocation | Structured output | Clean child | Plain / schema / 24 KB |
| --- | --- | --- | --- | --- | --- |
| claude | 2.1.329 | `claude -p --output-format json --no-session-persistence --setting-sources "" --tools "" --system-prompt …`, prompt on stdin | `--json-schema` → `/structured_output` | `--setting-sources ""` skips user and project settings, hooks and CLAUDE.md (a CLAUDE.md canary in the cwd was ignored; context was 612 tokens). `CLAUDECODE` and `CLAUDE_CODE_ENTRYPOINT` are removed so it runs nested in a Claude session. `--bare` is not used: it skips keychain reads and so the subscription login. | 2.2 s / 2.8 s / 2.1 s |
| codex | 0.169.0 | `codex exec --json --skip-git-repo-check --ephemeral -s read-only -o <file> -`, prompt on stdin | `--output-schema <file>` (strict: every property required, no extras); the answer is read from `-o` | Read-only sandbox, no session saved; about 23k input tokens of its own system prompt per call | 4.9 s / 4.4 s / 3.5 s |
| ollama | 0.40.11 | HTTP `POST /api/chat` with `stream: false`; models from `/api/tags` | `format: <schema>` | n/a | llama3.2:3b 2.2 / 0.6 / 10.3 s; kimi-k3:cloud passes after one repair turn. glm-4.7-flash fails to load in Ollama itself (`tensor … not found`). |
| lmstudio | — | OpenAI-compatible `POST /v1/chat/completions` | `response_format: json_schema` (strict). Reasoning models put the constrained output in `reasoning_content` with an empty `content`; cadre reads either | n/a | qwen3.5-9b passes plain and schema; the 24 KB prompt exceeds the context length the model was loaded with |
| opencode | 2.3.0 | `opencode run --format json [-m provider/model] <prompt>`; NDJSON events, text in `type=text` → `/part/text`, errors in `type=error` → `/error/message` | none; schema in the prompt | The default model on this machine is deprecated upstream, so name one: `opencode:<provider/model>` | glm-5p3-flash 2.4 / 3.1 / 1.4 s |
| agy | 1.5.17 | `agy -p <prompt> --output-format json --disable-slash-commands --mode plan --settings '{"permissions":{"deny":["command(*)"]}}'`; result in `/structured_output`, `/response`, `/error` | `--json-schema` | Headless agy auto-denies shell commands and then returns an empty `response` (stderr: "no output produced — a tool required the \"command\" permission"). Denying `command(*)` up front makes it use its own file tools instead, and it never executes. `--mode plan` is ignored with `--disable-slash-commands`. | gemini-4-neon-high 4.3 / 5.4 / 4.8 s |
| gemini | not installed | From the README: `gemini -p <prompt> --output-format json` → `/response` | none known | Since 2026-06-18 Gemini CLI serves enterprise Code Assist only; Google AI Pro/Ultra plans moved to `agy` | — |

## The minimum an agent must meet

A command that reads a prompt on stdin (or takes it as an argument), writes an answer to stdout and exits 0. A JSON schema flag, a model flag, a system-prompt flag and a no-tools switch each make it better, and none is required: cadre puts the schema in the prompt, extracts the JSON, and repairs once.

## Failure classes

`not_installed`, `not_signed_in`, `rate_limited`, `timeout`, `bad_output`, `cancelled` and `failed`. Rate-limit and sign-in failures are recognised from the error text (`429`, `quota`, `usage limit`, `log in`, `unauthorized` and similar); an agent can add its own patterns with `failures`.

## Timings from live runs

- Debate (claude, codex, kimi-k3:cloud; one rebuttal round; claude judging): **36 s**, consensus.
- One-pager (same three agents, HTML): **6 min 13 s**. Codex's draft alone took 111 s.
- Mock (claude, codex, kimi-k3:cloud): **8 min 9 s**; Kimi's draft took 333 s; every check passed without a fix pass.
- Debate grounded in a repo (claude, codex, agy:gemini-4-neon-high; two rebuttal rounds; panel judge): **7 min 10 s**, consensus.
- Epic (claude, codex): **5 min 31 s**; `cadre apply --yes` created 1 epic, 3 features, 4 tasks and 3 dependencies.
