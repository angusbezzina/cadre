# Recipes

A recipe is a kind of output that the agents collaborate on. cadre ships five built-in recipes, and you can add your own as a folder without writing any code.

| Recipe | What it makes |
| --- | --- |
| `doc` | Any finished document: a README, RFC, email, release notes or post. This is the default, so `cadre collab "<brief>"` makes a doc. |
| `onepager` | A decision memo, or finished one-page copy. |
| `mock` | A self-contained HTML UI mock. |
| `epic` | A beads epic, with its tasks and dependencies. |
| `files` | A set of files written under `--out`. |

`cadre recipes` lists them, including your own (`--json` for scripts).

## How a recipe runs

Every recipe goes through the same stages:

1. **Draft.** Every agent writes blind, in plain prose. The recipe's guidance and the brief are the only things it sees.
2. **Critique and rank.** Each agent reviews the other agents' drafts against the recipe's checklist. The drafts are anonymous, shown under letters and in a shuffled order. Each agent then ranks them from best to worst, and cadre adds up the rankings (a Borda count) into the run's `standings`.
3. **Fuse.** The lead merges the top three drafts (both drafts when there are only two). It records where each part came from and which views it overruled, with the reason for each. A conversion step then turns the merge into the recipe's structure; cadre skips this step when the merge is already valid.
4. **Check.** The agents other than the lead judge the result against the checklist, and cadre runs its own checks (required sections, word limits, safe paths, and offline HTML).
5. **Fix.** If any check fails, the lead fixes the result. The default is one fix round; set another number with `--rounds N` or `collab_rounds` in config, from 0 to 3. Fix rounds stop as soon as the checks pass or a fix changes nothing.

**Edit mode.** `--from FILE` (repeatable) replaces stages 1–3 with edits:

- Each agent proposes targeted search/replace edits to the file.
- The agents vote on each other's edits, and the lead decides which edits to accept.
- cadre applies the accepted edits to a copy of the file. Text that no edit touches stays byte for byte.
- An edit that overlaps an edit already applied is a conflict. An edit whose text is not in the file fails to apply. The run reports both kinds.
- The source file is never changed. An `--out` that would overwrite it is refused.

`doc`, `files` and your own recipes support `--from`.

**Revising.** `cadre collab revise <run> "<feedback>"` reviews and revises a finished run against your feedback. The revision is a new run, linked to the old one by `parent_run`. The old run stays as it was.

## Your own recipe

A recipe is a folder whose name is the recipe's name. cadre looks for it in two places:

- `~/.config/cadre/recipes/<name>/`, your recipes, available everywhere;
- `./.cadre/recipes/<name>/`, the project's recipes, which can be checked in. A project recipe overrides a recipe of yours that has the same name.

`cadre recipes export <name>` starts one in `./.cadre/recipes/<name>/` (or under `--dir`). It writes a commented `recipe.toml` and a `template.html` copied from the one-pager. Run the recipe with `cadre collab <name> "<brief>"`.

`recipe.toml` takes only these keys. An unknown key is an error, so a typo does not go unnoticed:

| Key | Meaning |
| --- | --- |
| `describe` | What it makes, as a noun phrase ("release notes for one version"). Required. |
| `guidance` | How to write it. cadre adds the general document rules after this text, so say only what is particular to this kind of document. Required. |
| `checks` | What the reviewers judge the result by, one sentence each. Defaults to the `doc` recipe's checklist. |
| `sections` | Section headings the result must have, in order. cadre checks them itself. |
| `max_words`, `section_max_words`, `title_max_words` | Word limits that cadre checks itself. |
| `template` | An HTML template in the folder, used in place of the built-in page. It takes the one-pager template's slots, including `{{process}}`. |

Example:

```toml
describe = "release notes for one version"
guidance = '''
Lead with what users will notice. Group changes under the headings below.
Name breaking changes first, each with what to do about it.
'''
checks = [
  "Every breaking change says what the reader must do.",
  "Nothing in it is internal-only jargon.",
]
sections = ["Breaking changes", "New", "Fixed"]
max_words = 600
```

The output is a document, the same as `doc`: a headline, sections in the order given, notes, and any views the agents differed on. It is rendered as `<name>.html`, or `<name>.md` with `--format md`. Each run stores the recipe's definition in its `run.json`. `cadre show`, `cadre share` and `cadre collab revise` read that stored copy, so a run still renders after the recipe's folder is edited or deleted.

These names are reserved and cannot be used for a recipe: `doc`, `onepager`, `spike`, `mock`, `epic`, `files` and `revise`.

## What each page shows

Every page made by a collab has a **How it was made** section, which appears in its Markdown too:

- the ranking: each draft's score, and which drafts the lead merged;
- where each part of the result came from;
- the views the lead overruled, and why;
- in edit mode, every edit and what happened to it;
- how many fix rounds ran, and why they stopped.

Runs made before v0.8.0 have none of this, and their pages leave the section out.
