---
name: cadre
description: Convene the other AI agents on this machine (Claude Code, Codex, Antigravity, opencode, Copilot, Qwen Code, Kimi, local model servers such as Ollama, and hosted APIs) to debate a question, critique a proposal, product or code change, or collaborate on a document, one-pager, mock UI, set of files or Beads epic. Use when the user wants independent second opinions, a consolidated review, a decision with arguments and counterarguments, or a jointly written artifact.
---

# cadre

cadre runs the user's configured agents and returns one JSON result. `cadre prime` prints the current commands, flags and exit codes. Trust it over this file if they differ.

## When to use it

- Choose `debate` for a decision with trade-offs.
- Choose `critique` for feedback on existing work, including a design, proposal, code diff or prior Cadre artifact.
- Choose `collab` to create or revise an artifact.

Runs take several minutes. Use a direct lookup for simple facts.

## Before the first run

1. `cadre --version`. If it is missing, tell the user and offer to install it; don't install without asking. Install: `curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh`, or `cargo install --git https://github.com/angusbezzina/cadre`.
2. `cadre doctor --json`. It needs at least two working agents. Read `roster` (the agents that will actually run) — not `usable` (which may include agents outside the default roster; `usable_agents` marks `in_roster` for each). If `roster` has fewer than two, relay what `problems` says to fix (install one, or sign in).

## Critiquing existing work

Check consent before sharing the subject, supporting files or saved content with **every vendor in the roster**. Use `--grounded` only with permission to let those agents read the live working directory. Access varies by adapter. A review ends at feedback. Only edit files or publish a link if separately requested.

```sh
cadre critique "Offer a sample workspace before signup." --json
cadre critique "Test feasibility" --type proposal --from plan.md --json
cadre critique "Assess onboarding" --type product --from flow.md --context research.md --json
git diff main | cadre critique "Check for regressions" --type code --from - --json
# After a finished debate or collaboration
cadre critique --run last --json
```

A brief or stdin is the subject. With repeatable `--from FILE` or `--run ID`, the brief sets the focus. Use stdin once. `--run` extracts a finished collab artifact or debate decision and its reasoning. It does not inherit private context or grounding. `--type auto` infers criteria from the subject and uses `general` if ambiguous.

The first roster member leads unless overridden by `--lead`. `--rounds` sets peer challenge rounds (0–3, default 1). Independent checks of the final review still run at zero, with up to one correction and recheck. `--length short|page|full` changes the presentation only. The default is the configured length or `page`. Cadre writes `critique.html` or `critique.md` with `--format md`.

Read the complete stdout object (`cadre schema critique`). Progress events go to stderr. Relay one concise account in the following order.

1. Flag `remaining_failures`, limitations in `coverage` and any `participants[].failed`. Exit 7 means the saved report has unresolved checks. Exit 0 can still carry critical findings or disagreement.
2. Lead with `report.assessment` and any strengths worth preserving. For each priority issue in `report.takeaways`, explain the evidence, impact and recommended change. Match `report.actions[].takeaway` to the takeaway's `id` and include `verify`. Keep important dissent explicit. Severity, confidence and agreement are separate.
3. Give the open decisions in `report.questions`, what would resolve them, and `report.next_steps` in order. Omit empty sections. If no changes are warranted, say so. Link `files[0]`.

Use `findings` and `report.dispositions` for provenance when asked. `cadre show last --length full --json` re-renders without new model calls. `cadre resume ID` completes an interruption. `cadre rerun ID` sends the saved snapshot to reviewers again.

## Running a debate

- **Write the question in full.** The other agents see only the question, so include the context, constraints and what a good answer decides. Pipe a long one on stdin: `cadre debate - --json < question.md`.
- **Files go to every vendor.** `--grounded` lets every agent in the roster read the current directory, and `--context FILE` sends that file to all of them. Use either only when the user agreed to share those files with those vendors.
- **Pick a length from what the user asked for:** a quick answer is `--length short`, a normal request is the default `page`, and "show me everything" or "the whole debate" is `--length full`. The JSON always holds the whole brief; length changes what the terminal and the report show.
- **Limits.** If the user wants longer or shorter answers, pass `--limit detail=100,argument=40` (`cadre prime` lists the keys).
- Always pass `--json` and read the one JSON object on stdout; stderr carries progress events. Run it in the background when you can.
- Exit codes: 0 done · 5 a tie (still a result: relay it) · 7 collab or critique checks still failed (output saved with `remaining_failures`) · 2 bad usage · 3 too few agents · 4 too many agents failed · 6 timeout · 130 cancelled (`cadre resume <run>` finishes it).

## Relaying a debate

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

Every page (`debate.html`, `critique.html`, `doc.html`, `onepager.html`, `mock.html`, `files.html`) embeds Cadre's interactive viewer and carries a Share menu (copy as Markdown, download a clean offline copy, save as Summary or Full PDF), so pointing the user at the local file is often enough. `cadre show <run> --format md --json` writes the page as Markdown to paste into a doc or issue.

A live interactive link means uploading the run. Run `cadre share` only when the user asks for a link, never on your own:

1. If the user asks to preview first, or the run used grounding or sensitive files, run `cadre share [<run>] --dry-run --json` and report the files and any warnings. For a critique, inspect both the Markdown and `cadre.json`. Review history and evidence excerpts can contain sensitive material even though the raw source snapshots are excluded.
2. When they ask to share: run `cadre share [<run>] --json` (defaults to the latest run; uploads `<slug>.md` and `cadre.json` to a secret GitHub gist), and give them `url` (the live interactive viewer link `https://angusbezzina.github.io/cadre/view/#g=<owner>/<id>`, plus `gist_url` as fallback). `cadre share [<run>] --remove --json` takes it down.

Never call cadre from inside a turn that cadre started.
