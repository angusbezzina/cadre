<p align="center"><img src="assets/cadre-mark.png" alt="" width="112"></p>

<h1 align="center">Cadre</h1>

<p align="center">Convene the AI agents on your machine to <b>debate</b> a question or <b>collaborate</b> on an artifact.</p>

cadre runs the agent CLIs you are already signed in to, and any model server you run, so they can argue a question out or draft something together. It has no daemon, no database and no credentials of its own: it starts each vendor's own client, so your existing subscriptions are what pay for the calls.

```
cadre debate "Monolith or microservices for a three-person startup?"
cadre collab onepager "Spike: passkeys as primary sign-in" --format html --out .
cadre collab mock "Settings page with a danger zone" --out .
cadre collab epic "Offline mode for the iOS app" && cadre apply last --yes
```

## What it works with

| Preset | Runs | You need |
| --- | --- | --- |
| `claude` | Claude Code (`claude`) | Claude Code installed and signed in |
| `codex` | OpenAI Codex CLI (`codex`) | Codex installed and `codex login` done |
| `agy` | Google Antigravity CLI (`agy`) | agy installed and signed in with a Google AI plan |
| `gemini` | Gemini CLI (`gemini`) | Gemini CLI installed and authenticated (Code Assist licence or API key). Preset not yet verified live. |
| `opencode` | opencode (`opencode`) | opencode installed and configured for a provider; use as `opencode:<provider/model>` |
| `ollama` | Ollama at `localhost:11434` | Ollama running with a model pulled; use as `ollama:<model>` |
| `lmstudio` | LM Studio's server at `localhost:1234` | The server running with a model loaded; `lmstudio:<model>` |
| `llamacpp` | llama.cpp's `llama-server` at `localhost:8080` | The server running; `llamacpp:<model>` |
| `openrouter` | OpenRouter's API | `OPENROUTER_API_KEY` set; `openrouter:<vendor/model>` |
| `openai-api` | OpenAI's API | `OPENAI_API_KEY` set; `openai-api:<model>` |

With no roster configured, cadre uses every installed `claude`, `codex`, `agy` and `gemini`, and adds an Ollama model if that makes fewer than two. Name any agent's model with `agent:model`, for example `claude:opus`. `cadre agents` shows what is usable here, `cadre doctor` explains what isn't and how to fix it, and `cadre agents test <agent>` checks one end to end.

Any other CLI or OpenAI-compatible server (vLLM, a gateway, your own script) is a few lines in your config, not code: see [docs/agents.md](docs/agents.md).

## Install

macOS or Linux (on Windows, use WSL):

```
curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh
```

Or build it with Rust: `cargo install --git https://github.com/angusbezzina/cadre`. Then:

```
cadre agents          # what is installed and usable
cadre init            # writes ~/.config/cadre/config.toml with your roster and judge
cadre skill install   # teaches your agents to use cadre
```

## Use it from your agent

cadre ships a skill: a `SKILL.md` that tells an agent when a second opinion is worth a debate, how to run cadre (`--json`, the right `--length`, writing the question in full), what to check before sharing files with other vendors, and how to relay the result: the decision word for word, the arguments with who made them, and the counterarguments. You then ask your agent something like "debate this with the other agents".

`cadre skill install` writes it to:

| Path | Read by | Written when |
| --- | --- | --- |
| `~/.agents/skills/cadre/SKILL.md` | Codex, and other agents that read `~/.agents/skills` | always |
| `~/.claude/skills/cadre/SKILL.md` | Claude Code | `claude` is on your PATH |
| `~/.gemini/config/skills/cadre/SKILL.md` | Antigravity | `agy` is on your PATH |

`--agents claude,agy` limits it to some of these and `--dry-run` shows what it would write. The skill is embedded in the binary, so it always matches the version you run; rerun the command after an upgrade and restart any running agent.

Other ways to get the same skill:

- Claude Code plugin: `/plugin marketplace add angusbezzina/cadre`, then `/plugin install cadre@cadre`.
- The `skills` CLI: `npx skills add angusbezzina/cadre --skill cadre`.

Each route only installs the instructions; the agent still runs the `cadre` binary, so install that first. It works from agents running on your machine, not from a chat in a browser.

Harnesses without skills can still use cadre if they can run a shell command. `cadre prime` prints a 30-line guide to put in a system prompt, hook or rules file, and `--json` makes every command return one JSON object on stdout (`cadre schema verdict|collab|event` prints its schema) with progress as NDJSON on stderr. Exit codes and the run directory are in [docs/reference.md](docs/reference.md#the-machine-contract).

## Debate

1. **Opening.** Every agent answers blind, in parallel.
2. **Rebuttal** (`--rounds`, default 1). Each agent sees the others' positions anonymised, answers the strongest objection, and holds, revises or concedes. Rounds stop early once positions converge.
3. **Judging.** A judge reads the anonymised transcript, scores each participant and picks a winner, a consensus or a tie.

The result leads with a one-sentence **decision** and a short paragraph on when it holds, what to do first and what would change it. Then come the **arguments** for it with who made each, the **counterarguments** against it marked answered or still open, the winning agent and model, and the scores. Every debate also writes `debate.html`, an offline report (`--out DIR` copies it).

Useful flags: `--agents claude,codex,ollama:llama3.2:3b`, `--judge <agent>` or `--judge panel`, `--length short|page|full`, `--grounded` (agents may read the current directory, read-only) and `--context FILE`. How the judge is chosen, the length levels and the word limits are in [docs/reference.md](docs/reference.md).

## Collaborate

1. **Draft.** Every agent drafts blind.
2. **Critique.** Each agent reviews the others' drafts anonymously.
3. **Synthesis.** The lead (`--lead`, default first in the roster) merges the drafts and records where each part came from.
4. **Check.** The other agents check the result, and cadre runs its own checks. There is one fix pass at most; anything still failing is reported.

| Recipe | Output |
| --- | --- |
| `onepager` | A one-pager answering a question: the answer, the reasons with each agent's evidence, the differing opinions and why each was overruled, and the next step. `--format md` or `html`. |
| `mock` | One self-contained `mock.html` with tabs between screens, framed as a web app, desktop window or phone (`--shell web\|desktop\|mobile`). Light and dark, no external requests. |
| `epic` | `epic.json`, `epic.md` and `apply.sh`. `cadre apply <run>` prints the plan; `--yes` creates the epic, features, tasks and dependencies with [bd](https://github.com/gastownhall/beads). |

The one-pager and mock templates can be restyled: `cadre templates export DIR`, then see [docs/reference.md](docs/reference.md#templates).

## Runs

Each run is kept in `~/.local/state/cadre/runs/<id>/`. `cadre runs` lists them, `cadre show <run>` re-prints one with no new calls, `cadre resume <run>` finishes an interrupted one and `cadre rerun <run>` debates the question again, optionally with other agents or settings. `last` works in place of an id.

## Development

```
cargo test                    # unit tests + end-to-end runs against scripted agents (no model, no network)
cargo clippy --all-targets
```

Pushing a `v*` tag builds the macOS and Linux binaries and publishes them with checksums. Measured adapter flags are in [docs/adapters.md](docs/adapters.md).
