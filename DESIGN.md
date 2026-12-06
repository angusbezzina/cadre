---
name: cadre
description: The crit wall after the review. One pinned sheet holds the answer; each agent's typeset notes sit beside the points they argued.
colors:
  wall: "oklch(0.86 0.018 150)"
  sheet: "oklch(0.985 0.004 110)"
  ink: "oklch(0.24 0.012 230)"
  ink-soft: "oklch(0.45 0.012 230)"
  rule: "oklch(0.89 0.008 150)"
  agent-1: "oklch(0.52 0.17 265)"
  agent-2: "oklch(0.72 0.15 75)"
  agent-3: "oklch(0.58 0.18 33)"
  agent-4: "oklch(0.57 0.11 165)"
  agent-5: "oklch(0.55 0.15 320)"
  agent-6: "oklch(0.58 0.10 215)"
  app-bg: "oklch(0.99 0.002 260)"
  app-surface: "oklch(0.965 0.004 260)"
  app-fg: "oklch(0.22 0.01 260)"
  app-muted: "oklch(0.50 0.012 260)"
  app-line: "oklch(0.90 0.006 260)"
  app-accent: "oklch(0.50 0.15 275)"
  app-accent-ink: "oklch(0.99 0.004 275)"
  app-ok: "oklch(0.55 0.12 155)"
  app-warn: "oklch(0.70 0.14 75)"
  app-bad: "oklch(0.55 0.18 28)"
typography:
  display:
    fontFamily: "Schibsted Grotesk, -apple-system, BlinkMacSystemFont, Segoe UI, Arial, sans-serif"
    fontSize: "clamp(1.625rem, 1.2rem + 1.6vw, 2.125rem)"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "-0.02em"
  title:
    fontFamily: "Schibsted Grotesk, -apple-system, BlinkMacSystemFont, Segoe UI, Arial, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 750
    lineHeight: 1.3
  body:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 400
    lineHeight: 1.55
  label:
    fontFamily: "Schibsted Grotesk, -apple-system, BlinkMacSystemFont, Segoe UI, Arial, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 700
    letterSpacing: "0.01em"
  note:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica Neue, Arial, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.45
  code:
    fontFamily: "ui-monospace, SF Mono, Menlo, Consolas, monospace"
    fontSize: "0.9em"
  app-heading:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.5rem"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "-0.015em"
  app-body:
    fontFamily: "-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica Neue, Arial, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 400
    lineHeight: 1.45
rounded:
  note: "2px"
  sheet-tab: "3px"
  app: "8px"
  app-card: "12px"
  frame: "10px"
  phone: "52px"
  pill: "999px"
spacing:
  sheet-width: "44rem"
  margin-width: "19rem"
  margin-width-wide: "35rem"
  gutter: "2.5rem"
  pad: "3.25rem"
  pad-narrow: "1.25rem"
  note-pad: "0.7rem 0.9rem 0.8rem"
components:
  sheet:
    backgroundColor: "{colors.sheet}"
    textColor: "{colors.ink}"
    width: "{spacing.sheet-width}"
    padding: "{spacing.pad}"
  note:
    textColor: "{colors.ink}"
    typography: "{typography.note}"
    rounded: "{rounded.note}"
    padding: "{spacing.note-pad}"
  region-heading:
    textColor: "{colors.ink-soft}"
    typography: "{typography.label}"
  answer:
    textColor: "{colors.ink}"
    typography: "{typography.display}"
    width: "26ch"
  agent-chip:
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.note}"
    size: "0.75rem"
  sheet-tab:
    backgroundColor: "{colors.wall}"
    textColor: "{colors.ink-soft}"
    typography: "{typography.label}"
    rounded: "{rounded.sheet-tab}"
    padding: "0.45rem 0.9rem 0.5rem"
  sheet-tab-current:
    backgroundColor: "{colors.sheet}"
    textColor: "{colors.ink}"
  app-button:
    backgroundColor: "{colors.app-bg}"
    textColor: "{colors.app-fg}"
    rounded: "{rounded.app}"
    padding: "0.5rem 0.95rem"
  app-button-primary:
    backgroundColor: "{colors.app-accent}"
    textColor: "{colors.app-accent-ink}"
    rounded: "{rounded.app}"
    padding: "0.5rem 0.95rem"
  app-input:
    backgroundColor: "{colors.app-bg}"
    textColor: "{colors.app-fg}"
    rounded: "{rounded.app}"
    padding: "0.5rem 0.7rem"
  app-card:
    backgroundColor: "{colors.app-bg}"
    textColor: "{colors.app-fg}"
    rounded: "{rounded.app-card}"
    padding: "1rem 1.1rem"
  app-badge:
    backgroundColor: "{colors.app-surface}"
    textColor: "{colors.app-muted}"
    rounded: "{rounded.pill}"
    padding: "0.1rem 0.5rem"
---

# Design System: cadre

## Overview

**Creative North Star: "The Crit Wall"**

Every cadre page is the wall after a design crit. A grey-green pinboard is the ground; one bright paper sheet is pinned to it and holds the answer; the agents' notes are stuck in the margin beside the points they argued. The reader gets the answer on the sheet first, then sees who backed each reason and who dissented, then reads the overruled views in full. The one-pager and the three mock shells (web, desktop, mobile) are one world: on a mock the device frame is what is pinned to the sheet, and the screen tabs are paper tabs on its top edge.

The system is a restylable base plate. Every surface reads a short token block at the top of the file, so a team rebrands by editing those lines; the base templates carry no cadre branding beyond the title strip and a one-line byline. Material is quiet and physical: paper on board, a soft lift under the sheet and notes, a pin on a supporting note, a struck corner on a dissent. Nothing is hand-drawn; the notes are typeset. Light and dark follow the reader's system setting, with the dark wall a deep green-black and the sheet a lifted slate.

It refuses the memo with a TL;DR callout and the dark dashboard of agent avatars.

**Key Characteristics:**
- One sheet, one margin: the answer lives on paper, attribution lives on notes beside it.
- Colour names an agent and nothing else; agents are coloured by participant order.
- Support is pinned; dissent has its corner struck off; both also say so in words.
- Three type sizes on the wall: small, body, big.
- Regions are named literally: Question, Answer, Why, Differing opinions, Next step.
- One self-contained file per page, rebranded from one token block.

## Colors

A muted grey-green board and near-white paper carry near-black ink; six saturated note colours are the only hues on the wall, and the mocked app has its own neutral, cool palette inside the frame.

### Primary
- **Agent Ultramarine** (`agent-1`): the first participant's swatch and note tint.
- **Agent Marigold** (`agent-2`): the second participant.
- **Agent Vermilion** (`agent-3`): the third participant.
- **Agent Pine** (`agent-4`): the fourth participant.
- **Agent Plum** (`agent-5`): the fifth participant.
- **Agent Slate Teal** (`agent-6`): the sixth participant.

Notes are not drawn in the raw agent colour: a note's paper is the agent colour mixed into the sheet at `--note-mix` (26% light, 34% dark), so the text on it stays ink. The pin on a supporting note is the agent colour mixed 70% with ink. Each agent colour is lighter and slightly less chromatic in dark mode; the dark values live in the `prefers-color-scheme: dark` block of each template and in the sidecar.

### Neutral
- **Pinboard Sage** (`wall`): the page ground; the board everything is pinned to.
- **Pinned Paper** (`sheet`): the one sheet, and the base every note colour mixes into.
- **Graphite Ink** (`ink`): all reading text, titles and the answer.
- **Pencil Grey** (`ink-soft`): region headings, the strip's metadata, the byline, idle sheet tabs.
- **Sheet Rule** (`rule`): the hairline between reasons and between differing views on the sheet.

### App palette (inside the mock frame)
- **App Paper** (`app-bg`) and **App Surface** (`app-surface`): the mocked app's background and its recessed panels (sidebar, toolbar chrome, segmented controls).
- **App Ink** (`app-fg`), **App Muted** (`app-muted`), **App Line** (`app-line`): text, secondary text, borders and dividers.
- **App Indigo** (`app-accent`) with **App Accent Ink** (`app-accent-ink`): primary buttons, the current nav item, links, switches, the active tab underline.
- **App OK / Warn / Bad** (`app-ok`, `app-warn`, `app-bad`): badges, banners, the invalid field and the danger button. Always tinted into `app-bg` for fills; the full colour is for borders and the danger button only.

### Named Rules
**The Colour Names the Agent Rule.** On the wall, a hue means a participant. An agent's colour appears only on its swatch in the strip, its name, its notes and their pins. Never use an agent colour for a status, a section, emphasis or decoration.

**The Participant Order Rule.** Colours are assigned by the order participants are listed (`data-agent` 1 to 6), not by which tool or model they are. The same tool can be ultramarine on one page and vermilion on the next.

**The Two Palettes Rule.** The wall tokens style the page; the `app-*` tokens style the mocked product. Neither crosses into the other's territory, so a team can rebrand the wall without repainting the proposed app, and the reverse.

## Typography

**Display Font:** Schibsted Grotesk (inlined, with -apple-system, Segoe UI, Arial fallback)
**Body Font:** the system UI stack (-apple-system, BlinkMacSystemFont, Segoe UI, Helvetica Neue, Arial)
**Label/Mono Font:** ui-monospace, SF Mono, Menlo, Consolas for code and URLs

**Character:** A heavy, slightly condensed grotesk sets the answer, the title, the reason numbers and the region headings; the system face sets everything that is read at length. The pairing reads like a typeset crit sheet: bold where the decision is, plain where the reasoning is.

### Hierarchy
- **Display** (700, `--size-big`, 1.2): the Answer only, at a 26ch measure, balanced. `strong` inside it goes to 800.
- **Title** (750, `--size-body`, 1.3): the page title in the strip.
- **Body** (400, `--size-body`, 1.55): the Question, each reason's point, outcomes, the next step (weight 600). Measure 62ch for the question and next step.
- **Label** (700, `--size-small`, 0.01em): region headings and sheet tabs, in Pencil Grey, sentence case.
- **Note** (400, `--size-small`, 1.45): note text; the author's name in 700, the stance word in a darker shade of the agent colour.
- **App heading / App body** (700 1.5rem / 400 0.9375rem): the mocked app's own ramp, scoped to the frame, with h2 at 1.125rem and h3 at 0.9375rem, both 650.

### Named Rules
**The Three Sizes Rule.** The wall uses exactly three sizes, all tokens: `--size-small`, `--size-body` and `--size-big`. Hierarchy beyond that comes from weight, face and position. The mocked app's ramp is separate and stays inside the frame.

**The Tabular Stamp Rule.** Run times, reason numbers and table figures use tabular numerals, so stamps and counts align.

## Layout

The one-pager is a two-column board: the sheet at `--sheet-width` (44rem), a `--gutter` (2.5rem), and the notes margin at `--margin-width` (19rem). Each reason is one grid row spanning both columns, so a reason's notes start level with its point. Content on the sheet sits inside `--pad` (3.25rem). The board and the strip share one centred max width, so the title strip lines up with the sheet's left edge.

At 90rem and wider the margin grows to 35rem and notes sit two abreast, keeping each reason's row near its point's height. Below 68rem the margin folds onto the sheet: notes move under their point, indented to the point's text, and a differing view's note moves above its outcome. Below 46rem `--pad` drops to 1.25rem and the sheet takes the full width.

The mock board is a frame column and a 19rem notes margin with a 2.5rem gap, inside an 84rem container. The sheet pads the frame by 2rem. Below 64rem the margin moves under the frame as a wrapping row of notes, and a wide web or desktop window scrolls sideways inside the sheet with a one-line hint. Below 40rem the phone frame drops its bezel and fills the width.

Vertical rhythm on the sheet is generous between regions (2 to 3rem) and tight inside a note (0.2rem between head and text).

## Elevation & Depth

Depth is physical and quiet: two layers lift off the wall, the sheet and the notes, and nothing else does. Shadows are tinted green-black to sit on the board, a 1–2px contact shadow plus a long, soft, negatively spread drop. In dark mode the sheet also gets `--sheet-edge`, an inset top highlight and a hairline ring, because a drop shadow alone disappears on a dark wall.

### Shadow Vocabulary
- **Pinned sheet** (`box-shadow: var(--sheet-edge), 0 1px 2px oklch(0.15 0.02 160 / 0.12), 0 22px 44px -26px oklch(0.12 0.02 160 / 0.5)`): the sheet, and the mock's stage.
- **Stuck note** (`box-shadow: 0 1px 1px oklch(0.2 0.02 160 / 0.08), 0 10px 18px -14px oklch(0.2 0.02 160 / 0.5)`): every note. On hover the note rises 1px and the drop deepens to `0 16px 24px -16px`.
- **Pin** (`box-shadow: 0 2px 3px oklch(0.15 0.02 160 / 0.35), 0.15rem 0.35rem 0.3rem -0.1rem oklch(0.15 0.02 160 / 0.25)`): the round pin on a supporting note, with a small highlight gradient.
- **Device frame** (`box-shadow: 0 2px 4px oklch(0.2 0.02 160 / 0.08), 0 24px 48px -28px oklch(0.2 0.02 160 / 0.5)`): the browser and desktop window on the sheet; the phone takes a deeper version.

### Named Rules
**The Two Layers Rule.** Only the sheet and the notes leave the wall. Region headings, reasons and outcomes are flat on the paper and separated by hairline rules, never by cards or panels.

**The No Shadow on Paper Rule.** Printing drops every shadow and the wall colour; the sheet stays and notes avoid page breaks.

## Shapes

Paper has square-ish corners: notes and swatches 2px, sheet tabs 3px on the top corners only, the sheet itself square. The one deliberate silhouette is the dissent's struck corner, a 1rem diagonal cut from the top-right of the note (`clip-path: polygon(0 0, calc(100% - 1rem) 0, 100% 1rem, 100% 100%, 0 100%)`). The one round form on the wall is the pin, a 0.6rem circle centred on a supporting note's top edge.

Inside the frame the mocked app is softer: `--app-radius` (8px) on controls, 12px on cards, pills on badges and the search field, a 10px window, a 52px phone.

## Components

### Notes
The signature component: a typeset sticky note in one agent's colour.
- **Paper:** the agent colour mixed into the sheet at `--note-mix`; ink text; 2px corners; the stuck-note shadow.
- **Head:** the agent's name in bold, then the stance in words: `supports`, `dissents` or `held`.
- **Support:** a pin on the top edge (`.note.supports`).
- **Dissent:** the top-right corner struck off (`.note.dissents`), stance in bold. Differing views use the dissent shape with `held`.
- **Hover:** lifts 1px over 0.35s on `cubic-bezier(0.22, 1, 0.36, 1)`; no motion under reduced motion.
- **Mock notes:** each screen has a pinned state note naming the screen, what it shows and its path or URL in the code face; the closing "About this mock" note is a grey note (`ink-soft` at 12%) without a pin.

### Agent strip
- **Style:** the wall's top strip in `--size-small` Pencil Grey: page title, then one chip per participant (a 0.75rem square swatch, the name in ink at 600, the model, and `lead` for the lead), then the run stamp pushed right in tabular figures.

### Region headings
- **Style:** the label style on the sheet, naming each region literally: Question, Answer, Why, Differing opinions, Next step.

### Reasons and outcomes
- **Reason:** a hairline rule above, the number in the display face at 800 in a 2rem column, the point in body text.
- **Outcome:** a differing view leads with its verdict in bold (`Overruled.`, `Partly adopted.`, `Left open.`) then why.

### Sheet tabs (mock)
- **Style:** paper tabs above the sheet in the label style; idle tabs are the sheet mixed 55% into the wall in Pencil Grey, the current tab is full sheet in ink. Radio inputs drive them, so switching screens needs no script.
- **Focus:** a visible 2px outline offset from the tab.

### Device frames (mock)
- **Web:** traffic lights and a centred address bar on App Surface. **Desktop:** traffic lights and a centred window title. **Mobile:** a 390×844 phone with a 10px bezel, status bar, island and home indicator. The frame is cadre's; agents only write the screen inside it.

### App kit (inside the frame)
A small, contracted vocabulary that agents write screens with. Class names are an API: `.app`, `.bar`, `.split`, `.side`, `.main`, `.row`, `.stack`, `.grid`, `.spacer`, `.divider`; `.navbar`, `.tabbar`; `.nav`, `.tabs`/`.tab`, `.crumbs`; `.muted`, `.small`, `.num`, `.kbd`; `.btn` (`.primary`, `.danger`, `.ghost`, `.sm`), `.field` (`.invalid`, `.hint`, `.error-text`), `.check`, `input.switch`, `.seg`, `.search`; `.card`, `.list`/`.item` (`.lead`, `.body`, `.trail`), `.table`, `.badge` (`.ok`, `.warn`, `.bad`), `.avatar`, `.icon`, `.menu`; `.empty`, `.banner` (`.ok`, `.warn`, `.bad`), `.toast`, `.skeleton`, `.spinner`. `.on` marks the current item in any navigation.
- **Buttons:** 8px corners, 600 weight, a hairline border; primary fills with App Indigo; hover shifts the fill over 0.2s.
- **Inputs:** App Paper with an App Line border; focus is a 2px App Indigo ring at 45% plus an accent border.
- **Cards:** App Paper, a hairline border, 12px corners, no shadow.
- **Badges and banners:** status colour tinted into App Paper, text a darker mix of the same status.

## Do's and Don'ts

### Do:
- **Do** put the answer on the sheet in the display style and keep every attributed claim on a note in the margin.
- **Do** colour a note, swatch or pin only with its agent's colour, assigned by participant order through `data-agent`.
- **Do** say the stance in words on every note (`supports`, `dissents`, `held`) so the pin and the struck corner are never the only signal.
- **Do** keep the wall to the three size tokens and the region names Question, Answer, Why, Differing opinions, Next step.
- **Do** style every surface from the token block at the top of the file, so a team rebrands by editing those lines.
- **Do** write mock screens with the kit classes and `app-*` tokens only; the frame, tabs, colours and fonts are the template's.
- **Do** keep both themes at WCAG AA, with dark values set in the `prefers-color-scheme: dark` block.

### Don't:
- **Don't** use an agent colour for status, emphasis, a section or decoration.
- **Don't** blur dissent into consensus: a dissent keeps its own note and corner, and an overruled view is shown in full beside why it lost.
- **Don't** add a TL;DR callout, a summary card or a dark dashboard of agent avatars.
- **Don't** draw notes by hand or use handwriting faces; notes are typeset.
- **Don't** lift anything off the wall but the sheet and the notes.
- **Don't** fetch anything: fonts are inlined, icons are inline SVG, and the file opens offline.

## Unified Interactive Viewer (One Viewer, Two Shells)

All default HTML outputs (`debate.html`, `onepager.html`, `mock.html`) and the hosted static viewer at `https://angusbezzina.github.io/cadre/view/` share a single zero-dependency viewer (`viewer/index.html`) driven by a versioned `cadre.json` bundle:

- **Offline local shell:** Local HTML files inline `<script type="application/json" id="cadre-bundle">` (and local-only rerun metadata marked `data-local`), staying self-contained under 1 MB with zero external network requests. Custom `--template FILE` / `templates_dir` slot templates remain supported for team rebranding of `onepager` and `mock`.
- **Hosted Gist shell:** `cadre share` uploads `<slug>.md` + `cadre.json` to a secret GitHub Gist and links to `/cadre/view/#g=<owner>/<id>`, fetching raw `cadre.json` from `gist.githubusercontent.com` with zero API rate-limit issues.
- **Interactive Debate Views:**
  - **Stance-Shift Strip:** Directly below the Decision, one row per participant showing agent icon, letter badge, score, and explicit text stance arc (`Held`, `Revised ← B`, `Conceded ← B, C`, `Opened`, `Dropped`) so panel movement is visible at a glance without relying on colour alone.
  - **Verdict / Compare Agents switcher (`#view=verdict|compare`):** Toggles between the brief-first Verdict view (with on-demand Transcript & Judge Ballots) and side-by-side responsive agent columns per round (collapsing cleanly at 375 px).
  - **Agent Spotlight (`#agent=<label>`):** Clicking any agent chip, stance row, or score row spotlights that participant's arguments, counterarguments, perspectives, and turns across the page while dimming others; `Escape` or clicking again clears it.
- **Sandboxed Mock Viewports:** Mock screen fragments render inside `<iframe sandbox="" srcdoc="...">` containing only the `app-*` CSS kit, keeping the outer shell, tabs, and viewer origin completely isolated from untrusted markup.
- **Scoped PDF Print:** `Save as PDF (Summary)` prints light paper colours respecting open/closed disclosures, while `Save as PDF (Full)` temporarily expands all turns and claims for archival export and restores UI state on `afterprint`.
