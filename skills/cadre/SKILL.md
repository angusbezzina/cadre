---
name: cadre
description: Convene the other AI agents on this machine (Claude Code, Codex, Antigravity, opencode, Copilot, Qwen Code, Kimi, local model servers such as Ollama, and hosted APIs) to debate a question and return a decision with the arguments for it and the counterarguments against it, or to collaborate on a one-pager, a mock UI or a beads epic. Use when a decision would benefit from independent second opinions from other models, or when the user asks to debate something, get other models' views, or have the agents collaborate.
---

# cadre

cadre runs the agent CLIs the user is already signed in to, has them debate or draft independently, and returns one JSON result. `cadre prime` prints the current commands, flags and exit codes; trust it over this file if they differ.

## When to use it

- A real decision with trade-offs where other models' independent views help: architecture, tooling, a plan, a review of a design.
- The user asks to debate, get a second opinion from other models, or have the agents collaborate.

Not for facts one lookup answers, for edits to code, or for anything urgent: a debate takes several minutes.

## Before the first run

1. `cadre --version`. If it is missing, tell the user and offer to install it; don't install without asking. Install: `curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh`, or `cargo install --git https://github.com/angusbezzina/cadre`.
2. `cadre doctor --json`. It needs at least two working agents. If it reports fewer, relay what it says to fix (install one, or sign in).

## Running a debate

- **Write the question in full.** The other agents see only the question, so include the context, constraints and what a good answer decides. Pipe a long one on stdin: `cadre debate - --json < question.md`.
- **Files go to every vendor.** `--grounded` lets every agent in the roster read the current directory, and `--context FILE` sends that file to all of them. Use either only when the user agreed to share those files with those vendors.
- **Pick a length from what the user asked for:** a quick answer is `--length short`, a normal request is the default `page`, and "show me everything" or "the whole debate" is `--length full`. The JSON always holds the whole brief; length changes what the terminal and the report show.
- **Limits.** If the user wants longer or shorter answers, pass `--limit detail=100,argument=40` (`cadre prime` lists the keys).
- Always pass `--json` and read the one JSON object on stdout; stderr carries progress events. Run it in the background when you can.
- Exit codes: 0 done · 5 a tie (still a result: relay it) · 2 bad usage · 3 too few agents · 4 too many agents failed · 6 timeout · 130 cancelled (`cadre resume <run>` finishes it).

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

`cadre collab onepager|mock|epic "<brief>" --json` drafts with every agent, has them critique each other, and merges. For `epic`, show the plan from `cadre apply <run>` and run `cadre apply <run> --yes` only when the user agrees.

## Sharing a result

Every page (`debate.html`, `onepager.html`, `mock.html`) embeds Cadre's interactive viewer and carries a Share menu (copy as Markdown, download a clean offline copy, save as Summary or Full PDF), so pointing the user at the local file is often enough. `cadre show <run> --format md --json` writes the page as Markdown (including the panel-movement table) to paste into a doc or issue.

A live interactive link means uploading the run. Run `cadre share` only when the user asks for a link, never on your own:

1. `cadre share <run> --dry-run --json`, and tell the user what would be uploaded (`<slug>.md` and `cadre.json`), where (a secret GitHub gist by default: anyone with the link can read it) and each warning (files the run could read, anything that looks like a secret).
2. Only when they agree: `cadre share <run> --yes --json`, and give them `url` (the live interactive viewer link `https://angusbezzina.github.io/cadre/view/#g=<owner>/<id>`, plus `gist_url` as fallback). `cadre share <run> --remove --json` takes it down.

Never call cadre from inside a turn that cadre started.
