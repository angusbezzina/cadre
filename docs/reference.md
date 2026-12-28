# Reference

Detail behind the README. `cadre <command> --help` and `cadre prime` are the quick versions.

## Critique

Use `cadre critique` for feedback on existing work. Use `debate` to decide a question or `collab` to create or edit an artifact. Critique leaves the subject unchanged.

```sh
cadre critique "Offer a free trial before asking for a credit card."
cadre critique - < idea.txt
cadre critique "Test feasibility" --type proposal --from proposal.md --from budget.md
cadre critique "Assess the signup flow" --type product --from flow.md --context research.md
git diff main | cadre critique "Find regressions" --type code --from -
cadre critique "Review the collaboration engine" --grounded
# After a finished debate or collaboration
cadre critique "What evidence is missing?" --run last
```

### What reviewers receive

| Input | Scope |
| --- | --- |
| A positional brief, `-` or piped text | The work itself. With `--from` or `--run`, the optional brief instead tells reviewers what to focus on. Omit it for a general review. |
| `--from FILE` | A primary source. Repeat for multiple files. Use `--from -` for stdin. Stdin can supply the subject or the focus once. |
| `--run ID` | The saved content of a finished collaboration or the decision and reasoning from a debate. Use an unambiguous prefix or `last`. Cadre resolves the source run before creating the critique and records its ID in `source_run`. Choose either `--run` or `--from`. |
| `--context FILE` | Supporting material. Repeat for multiple files. |
| `--grounded` | Allows access to the live working directory where the adapter supports it. See [adapter limitations](adapters.md). |

The entire roster receives the supplied material. Each UTF-8 source or context file is limited to its first 100,000 bytes, ending on a character boundary. Check `coverage` for truncation, missing reviewers and limits on access. `--run` extracts saved text, including file contents or mock screen markup. It does not execute files, interact with a live UI or inherit the old run's directory access, transcript or private context.

The focus takes precedence over the criteria. `--type auto` uses subject names and text, falling back to `general` for ambiguous material. Force a type to choose the criteria directly.

| Type | Criteria |
| --- | --- |
| `proposal` | Assumptions, feasibility, evidence, risks and alternatives |
| `product` | Value, differentiation, usability, adoption and viability |
| `code` | Correctness, reliability, maintainability, performance and test coverage |
| `general` | Strengths, blind spots, consistency and improvements |

### Reviewing and checking

At least two agents must return usable independent reviews. Choose the roster with `--agents` and set the per-turn timeout with `--timeout SECS`. In each challenge round peers respond to anonymous findings and authors defend, revise or withdraw them. `--rounds` accepts 0–3, defaults to 1 and stops early when nothing remains open.

The lead (`--lead`, default first in the roster) combines related issues and prioritises them by impact. Another reviewer can take over if the requested lead is unavailable. Cadre derives agreement from recorded positions, counting each reviewer at most once per takeaway. Evidence sets confidence. A critical issue can be supported by only one person.

Cadre checks the finding IDs, evidence and action links. Reviewers other than the actual lead check the report for consistency, priority, clarity, coverage and practical changes. This happens even with zero challenge rounds. The lead gets one corrective attempt, followed by a fresh check if the report changed. An unavailable judge cannot count as a pass. Critical findings and unresolved disagreements can appear in a successful review. Exit `7` means the report was saved with outstanding quality failures.

### Reading a critique

The default HTML report opens with the first recommended change and why it matters. Each numbered issue keeps its fix, consequences, verification and caveats together. Open **Evidence and review history** to trace it to individual findings and responses. On longer reports, use the issue index to jump between problems. The report also includes strengths, open decisions and sequenced next steps.

The support count covers the current version. A reviewer who commented before the author revised a finding may support the original without having confirmed the revision. The report distinguishes these earlier responses and suggested refinements from objections.

Use `cadre show ID --format html --out DIR` to give a saved review the new layout without calling the agents again. The viewer uses the existing assessment and linked actions when a review predates the dedicated opening and headlines. Reformatting preserves any unresolved report checks.

Empty sections are omitted. `--length short` highlights the highest priorities and caveats. `--length full` includes the review history and checks. All lengths keep coverage gaps and failed checks visible. The configured `length` applies unless overridden. JSON always carries the complete result.

Use `--out DIR` to copy the offline `critique.html` report, or `--format md` for `critique.md`. Use `cadre runs` to find an ID, `cadre show last --length full --format md` to re-render without any model calls and `cadre resume ID` to finish an interrupted run. `cadre rerun ID` starts a new review of the saved snapshot. It accepts `--agents`, `--lead`, `--rounds`, `--length`, `--timeout`, `--grounded` and `--ungrounded`. Grounded access still uses the live directory.

Inspect `cadre schema critique` for the full JSON contract. For example, this extracts a review and its caveats for a calling program.

```sh
cadre show last --json | jq '{review_type, criteria, report, coverage, remaining_failures, files}'
```

Read `report.recommendation` and `report.rationale` for the first change, then `report.assessment` for the overall evaluation. Older runs may omit those opening fields and `report.takeaways[].headline`. Match each `report.actions[].takeaway` to `report.takeaways[].id`, then follow its `findings` IDs to the original observations, evidence and responses in the top-level `findings`. `report.dispositions` explains what happened to every finding. `rounds_used` and `stop_reason` describe peer exchange. `judges`, `checks`, `revisions`, `check_stop_reason` and `remaining_failures` describe report quality.

## The judge

`--judge`, else the configured `judge`, else your most-used agent (ranked from session file dates, metadata only; see `cadre agents rank`), else the first agent in the roster. When the judge also debated, the result says so, since models favour their own arguments. `--judge panel` has every participant judge and drops the scores each gives itself.

The judge reads an anonymised transcript and scores each participant on evidence, logic, the objection handled and practicality, 0 to 10 each.

## Length

`--length` sets how much the terminal and `debate.html` show. The JSON always holds everything.

| `--length` | Shows |
| --- | --- |
| `short` | The decision and its paragraph, the three strongest arguments and the top counterargument. |
| `page` (default) | Every argument and counterargument, the scores and who judged. |
| `full` | The page, then what was conceded, the judges' reasons and every turn. |

`cadre show <run> --length full` re-renders a finished run with no new calls. Set a default with `length = "short"` in the config.

## Limits

Every debate answer has a word limit. An answer over its limit is sent back once to be shortened, then cut at a sentence, and the cut is noted in the run. Defaults, in words unless they count items:

| Limit | Default | Limit | Default |
| --- | --- | --- | --- |
| `question_summary` | 15 | `counterargument` | 30 |
| `decision` (one sentence) | 25 | `position` | 60 |
| `detail` (its paragraph) | 60 | `claims` (items) | 4 |
| `arguments` (items) | 5 | `claim` | 40 |
| `argument` | 30 | `response` | 80 |
| `counterarguments` (items) | 3 | `reason` (each score's) | 30 |

Change them in a `[limits]` table in the config, or for one run with `--limit decision=60,claims=3`. `0` turns a limit off. A link's target doesn't count, so file citations cost only their label.

## Templates

The one-pager and mock render into HTML templates with every colour, font and size in a block of tokens at the top. To restyle them:

```
cadre templates export ~/cadre-templates
# edit the tokens, then in ~/.config/cadre/config.toml:
templates_dir = "~/cadre-templates"
```

`--template FILE` uses one file for one run, and `cadre show <run> --template FILE` re-renders a finished run. Slots:

- One-pager, doc and user recipes: `{{process}}` (how it was made: ranking, sources, overruled views, edits; empty for older runs), `{{title}}`, `{{question}}`, `{{full_question}}` (the brief behind a disclosure; empty outside a run), `{{answer}}`, `{{outcome}}` (how the differing views came out and who wrote the answer), `{{agents}}`, `{{date}}`, `{{stamp}}` (plain text), `{{badge}}` (the run badge), `{{rerun}}` (the re-run dialog the badge's button opens; put it near the end of `<body>`), `{{share}}` (the Share menu; put it beside the badge), `{{print}}` (in `<head>`: the PDF's file name and the printed footer), `{{byline}}`, `{{content}}` (every section), or `{{section:why}}`, `{{section:differing}}` and `{{section:next}}` one at a time. A template needs `{{content}}`, `{{answer}}` or a `{{section:...}}` slot.
- Mock: `{{title}}`, `{{shell}}`, `{{tabs}}`, `{{screens}}`, `{{paths}}`, `{{states}}`, `{{notes}}`, `{{agents}}`, `{{date}}`, `{{stamp}}`, `{{badge}}`, `{{rerun}}`, `{{share}}`, `{{print}}`, `{{avatars}}` (who made it, as avatars), `{{byline}}`, `{{process}}`. Keep the kit's class names (listed in `src/recipes/mock.rs`): the agents write screens against them.

Debate and critique use the built-in viewer. A custom template without `{{share}}` or `{{print}}` still renders, though its page has no Share menu or printed footer.

## Sharing

Every default local page (`debate.html`, `critique.html`, `doc.html`, `onepager.html`, `mock.html`, `files.html`) embeds Cadre's zero-dependency JSON viewer (`viewer/index.html`) with the run's `cadre.json` bundle inlined. The Share menu beside its run badge works offline.

- **Copy as Markdown** copies the page for a doc, issue or chat. `cadre show <run> --format md` writes the same format (`debate.md`, `critique.md`, `doc.md`, `onepager.md`, `mock.md` or `files.md`), including the panel-movement table for debates.
- **Download page**: one clean offline HTML file with the bundle inlined and everything local-only stripped (the re-run button/dialog, "Get a link").
- **Save as PDF (Summary)** / **Save as PDF (Full)**: scoped print/PDF export. Summary prints light paper colours respecting currently open or closed disclosures; Full temporarily expands every turn and claim for archival export and restores your UI state afterwards. A mock prints each screen on its own page.
- **Share…**: sends the link (when shared) or Markdown through the system share sheet, where the browser has one.
- **Get a link…**: shows the `cadre share` command, since a saved page can't upload itself.

`cadre share [<run>]` (defaulting to the latest run) uploads the run and prints a live interactive viewer URL. By default it creates a secret GitHub gist with the `gh` CLI containing two files: `<slug>.md` (the gist opens on the Markdown summary) and `cadre.json` (the versioned bundle, stripped of local paths and rerun settings). It returns `https://angusbezzina.github.io/cadre/view/#g=<owner>/<id>`, which loads `cadre.json` directly from `gist.githubusercontent.com` without hitting GitHub's REST API rate limit. Anyone with the link can read a secret gist, and it is not listed or searchable.

Use `--dry-run` to write the files to the run's `share/` folder and inspect their sizes and warnings (when the run could read your files via `--grounded`/`--context`, or when Markdown/`cadre.json` holds something that looks like a key or token) without uploading. Warnings are also printed on upload. The viewer URL and raw `gist_url` are recorded in the run's `shares.json`, and the run's local pages are written again so their Share menu copies the live link and their Markdown ends with it. `cadre share [<run>] --remove` deletes the gist and removes the link from local pages.

For a critique, preview both files with `cadre share last --dry-run` before publishing. Exports omit private source snapshots and local rerun settings. Review history and quoted evidence may still contain sensitive text, even when the page opens with a short summary.

To point gist links at your own hosted viewer (or set `""` to return the raw GitHub gist URL directly), configure `[share] viewer_url`:

```toml
[share]
viewer_url = "https://viewer.example/cadre/"
```

To upload somewhere else instead of GitHub Gist, set `[share] command` in the config. It is run with `sh -c`, `{md}`, `{json}` (`cadre.json`), `{html}` (clean offline HTML, written when referenced), `{title}` and `{run}` are replaced (quoted), and the last URL it prints is the link:

```toml
[share]
command = "scp {html} me@host:/srv/www/{run}.html && echo https://host.example/{run}.html"
remove_command = "ssh me@host rm /srv/www/{run}.html"   # {url} and {run}
```

## The machine contract

With `--json`:

- stdout is one JSON object. `cadre schema verdict|critique|collab|event|share|bundle` prints its JSON Schema. stderr carries NDJSON progress events with the run kind in `run_started`. For `collab`, stdout JSON includes the merged `content` and `content_file` (`out/content.json`) alongside `files`, `participants`, `checks`, `judges` (never the lead), `fixed`, `rounds_used`, `max_rounds`, `stop_reason` (`passed`, `cap`, `unchanged`, `fix_failed`, `no_rounds`) and `remaining_failures`; `mode` (`fresh`, `edit`, `revise`); `rankings` (each agent's anonymous order of the others' drafts), `standings` (Borda score, checklist passes, rank, and whether the lead fused it) and `overruled` (view, who held it, why); with `--from`, `from` and `edits` (each with `status` `applied`, `rejected`, `conflict` or `failed`, and a `reason`); for a revision, `parent_run` and `feedback`.
- For [critique](#critique), `run_started` includes `roster`, `roster_source`, `lead`, `review_type`, `source_run` and `max_rounds`. The phases are `review`, paired `challenge.N` and `defence.N`, `synthesis`, `check`, and, when needed, `fix` and `check.2`.
- Collab phases in events: `draft` (free text), `critique` (checklist reviews plus a ranking), `synthesis` (the lead's merge, in prose), `convert` (the merge structured into the recipe's schema, skipped when the merge is already valid JSON), `check[.N]` and `fix[.N]`; with `--from`: `propose`, `review`, `decide`.
- Exit codes: 0 ok · 2 usage · 3 too few usable agents · 4 quorum lost · 5 tie · 6 timeout · 7 collab or critique checks failed (output saved with `remaining_failures`) · 130 cancelled.
- Each run lives in `~/.local/state/cadre/runs/<id>/` (or under `CADRE_HOME`): `run.json`, `events.ndjson`, `turns/`, `result.json` and `out/`; once shared, `share/` (`<slug>.md` and `cadre.json`) and `shares.json` (each link: `url`, `gist_url`, `owner`, `target`, `id`, `files`, `created`).
- `cadre show <id> --format md|html` writes a run's page again, for a debate, critique or any collab page (doc, one-pager, mock, files, user recipes); `--length` sets the length of a debate or critique. Runs made before cadre recorded rankings and overruled views re-render without the "How it was made" section.
- `cadre collab revise <id> "feedback"` makes a new run that reviews and revises a finished collab against the feedback; the old run is only read. It takes `--agents`, `--lead`, `--rounds`, `--format`, `--template`, `--context`, `--grounded`, `--timeout` and `--out`.
- `cadre resume <id>` finishes an interrupted run without repeating finished turns.
- `cadre rerun <id>` runs a [critique](#reading-a-critique), debate or collab again with its question or brief, context, folder and settings. Change a debate with `--agents`, `--rounds`, `--judge`, `--length`, `--limit`, `--grounded`/`--ungrounded` or `--timeout`, and a collab with `--agents`, `--lead`, `--mode`, `--substitute`, `--grounded`/`--ungrounded` or `--timeout`. Each page's run badge has a button that builds this command.
- cadre never prompts interactively. Agents run with their tools off in an empty directory; `--grounded` lets them read the current directory, read-only. The exceptions, and the agents with no read-only mode, are listed in [adapters.md](adapters.md).
- A run started by cadre cannot start cadre (`CADRE_DEPTH`).

## Configuration

Built-in presets, then `~/.config/cadre/config.toml` (or the file `CADRE_CONFIG` names), then `./.cadre.toml`, then environment, then flags. `cadre init` writes a starter with the detected roster and judge.
