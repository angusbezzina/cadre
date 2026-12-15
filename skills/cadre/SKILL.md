---
name: cadre
description: Convene the other AI agents on this machine (Claude Code, Codex, Antigravity, opencode, Copilot, Qwen Code, Kimi, local model servers such as Ollama, and hosted APIs) to debate a question and return a decision with the arguments for it and the counterarguments against it, or to collaborate on any document, a one-pager, a mock UI, a set of files or a beads epic. Use when a decision would benefit from independent second opinions from other models, or when the user asks to debate something, get other models' views, or have the agents collaborate.
---

# cadre

cadre runs the agent CLIs the user is already signed in to, has them debate or draft independently, and returns one JSON result. `cadre prime` prints the current commands, flags and exit codes; trust it over this file if they differ.

## When to use it

- A real decision with trade-offs where other models' independent views help: architecture, tooling, a plan, a review of a design.
- The user asks to debate, get a second opinion from other models, or have the agents collaborate.

Not for facts one lookup answers, for edits to code, or for anything urgent: a debate takes several minutes.

## Before the first run

1. `cadre --version`. If it is missing, tell the user and offer to install it; don't install without asking. Install: `curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh`, or `cargo install --git https://github.com/angusbezzina/cadre`.
2. `cadre doctor --json`. It needs at least two working agents. Read `roster` (the agents that will actually run) — not `usable` (which may include agents outside the default roster; `usable_agents` marks `in_roster` for each). If `roster` has fewer than two, relay what `problems` says to fix (install one, or sign in).

## Running a debate

- **Write the question in full.** The other agents see only the question, so include the context, constraints and what a good answer decides. Pipe a long one on stdin: `cadre debate - --json < question.md`.
- **Files go to every vendor.** `--grounded` lets every agent in the roster read the current directory, and `--context FILE` sends that file to all of them. Use either only when the user agreed to share those files with those vendors.
- **Pick a length from what the user asked for:** a quick answer is `--length short`, a normal request is the default `page`, and "show me everything" or "the whole debate" is `--length full`. The JSON always holds the whole brief; length changes what the terminal and the report show.
- **Limits.** If the user wants longer or shorter answers, pass `--limit detail=100,argument=40` (`cadre prime` lists the keys).
- Always pass `--json` and read the one JSON object on stdout; stderr carries progress events. Run it in the background when you can.
- Exit codes: 0 done · 5 a tie (still a result: relay it) · 7 collab checks still failed (artifact written; report `remaining_failures`) · 2 bad usage · 3 too few agents · 4 too many agents failed · 6 timeout · 130 cancelled (`cadre resume <run>` finishes it).

## Relaying the result

Use this shape at every length; a shorter length only means fewer items:

```
**Decision:** <decision, word for word>
<detail, word for word>

**How the panel moved:** (include when rounds_run > 0, from `movement.participants`)
- <displayName> [<label>] (<totalScore>): <held|revised|conceded|dropped> — <summaryNote>
- ...

**Why (<N>):**
- <arguments[0].point> (<by[].agent, comma-separated>)
- ...

**Counterargument:** <counterarguments[0].point> (<by[].agent, comma-separated>)
<Answered | Still open>: <response>

<How it came out: outcome, winner.agent and winner.model. Add "the judge also debated" when
judge.was_participant is true, and name each participant with `failed` set as having dropped out.>
Report: <files[0]>
```

At `--length short`, give the first three arguments and the first counterargument; otherwise give them all ("Counterarguments" when there are several). `cadre show <run> --length full` adds every turn of the debate.

If an agent drops out with "Operation not permitted", your own sandbox stopped cadre from starting it. Say so, and suggest the user run the debate where cadre may start other agents (for example, approve running it outside the sandbox).

## Collaborating

`cadre collab [doc|onepager|mock|epic|files|<user recipe>] "<brief>" --json` drafts with every agent in the roster, has them review and rank each other's drafts against a checklist, has the lead fuse the best, and checks. With only a brief it makes a `doc` (any free-form document). Pages are HTML by default; pass `--format md` when you want Markdown.

- **Existing file:** `--from FILE` makes the agents propose targeted edits instead of writing from scratch; untouched text stays byte for byte, the source is never changed, and `edits` lists what was applied, rejected, in conflict or unappliable. Use it when the user already has a draft.
- **Feedback on a result:** `cadre collab revise <run> "feedback" --json` revises a finished run as a new run (`parent_run`); prefer it to a fresh run when the user wants changes.
- **Dissent:** `standings` and `rankings` show how the drafts ranked; `overruled` lists the views the lead did not take and why. Relay a substantial overruled view rather than presenting the result as unanimous.
- **Rounds:** `--rounds N` (0–3, default 1) allows more fix rounds after the checks; they stop early when checks pass (`stop_reason`).
- **User recipes:** `cadre recipes --json` lists recipes, including the user's own folders.

- **Reading the result:** stdout JSON carries the merged artifact directly in `content` (and its path in `content_file`), plus rendered files in `files`, who took part in `roster` / `usable` / `outside_roster` / `participants`, and any check problems in `remaining_failures`. The first stderr event (`run_started`) names `roster` and `outside_roster` before the run starts.
- **One-pager mode:** `onepager` automatically detects whether the brief asks for finished copy (artifact mode: headline, subhead, sections in reading order, panel notes secondary) or a decision memo (question, answer, reasons, next step). Pass `--mode artifact` or `--mode decision` to override.
- **Rate limits & substitution:** a rate-limited draft is retried once with backoff. If it still fails, `outside_roster` names other usable agents; pass `--substitute` to let cadre pull one in automatically.
- **Check failures:** if checks still fail after the fix pass, `fixed` is `false`, `remaining_failures` lists every failing check, the page displays them, and cadre exits `7` — report them honestly to the user rather than calling the run clean.
- For `epic`, show the plan from `cadre apply <run>` and run `cadre apply <run> --yes` only when the user agrees.

## Sharing a result

Every page (`debate.html`, `doc.html`, `onepager.html`, `mock.html`, `files.html`) embeds Cadre's interactive viewer and carries a Share menu (copy as Markdown, download a clean offline copy, save as Summary or Full PDF), so pointing the user at the local file is often enough. `cadre show <run> --format md --json` writes the page as Markdown (including the panel-movement table) to paste into a doc or issue.

A live interactive link means uploading the run. Run `cadre share` only when the user asks for a link, never on your own:

1. If the user asks to preview first (or the run was grounded / given sensitive files), run `cadre share [<run>] --dry-run --json` and report the files and any warnings.
2. When they ask to share: run `cadre share [<run>] --json` (defaults to the latest run; uploads `<slug>.md` and `cadre.json` to a secret GitHub gist), and give them `url` (the live interactive viewer link `https://angusbezzina.github.io/cadre/view/#g=<owner>/<id>`, plus `gist_url` as fallback). `cadre share [<run>] --remove --json` takes it down.

Never call cadre from inside a turn that cadre started.
