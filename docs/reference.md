# Reference

Detail behind the README. `cadre <command> --help` and `cadre prime` are the quick versions.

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

Every answer has a word limit. An answer over its limit is sent back once to be shortened, then cut at a sentence, and the cut is noted in the run. Defaults, in words unless they count items:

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

The debate report (`debate.html`) is built in and not templated. A template without `{{share}}` or `{{print}}` still renders; its page has no Share menu or printed footer.

## Sharing

Every default local page (`debate.html`, `doc.html`, `onepager.html`, `mock.html`, `files.html`) embeds Cadre's unified zero-dependency JSON viewer (`viewer/index.html`) with the run's `cadre.json` bundle inlined, and carries a Share menu beside its run badge. Everything in the menu works from the saved file, offline:

- **Copy as Markdown**: the page as Markdown, for a doc, an issue or a chat. It is the same text `cadre show <run> --format md` writes (`debate.md`, `doc.md`, `onepager.md`, `mock.md` or `files.md`), including the panel-movement table for debates and ending with the run, its date, its agents and its link once shared.
- **Download page**: one clean offline HTML file with the bundle inlined and everything local-only stripped (the re-run button/dialog, "Get a link").
- **Save as PDF (Summary)** / **Save as PDF (Full)**: scoped print/PDF export. Summary prints light paper colours respecting currently open or closed disclosures; Full temporarily expands every turn and claim for archival export and restores your UI state afterwards. A mock prints each screen on its own page.
- **Share…**: sends the link (when shared) or Markdown through the system share sheet, where the browser has one.
- **Get a link…**: shows the `cadre share` command, since a saved page can't upload itself.

`cadre share [<run>]` (defaulting to the latest run) uploads the run and prints a live interactive viewer URL. By default it creates a secret GitHub gist with the `gh` CLI containing two files: `<slug>.md` (the gist opens on the Markdown summary) and `cadre.json` (the versioned bundle, stripped of local paths and rerun settings). It returns `https://angusbezzina.github.io/cadre/view/#g=<owner>/<id>`, which loads `cadre.json` directly from `gist.githubusercontent.com` without hitting GitHub's REST API rate limit. Anyone with the link can read a secret gist, and it is not listed or searchable.

Use `--dry-run` to write the files to the run's `share/` folder and inspect their sizes and warnings (when the run could read your files via `--grounded`/`--context`, or when Markdown/`cadre.json` holds something that looks like a key or token) without uploading. Warnings are also printed on upload. The viewer URL and raw `gist_url` are recorded in the run's `shares.json`, and the run's local pages are written again so their Share menu copies the live link and their Markdown ends with it. `cadre share [<run>] --remove` deletes the gist and removes the link from local pages.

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

- stdout is one JSON object. `cadre schema verdict|collab|event|share|bundle` prints its JSON Schema. stderr carries NDJSON progress events (`run_started` names `roster`, `roster_source`, `usable`, `outside_roster`, the collab `mode` and `max_rounds`). For `collab`, stdout JSON includes the merged `content` and `content_file` (`out/content.json`) alongside `files`, `participants`, `checks`, `judges` (never the lead), `fixed`, `rounds_used`, `max_rounds`, `stop_reason` (`passed`, `cap`, `unchanged`, `fix_failed`, `no_rounds`) and `remaining_failures`; `mode` (`fresh`, `edit`, `revise`); `rankings` (each agent's anonymous order of the others' drafts), `standings` (Borda score, checklist passes, rank, and whether the lead fused it) and `overruled` (view, who held it, why); with `--from`, `from` and `edits` (each with `status` `applied`, `rejected`, `conflict` or `failed`, and a `reason`); for a revision, `parent_run` and `feedback`.
- Collab phases in events: `draft` (free text), `critique` (checklist reviews plus a ranking), `synthesis` (the lead's merge, in prose), `convert` (the merge structured into the recipe's schema, skipped when the merge is already valid JSON), `check[.N]` and `fix[.N]`; with `--from`: `propose`, `review`, `decide`.
- Exit codes: 0 ok · 2 usage · 3 no usable agents · 4 quorum lost · 5 tie · 6 timeout · 7 checks failed (artifact written; see `remaining_failures`) · 130 cancelled.
- Each run lives in `~/.local/state/cadre/runs/<id>/` (or under `CADRE_HOME`): `run.json`, `events.ndjson`, `turns/`, `result.json` and `out/`; once shared, `share/` (`<slug>.md` and `cadre.json`) and `shares.json` (each link: `url`, `gist_url`, `owner`, `target`, `id`, `files`, `created`).
- `cadre show <id> --format md|html` writes a run's page again, for a debate or any collab page (doc, one-pager, mock, files, user recipes); `--length` sets a debate's length. Runs made before cadre recorded rankings and overruled views re-render without the "How it was made" section.
- `cadre collab revise <id> "feedback"` makes a new run that reviews and revises a finished collab against the feedback; the old run is only read. It takes `--agents`, `--lead`, `--rounds`, `--format`, `--template`, `--context`, `--grounded`, `--timeout` and `--out`.
- `cadre resume <id>` finishes an interrupted run without repeating finished turns.
- `cadre rerun <id>` runs a debate or collab again with its question or brief, context, folder and settings. Change a debate with `--agents`, `--rounds`, `--judge`, `--length`, `--limit`, `--grounded`/`--ungrounded` or `--timeout`, and a collab with `--agents`, `--lead`, `--mode`, `--substitute`, `--grounded`/`--ungrounded` or `--timeout`. Each page's run badge has a button that builds this command.
- cadre never prompts interactively. Agents run with their tools off in an empty directory; `--grounded` lets them read the current directory, read-only. The exceptions, and the agents with no read-only mode, are listed in [adapters.md](adapters.md).
- A run started by cadre cannot start cadre (`CADRE_DEPTH`).

## Configuration

Built-in presets, then `~/.config/cadre/config.toml` (or the file `CADRE_CONFIG` names), then `./.cadre.toml`, then environment, then flags. `cadre init` writes a starter with the detected roster and judge.
