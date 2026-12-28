pub const PRIME: &str = "cadre convenes the AI agents on this machine to debate, critique or collaborate.

Debate a question; the result is a one-sentence decision and a paragraph under it, the
arguments for it and the counterarguments against it (each answered or open), the winning
agent and model, and the scores:
  cadre debate \"Should we shard the events table now?\" --json
  cadre debate \"...\" --length short|page|full   (how much is shown; default page; JSON is whole)
  cadre debate \"...\" --limit decision=60,claims=3   (word limits; `[limits]` in config sets them)
    limit keys (words unless items): question_summary 15, decision 25, detail 60,
    arguments 5 items, argument 30, counterarguments 3 items, counterargument 30,
    position 60, claims 4 items, claim 40, response 80, reason 30; 0 turns one off
  cadre debate - --agents claude,codex,ollama:glm-4.7-flash --rounds 2 --json < question.md
Critique existing work. The result is one prioritised review with evidence and practical next steps.
  cadre critique \"Offer a trial before asking for a credit card.\" --json
  cadre critique \"Test feasibility\" --type proposal --from plan.md --context budget.md --json
  git diff main | cadre critique \"Check for regressions\" --type code --from - --json
  cadre critique --run last --json   (finished collab artifact or debate decision, also takes an ID)
  A brief or stdin is the subject. With --from FILE (repeatable) or --run ID it sets the focus.
  Use stdin only once. Every reviewer receives the material. Only use --grounded for live directory access.
  --type auto|proposal|product|code|general defaults to auto (general if ambiguous).
  --lead defaults to the first agent. --rounds 0-3 sets peer challenge rounds (default 1).
  Other reviewers always check the report, with one correction and recheck if needed.
  --length short|page|full defaults to the configured length or page. --out DIR copies critique.html
  or critique.md (--format md). Preview sensitive evidence with cadre share last --dry-run.
Collaborate on any artifact (doc, the default | onepager | mock | epic | files | your recipes);
pages are HTML unless you pass --format md:
  cadre collab \"Release notes for v2 from the changelog\" --context CHANGELOG.md --out . --json
  cadre collab doc \"Tighten this README\" --from README.md --out edited --json   (edits; rest verbatim)
  cadre collab onepager \"Spike: move auth to passkeys\" --out . --json
  cadre collab onepager - --mode artifact --format md --out . --json < brief.md
  cadre collab mock \"Settings screen with a danger zone\" --shell web|desktop|mobile --out . --json
  cadre collab files \"A Makefile and CI workflow\" --out ci --json   (written only under --out, never run)
  cadre collab epic \"Offline mode for the iOS app\" --json && cadre apply last --yes
  cadre collab revise last \"Shorter; lead with install\" --json   (a new run linked by parent_run)
  cadre recipes --json · cadre recipes export <name>   (recipe folders in ~/.config/cadre/recipes, ./.cadre/recipes)
Options: --agents a,b (default: configured roster) · --judge <agent>|panel · --grounded (agents may
read the current directory, read-only) · --context FILE (repeatable) · --timeout SECS per turn ·
--mode auto|decision|artifact (onepager: auto detects finished copy vs decision memo) ·
--substitute (collab: fill in another usable agent outside the roster when a draft fails) ·
--rounds N (collab: at most N fix rounds, 0-3, default 1; stops early when checks pass) ·
--template FILE (your own HTML for doc, onepager or mock; `cadre templates export DIR` writes the built-ins).

Contract (with --json):
  stdout: one JSON object (cadre schema verdict|critique|collab|event|share|bundle); stderr: NDJSON progress events.
  critique JSON contains `report` (assessment, strengths, takeaways, actions, questions, next_steps,
  dispositions), `findings` with responses, `coverage`, `participants`, `judges`, `checks`, `revisions`,
  `check_stop_reason`, `remaining_failures` and `files`. A valid report with critical findings exits 0.
  collab stdout JSON includes `content` (the merged artifact) and `content_file` (`out/content.json`),
  plus `files` (rendered page paths), `roster`, `usable`, `outside_roster`, `participants`, `checks`,
  `judges`, `fixed`, `rounds_used`, `stop_reason`, `remaining_failures`, `standings` and `rankings`
  (how the drafts ranked), `overruled` (views the lead did not take, and why), `edits` (with --from)
  and `parent_run` (a revision). The first stderr event (`run_started`) names `roster`, `usable`,
  and `outside_roster`. `cadre doctor --json` marks which usable agents are in `roster` via `usable_agents`.
  exit: 0 ok · 2 usage · 3 too few agents · 4 quorum lost · 5 tie · 6 timeout · 7 checks failed (artifact or review saved) · 130 cancelled.
  runs: ~/.local/state/cadre/runs/<id>/ (events.ndjson, turns/, result.json, out/).
  `cadre show <id|last> [--length full] [--format md|html]` re-prints a result and writes its page
  again, with no new calls (`--format md`: debate.md, critique.md, doc.md, onepager.md, mock.md, files.md or <recipe>.md);
  `cadre share [<id>] [--dry-run|--remove]` uploads Markdown + `cadre.json` to a secret GitHub gist and
  returns an interactive viewer link (defaults to `last`; `--dry-run` previews without uploading;
  `[share] viewer_url` overrides the host; `--remove` takes it down; run only when asked);
  `cadre resume <id>` finishes an interrupted run. `cadre rerun <id>` repeats it with its saved settings.
  Critique reruns reuse the snapshot. Override --agents, --lead, --rounds, --length, --timeout or grounding.
Agents: `cadre agents` lists what is usable (`--all`: every preset, as agent CLIs, local model
servers and hosted APIs that read a key from the environment); `cadre agents use a b c` sets the
roster; `cadre agents test <agent>` checks one; `cadre doctor` says how to fix the rest. Any CLI,
or an OpenAI, Ollama or Anthropic-format server, is an [agents.<name>] table in
~/.config/cadre/config.toml (`cadre init` writes a starter).
Runs take minutes: every agent answers each phase in parallel. Never call cadre from inside a
turn cadre started (CADRE_DEPTH guards this).
";
