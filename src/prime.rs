pub const PRIME: &str = "cadre: convene the AI agents on this machine to debate or collaborate.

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
Collaborate on an artifact (onepager | mock | epic):
  cadre collab onepager \"Spike: move auth to passkeys\" --format html --out . --json
  cadre collab onepager - --mode artifact --format md --out . --json < brief.md
  cadre collab mock \"Settings screen with a danger zone\" --shell web|desktop|mobile --out . --json
  cadre collab epic \"Offline mode for the iOS app\" --json && cadre apply last --yes
Options: --agents a,b (default: configured roster) · --judge <agent>|panel · --grounded (agents may
read the current directory, read-only) · --context FILE (repeatable) · --timeout SECS per turn ·
--mode auto|decision|artifact (onepager: auto detects finished copy vs decision memo) ·
--substitute (collab: fill in another usable agent outside the roster when a draft fails) ·
--template FILE (your own HTML for onepager or mock; `cadre templates export DIR` writes the built-ins).

Contract (with --json):
  stdout: one JSON object (cadre schema verdict|collab|event|share|bundle); stderr: NDJSON progress events.
  collab stdout JSON includes `content` (the merged artifact) and `content_file` (`out/content.json`),
  plus `files` (rendered page paths), `roster`, `usable`, `outside_roster`, `participants`, `checks`,
  `fixed`, and `remaining_failures`. The first stderr event (`run_started`) names `roster`, `usable`,
  and `outside_roster`. `cadre doctor --json` marks which usable agents are in `roster` via `usable_agents`.
  exit: 0 ok · 2 usage · 3 no usable agents · 4 quorum lost · 5 tie · 6 timeout · 7 checks failed (artifact written) · 130 cancelled.
  runs: ~/.local/state/cadre/runs/<id>/ (events.ndjson, turns/, result.json, out/).
  `cadre show <id|last> [--length full] [--format md|html]` re-prints a result and writes its page
  again, with no new calls (`--format md`: debate.md, onepager.md or mock.md);
  `cadre share [<id>] [--dry-run|--remove]` uploads Markdown + `cadre.json` to a secret GitHub gist and
  returns an interactive viewer link (defaults to `last`; `--dry-run` previews without uploading;
  `[share] viewer_url` overrides the host; `--remove` takes it down; run only when asked);
  `cadre resume <id>` finishes an interrupted run; `cadre rerun <id> [--agents ..] [--rounds N]
  [--judge ..]` debates a run's question again with its settings unless changed.
Agents: `cadre agents` lists what is usable (`--all`: every preset, as agent CLIs, local model
servers and hosted APIs that read a key from the environment); `cadre agents use a b c` sets the
roster; `cadre agents test <agent>` checks one; `cadre doctor` says how to fix the rest. Any CLI,
or an OpenAI, Ollama or Anthropic-format server, is an [agents.<name>] table in
~/.config/cadre/config.toml (`cadre init` writes a starter).
Runs take minutes: every agent answers each phase in parallel. Never call cadre from inside a
turn cadre started (CADRE_DEPTH guards this).
";
