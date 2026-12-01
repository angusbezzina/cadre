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

- One-pager: `{{title}}`, `{{question}}`, `{{full_question}}` (the brief behind a disclosure; empty outside a run), `{{answer}}`, `{{outcome}}` (how the differing views came out and who wrote the answer), `{{agents}}`, `{{date}}`, `{{stamp}}` (plain text), `{{badge}}` (the run badge), `{{rerun}}` (the re-run dialog the badge's button opens; put it near the end of `<body>`), `{{share}}` (the Share menu; put it beside the badge), `{{print}}` (in `<head>`: the PDF's file name and the printed footer), `{{byline}}`, `{{content}}` (every section), or `{{section:why}}`, `{{section:differing}}` and `{{section:next}}` one at a time. A template needs `{{content}}`, `{{answer}}` or a `{{section:...}}` slot.
- Mock: `{{title}}`, `{{shell}}`, `{{tabs}}`, `{{screens}}`, `{{paths}}`, `{{states}}`, `{{notes}}`, `{{agents}}`, `{{date}}`, `{{stamp}}`, `{{badge}}`, `{{rerun}}`, `{{share}}`, `{{print}}`, `{{avatars}}` (who made it, as avatars), `{{byline}}`. Keep the kit's class names (listed in `src/recipes/mock.rs`): the agents write screens against them.

The debate report (`debate.html`) is built in and not templated. A template without `{{share}}` or `{{print}}` still renders; its page has no Share menu or printed footer.

## Sharing

Every page (`debate.html`, `onepager.html`, `mock.html`) has a Share menu beside its run badge. Everything in it works from the saved file, offline:

- **Copy as Markdown**: the page as Markdown, for a doc, an issue or a chat. It is the same text `cadre show <run> --format md` writes (`debate.md`, `onepager.md` or `mock.md`), and it ends with the run, its date and its agents.
- **Download page**: one clean HTML file without what only works on your machine (the re-run button, "Get a link").
- **Save as PDF**: the print dialog. Printed, a page is light whatever the theme, opens every disclosure, puts the run and page number in the footer, and takes its title as the PDF's name. A mock prints each screen on a sheet of its own.
- **Share…**: the Markdown, through the system share sheet, where the browser has one.
- **Get a link…**: shows the `cadre share` command, since a saved page can't upload itself.

`cadre share <run>` uploads the page and prints a link. By default it makes a secret GitHub gist with the `gh` CLI: the Markdown (the gist opens on it) and the HTML as a file to download, since GitHub does not render HTML. Anyone with the link can read a secret gist, and it is not listed or searchable. Before it uploads, it lists the files and their sizes, warns when the run could read your files (`--grounded`, `--context`) or the page holds something that looks like a key or token, and asks. `--dry-run` writes the files to the run's `share/` folder and uploads nothing; `--yes` uploads without asking (needed with `--json`). The link is recorded in the run's `shares.json`, and the run's pages are written again so their Share menu copies it and their Markdown ends with it. `cadre share <run> --remove` takes the newest link down.

To upload somewhere else, set a command in the config. It is run with `sh -c`, `{md}`, `{html}`, `{title}` and `{run}` are replaced (quoted), and the last URL it prints is the link:

```toml
[share]
command = "scp {html} me@host:/srv/www/{run}.html && echo https://host.example/{run}.html"
remove_command = "ssh me@host rm /srv/www/{run}.html"   # {url} and {run}
```

## The machine contract

With `--json`:

- stdout is one JSON object. `cadre schema verdict|collab|event|share` prints its JSON Schema. stderr carries NDJSON progress events.
- Exit codes: 0 ok · 2 usage · 3 no usable agents · 4 quorum lost · 5 tie · 6 timeout · 130 cancelled.
- Each run lives in `~/.local/state/cadre/runs/<id>/` (or under `CADRE_HOME`): `run.json`, `events.ndjson`, `turns/`, `result.json` and `out/`; once shared, `share/` (the uploaded files) and `shares.json` (each link: `url`, `target`, `id`, `files`, `created`).
- `cadre show <id> --format md|html` writes a run's page again, for a debate, one-pager or mock; `--length` sets a debate's length.
- `cadre resume <id>` finishes an interrupted run without repeating finished turns.
- `cadre rerun <id>` runs a debate or collab again with its question or brief, context, folder and settings. Change a debate with `--agents`, `--rounds`, `--judge`, `--length`, `--limit`, `--grounded`/`--ungrounded` or `--timeout`, and a collab with `--agents`, `--lead`, `--grounded`/`--ungrounded` or `--timeout`. Each page's run badge has a button that builds this command.
- cadre never prompts, except `cadre share` on a terminal, which asks before it uploads (with `--json` it needs `--yes`). Agents run with their tools off in an empty directory; `--grounded` lets them read the current directory, read-only. The exceptions, and the agents with no read-only mode, are listed in [adapters.md](adapters.md).
- A run started by cadre cannot start cadre (`CADRE_DEPTH`).

## Configuration

Built-in presets, then `~/.config/cadre/config.toml` (or the file `CADRE_CONFIG` names), then `./.cadre.toml`, then environment, then flags. `cadre init` writes a starter with the detected roster and judge.
