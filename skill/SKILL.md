---
name: cadre
description: Convene the AI agents on this machine (Claude Code, Codex, Antigravity/Gemini, opencode, Ollama and others) to debate a question and return a judged winner with its rationale, or to collaborate on a one-pager that answers a question with the agents' evidence, a mock UI of a web, desktop or mobile app, or a beads epic. Use when a decision would benefit from independent second opinions from other models, or when asked to debate, get other models' views, or have the agents collaborate.
---

# cadre

Run `cadre prime` first: it prints the current commands, flags, JSON contract and exit codes.

- Always pass `--json`, then read the single JSON object on stdout. stderr carries progress events.
- Debates take about a minute; collaborations take several minutes. Run them in the background when you can.
- Give the question or brief in full: the other agents see nothing else, apart from `--context FILE` and, with `--grounded`, read-only access to the current directory.
- Report the winner as `winner.agent` with `winner.model`, followed by `rationale` and `logic`. When `judge.was_participant` is true, say that the judge also debated.
- For `collab epic`, show the plan from `cadre apply <run>` and run `--yes` only when the user agrees.
- Never call cadre from inside a turn that cadre started.
