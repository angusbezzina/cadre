<p align="center"><img src="assets/cadre-mark.png" alt="" width="112"></p>

<h1 align="center">Cadre</h1>

<p align="center">Convene the AI agents on your machine to <b>debate</b> a question or <b>collaborate</b> on an artifact.</p>

cadre drives the agent CLIs you are already signed in to (Claude Code, Codex, Antigravity, Gemini CLI, opencode) and any model server (Ollama, LM Studio, llama.cpp, OpenRouter, anything OpenAI-compatible). It has no daemon, no database and no credentials of its own: it runs each vendor's own client, so your subscriptions are used as they are.

```
cadre debate "Monolith or microservices for a three-person startup?"
cadre collab onepager "Spike: passkeys as primary sign-in" --format html --out .
cadre collab mock "Settings page with a danger zone" --out .
cadre collab epic "Offline mode for the iOS app" && cadre apply last --yes
```

## Install

macOS or Linux (on Windows, use WSL):

```
curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh
```

Or build it with Rust: `cargo install --git https://github.com/angusbezzina/cadre`. Then:

```
cadre agents          # what is installed and usable
cadre init            # writes ~/.config/cadre/config.toml with your roster and judge
cadre skill install   # teaches Claude Code, Codex and Antigravity to use cadre
```

### Use it from your agent

`cadre skill install` writes cadre's skill to `~/.claude/skills`, `~/.gemini/config/skills` (Antigravity) and `~/.agents/skills` (Codex and other agents that read it). The skill ships inside the binary, so it always matches the version you run; rerun the command after an upgrade. Then ask your agent to "debate this with the other agents".

The same skill is also available as a Claude Code plugin (`/plugin marketplace add angusbezzina/cadre`, then `/plugin install cadre@cadre`) or through `npx skills add angusbezzina/cadre --skill cadre`. Either way the agent drives the `cadre` binary, so install that first. It runs from local agents, not from a chat in a browser.

## Debate

1. **Opening.** Every agent answers blind, in parallel.
2. **Rebuttal** (`--rounds`, default 1). Each agent sees the others' positions as participant A, B, C, answers the strongest objection, and holds, revises or concedes. Rounds stop early once positions converge.
3. **Judging.** The judge reads an anonymised transcript, scores evidence, logic, the objection handled and practicality (0 to 10 each), and picks a `winner`, `consensus` or `tie`.

The result leads with the **decision**: one sentence, and a short paragraph on when it holds, what to do first and what would change it. Then the **arguments** for it, strongest first, with who made each; the **counterarguments** against it, each marked answered or still open; the winning agent and model; and the scores.

Every debate also writes `debate.html`, a report of the result that opens offline, prints on one page at the default length, and has a light, dark and system theme switch (`--out DIR` copies it). Its run badge builds a `cadre rerun` command for you.

**The judge** is `--judge`, else your configured `judge`, else your most-used agent (from session file dates, metadata only), else the first agent in the roster. When the judge also debated, the result says so, since models favour their own arguments. `--judge panel` has every participant judge and drops the scores each gives itself.

### Length and limits

`--length` sets how much you see; the JSON always holds everything.

| `--length` | Shows |
| --- | --- |
| `short` | The decision and its paragraph, the three strongest arguments and the top counterargument. |
| `page` (default) | Every argument and counterargument, the scores and who judged. |
| `full` | The page, then what was conceded, the judges' reasons and every turn. |

`cadre show <run> --length full` re-renders a finished run with no new calls. Set a default with `length = "short"` in the config.

Every answer has a word limit. An answer over its limit is sent back once to be shortened, then cut at a sentence, and the cut is noted in the run. Defaults, in words unless they count items:

| Limit | Default | Limit | Default |
| --- | --- | --- | --- |
| `question_summary` | 15 | `counterargument` | 30 |
| `decision` (one sentence) | 25 | `position` | 60 |
| `detail` (its paragraph) | 60 | `claims` (items) | 4 |
| `arguments` (items) | 5 | `claim` | 40 |
| `argument` | 30 | `response` | 80 |
| `counterarguments` (items) | 3 | `reason` (each score's) | 30 |

Change them in a `[limits]` table in the config, or for one run with `--limit decision=60,claims=3`. `0` turns a limit off. A link's target doesn't count, so file citations cost only their label.

## Collaborate

1. **Draft.** Every agent drafts blind.
2. **Critique.** Each agent reviews the others' drafts anonymously: keep, change, missing.
3. **Synthesis.** The lead (`--lead`, default first in the roster) merges the drafts and records where each part came from.
4. **Check.** The other agents check the result against the recipe's checks, and cadre runs its own. One fix pass at most; anything still failing is reported, not hidden.

| Recipe | Output |
| --- | --- |
| `onepager` | A one-pager that answers a question: the topline answer, three to five reasons with each agent's evidence, the differing opinions and why each was overruled, and the next step. `--format md` or `html`. |
| `mock` | One self-contained `mock.html`: screens written from a small component kit, framed as a web app, a desktop window or a phone (`--shell web\|desktop\|mobile`), with tabs between screens. Light and dark, no external requests. |
| `epic` | `epic.json`, `epic.md` and `apply.sh`. `cadre apply <run>` prints the plan; `--yes` creates the epic, features, tasks and dependencies with `bd`. |

### Templates

The one-pager and mock render into HTML templates with every colour, font and size in a block of tokens at the top. To restyle them:

```
cadre templates export ~/cadre-templates
# edit the tokens, then in ~/.config/cadre/config.toml:
templates_dir = "~/cadre-templates"
```

`--template FILE` uses one file for one run, and `cadre show <run> --template FILE` re-renders a finished run. Slots:

- One-pager: `{{title}}`, `{{question}}`, `{{answer}}`, `{{agents}}`, `{{date}}`, `{{stamp}}`, `{{byline}}`, `{{content}}` (every section), or `{{section:why}}`, `{{section:differing}}` and `{{section:next}}` one at a time.
- Mock: `{{title}}`, `{{shell}}`, `{{tabs}}`, `{{screens}}`, `{{paths}}`, `{{states}}`, `{{notes}}`, `{{agents}}`, `{{date}}`, `{{stamp}}`, `{{byline}}`. Keep the kit's class names (listed in `src/recipes/mock.rs`): the agents write screens against them.

## For agents and scripts

`cadre prime` prints a 30-line guide. With `--json`:

- stdout is one JSON object (`cadre schema verdict|collab|event`); stderr carries NDJSON progress events.
- Exit codes: 0 ok · 2 usage · 3 no usable agents · 4 quorum lost · 5 tie · 6 timeout · 130 cancelled.
- Each run lives in `~/.local/state/cadre/runs/<id>/`: `run.json`, `events.ndjson`, `turns/`, `result.json` and `out/`.
- `cadre resume <id>` finishes an interrupted run without repeating finished turns.
- `cadre rerun <id>` debates a run's question again with its context, folder and settings, changed with `--agents`, `--rounds`, `--judge`, `--length`, `--limit`, `--grounded`/`--ungrounded` or `--timeout`.
- cadre never prompts. Agents run with no tools in an empty directory; `--grounded` lets them read the current directory, read-only.
- A run started by cadre cannot start cadre (`CADRE_DEPTH`).

## Agents

Built-in presets: `claude`, `codex`, `agy` (Antigravity CLI: Google AI Pro/Ultra plans), `gemini` (Gemini CLI: Code Assist and API keys), `opencode`, `ollama`, `lmstudio`, `llamacpp`, `openrouter` and `openai-api`. Name a model with `agent:model`, for example `ollama:llama3.2:3b` or `claude:opus`.

Any other CLI or server is a config entry; see [docs/agents.md](docs/agents.md). `cadre agents test <agent>` checks one: signed in, structured output, and a 24 KB prompt.

## Development

```
cargo test                    # unit tests + end-to-end runs against scripted agents (no model, no network)
cargo clippy --all-targets
```

Pushing a `v*` tag builds the macOS and Linux binaries and publishes them with checksums (`.github/workflows/release.yml`); `install.sh` downloads the latest. Adapter notes are in [docs/adapters.md](docs/adapters.md).

## Licence

MIT or Apache 2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
