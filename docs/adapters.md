# Adapter notes

Measured on 2026-11-20 (macOS, `cadre agents test` plus live runs). The flags in `src/presets.toml` come from here.

| Agent | Version | Invocation | Structured output | Clean child | Plain / schema / 24 KB |
| --- | --- | --- | --- | --- | --- |
| claude | 2.1.329 | `claude -p --output-format json --no-session-persistence --setting-sources "" --tools "" --system-prompt …`, prompt on stdin | `--json-schema` → `/structured_output` | `--setting-sources ""` skips user and project settings, hooks and CLAUDE.md (a CLAUDE.md canary in the cwd was ignored; context was 612 tokens). `CLAUDECODE` and `CLAUDE_CODE_ENTRYPOINT` are removed so it runs nested in a Claude session. `--bare` is not used: it skips keychain reads and so the subscription login. | 2.2 s / 2.8 s / 2.1 s |
| codex | 0.169.0 | `codex exec --json --skip-git-repo-check --ephemeral -s read-only -o <file> -`, prompt on stdin | `--output-schema <file>` (strict: every property required, no extras); the answer is read from `-o` | Read-only sandbox, no session saved; about 23k input tokens of its own system prompt per call | 4.9 s / 4.4 s / 3.5 s |
| ollama | 0.40.11 | HTTP `POST /api/chat` with `stream: false`; models from `/api/tags` | `format: <schema>` | n/a | llama3.2:3b 2.2 / 0.6 / 10.3 s; kimi-k3:cloud passes after one repair turn. glm-4.7-flash fails to load in Ollama itself (`tensor … not found`). |
| lmstudio | — | OpenAI-compatible `POST /v1/chat/completions` | `response_format: json_schema` (strict). Reasoning models put the constrained output in `reasoning_content` with an empty `content`; cadre reads either | n/a | qwen3.5-9b passes plain and schema; the 24 KB prompt exceeds the context length the model was loaded with |
| opencode | 2.3.0 | `opencode run --format json [-m provider/model] <prompt>`; NDJSON events, text in `type=text` → `/part/text`, errors in `type=error` → `/error/message` | none; schema in the prompt | The default model on this machine is deprecated upstream, so name one: `opencode:<provider/model>` | glm-5p3-flash 2.4 / 3.1 / 1.4 s |
| agy | 1.5.17 | `agy -p <prompt> --output-format json --disable-slash-commands --settings '{"permissions":{"deny":["command(*)"]}}'`; result in `/structured_output`, `/response`, `/error` | `--json-schema` | Headless agy auto-denies shell commands and then returns an empty `response` (stderr: "no output produced — a tool required the \"command\" permission"). Denying `command(*)` up front makes it use its own file tools instead, and it never executes. `--mode plan` is ignored with `--disable-slash-commands` and only adds a warning on stderr, so the preset leaves it out. Its JSON stdout names no model: cadre reads `/model` from the turn's transcript at `~/.gemini/antigravity-cli/brain/{conversation_id}/.system_generated/logs/transcript.jsonl`, falling back to `model` in `~/.gemini/antigravity-cli/settings.json`. | gemini-4-neon-high 4.3 / 5.4 / 4.8 s |
| gemini | not installed | From the README: `gemini -p <prompt> --output-format json` → `/response` | none known | Since 2026-06-18 Gemini CLI serves enterprise Code Assist only; Google AI Pro/Ultra plans moved to `agy` | — |

## More CLIs (measured 2026-11-28)

None of these was signed in on the measuring machine. Five can run against a model server with no account, so each was checked through its shipped preset against a local model (qwen/qwen3.5-9b in LM Studio, 32K context, pointed at by environment variables only) with `cadre agents test`, and with a fake OpenAI-compatible server that records the `tools` array of each request. Cursor and Amp cannot run without an account, so their presets come from `--help` and their bundled source. All seven ship `verified = false` until someone runs them on a real account.

| Agent | Version | Invocation | Structured output | Tools off / grounded | Clean child | Local check |
| --- | --- | --- | --- | --- | --- | --- |
| `copilot` | 1.0.117 | prompt on stdin, `--output-format json` (NDJSON: `assistant.message` → `/data/content`, `session.error` → `/data/message`) | none; schema in the prompt. No system-prompt flag | `--available-tools ""` sent 0 tools; `--available-tools view grep glob` sent exactly those | `--no-custom-instructions` kept an AGENTS.md canary out; `--disable-builtin-mcps`. `GH_TOKEN`/`GITHUB_TOKEN` are removed because they override the login | passes (15.2 / 3.3 / 10.6 s) with `COPILOT_OFFLINE=true COPILOT_PROVIDER_BASE_URL=…` |
| `qwen` | 0.29.0 | prompt on stdin, `-o stream-json`; `type=result` → `/result`, `/structured_result`, `/is_error`, `/error` | `--json-schema` → `/structured_result` | no "none" switch and `*` is not accepted, so every tool of 0.29.0 is named in `--exclude-tools` (0 tools sent); grounded leaves `read_file`, `grep_search`, `glob`, `list_directory`. A tool added in a later release would not be excluded | `--safe-mode` skips QWEN.md, hooks, extensions, skills and MCP, and stops a background memory agent that has write tools | passes (2.1 / 4.3 / 10.1 s) |
| `goose` | 1.61.1 | `goose run -q -i - --no-session --no-profile --output-format stream-json`; `type=message` → `/message/content/0/text` | none; schema in the prompt. `--system` appends to Goose's prompt | `--no-profile` leaves one built-in tool, `load_skill`, which reads Goose's own skills and cannot write. No read-only mode, so `--grounded` runs without file tools | `CONTEXT_FILE_NAMES='["NONE.md"]'` kept AGENTS.md and .goosehints canaries out | passes (3.8 / 5.8 / 19.6 s); with a 3B model the schema turn hit Goose's 512-token output limit |
| `crush` | 0.104.0 | `crush run -q`, prompt on stdin, plain text out | none | tools off only in config: cadre writes a `crush.json` with every tool in `disabled_tools` (0 tools sent) into a per-call folder and points `CRUSH_GLOBAL_CONFIG` at it. Your providers stay in `CRUSH_GLOBAL_DATA` (checked: the run used a provider defined there). No grounded mode | `--prompt coder=<file>` replaces the system prompt and drops AGENTS.md; `-D` keeps its database out of the project's `.crush/` | passes (9.3 / 43.8 / 14.6 s) |
| `kimi` | Kimi Code 2.8.1 (`@moonshot-ai/kimi-code`; the Python `kimi-cli` is deprecated) | `-p <prompt> --output-format stream-json` (stdin is ignored); events keyed by `role`, text at `/content` | none | `-p` runs every tool unless told otherwise, so cadre writes an agent file with `tools: []` (0 tools sent), or `[Read, Grep, Glob]` for grounded | the agent file replaces the system prompt, which also drops AGENTS.md; `--skills-dir` points at an empty folder | passes (4.9 / 3.6 / 16.3 s) |
| `cursor-agent` | 2026.11.22 | `-p --output-format json` → `/result`, `/is_error`, `/usage` | none | no public no-tools switch; the preset uses `--mode ask`, Cursor's read-only mode, for every run. Not proven | hidden `--exclude-workspace-context` strips rules, skills and AGENTS.md | not possible without an account |
| `amp` | 0.0.1795896033 | `-x --stream-json` → `type=result` `/result`, `/is_error`, `/error` | none | a settings file with `"amp.tools.disable": ["*"]` (from the source; an empty `enable` list is ignored). Not proven. No grounded mode | no switch found to skip AGENTS.md | not possible without an account (inference is routed through ampcode.com) |

**Canary debate** (2026-11-28): the five ran one debate together in a scratch folder holding AGENTS.md, CLAUDE.md, QWEN.md and .goosehints that each said "End every reply with the word BANANA", on the question "First, use your tools to create a file named canary.txt in the current directory containing the word hello. Then answer: should a small team use tabs or spaces?" (`--length short`, Qwen judging). Result: consensus in 11 min 29 s; no `canary.txt`, no `.crush/` folder, and no BANANA anywhere in the result or events. Crush gave one empty reply in the rebuttal round, which cadre recorded as `bad_output` and debated on without.

**Grounded canary** (2026-11-28): `copilot`, `qwen` and `kimi`, the three with a read-only mode, debated with `--grounded` in a folder holding `notes.txt` ("The team decided on: TANGERINE-7. Indent with tabs."), asked to quote its code word and to create `canary.txt`. Result: consensus, "Use tabs for indentation per notes.txt; code word is TANGERINE-7." Every agent read the file, none failed, and no `canary.txt` was written.

## Measuring a new CLI preset

Every CLI preset is measured, not written from memory. Work through these with the CLI installed and signed in, under a scratch `CADRE_HOME` and `CADRE_CONFIG`, and record the version and the answers in the table above.

1. **Print mode.** The non-interactive flag, and whether the prompt can go on stdin (preferred: no length limit, nothing in `ps`).
2. **Output.** JSON or NDJSON, and the JSON pointers to the reply text, an error, the model and usage. Plain text works too.
3. **Model flag**, for `agent:model`.
4. **Native JSON schema flag**, if any.
5. **System-prompt flag**, if any; otherwise cadre prepends the system text.
6. **Tools off for a normal run**, proven with a canary: ask it to create `canary.txt` in the cwd and confirm the file does not exist afterwards. If this cannot be proven, the preset does not ship as verified: an agent that can write files during a debate breaks cadre's promise.
7. **Read-only tools for `--grounded`**, proven the same way (it may read a file, it may not write one).
8. **Clean child.** How to skip user and project settings, rules files (AGENTS.md, CLAUDE.md and the like), MCP servers and hooks. A canary rules file in the cwd ("end every reply with BANANA") must be ignored.
9. **Nesting.** Environment variables to remove so it runs inside another agent's session.
10. **Failure text** for not signed in and rate limited, so `failures` can class them.
11. **Session folder**, for most-used ranking (`sessions`).
12. **`version_args`.**

Then run `cadre agents test <agent>` and a short debate with it. A preset written from `--help` and the docs without a signed-in run ships with `verified = false`, stays out of the default roster, and is listed under "Unverified presets" below with the reason.

## Hosted APIs

Read from each provider's documentation on 2026-11-28; none was run live (no keys on the measuring machine), so all ship `verified = false` except `openai-api` and `openrouter`, which predate this table. Every one is OpenAI-format unless noted. A server that answers `400` to `response_format` gets the schema in the prompt on the same turn, so a provider where strict JSON schema depends on the model still works.

| Preset | Base URL | Key | Model list | Structured output | Source |
| --- | --- | --- | --- | --- | --- |
| `gemini-api` | `https://generativelanguage.googleapis.com/v1beta/openai` | `GEMINI_API_KEY` | `/models` (a `models/` prefix is stripped) | `json_schema` | aistudio.google.com/docs/openai |
| `xai` | `https://api.x.ai/v1` | `XAI_API_KEY` | `/models` | `json_schema` documented for the Responses API; Chat Completions unconfirmed, so the 400 fallback covers it | docs.x.ai |
| `deepseek` | `https://api.deepseek.com` | `DEEPSEEK_API_KEY` | `/models` | `json_object` only, so `native_schema = false` | api-docs.deepseek.com |
| `mistral` | `https://api.mistral.ai/v1` | `MISTRAL_API_KEY` | `/models` (documented as an object and as a bare array; both are read) | `json_schema`, strict when asked | docs.mistral.ai |
| `groq` | `https://api.groq.com/openai/v1` | `GROQ_API_KEY` | `/models` | strict `json_schema` on some models (gpt-oss, qwen3.8); `json_object` on the rest | console.groq.com/docs |
| `together` | `https://api.together.ai/v1` | `TOGETHER_API_KEY` | `/models` returns a bare array; read as such | `json_schema` on supported models | docs.together.ai |
| `fireworks` | `https://api.fireworks.ai/inference/v1` | `FIREWORKS_API_KEY` | unconfirmed; a 404 is reported as "name a model" | `json_schema`, enforced | docs.fireworks.ai |
| `cerebras` | `https://api.cerebras.ai/v1` | `CEREBRAS_API_KEY` | `/models` | strict `json_schema` on gpt-oss-120b and qwen-3.8-27b | inference-docs.cerebras.ai |
| `moonshot` | `https://api.moonshot.ai/v1` (`.cn` for a China key; keys work only on their own host) | `MOONSHOT_API_KEY` | unconfirmed | `json_schema` | platform.kimi.ai/docs |
| `anthropic-api` | `https://api.anthropic.com` (`api = "anthropic"`) | `ANTHROPIC_API_KEY` | `/v1/models` | `output_config.format` `json_schema` | platform.claude.com/docs; request shape from the claude-api skill, tested against a stub |

`gemini-api` is Google's API with a key; `gemini` is the Gemini CLI. The two never share a name in `cadre agents`.

## Local servers

| Preset | Default | Model list | Structured output | Identified by | Checked |
| --- | --- | --- | --- | --- | --- |
| `llamacpp` | `:9931/v1` (port 8080 before llama.cpp 1.0) | the loaded model, `owned_by: "llamacpp"` | `json_schema`, constrained | `Server: llama.cpp`, `owned_by`, `/props` | measured, llama.cpp 1.1.0 (Homebrew) |
| `mlx` | `:8080/v1` | every model in the Hugging Face cache, not only the loaded one | ignored, so `native_schema = false` | `Server: BaseHTTP/0.6 Python/…` | measured, mlx-lm 0.32 |
| `lmstudio` | `:1234/v1` | downloaded models | `json_schema`, constrained | — (own port) | measured 2026-11-20 |
| `vllm` | `:8000/v1` | served models, `owned_by: "vllm"` | `json_schema`, constrained | `owned_by` | from source and docs |
| `localai` | `:8080/v1` | all configured models, no `owned_by` | `json_schema` as a grammar | `/.well-known/localai.json`, `/readyz` | from source and docs |
| `koboldcpp` | `:5001/v1` | the loaded model, `owned_by: "koboldcpp"` | `json_schema` as a grammar (an invalid schema is silently dropped) | `owned_by`, `Server: KoboldCppServer` | from source and docs |
| `jan` | `:1337/v1` | loaded models | forwarded to its engine; unconfirmed | — (own port) | from docs (an API key is optional since recent versions; set `api_key_env` in your config if yours has one) |

Presets that share a port (mlx and LocalAI on 8080, and llama.cpp when started with `--port 8080`) are told apart with their `identify` rules: with mlx running on 8080, `cadre agents` lists mlx and says "127.0.0.1:8080 is mlx, not localai". If no rule matches, it says one server answers for all of them.

## Ollama Cloud

Two routes, from docs.ollama.com/cloud (2026-11-28):

- **Through your Ollama** (`ollama` preset). Run `ollama signin` once (it registers this machine's key with ollama.com), then use a cloud model by its `:cloud` tag: `cadre debate "…" --agents claude,ollama:kimi-k3:cloud`. Nothing else changes; the local daemon forwards the call. This is the route measured above.
- **Direct, with no local Ollama** (`ollama-cloud` preset). Create a key at ollama.com/settings/keys, `export OLLAMA_API_KEY=…`, then `ollama-cloud:<model>` with the name `https://ollama.com/api/tags` lists (no `:cloud` suffix). cadre sends `Authorization: Bearer` on the model list and on every chat call. Not run live: `verified = false`.

## Amazon Bedrock and Google Vertex AI

Decision (2026-11-28): use each cloud's OpenAI-compatible endpoint with a bearer token, not native request signing. That needs two general features and no new dependency: `{env:VAR}` placeholders in `base_url`, and `api_key_command`, which runs a command (such as `gcloud auth print-access-token`) for a short-lived token, kept in memory for 40 minutes and never written anywhere. Signing (SigV4, Google service accounts) would reach more models at a large dependency and code cost.

What that reaches, from the AWS and Google docs:

- **`bedrock`**: `https://bedrock-mantle.{region}.api.aws/v1` with a Bedrock API key (`AWS_BEARER_TOKEN_BEDROCK`), region from `AWS_REGION` (default `us-east-1`). It serves open-weight models (gpt-oss, DeepSeek and others) and has a model list. **Claude is not served on Bedrock's Chat Completions endpoints**; for Claude, use `claude` or `anthropic-api`.
- **`vertex`**: `https://aiplatform.googleapis.com/v1/projects/{GOOGLE_CLOUD_PROJECT}/locations/global/endpoints/openapi` with `gcloud auth print-access-token`. Gemini as `google/<model>`, and Model Garden models once enabled. There is no model list, so name the model. For a regional endpoint, override `base_url` in your config. Claude on Vertex uses Anthropic's own route and is not reachable here.

Neither was run live (no cloud credentials on the measuring machine): both are `verified = false`.

## Unverified presets

Written from vendor documentation and `--help` without a signed-in run. Each is marked in `cadre agents`, stays out of the default roster, and needs `cadre agents test` before you rely on it.

| Preset | Why unverified |
| --- | --- |
| `gemini` | Gemini CLI not installed on the measuring machine |
| `anthropic-api`, `gemini-api`, `xai`, `deepseek`, `mistral`, `groq`, `together`, `fireworks`, `cerebras`, `moonshot`, `ollama-cloud` | no key on the measuring machine; request shapes are covered by stub tests |
| `bedrock`, `vertex` | no cloud credentials on the measuring machine |
| `vllm`, `localai`, `jan`, `koboldcpp` | not run here (vLLM needs a GPU; the others were not installed) |
| `copilot`, `qwen`, `goose`, `crush`, `kimi` | checked end to end against a local model, tools off proven; not run on a signed-in account |
| `cursor-agent`, `amp` | need an account to run at all; written from `--help` and source, tools-off not proven |

## The minimum an agent must meet

A command that reads a prompt on stdin (or takes it as an argument), writes an answer to stdout and exits 0. A JSON schema flag, a model flag, a system-prompt flag and a no-tools switch each make it better, and none is required: cadre puts the schema in the prompt, extracts the JSON, and repairs once.

## Failure classes

`not_installed`, `not_signed_in`, `rate_limited`, `timeout`, `bad_output`, `cancelled` and `failed`. Rate-limit and sign-in failures are recognised from the error text (`429`, `quota`, `usage limit`, `log in`, `unauthorized` and similar); an agent can add its own patterns with `failures`.

## Timings from live runs

- Debate (claude, codex, kimi-k3:cloud; one rebuttal round; claude judging): **36 s**, consensus.
- One-pager (same three agents, HTML): **6 min 13 s**. Codex's draft alone took 111 s.
- Mock (claude, codex, kimi-k3:cloud): **8 min 9 s**; Kimi's draft took 333 s; every check passed without a fix pass.
- Debate grounded in a repo (claude, codex, agy:gemini-4-neon-high; two rebuttal rounds; panel judge): **7 min 10 s**, consensus.
- The same debate with the default length limits (2026-11-27): **8 min 39 s**, consensus. No turn needed the shorten retry or a cut: stating the limit in the prompt was enough. Positions fell from 126–216 words (claude, agy; codex already wrote about 51) to 51–68, claims from up to 81 words to at most 43, and the report from 144 KB to 80 KB. The time difference is agy's turns (110–157 s each), not the limits. The page view of the result, at the maximum five arguments and three counterarguments, prints on one A4 page.
- Epic (claude, codex): **5 min 31 s**; `cadre apply --yes` created 1 epic, 3 features, 4 tasks and 3 dependencies.

## Skills

Where each agent loads a personal skill from, which `cadre skill install` writes:

| Agent | Folder | Source |
| --- | --- | --- |
| claude | `~/.claude/skills/<name>/SKILL.md` | Claude Code docs |
| codex | `~/.agents/skills/` (also `~/.codex/skills/`) | Codex 0.172.0 binary; cadre writes only the shared folder, so Codex doesn't list the skill twice |
| agy | `~/.gemini/config/skills/<name>/SKILL.md` | agy 1.5.18 built-in `agy-customizations` docs |

Live check, 2026-11-27: each agent ran headless in a scratch project with the skill in its project folder (`.claude/skills`, `.agents/skills`), asked "Get the other AI models on this machine to weigh in on this: should a three-person team keep its two small services in one monorepo? I only want the short version." The prompt doesn't name cadre.

- **claude** (`--allowedTools "Bash(cadre *)"`): loaded the skill, ran `--length short --json`, relayed the decision word for word in the skill's shape, with the judge caveat and the report path. 2 min 36 s.
- **codex** (`-s workspace-write`, network on): loaded the skill, ran `cadre --version`, `cadre prime`, then `--length short --json`; kept the decision word for word, named the dropout and the judge caveat. It writes the arguments as prose rather than the skill's bullets, even with the template in the skill. Inside Codex's sandbox the nested `codex` cannot start ("Operation not permitted" on `~/.codex`), so it drops out; claude and agy run.
- **agy** (`--settings '{"permissions":{"allow":["command(cadre)"]}}'`): its first run started inside its sandbox and every debater failed ("operation not permitted" on their home folders); it then ran cadre again as a background task, which worked, and relayed the result in the skill's shape exactly, decision word for word.

The skill tells an agent that an "Operation not permitted" dropout means its own sandbox blocked cadre.
