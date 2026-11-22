pub const PRIME: &str = "cadre: convene the AI agents on this machine to debate or collaborate.

Debate a question; the result names the winning agent and model, the rationale and the logic:
  cadre debate \"Should we shard the events table now?\" --json
  cadre debate - --agents claude,codex,ollama:glm-4.7-flash --rounds 2 --json < question.md
Collaborate on an artifact (onepager | mock | epic):
  cadre collab onepager \"Spike: move auth to passkeys\" --format html --out . --json
  cadre collab mock \"Settings screen with a danger zone\" --shell web|desktop|mobile --out . --json
  cadre collab epic \"Offline mode for the iOS app\" --json && cadre apply last --yes
Options: --agents a,b (default: configured roster) · --judge <agent>|panel · --grounded (agents may
read the current directory, read-only) · --context FILE (repeatable) · --timeout SECS per turn ·
--template FILE (your own HTML for onepager or mock; `cadre templates export DIR` writes the built-ins).

Contract (with --json):
  stdout: one JSON object (cadre schema verdict|collab); stderr: NDJSON progress events.
  exit: 0 ok · 2 usage · 3 no usable agents · 4 quorum lost · 5 tie · 6 timeout · 130 cancelled.
  runs: ~/.local/state/cadre/runs/<id>/ (events.ndjson, turns/, result.json, out/).
  `cadre show <id|last>` re-prints a result; `cadre resume <id>` finishes an interrupted run.
Agents: `cadre agents` lists what is installed; `cadre agents use a b c` sets the roster;
`cadre agents test <agent>` checks one; any CLI or OpenAI-compatible server can be added as
an [agents.<name>] table in ~/.config/cadre/config.toml (`cadre init` writes a starter).
Runs take minutes: every agent answers each phase in parallel. Never call cadre from inside a
turn cadre started (CADRE_DEPTH guards this).
";
