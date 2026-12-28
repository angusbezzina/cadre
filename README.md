<p align="center"><img src="assets/cadre-mark.svg" alt="Cadre" width="112"></p>

<h1 align="center">Cadre</h1>

<p align="center">Turn the AI agents on your machine into a <b>brains trust</b>.<br>Convene them to <b>debate</b> a decision, <b>collaborate</b> on an artifact or <b>critique</b> existing work.</p>

Asking one model gives you one confident answer with its own blind spots. Pasting between chat tabs gives you groupthink or a wall of transcript.

Cadre asks each model to work independently before the panel sees anyone else's answer. Choose `debate` for a decision, `collab` for a new or revised artifact, or `critique` for a prioritised review of something you already have.

- **Structured reasoning, not groupthink** — models answer in isolation before critiquing anonymised positions, showing who held, revised, or conceded.
- **Uses what you already have** — no daemon, database, or separate account; Cadre invokes your signed-in agent CLIs alongside local model servers and hosted APIs.
- **Decision-ready artifacts** — concise terminal briefs, self-contained interactive HTML reports, documents of any kind, decision one-pagers, UI mocks, file sets, and Beads epics — or your own recipes.
- **Safe by default** — agents run isolated with tools disabled and local project instructions skipped unless you explicitly opt in.

## Contents

- [Quick start](#quick-start)
- [What you can run](#what-you-can-run)
- [How it works](#how-it-works)
- [Supported agents](#supported-agents)
- [Sharing and automation](#sharing-and-automation)
- [Agent skill (recommended)](#agent-skill-recommended)
- [Documentation](#documentation)

## Quick start

macOS or Linux (on Windows, use WSL):

```sh
curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh
```

Or build from source with Rust (1.80+):

```sh
cargo install --git https://github.com/angusbezzina/cadre
```

Check which agents are ready on your machine and run your first debate:

```sh
cadre agents          # see which CLIs, local servers, and API keys are ready
cadre init            # optional: save your default roster and judge to ~/.config/cadre/config.toml
cadre debate "Should our public API use cursor pagination or offset pagination?"
```

With no roster configured, Cadre automatically picks your installed `claude`, `codex`, and `agy` agents (adding a local Ollama model if fewer than two are available). The default judge is your most-used agent, ranked from session file timestamps only (transcripts are never read). Pass `--judge panel` to have every participant judge and drop self-scores.

## What you can run

```sh
# Argue a trade-off and score the reasoning
cadre debate "Monolith or microservices for a three-person startup?"

# Review an existing proposal or a diff without changing it
cadre critique "Which assumptions need testing?" --type proposal --from proposal.md
git diff main | cadre critique "Check for regressions" --type code --from -

# Write any document together (a doc is the default recipe)
cadre collab "Release notes for v2 from this changelog" --context CHANGELOG.md --out .

# Improve a file you already have: targeted edits, untouched text kept verbatim
cadre collab doc "Tighten this README for new users" --from README.md --out edited

# Produce a decision memo (self-contained HTML; --format md for Markdown)
cadre collab onepager "Spike: passkeys as primary sign-in" --out .

# Revise a finished run from your feedback
cadre collab revise last "Shorter, and say who decides by Friday"

# Draft an interactive offline UI mock (web, desktop, or mobile frame)
cadre collab mock "Settings page with a danger zone" --shell web --out .

# Break a feature into tasks and apply the plan with bd (Beads)
cadre collab epic "Offline mode for the iOS app" && cadre apply last --yes

# Share the latest run as a live interactive URL (secret GitHub gist + static viewer)
cadre share
```

### Example verdict

Every debate prints a compact terminal brief (decision first, panel movement, attributed arguments, and answered vs. open counterarguments) and writes a self-contained offline `debate.html` report with light/dark themes, side-by-side agent comparison, click-to-filter Agent Spotlight, and Summary/Full PDF export.

Below is a panel run across Claude Code (`claude`), OpenAI Codex CLI (`codex`), and Google Antigravity CLI (`agy`):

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

A run takes a few minutes, so Cadre is best suited to decisions with real trade-offs (architecture, RFCs, specs, UI options) rather than quick lookups or direct code edits.

## How it works

### Debate

1. **Opening** — every agent answers blind, in parallel, preventing anchoring.
2. **Rebuttal** (`--rounds`, default `1`) — agents read anonymised positions, address the strongest objection, and hold, revise, or concede. Rounds stop early once positions converge.
3. **Judging** — a judge (or `--judge panel`, which drops self-scores) reads the anonymised transcript, scores each agent out of 40 (`evidence`, `logic`, `objection`, `practicality`), and picks a winner, consensus, or tie.

Replies enforce word limits to stay concise. Re-render any finished run with `cadre show last --length full` to inspect conceded points, score reasons, and full turns without making new model calls. See [docs/reference.md](docs/reference.md) for all flags (`--agents`, `--judge`, `--rounds`, `--length`, `--grounded`, `--context`).

### Critique

Give the panel an idea, a product description, code, or the result of a finished collaboration or debate. Everyone receives the same material. Check the roster before sending files or allowing directory access.

```sh
cadre critique "Let visitors try a sample workspace before signing up."
cadre critique "Where might users drop out?" --type product --from flow.md --context research.md
cadre critique "Review the collaboration engine" --grounded
cadre collab onepager "Plan a pilot for self-service onboarding"
cadre critique --run last
```

Each reviewer works independently. Peers then challenge individual findings anonymously, and authors can defend, revise or withdraw them. The lead combines related findings and weighs the evidence. A single well-supported concern can come first. Other reviewers check the finished report for gaps, contradictions and practical next steps. Even `--rounds 0` keeps that final check.

For example, suppose three reviewers mention a long signup form, twelve required fields and premature team setup. A consolidated review might read like this.

> **Let people create a project before configuring their team.** Keep the example workspace because it shows what they can build. Asking for all twelve fields up front risks losing people before they try the product.
>
> Defer team settings until the first invitation. Before changing the form, confirm which fields project creation actually requires. Then test a shorter form with a small group and compare the share of people who create a project on day one.

Cadre writes `critique.html` by default. Use `cadre show last --length full --format md` to inspect the evidence, dissent, withdrawals and checks in `critique.md` without calling the agents again. A valid review can identify critical problems and exit successfully. Exit `7` means the **report itself** still has unresolved checks. See the [critique reference](docs/reference.md#critique) for inputs, review criteria and JSON fields.

### Collaborate

Collaboration runs a pipeline shaped by research on multi-agent writing:

1. **Draft** — every agent writes blind, in plain prose (no JSON while writing).
2. **Critique and rank** — each agent reviews the others' anonymised drafts against the recipe's checklist and ranks them, in a shuffled order.
3. **Fuse** — the lead (`--lead`, default first in roster) merges the top-ranked drafts and records each view it overrules and why; a conversion step then structures the merge into the recipe's schema.
4. **Check** — the agents other than the lead judge the checklist and cadre runs its own checks; up to `--rounds` fix rounds (default 1, at most 3) stop early when the checks pass or a fix changes nothing.

With `--from FILE`, agents instead propose targeted search/replace edits to your file, vote on each other's, and the lead picks; text no edit touches stays byte for byte, and conflicting or unappliable edits are listed. `cadre collab revise <run> "feedback"` runs one more critique-and-revision pass as a new run linked to the old one. Every page shows how it was made: the ranking, where each part came from, the views the lead overruled, and the edits.

| Recipe | Output |
| --- | --- |
| `doc` (default) | Any document — README, RFC, email, release notes — as `doc.html` (`--format md` for `doc.md`); with `--from`, your file edited in place under `out/`. |
| `onepager` | Decision memo with answer first, attributed rationale, overruled opinions, and next steps (`onepager.html`, or `--format md`). |
| `mock` | Self-contained `mock.html` with tabbed screens inside sandboxed viewports (`--shell web\|desktop\|mobile`), light/dark, zero external requests. |
| `epic` | `epic.json`, `epic.md`, and `apply.sh`. Preview with `cadre apply <run>`, or create the epic, tasks, and dependencies in [bd](https://github.com/gastownhall/beads) (Beads) with `--yes`. |
| `files` | A set of files (scripts, configs, SVGs, small code changes) written only under `--out` — never through `..`, an absolute path or a symlink, and never run — with a page listing each file and who wrote it. |
| your own | A folder with `recipe.toml` in `~/.config/cadre/recipes/<name>` or `./.cadre/recipes/<name>`: description, guidance, checklist, required sections and word limits. `cadre recipes` lists them; `cadre recipes export <name>` starts one. See [docs/recipes.md](docs/recipes.md). |

### Safety by default

Where supported by the CLI, agents run in an empty directory with tools disabled and project instruction files (`CLAUDE.md`, `AGENTS.md`, hooks, MCP servers) skipped so they cannot edit your workspace or inherit local prompts.

- Pass `--grounded` to allow read-only access to the current directory.
- Pass `--context FILE` (repeatable) to share specific files explicitly.
- `CADRE_DEPTH` prevents an agent started by `cadre` from recursively invoking `cadre`.

Per-adapter isolation details and exceptions are documented in [docs/adapters.md](docs/adapters.md).

## Supported agents

Cadre ships with **35 built-in presets** across three categories and lets you mix them freely in a single run. Pin a specific model with `agent:model` (for example `claude:opus` or `ollama:qwen3:8b`).

| Category | Examples | Auth / setup |
| --- | --- | --- |
| **Agent CLIs** | `claude`, `codex`, `agy`, `opencode`, `copilot`, `cursor-agent`, `gemini`, `qwen`, `kimi`, `goose`, `crush`, `amp` | Uses your existing signed-in CLI subscription |
| **Local servers** | `ollama`, `lmstudio`, `llamacpp`, `mlx`, `vllm`, `localai`, `jan`, `koboldcpp` | Free on your machine (`<preset>:<model>`) |
| **Hosted APIs** | `openai-api`, `anthropic-api`, `gemini-api`, `openrouter`, `xai`, `deepseek`, `mistral`, `groq`, `together`, `bedrock`, `vertex`, `ollama-cloud` | Environment variable read at call time, never saved to disk |

See [docs/presets.md](docs/presets.md) for the full list of all 35 presets, endpoints, and verification status, or [docs/agents.md](docs/agents.md) to add any custom CLI or OpenAI-/Ollama-/Anthropic-compatible server in `~/.config/cadre/config.toml`.

```sh
# Mix cloud subscriptions with a local model
cadre debate "Server-side sessions or JWTs for a B2B web app?" --agents claude,codex,ollama:qwen3:8b

# Local only (no cloud calls)
cadre debate "How should we structure this module?" \
  --agents ollama:qwen3:8b,ollama:llama3.2:3b --judge ollama:qwen3:8b

# Inspect, diagnose, and save your default roster
cadre agents --all
cadre doctor
cadre agents test ollama:qwen3:8b
cadre agents use claude codex ollama:qwen3:8b
```

<details>
<summary><b>Tip: Using Ollama (local models, remote GPU hosts, and Ollama Cloud)</b></summary>

```sh
ollama pull qwen3:8b
cadre agents test ollama:qwen3:8b
cadre debate "Should we split our monorepo?" --agents claude,ollama:qwen3:8b
```

Use the exact model name and tag from `ollama list`. For a remote Ollama host, override `base_url` in `~/.config/cadre/config.toml`:

```toml
[agents.ollama]
base_url = "http://gpu-box:11434"
```

Ollama Cloud works either via local Ollama after `ollama signin` (`ollama:<model>:cloud`) or directly with `OLLAMA_API_KEY` (`ollama-cloud:<model>`). Small models make weak judges, so keep a hosted model as `--judge` when available.

</details>

## Sharing and automation

- **Managing runs** — runs are saved under `~/.local/state/cadre/runs/<id>/`. Use `cadre runs`, `cadre show <run>`, `cadre resume <run>`, and `cadre rerun <run>` (`last` works in place of an ID).
- **Sharing results** — every HTML report includes an offline Share menu (copy Markdown, download clean HTML, save Summary/Full PDF). Run `cadre share` to publish a secret GitHub gist and get a live interactive viewer URL (`--dry-run` to inspect warnings first, `--remove` to delete). See [docs/reference.md#sharing](docs/reference.md#sharing).
- **Custom HTML templates** — export and restyle `onepager` and `mock` CSS tokens with `cadre templates export DIR`. See [docs/reference.md#templates](docs/reference.md#templates).
- **Scripts and custom harnesses** — `cadre prime` prints a concise harness guide, `--json` emits a single JSON object on stdout with NDJSON progress on stderr, and `cadre schema verdict|critique|collab|event|share|bundle` prints JSON Schemas. See [docs/reference.md#the-machine-contract](docs/reference.md#the-machine-contract).

## Agent skill (recommended)

> Installing the skill is **optional** — Cadre works standalone from any terminal or script. However, we **recommend** installing it if you work inside Claude Code, Codex, or Antigravity so you can ask your agent to *"debate this with the other agents"* or *"get a second opinion"* without leaving your session.

```sh
cadre skill install
```

The embedded `SKILL.md` teaches your agent how to choose a workflow, frame the question, confirm consent before sharing files with vendors and relay the result with its caveats.

`cadre skill install` writes to:

| Path | Read by | Written when |
| --- | --- | --- |
| `~/.agents/skills/cadre/SKILL.md` | Codex and other agents reading `~/.agents/skills` | always |
| `~/.claude/skills/cadre/SKILL.md` | Claude Code | `claude` is on your `PATH` |
| `~/.gemini/config/skills/cadre/SKILL.md` | Antigravity | `agy` is on your `PATH` |

Pass `--agents shared,claude` (`codex` aliases `shared`) to target specific paths, or `--dry-run` to preview. Because the skill is embedded in the binary, rerun `cadre skill install` after upgrading `cadre` and restart any running agent.

Alternative install methods:

- **Claude Code plugin:** `/plugin marketplace add angusbezzina/cadre`, then `/plugin install cadre@cadre`.
- **`skills` CLI:** `npx skills add angusbezzina/cadre --skill cadre`.

Each method installs only the skill instructions; your agent still invokes the `cadre` binary, so install `cadre` first. The skill works from local agents running on your machine, not from a browser chat.

## Documentation

- [Reference](docs/reference.md) — judge selection, `--length` levels, word limits, templates, sharing, and the `--json` contract.
- [Presets](docs/presets.md) — all 35 built-in agent CLIs, local servers, and hosted APIs.
- [Custom agents](docs/agents.md) — adding any CLI or OpenAI-/Ollama-/Anthropic-compatible server in `config.toml`.
- [Adapter notes](docs/adapters.md) — per-agent sandboxing, isolation details, and verification notes.
