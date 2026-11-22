# cadre

Convene the AI agents on your machine to **debate** a question or **collaborate** on an artifact.

cadre drives the agent CLIs you are already signed in to (Claude Code, Codex, Antigravity, Gemini CLI, opencode) and any model server (Ollama, LM Studio, llama.cpp, OpenRouter, anything OpenAI-compatible), headlessly. It has no daemon, no database and no credentials of its own: it runs each vendor's own client, so your subscriptions are used as they are.

```
cadre debate "Monolith or microservices for a three-person startup?"
cadre collab onepager "Spike: passkeys as primary sign-in" --format html --out .
cadre collab mock "Settings page with a danger zone" --out .
cadre collab epic "Offline mode for the iOS app" && cadre apply last --yes
```

## Install

```
cargo install --path .
cadre agents          # what is installed and usable
cadre init            # writes ~/.config/cadre/config.toml with your roster and judge
```

## Debate

1. **Opening.** Every agent answers blind, in parallel.
2. **Rebuttal** (`--rounds`, default 1). Each agent sees the others' positions anonymously (participant A, B, C), answers the strongest objection, and then holds, revises or concedes, citing what moved it. Rounds stop early once positions converge.
3. **Judging.** The judge reads an anonymised transcript and scores evidence, logic, the objection handled and practicality (0 to 10 each), then picks `winner`, `consensus` or `tie`.

The result names the winning agent and its model, the rationale, the decisive logic in order, what was conceded, the strongest dissent, and every score.

**The judge** is `--judge`, else your configured `judge`, else your most-used agent (session files modified in the last 30 days, metadata only), else the first agent in the roster. When the judge also debated, the verdict says so, because models tend to favour their own arguments. `--judge panel` has every participant judge and drops the scores each gives itself.

## Collaborate

1. **Draft.** Every agent drafts blind.
2. **Critique.** Each agent reviews the others' drafts anonymously: keep, change, missing.
3. **Synthesis.** The lead (`--lead`, default first in the roster) merges the drafts and records which draft each part came from.
4. **Check.** The other agents check the result against the recipe's checks, and cadre runs its own rule checks. One fix pass at most; any failure that remains is reported, not hidden.

| Recipe | Output |
| --- | --- |
| `onepager` | A one-pager that answers a question: the question, the topline answer, three to five reasons with each agent's supporting or dissenting evidence, the differing opinions and why each was overruled, and the next step. `--format md` or `html` (`onepager.md` or `onepager.html`). |
| `mock` | One self-contained `mock.html`: the agents write each screen from a small component kit, and cadre frames them as a web app in a browser, a desktop window or a phone (`--shell web\|desktop\|mobile`), with tabs between screens. No external requests, light and dark. |
| `epic` | `epic.json`, `epic.md` and `apply.sh`. `cadre apply <run>` prints the plan, and `--yes` creates the epic, features, tasks and dependencies with `bd` in the current workspace. |

## Templates

The HTML one-pager and the mock render into templates with every colour, font and size in a short block of tokens at the top. To restyle them:

```
cadre templates export ~/cadre-templates
# edit the tokens, then in ~/.config/cadre/config.toml:
templates_dir = "~/cadre-templates"
```

`--template FILE` uses one file for one run, and `cadre show <run> --template FILE` re-renders a finished run without new calls. Slots:

- One-pager: `{{title}}`, `{{question}}`, `{{answer}}`, `{{agents}}`, `{{date}}`, `{{stamp}}` (run, duration and date), `{{byline}}`, `{{content}}` (every section), or `{{section:why}}`, `{{section:differing}}` and `{{section:next}}` one at a time.
- Mock: `{{title}}`, `{{shell}}`, `{{tabs}}`, `{{screens}}`, `{{paths}}`, `{{states}}`, `{{notes}}`, `{{agents}}`, `{{date}}`, `{{stamp}}`, `{{byline}}`. Keep the kit's class names (listed in `src/recipes/mock.rs`): the agents write screens against them.

## For agents

`cadre prime` prints a 30-line guide. With `--json`:

- stdout is one JSON object (`cadre schema verdict|collab|event`), and stderr carries NDJSON progress events.
- Exit codes: 0 ok · 2 usage · 3 no usable agents · 4 quorum lost · 5 tie · 6 timeout · 130 cancelled.
- Each run lives in `~/.local/state/cadre/runs/<id>/`: `run.json`, `events.ndjson`, `turns/`, `result.json` and `out/`.
- `cadre resume <id>` finishes an interrupted run without repeating finished turns.
- cadre never prompts. Agents run with no tools in an empty directory; `--grounded` lets them read the current directory, read-only.
- A run started by cadre cannot start cadre (`CADRE_DEPTH`).

## Agents

Built-in presets: `claude`, `codex`, `agy` (Antigravity CLI: Google AI Pro/Ultra plans), `gemini` (Gemini CLI: Code Assist and API keys), `opencode`, `ollama`, `lmstudio`, `llamacpp`, `openrouter` and `openai-api`. Name a model with `agent:model`, for example `ollama:llama3.2:3b` or `claude:opus`.

Any other agent is a config entry; see [docs/agents.md](docs/agents.md). `cadre agents test <agent>` checks that one works: signed in, structured output, and a 24 KB prompt.

## Development

```
cargo test            # unit tests + end-to-end runs against scripted agents (no model, no network)
cargo clippy --all-targets
```

Adapter notes from the probes are in [docs/adapters.md](docs/adapters.md).
