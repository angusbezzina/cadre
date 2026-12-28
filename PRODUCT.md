# Product

cadre: a light command-line tool that convenes the AI agents already on a machine (Claude Code, Codex, Antigravity, opencode, Ollama, any command that reads a prompt and prints an answer) to debate a question, collaborate on an artifact or critique existing work.

## Platform

web

Every visual artifact cadre emits is one self-contained HTML file that opens offline in any browser.

## Stack

Rust binary. Templates are plain HTML with inline CSS, compiled into the binary and exportable for editing. No framework, no build step, no external requests.

## Users

- A developer or tech lead who asked a question or gave a brief and reads the result in a browser minutes later, wanting the answer first and the reasoning on demand.
- The people they forward it to (a manager, a teammate deciding), who did not watch the agents and need to trust the answer from the page alone.
- Teams who restyle the templates to their own brand and reuse them for every run.
- Agents calling cadre with `--json`; they read the structured result, not the page.

## Product Purpose

Turn several independent models' work into one artifact a person can act on: a one-pager that answers a question with evidence, or a mock UI of a web, desktop or mobile app.

## Positioning

The page shows what the panel recommends, what evidence mattered and where reviewers still disagree. A critique explains which changes matter most and how to verify them.

## Operating Context

Read on a laptop or phone, often forwarded. Light or dark per the reader's system setting.

## Capabilities and Constraints

- A critique leads with the assessment, strengths, prioritised takeaways, recommended changes, open questions and next steps. Keep coverage gaps and unresolved checks visible. Offer evidence, rebuttals and dispositions on demand.
- One-pager: title, question, topline answer, rationale whose every point cites the agents' discussion, differing opinions with why they were overruled, next step.
- Mocks: cadre owns the frame (browser, desktop window, phone), screen tabs, tokens and a small component kit; agents write screens as fragments using that kit.
- All styling flows from a short block of CSS tokens so a team can rebrand by editing a few lines.
- Output under 1 MB, no network requests, works at 375 px wide.

## Brand Commitments

Neutral by design: the base templates carry no cadre branding beyond a one-line byline. Teams supply their own brand through the tokens.

## Evidence on Hand

Each run's drafts, critiques and synthesis, with which agent wrote what.

## Product Principles

- Answer first; evidence one step down; detail on demand.
- Attribute claims to the agent that made them; never blur dissent into consensus.
- Plain sentences, no filler.

## Accessibility & Inclusion

WCAG AA contrast in both themes, semantic headings and lists, no meaning carried by colour alone (agree and dissent also differ by label), respects reduced motion.
