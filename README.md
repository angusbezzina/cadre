<p align="center"><img src="assets/cadre-mark.png" alt="Cadre" width="112"></p>

<h1 align="center">Cadre</h1>

<p align="center">Turn the AI agents on your machine into a <b>brains trust</b>.<br>Convene them to <b>debate</b> a decision or <b>collaborate</b> on an artifact.</p>

Asking one model gives you one confident answer with its own blind spots. Pasting between chat tabs gives you groupthink or a wall of transcript.

**cadre** puts independent models in a structured room—blind openings, anonymised cross-examination, and impartial judging—and hands back a decision you can act on: the answer first, who backed each argument, and which counterarguments are still open.

It has **no daemon, no database, and no credentials of its own**. It drives the agent CLIs you are already signed in to (so your existing subscriptions pay), alongside any local model server or API key you choose.

---

## What you can run

```sh
# Argue a trade-off out and score the reasoning
cadre debate "Monolith or microservices for a three-person startup?"

# Produce a shareable decision memo (Markdown or self-contained HTML)
cadre collab onepager "Spike: passkeys as primary sign-in" --format html --out .

# Draft an interactive offline UI prototype (web, desktop, or mobile frame)
cadre collab mock "Settings page with a danger zone" --shell web --out .

# Break a feature into tasks and apply it to Beads (bd)
cadre collab epic "Offline mode for the iOS app" && cadre apply last --yes
```

### What a verdict looks like

Not a chat transcript—a crisp brief in your terminal, plus a self-contained offline `debate.html` report (light and dark) you can open in a browser or forward to a teammate who didn't watch the run.

```sh
cadre debate "Should a small SaaS team run its background job queue on Postgres (SKIP LOCKED) or adopt a dedicated broker like Redis or SQS from day one?" \
  --agents claude,codex,agy --judge panel
```

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/debate-preview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/debate-preview-light.png">
    <img src="assets/debate-preview-light.png" alt="Rendered cadre debate.html report showing the decision, attributed arguments, counterarguments, and panel scores across claude, codex, and agy" width="760">
  </picture>
</p>

<details>
<summary><b>Terminal output from the same run</b></summary>

```text
cadre debate · run 20261128-232612-c02f
  agents: agy, claude, codex
▸ opening
  ✓ claude [B] 8.0s
  ✓ codex [C] 20.7s
  ✓ agy [A] 40.9s
▸ rebuttal.1
  ✓ claude [B] 10.2s
  ✓ codex [C] 22.6s
  ✓ agy [A] 67.2s
▸ panel
  ✓ claude [B] 14.3s (repaired)
  ✓ codex [C] 36.3s
  ✓ agy [A] 101.3s

Decision
  Use a maintained SKIP LOCKED library on existing Postgres unless intake
  availability, independent subscriptions, or API latency requirements justify
  dedicated messaging from day one.

  Commit each job with its business write. Cap worker concurrency and drain a
  realistic backlog during peak API traffic. Choose dedicated messaging if the
  API misses its latency target, incoming work must be accepted during a
  Postgres outage, or services need to subscribe and retry independently.

  Consensus of 3; best stated by claude (claude-opus-5-5)

Why
  1. A job and its business write can commit or roll back together in
     Postgres. With a separate broker, a transactional outbox can preserve the
     intent to publish after a crash. (agy, claude, codex)
  2. A Postgres queue reuses the team’s monitoring, backups, and access
     controls. That reduces the number of systems a small team must operate.
     (agy, claude, codex)
  3. A worker can finish a side effect and crash before recording completion
     with either design. Reuse the same idempotency key on every retry. (agy,
     claude, codex)

Counterarguments
  - Draining a backlog can slow API requests because queue updates and deletes
    consume I/O and create vacuum work, even when average job volume is low.
    (agy, claude, codex)
    Answered: Measure request latency against its target during a backlog
    drain at peak traffic. If capped workers still cause a breach, move the
    affected queue to a broker.
  - A Postgres outage stops the queue from accepting work that could otherwise
    arrive independently. (agy, claude, codex)
    Answered: Use a broker when independent intake must stay available. Jobs
    created by business transactions already depend on Postgres to commit
    those transactions.
  - Several services may each need a copy of every event, with independent
    subscriptions and retries. (claude, codex)
    Answered: Use a topic with one queue per subscriber. For events tied to
    business writes, publish through a transactional outbox or equivalent.

Scores (out of 40)
  [B] claude (claude-opus-5-5)              35.0  evidence 8.5 · logic 8.5 · objection 9 · practicality 9
  [C] codex (gpt-6.2-astra)                 35.0  evidence 8 · logic 9 · objection 9 · practicality 9
  [A] agy                                   31.5  evidence 7 · logic 8 · objection 8.5 · practicality 8

Judged by a panel of every participant (chosen with --judge); nobody scored itself
Report: ~/.local/state/cadre/runs/20261128-232612-c02f/out/debate.html
More: cadre show 20261128-232612-c02f --length full
```

</details>

> **Best used for:** decisions with real trade-offs—architecture, RFCs, product specs, UI directions—where a few minutes of parallel deliberation pays off. Not for single-fact lookups or direct code edits.

---

## Quick start

macOS or Linux (on Windows, use WSL):

```sh
curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh
```

Or build from source with Rust: `cargo install --git https://github.com/angusbezzina/cadre`.

Then inspect what's already usable on your machine and convene your first roundtable:

```sh
cadre agents          # see which CLIs, local servers, and API keys are ready
cadre init            # optional: write ~/.config/cadre/config.toml with your roster and judge
cadre debate "Should we use Postgres or SQLite for our job queue?"
```

**Zero-config defaults:** With no roster configured, cadre automatically uses up to four installed `claude`, `codex`, and `agy` agents (in that order), and adds a local Ollama model if that makes fewer than two. The default judge is your most-used agent (ranked from local session metadata only), or pass `--judge panel` so every participant judges without scoring itself.

---

## Use it from inside your primary agent

You don't have to leave Claude Code, Codex, or Antigravity to get a second opinion. Install cadre's built-in skill and your primary agent becomes the chair of the roundtable—just ask *"debate this with the other agents"* or *"get a second opinion from the other models"*.

```sh
cadre skill install
```

The embedded `SKILL.md` teaches your agent when a decision warrants a debate, how to write a self-contained question, when to ask before sharing repo files with other vendors, and how to relay the verdict word for word with attribution and dissent intact.

`cadre skill install` writes to:

| Path | Read by | Written when |
| --- | --- | --- |
| `~/.agents/skills/cadre/SKILL.md` | Codex and other agents reading `~/.agents/skills` | always |
| `~/.claude/skills/cadre/SKILL.md` | Claude Code | `claude` is on your `PATH` |
| `~/.gemini/config/skills/cadre/SKILL.md` | Antigravity | `agy` is on your `PATH` |

Pass `--agents claude,agy` to target specific agents, or `--dry-run` to preview. Because the skill is embedded in the binary, rerun `cadre skill install` after an upgrade and restart any running agent.

Other ways to install the same skill:

- **Claude Code plugin:** `/plugin marketplace add angusbezzina/cadre`, then `/plugin install cadre@cadre`.
- **The `skills` CLI:** `npx skills add angusbezzina/cadre --skill cadre`.

> These routes install only the instructions; the agent still invokes the `cadre` binary, so install `cadre` first. It works from local agents running on your machine, not from a browser chat.

---

## How it works

### Debate

```text
  Question ──▶ 1. Blind opening    (every agent answers in parallel, unseen by peers)
           ──▶ 2. Rebuttal rounds  (anonymised digest; each agent must hold, revise, or concede)
           ──▶ 3. Judge / Panel    (scores evidence, logic, objection handled, practicality / 40)
           ──▶ Verdict + offline debate.html
```

1. **Opening.** Every agent answers blind, in parallel—no anchoring on another model's answer.
2. **Rebuttal** (`--rounds`, default `1`). Each agent reads the other positions **anonymised by letter** (removing vendor bias), answers the strongest objection, and explicitly holds, revises, or concedes. Rounds stop early once positions converge.
3. **Judging.** A judge reads the anonymised transcript, scores each participant out of 40 (`evidence`, `logic`, `objection`, `practicality`), and declares a winner, a consensus, or a tie. If the judge also debated, the result says so; `--judge panel` has every participant judge and drops self-scores.

Every turn has enforced word limits so models stay sharp instead of writing essays. Use `--length short|page|full` to control how much is shown (`cadre show last --length full` reveals every turn and judge ballot with no extra calls).

Useful flags: `--agents claude,codex,ollama:qwen3:8b`, `--judge <agent>|panel`, `--rounds N`, `--length short|page|full`, `--grounded`, `--context FILE`. Full rules, judge selection, and word limits are in [docs/reference.md](docs/reference.md).

### Collaborate

```text
  Brief ──▶ 1. Blind drafts  ──▶ 2. Anonymised critique  ──▶ 3. Lead synthesis  ──▶ 4. Peer & cadre checks
```

1. **Draft.** Every agent drafts independently.
2. **Critique.** Each agent reviews the other drafts anonymously—what to keep, what to change, what is missing.
3. **Synthesis.** The lead (`--lead`, default first in the roster) merges the best parts and records provenance for each section.
4. **Check.** The other agents check the merged artifact alongside cadre's own structural checks, with at most one fix pass; anything still failing is reported.

| Recipe | What it produces |
| --- | --- |
| `onepager` | A decision memo: answer first, rationale citing each agent's evidence, differing opinions with why each was overruled, and the next step. `--format md` or `html` (self-contained, light/dark, ready to forward). |
| `mock` | One self-contained `mock.html` with tabbed screens framed in a browser, desktop window, or phone (`--shell web\|desktop\|mobile`). Light and dark, zero external requests. |
| `epic` | `epic.json`, `epic.md`, and `apply.sh`. `cadre apply <run>` previews the plan; `--yes` creates the epic, features, tasks, and dependencies in [bd](https://github.com/gastownhall/beads). |

### Safe by default

By default, every agent runs **tools-off in an empty directory**, with project instruction files (`CLAUDE.md`, `AGENTS.md`, hooks, MCP servers) stripped so agents cannot mutate your workspace or inherit hidden prompts.

- Pass `--grounded` to let agents **read** the current directory (read-only).
- Pass `--context FILE` (repeatable) to share specific files explicitly.
- `CADRE_DEPTH` prevents an agent invoked by cadre from recursively invoking cadre.

Per-adapter isolation details and canary measurements are documented in [docs/adapters.md](docs/adapters.md).

---

## What it works with

Cadre mixes **three kinds of agent freely in a single run**: the agent CLIs already signed in on your machine, local model servers, and hosted APIs. Pin a specific model with `agent:model` (for example `claude:opus` or `ollama:qwen3:8b`).

### Example roundtables

```sh
# Zero extra cost: your signed-in Claude, Codex, and Antigravity subscriptions (the default)
cadre debate "Should we migrate from REST to GraphQL?"

# Frontier subscriptions + a local contrarian
cadre debate "Is SQLite enough for our job queue?" --agents claude,codex,ollama:qwen3:8b

# 100% local and private (no cloud calls)
cadre debate "How should we structure this module?" \
  --agents ollama:qwen3:8b,ollama:llama3.2:3b --judge ollama:qwen3:8b

# One API key, multiple model families via OpenRouter
cadre debate "Event sourcing vs CRUD for billing?" \
  --agents openrouter:anthropic/claude-sonnet-4,openrouter:openai/gpt-5,openrouter:google/gemini-2.5-pro \
  --judge panel
```

### Verified presets (tested end-to-end)

| Kind | Presets | How it's paid / configured |
| --- | --- | --- |
| **Agent CLIs** | `claude` (Claude Code), `codex` (OpenAI Codex CLI), `agy` (Google Antigravity CLI), `opencode` (`opencode:<provider/model>`) | Your existing CLI login / subscription |
| **Local model servers** | `ollama`, `lmstudio` (`lms server start`), `llamacpp` (`llama-server` on `:9931`), `mlx` (`mlx_lm.server` on Apple silicon) | Free on your machine; use `<preset>:<model>` |
| **Hosted APIs** | `openai-api` (`OPENAI_API_KEY`), `openrouter` (`OPENROUTER_API_KEY`) | Env var read at call time (never written to disk); use `<preset>:<model>` |

Useful diagnostics:

```sh
cadre agents                  # what is usable right now
cadre agents --all            # every built-in preset
cadre doctor                  # explains what isn't working and how to fix it
cadre agents test <agent>     # end-to-end check (plain reply, JSON schema, 24 KB prompt)
cadre agents use claude codex ollama:qwen3:8b   # save your default roster
```

Any other CLI or OpenAI-, Ollama-, or Anthropic-compatible server (a corporate gateway, a custom script) takes a few lines of TOML in `~/.config/cadre/config.toml`—no code changes required. See [docs/agents.md](docs/agents.md).

<details>
<summary><b>All 35 built-in presets (including extended CLI, local server, and API presets)</b></summary>

`†` marks a preset written from vendor docs and `--help` that has not yet been run on a live account or key: it works the same way, so verify it with `cadre agents test <agent>` first. Full details and endpoints are in [docs/presets.md](docs/presets.md).

**Agent CLIs (existing subscription pays)**

| Preset | You need |
| --- | --- |
| `claude` | Claude Code, signed in |
| `codex` | OpenAI Codex CLI, `codex login` done |
| `agy` | Google Antigravity CLI, signed in with a Google AI plan |
| `opencode` | opencode, configured for a provider (`opencode:<provider/model>`) |
| `copilot` † | GitHub Copilot CLI, signed in |
| `cursor-agent` † | Cursor's CLI, `cursor-agent login` done |
| `kimi` † | Kimi Code, signed in |
| `qwen` † | Qwen Code, set up with any auth |
| `goose` † | Goose, `goose configure` done |
| `crush` † | Crush, with a provider |
| `amp` † | Amp, `amp login` done |
| `gemini` † | Gemini CLI with a Code Assist licence or API key (Google AI plans use `agy`) |

**Local model servers (free, on your machine — use `<preset>:<model>`)**

| Preset | You need |
| --- | --- |
| `ollama` | Ollama running with a model pulled |
| `lmstudio` | LM Studio's server (`lms server start`) |
| `llamacpp` | `llama-server` (port 9931) |
| `mlx` | `mlx_lm.server` on Apple silicon |
| `vllm` †, `localai` †, `jan` †, `koboldcpp` † | The server running on its default port |

**Hosted APIs (API key in the environment — use `<preset>:<model>`)**

| Preset | Key / Auth |
| --- | --- |
| `openai-api` | `OPENAI_API_KEY` |
| `openrouter` | `OPENROUTER_API_KEY` (one key, many vendors) |
| `anthropic-api` † | `ANTHROPIC_API_KEY` |
| `gemini-api` † | `GEMINI_API_KEY` |
| `xai` †, `deepseek` †, `mistral` †, `groq` †, `together` †, `fireworks` †, `cerebras` †, `moonshot` † | `XAI_API_KEY`, `DEEPSEEK_API_KEY`, `MISTRAL_API_KEY`, `GROQ_API_KEY`, `TOGETHER_API_KEY`, `FIREWORKS_API_KEY`, `CEREBRAS_API_KEY`, `MOONSHOT_API_KEY` |
| `ollama-cloud` † | `OLLAMA_API_KEY` |
| `bedrock` † | `AWS_BEARER_TOKEN_BEDROCK` and `AWS_REGION` (open-weight models; not Claude) |
| `vertex` † | `gcloud auth login` and `GOOGLE_CLOUD_PROJECT` |

</details>

<details>
<summary><b>Using Ollama (local models, remote GPU hosts, and Ollama Cloud)</b></summary>

```sh
ollama pull qwen3:8b                      # any model from `ollama list`
cadre agents test ollama:qwen3:8b         # checks it answers in the shape cadre needs
cadre debate "Is SQLite enough for our job queue?" --agents claude,ollama:qwen3:8b
```

The part after `ollama:` is the model name exactly as Ollama lists it, tag included. To include it on every run: `cadre agents use claude codex ollama:qwen3:8b`.

For Ollama on another machine, override the address in `~/.config/cadre/config.toml`:

```toml
[agents.ollama]
base_url = "http://gpu-box:11434"
```

Ollama's cloud models work two ways: signed in with `ollama signin`, use them via your local Ollama with their `:cloud` tag (`ollama:kimi-k3:cloud`); without Ollama installed, create a key at `ollama.com/settings/keys`, export `OLLAMA_API_KEY`, and use `ollama-cloud:<model>`.

Small models make weak judges—when a frontier model is available in the run, keep it as the `--judge`.

</details>

---

## Managing runs, templates, and automation

- **Runs:** Every run is saved in `~/.local/state/cadre/runs/<id>/`. Use `cadre runs` to list them, `cadre show <run> [--length full]` to re-read or re-render with no new model calls, `cadre resume <run>` to finish an interrupted run, and `cadre rerun <run>` to debate the same question with different agents or flags. `last` works anywhere a run id is expected.
- **White-label HTML templates:** The `onepager` and `mock` outputs are driven by a small CSS token block at the top of each template, with no cadre branding beyond a one-line byline. Export and restyle them for your team with `cadre templates export DIR`—see [docs/reference.md](docs/reference.md#templates).
- **Scripts and custom harnesses:** Harnesses without skills can still call cadre if they can run a shell command. `cadre prime` prints a 34-line guide for system prompts, hooks, or rules files, and `--json` makes every command emit one JSON object on stdout (`cadre schema verdict|collab|event` prints its JSON Schema) with NDJSON progress on stderr. Exit codes and run layout are in [docs/reference.md](docs/reference.md#the-machine-contract).

---

## Development

```sh
cargo test                    # unit tests + end-to-end runs against scripted agents (no model, no network)
cargo clippy --all-targets
```

Pushing a `v*` tag builds macOS and Linux binaries and publishes them with checksums. Measured adapter flags and canary tests are in [docs/adapters.md](docs/adapters.md).
