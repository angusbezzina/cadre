<p align="center"><img src="assets/cadre-mark.svg" alt="Cadre" width="112"></p>

<h1 align="center">Cadre</h1>

<p align="center">Turn the AI agents on your machine into a <b>brains trust</b>.<br>Convene them to <b>debate</b> a decision or <b>collaborate</b> on an artifact.</p>

Asking one model gives you one confident answer with its own blind spots. Pasting between chat tabs gives you groupthink or a wall of transcript.

Cadre runs independent models through blind openings, anonymised rebuttals and a scored judgement. It returns the decision first, which models backed each argument, and which counterarguments remain open.

It has no daemon, no database and no credentials of its own: it starts the agent CLIs you are already signed in to, so your existing subscriptions pay for the calls, alongside any local model server or API key you configure.

## What you can run

```sh
# Argue a trade-off out and score the reasoning
cadre debate "Monolith or microservices for a three-person startup?"

# Produce a shareable decision memo (Markdown or self-contained HTML)
cadre collab onepager "Spike: passkeys as primary sign-in" --format html --out .

# Draft an interactive offline UI mock (web, desktop or mobile frame)
cadre collab mock "Settings page with a danger zone" --shell web --out .

# Break a feature into tasks and apply the plan with bd (Beads)
cadre collab epic "Offline mode for the iOS app" && cadre apply last --yes

# Share the latest run as a live interactive URL (secret GitHub gist + static viewer)
cadre share
```

### What a verdict looks like

Each debate prints a compact brief in your terminal — decision first, a **How the panel moved** table, attributed arguments, and answered vs. open counterarguments — and writes a self-contained offline `debate.html` powered by Cadre's unified JSON viewer (zero external requests, light/dark themes, **Panel movement** Stance-Shift Strip, side-by-side **Compare agents** columns, click-to-filter **Agent Spotlight**, and scoped **Summary** vs. **Full** PDF export).

Run `cadre share` to upload `<slug>.md` and `cadre.json` to a secret GitHub gist and get a live interactive URL (`https://angusbezzina.github.io/cadre/view/#g=<owner>/<id>`), or use `cadre share --dry-run` to preview files and warnings first. Below is a panel run across Claude Code (`claude`), OpenAI Codex CLI (`codex`) and Google Antigravity CLI (`agy`):

```sh
cadre debate "Should a small SaaS team run its background job queue on Postgres (SKIP LOCKED) or adopt a dedicated broker like Redis or SQS from day one?" \
  --agents claude,codex,agy --judge panel
```

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/debate-preview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/debate-preview-light.png">
    <img src="assets/debate-preview-light.png" alt="Rendered cadre debate.html report showing the decision, panel movement strip, Verdict/Compare agents switcher, attributed arguments, counterarguments, and panel scores across claude, codex, and agy" width="680">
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

How the panel moved
  claude [B]   35.0  held      — Use a maintained SKIP LOCKED library on Postgres...
  codex  [C]   35.0  revised   — moved by B: cap worker concurrency during drain
  agy    [A]   31.5  conceded  — moved by B, C: transactional writes matter most

Why (3)
  1. A job and its business write can commit or roll back together in
     Postgres. With a separate broker, a transactional outbox can preserve the
     intent to publish after a crash. (agy, claude, codex)
  2. A Postgres queue reuses the team’s monitoring, backups, and access
     controls. That reduces the number of systems a small team must operate.
     (agy, claude, codex)
  3. A worker can finish a side effect and crash before recording completion
     with either design. Reuse the same idempotency key on every retry. (agy,
     claude, codex)

Counterarguments (3 answered)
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
Share: cadre share 20261128-232612-c02f
More: cadre show 20261128-232612-c02f --length full
Run: ~/.local/state/cadre/runs/20261128-232612-c02f
```

</details>

A debate or collaboration takes a few minutes, so Cadre fits decisions with real trade-offs (architecture, RFCs, product specs, UI options) rather than quick lookups or direct code edits.

## Quick start

macOS or Linux (on Windows, use WSL):

```sh
curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh
```

Or build from source with Rust: `cargo install --git https://github.com/angusbezzina/cadre`.

Then check which agents are ready on your machine and run a debate:

```sh
cadre agents          # see which CLIs, local servers and API keys are ready
cadre init            # optional: write ~/.config/cadre/config.toml with your roster and judge
cadre debate "Should our public API use cursor pagination or offset pagination?"
```

With no roster configured, Cadre automatically picks your installed `claude`, `codex` and `agy` agents in that order (up to four if you define custom `auto = true` agents), adding a local Ollama model if fewer than two are available. The default judge is your most-used agent, ranked from session file timestamps only (transcripts are never read). Pass `--judge panel` to have every participant judge and drop self-scores.

## Use it from inside your agent

You don't have to leave Claude Code, Codex or Antigravity to get a second opinion. Install Cadre's built-in skill, then ask your agent something like "debate this with the other agents" or "get a second opinion from the other models".

```sh
cadre skill install
```

The embedded `SKILL.md` teaches your agent when a decision is worth a debate and how to write the question in full. It also checks before sharing repo files with other vendors and relays the verdict word for word with each model's arguments and counterarguments.

`cadre skill install` writes to:

| Path | Read by | Written when |
| --- | --- | --- |
| `~/.agents/skills/cadre/SKILL.md` | Codex and other agents reading `~/.agents/skills` | always |
| `~/.claude/skills/cadre/SKILL.md` | Claude Code | `claude` is on your `PATH` |
| `~/.gemini/config/skills/cadre/SKILL.md` | Antigravity | `agy` is on your `PATH` |

Pass `--agents shared,claude` (`codex` is an alias for `shared`) to limit which paths are written, or `--dry-run` to preview. Because the skill is embedded in the binary, rerun `cadre skill install` after an upgrade and restart any running agent.

Other ways to install the same skill:

- Claude Code plugin: `/plugin marketplace add angusbezzina/cadre`, then `/plugin install cadre@cadre`.
- The `skills` CLI: `npx skills add angusbezzina/cadre --skill cadre`.

Each route installs only the instructions; the agent still calls the `cadre` binary, so install `cadre` first. It works from local agents running on your machine, not from a browser chat.

## How it works

### Debate

1. **Opening.** Every agent answers blind, in parallel, so no model anchors on another's position.
2. **Rebuttal** (`--rounds`, default `1`). Each agent reads the other positions anonymised by letter, answers the strongest objection, and holds, revises or concedes. Rounds stop early once positions converge or every agent holds.
3. **Judging.** A judge reads the anonymised transcript, scores each participant out of 40 (`evidence`, `logic`, `objection`, `practicality`), and picks a winner, a consensus or a tie. If a single judge also debated, the result flags it; `--judge panel` avoids self-scoring.

Every turn has enforced word limits to keep replies concise. Use `--length short|page|full` to control how much is shown: `cadre show last --length full` expands the terminal summary (conceded points, score reasons, final positions) and re-renders `debate.html` with every turn and judge ballot, with no new calls.

Useful flags: `--agents claude,codex,ollama:llama3.2:3b`, `--judge <agent>|panel`, `--rounds N`, `--length short|page|full`, `--grounded` and `--context FILE`. Judge selection, length levels and word limits are in [docs/reference.md](docs/reference.md).

### Collaborate

1. **Draft.** Every agent drafts blind.
2. **Critique.** Each agent reviews the other drafts anonymously, noting what to keep, what to change and what is missing.
3. **Synthesis.** The lead (`--lead`, default first in the roster) merges the drafts and records where each part came from.
4. **Check.** The other agents check the result alongside Cadre's own checks. There is one fix pass at most; anything still failing is reported.

| Recipe | Output |
| --- | --- |
| `onepager` | A one-pager answering a question: the answer first, rationale citing each agent's evidence, differing opinions with why each was overruled, and the next step. `--format md` or `html` (embedded JSON viewer with Agent Spotlight, light and dark, offline). |
| `mock` | One self-contained `mock.html` with tabbed screens rendered inside sandboxed viewports framed in a browser, desktop window or phone (`--shell web\|desktop\|mobile`). Light and dark, no external requests. |
| `epic` | `epic.json`, `epic.md` and `apply.sh`. `cadre apply <run>` prints the plan; `--yes` creates the epic, features, tasks and dependencies in [bd](https://github.com/gastownhall/beads) (Beads). |

### Safe by default

Where the CLI supports it, agents run by default with their tools off in an empty directory, and project instruction files (`CLAUDE.md`, `AGENTS.md`, hooks, MCP servers) are skipped so they cannot edit your workspace or inherit local prompts.

- Pass `--grounded` to let supported agents read the current directory (read-only).
- Pass `--context FILE` (repeatable) to share specific files explicitly.
- `CADRE_DEPTH` prevents an agent started by `cadre` from calling `cadre` again.

Per-adapter isolation details, exceptions and agents without a read-only mode are listed in [docs/adapters.md](docs/adapters.md).

## Where it works

Cadre mixes three kinds of agent in a single run: the agent CLIs already signed in on your machine, local model servers and hosted APIs. Pin a specific model with `agent:model` (for example `claude:opus` or `ollama:qwen3:8b`).

```sh
# Your signed-in Claude, Codex and Antigravity subscriptions (the default)
cadre debate "Should we migrate from REST to GraphQL?"

# Cloud subscriptions plus a local model
cadre debate "Server-side sessions or JWTs for a B2B web app?" --agents claude,codex,ollama:qwen3:8b

# Local only (no cloud calls)
cadre debate "How should we structure this module?" \
  --agents ollama:qwen3:8b,ollama:llama3.2:3b --judge ollama:qwen3:8b

# One API key across vendors via OpenRouter
cadre debate "Event sourcing vs CRUD for billing?" \
  --agents openrouter:anthropic/claude-sonnet-4,openrouter:openai/gpt-5,openrouter:google/gemini-2.5-pro \
  --judge panel
```

Check and configure what is available here:

```sh
cadre agents                  # what is usable right now
cadre agents --all            # every built-in preset
cadre doctor                  # explains what isn't working and how to fix it
cadre agents test <agent>     # end-to-end check (plain reply, JSON schema, 24 KB prompt)
cadre agents use claude codex ollama:qwen3:8b   # save your default roster
```

API keys are read from the environment when a call is made and never written to a file. Any other CLI or OpenAI-, Ollama- or Anthropic-compatible server (a gateway or your own script) takes a few lines in `~/.config/cadre/config.toml`, with no code changes needed. See [docs/agents.md](docs/agents.md).

<details>
<summary><b>All 35 built-in presets</b></summary>

`†` marks a preset written from vendor docs and `--help` that has not yet been run on a live account or key. It works the same way, so check it with `cadre agents test <agent>` first. Full details and endpoints are in [docs/presets.md](docs/presets.md).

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

**Local model servers (free, on your machine; use `<preset>:<model>`)**

| Preset | You need |
| --- | --- |
| `ollama` | Ollama running with a model pulled |
| `lmstudio` | LM Studio's server (`lms server start`) |
| `llamacpp` | `llama-server` (port 9931) |
| `mlx` | `mlx_lm.server` on Apple silicon |
| `vllm` †, `localai` †, `jan` †, `koboldcpp` † | The server running on its default port |

**Hosted APIs (API key in the environment; use `<preset>:<model>`)**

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
<summary><b>Using Ollama (local models, remote GPU hosts and Ollama Cloud)</b></summary>

```sh
ollama pull qwen3:8b                      # any model from `ollama list`
cadre agents test ollama:qwen3:8b         # checks it answers in the shape cadre needs
cadre debate "Should we split our monorepo into separate repos?" --agents claude,ollama:qwen3:8b
```

The part after `ollama:` is the model name exactly as Ollama lists it, tag included. To include it on every run: `cadre agents use claude codex ollama:qwen3:8b`.

For Ollama on another machine, override the address in `~/.config/cadre/config.toml`:

```toml
[agents.ollama]
base_url = "http://gpu-box:11434"
```

Ollama's cloud models work two ways: signed in with `ollama signin`, use them via your local Ollama with their `:cloud` tag (`ollama:kimi-k3:cloud`). Without Ollama installed, create a key at `ollama.com/settings/keys`, export `OLLAMA_API_KEY`, and use `ollama-cloud:<model>`.

Small models make weak judges, so when a hosted agent is available in the run, keep it as the `--judge`.

</details>

## Runs, templates and automation

- **Runs:** Each run is saved in `~/.local/state/cadre/runs/<id>/`. Use `cadre runs` to list them, `cadre show <run>` to re-print or re-render a finished run, `cadre resume <run>` to finish an interrupted run, and `cadre rerun <run>` to run the same debate or collab again with different agents or settings. `last` works in place of an id.
- **Share a page:** Every page embeds the unified interactive viewer and has a Share menu: copy as Markdown, download a clean offline copy, save a Summary or Full PDF, or get a live link. `cadre share` (or `cadre share <run>`) uploads `<slug>.md` and `cadre.json` to a secret GitHub gist and returns a live interactive viewer URL (`https://angusbezzina.github.io/cadre/view/#g=<owner>/<id>`, configurable via `[share] viewer_url`); use `--dry-run` to preview files and warnings first, or `cadre share --remove` to take it down. See [docs/reference.md](docs/reference.md#sharing).
- **Custom HTML templates:** The `onepager` and `mock` outputs read from a short CSS token block at the top of each template, with no Cadre branding beyond a one-line byline. Export and restyle them with `cadre templates export DIR`, then see [docs/reference.md](docs/reference.md#templates).
- **Scripts and custom harnesses:** Any harness with shell access can call `cadre` without a skill. `cadre prime` prints a concise guide for system prompts, hooks or rules files, and `--json` makes every command return one JSON object on stdout (`cadre schema verdict|collab|event|share|bundle` prints its JSON Schema) with progress as NDJSON on stderr. Exit codes and the run directory are in [docs/reference.md](docs/reference.md#the-machine-contract).

More documentation: [reference](docs/reference.md), [presets](docs/presets.md), [custom agents](docs/agents.md) and [adapter notes](docs/adapters.md). Licensed under [MIT](LICENSE).
