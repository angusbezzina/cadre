//! A mock UI: the agents write each screen as an HTML fragment using the kit's
//! classes; cadre puts the screens in a frame (a browser window, a desktop
//! window or a phone) with tabs between them, as one self-contained file.

use super::{EmitOpts, Recipe, Who};
use crate::schema::{arr, en, obj, s};
use crate::util::{html_escape, inline_html};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const TEMPLATE: &str = include_str!("../../templates/mock.html");

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Mock {
    pub title: String,
    pub shell: Shell,
    #[serde(default)]
    pub notes: String,
    pub screens: Vec<Screen>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    Web,
    Desktop,
    Mobile,
}

impl Shell {
    fn as_str(self) -> &'static str {
        match self {
            Shell::Web => "web",
            Shell::Desktop => "desktop",
            Shell::Mobile => "mobile",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub state: String,
    #[serde(default)]
    pub path: String,
    pub html: String,
}

pub struct MockRecipe;

const MAX_SCREENS: usize = 12;
const MAX_BYTES: usize = 1_000_000;

const GUIDANCE: &str = "Content rules:
- shell: web (a web app in a browser), desktop (a native desktop app window) or mobile (a phone app). Use the one the brief names; otherwise pick the one the product is.
- screens: one to twelve, each a screen or state the brief asks for (include the empty, error and loading states it implies). name is two or three words for the tab; state is one sentence saying what the screen shows and what the reviewer should notice; path is the URL path for web (e.g. /billing), the window title for desktop, empty for mobile.
- html: the screen's body as an HTML fragment. No <html>, <head>, <body>, <style>, <script> or <link>, no on* attributes, and nothing fetched from the network (draw icons as inline <svg>). Build it from the kit classes below; a style attribute is allowed for one-off sizes only. The frame, tabs, colours and fonts are cadre's.
- Kit, layout: .app (the screen's root; fills the frame), .bar (top toolbar row), .split (sidebar plus main; put .side then .main inside), .side (navigation column), .main (padded content area), .row (horizontal, centred, gap), .stack (vertical, gap), .grid (responsive columns), .spacer (pushes the rest of a row to the end), .divider.
- Kit, mobile: .navbar (top title bar; .back for a back link, h1 inside), .tabbar (bottom tab bar of <a> with .on on the current one).
- Kit, navigation: .nav (vertical links, .on marks the current), .tabs with .tab children (.on marks the current), .crumbs.
- Kit, text: h1, h2, h3, p, .muted, .small, .num (tabular figures), .kbd.
- Kit, controls: .btn (add .primary, .danger, .ghost or .sm), .field (a <label class=field><span>Label</span><input>…<small class=hint>…</small></label>; add .invalid and a <small class=error-text>), input, select, textarea, .check (a label wrapping a checkbox), input.switch (a checkbox drawn as a switch), .seg (segmented control: buttons, .on on the current), .search (an input with a search look).
- Kit, content: .card, .list (a <ul> of li.item; inside an item use .lead for an avatar or icon, .body for text, .trail for trailing meta or actions), table.table, .badge (add .ok, .warn or .bad), .avatar (initials), .icon (an inline <svg> sized to the text), .menu (a dropdown list of buttons).
- Kit, states: .empty (an empty state: .icon, h3, p, then an action), .banner (add .ok, .warn or .bad), .toast, .skeleton (a grey loading bar; set its width), .spinner.
- Realistic content: real names, numbers and copy for the product, never lorem ipsum or placeholder labels.
- title: a name of two to four words. notes: one or two sentences on what the mock shows and what it leaves out.";

/// What a screen fragment must not carry, one sentence per problem.
fn fragment_problems(html: &str) -> Vec<String> {
    let lower = html.to_lowercase();
    let mut f = Vec::new();
    for (tag, what) in [
        ("<html", "<html>"),
        ("<head", "<head>"),
        ("<body", "<body>"),
        ("<style", "a <style> block"),
        ("<script", "a <script>"),
        ("<link", "a <link>"),
        ("<iframe", "an <iframe>"),
    ] {
        if lower.contains(tag) {
            f.push(format!("contains {what}; send the screen's markup only"));
        }
    }
    if has_event_handler(&lower) {
        f.push("has an on* event attribute; screens carry no script".into());
    }
    let refs = crate::share::external_refs(html);
    if !refs.is_empty() {
        f.push(format!(
            "fetches from the network ({}); draw it inline",
            refs.join("; ")
        ));
    }
    if lower.contains("lorem ipsum") {
        f.push("contains lorem ipsum; use realistic content".into());
    }
    f
}

fn has_event_handler(lower: &str) -> bool {
    let b = lower.as_bytes();
    let mut i = 0;
    while let Some(at) = lower[i..].find(" on") {
        let start = i + at + 3;
        let mut j = start;
        while j < b.len() && b[j].is_ascii_lowercase() {
            j += 1;
        }
        let k = lower[j..].trim_start();
        if j > start && k.starts_with('=') && lower[..start].rfind('<') > lower[..start].rfind('>')
        {
            return true;
        }
        i = start;
    }
    false
}

impl Recipe for MockRecipe {
    fn name(&self) -> &'static str {
        "mock"
    }
    fn describe(&self) -> &'static str {
        "a mock UI: screens of a web, desktop or mobile app"
    }
    fn guidance(&self) -> &'static str {
        GUIDANCE
    }
    fn schema(&self) -> Value {
        obj(vec![
            ("title", s()),
            ("shell", en(&["web", "desktop", "mobile"])),
            ("notes", s()),
            (
                "screens",
                arr(obj(vec![
                    ("name", s()),
                    ("state", s()),
                    ("path", s()),
                    ("html", s()),
                ])),
            ),
        ])
    }
    fn validate(&self, v: &Value) -> Result<Value, String> {
        let m: Mock = crate::structured::typed(v)?;
        serde_json::to_value(m).map_err(|e| e.to_string())
    }
    fn machine_checks(&self, v: &Value) -> Vec<String> {
        let Ok(m) = serde_json::from_value::<Mock>(v.clone()) else {
            return vec!["the content does not match the mock schema".into()];
        };
        let mut f = Vec::new();
        let n = m.screens.len();
        if !(1..=MAX_SCREENS).contains(&n) {
            f.push(format!("there are {n} screens; give one to {MAX_SCREENS}"));
        }
        let total: usize = m.screens.iter().map(|s| s.html.len()).sum();
        if total > MAX_BYTES {
            f.push(format!(
                "the screens total {total} bytes; keep them under {MAX_BYTES}"
            ));
        }
        for (i, s) in m.screens.iter().enumerate() {
            let label = if s.name.trim().is_empty() {
                format!("screen {}", i + 1)
            } else {
                format!("screen {} ({})", i + 1, s.name.trim())
            };
            if s.name.trim().is_empty() {
                f.push(format!("{label} has no name"));
            }
            if s.html.trim().is_empty() {
                f.push(format!("{label} has no markup"));
            }
            for p in fragment_problems(&s.html) {
                f.push(format!("{label} {p}"));
            }
        }
        f
    }
    fn agent_checks(&self) -> Vec<&'static str> {
        vec![
            "The screens cover every screen and state the brief asks for, including the empty, error and loading states it implies.",
            "Content is realistic: real names, numbers and copy, no placeholder labels.",
            "Each screen is built from the kit's classes and reads as one coherent app across screens.",
            "Each state line says what the screen shows and what the reviewer should notice.",
        ]
    }
    fn present(&self, v: &Value) -> String {
        match serde_json::from_value::<Mock>(v.clone()) {
            Ok(m) => {
                let mut out = format!(
                    "title: {}\nshell: {}\nnotes: {}\n",
                    m.title,
                    m.shell.as_str(),
                    m.notes
                );
                for (i, s) in m.screens.iter().enumerate() {
                    out.push_str(&format!(
                        "\nscreen {}: {} ({})\nstate: {}\nhtml:\n{}\n",
                        i + 1,
                        s.name,
                        s.path,
                        s.state,
                        s.html
                    ));
                }
                out
            }
            Err(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        }
    }
    fn markdown(&self, v: &Value, opts: &EmitOpts) -> Option<String> {
        let m: Mock = serde_json::from_value(v.clone()).ok()?;
        Some(markdown(&m, opts))
    }
    fn html(&self, v: &Value, opts: &EmitOpts) -> Result<Option<String>> {
        let m: Mock = serde_json::from_value(v.clone())?;
        if let Some(t) = &opts.template {
            let template = std::fs::read_to_string(t)
                .with_context(|| format!("reading template {}", t.display()))?;
            return Ok(Some(render(&template, &m, opts)));
        }
        let bundle = crate::bundle::Bundle::from_mock(&m, opts, false);
        let local = crate::bundle::local_data_for_collab(opts);
        Ok(Some(crate::bundle::render_viewer(&bundle, local.as_ref())))
    }
    fn emit(&self, v: &Value, dir: &Path, opts: &EmitOpts) -> Result<Vec<PathBuf>> {
        let html = self.html(v, opts)?.expect("mock has HTML");
        let path = dir.join("mock.html");
        std::fs::write(&path, html)?;
        Ok(vec![path])
    }
}

/// A user's mock template must have somewhere to put the screens.
pub fn check_template(text: &str) -> Result<(), String> {
    if text.contains("{{screens}}") {
        Ok(())
    } else {
        Err("the mock template has no {{screens}} slot".into())
    }
}

/// Who made the mock, as a row of avatars naming each agent, its model and
/// the lead.
fn avatars(people: &[Who]) -> String {
    if people.is_empty() {
        return String::new();
    }
    let items: Vec<(usize, String, String)> = people
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let name = super::display_name(w);
            let mut tip = match w.model.as_deref() {
                Some(m) => format!("{name} ({m})"),
                None => name.clone(),
            };
            if w.lead {
                tip.push_str(", lead");
            }
            (i % 6 + 1, name, tip)
        })
        .collect();
    super::faces(&items, "Made by")
}

fn byline(opts: &EmitOpts) -> String {
    let names: Vec<String> = opts.participants.iter().map(super::display_name).collect();
    let mut b = String::from("Written with cadre");
    if !names.is_empty() {
        b.push_str(&format!(" by {}", names.join(", ")));
    }
    if !opts.date.is_empty() {
        b.push_str(&format!(", {}", opts.date));
    }
    b
}

/// The mock as Markdown: what it is and what each screen shows. The screens
/// themselves are in the HTML.
pub fn markdown(m: &Mock, opts: &EmitOpts) -> String {
    use crate::md::{block, inline};
    let mut md = format!("# {}\n\n", inline(&m.title));
    if !opts.participants.is_empty() {
        md.push_str(&format!("*{}*\n\n", inline(&byline(opts))));
    }
    let shell = match m.shell {
        Shell::Web => "A web app in a browser",
        Shell::Desktop => "A desktop app window",
        Shell::Mobile => "A phone app",
    };
    md.push_str(&format!(
        "**Mock UI:** {shell}, {} screen{}.\n\n",
        m.screens.len(),
        if m.screens.len() == 1 { "" } else { "s" }
    ));
    if !m.notes.trim().is_empty() {
        md.push_str(&format!("{}\n\n", block(&m.notes)));
    }
    md.push_str("## Screens\n\n");
    for (i, s) in m.screens.iter().take(MAX_SCREENS).enumerate() {
        let path = match s.path.trim() {
            "" => String::new(),
            p => format!(" (`{}`)", p.replace('`', "'")),
        };
        md.push_str(&format!(
            "{}. **{}**{path}: {}\n",
            i + 1,
            inline(&s.name),
            inline(&s.state)
        ));
    }
    md.push_str("\nThe screens themselves are drawn in the mock's HTML page.\n");
    md.push_str(&opts.unresolved_checks_md());
    md.push_str(&opts.process_md());
    md.push_str(&opts.md_footer());
    md
}

pub fn render(template: &str, m: &Mock, opts: &EmitOpts) -> String {
    let mut tabs =
        String::from("<div class=\"tabs-row\" role=\"radiogroup\" aria-label=\"Screens\">");
    let mut screens = String::new();
    let mut states = String::new();
    let mut paths = String::new();
    for (i, s) in m.screens.iter().take(MAX_SCREENS).enumerate() {
        let n = i + 1;
        tabs.push_str(&format!(
            "<label class=\"screen-tab\"><input type=\"radio\" name=\"screen\" value=\"{n}\"{}><span>{}</span></label>",
            if n == 1 { " checked" } else { "" },
            html_escape(s.name.trim())
        ));
        screens.push_str(&format!(
            "<section class=\"screen\" data-screen=\"{n}\" data-path=\"{}\" aria-label=\"{}\">{}</section>",
            html_escape(s.path.trim()),
            html_escape(s.name.trim()),
            s.html
        ));
        paths.push_str(&format!(
            "<span class=\"path\" data-screen=\"{n}\">{}</span>",
            html_escape(if s.path.trim().is_empty() {
                m.title.trim()
            } else {
                s.path.trim()
            })
        ));
        states.push_str(&format!(
            "<div class=\"note state\" data-screen=\"{n}\"><p class=\"note-head\"><span class=\"who\">{}</span></p><p class=\"says\">{}</p><p class=\"where{}\">{}</p></div>",
            html_escape(s.name.trim()),
            inline_html(s.state.trim()),
            if m.shell == Shell::Web { " url" } else { "" },
            html_escape(s.path.trim())
        ));
    }
    tabs.push_str("</div>");
    let byline = byline(opts);
    let mut out = template.to_string();
    for (slot, value) in [
        ("{{shell}}", m.shell.as_str().to_string()),
        ("{{tabs}}", tabs),
        ("{{screens}}", screens),
        ("{{states}}", states),
        ("{{paths}}", paths),
        ("{{notes}}", inline_html(m.notes.trim())),
        ("{{agents}}", super::agents_row(&opts.participants)),
        ("{{date}}", html_escape(&opts.date)),
        ("{{stamp}}", html_escape(&super::stamp(opts))),
        ("{{badge}}", super::badge(opts)),
        ("{{rerun}}", super::rerun_html(opts)),
        (
            "{{share}}",
            opts.share_html(m.title.trim(), &markdown(m, opts)),
        ),
        ("{{print}}", opts.print_head(m.title.trim())),
        ("{{avatars}}", avatars(&opts.participants)),
        ("{{byline}}", html_escape(&byline)),
        ("{{title}}", html_escape(m.title.trim())),
        ("{{process}}", opts.process_html()),
    ] {
        out = out.replace(slot, &value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Format;

    fn mock(html: &str) -> Value {
        serde_json::json!({
            "title": "Billing", "shell": "web", "notes": "n",
            "screens": [{"name": "Plan", "state": "The current plan.", "path": "/billing", "html": html}]
        })
    }

    #[test]
    fn fragments_are_markup_only() {
        assert!(MockRecipe
            .machine_checks(&mock(
                "<div class=app><button class=\"btn primary\">Upgrade</button></div>"
            ))
            .is_empty());
        for bad in [
            "<style>.x{}</style>",
            "<script>1</script>",
            "<button onclick=\"x()\">a</button>",
            "<html><body>x</body></html>",
            "<p>Lorem ipsum</p>",
        ] {
            assert!(!MockRecipe.machine_checks(&mock(bad)).is_empty(), "{bad}");
        }
        assert!(MockRecipe
            .machine_checks(&mock("<p>Turn on notifications</p>"))
            .is_empty());
    }

    #[test]
    fn markdown_lists_every_screen() {
        let m: Mock = serde_json::from_value(serde_json::json!({
            "title": "Billing", "shell": "web", "notes": "Plans and the danger zone.",
            "screens": [
                {"name": "Plan", "state": "The current plan.", "path": "/billing", "html": "<div class=app>a</div>"},
                {"name": "Cancel", "state": "# Confirm | cancel.", "path": "", "html": "<div class=app>b</div>"},
                {"name": "Empty", "state": "No invoices yet.", "path": "/billing/invoices", "html": "<div class=app>c</div>"}
            ]
        }))
        .unwrap();
        let opts = EmitOpts {
            format: Format::Md,
            template: None,
            date: "1 January 2027".into(),
            run: "r1".into(),
            elapsed_secs: None,
            participants: vec![Who {
                label: "A".into(),
                agent: "claude".into(),
                model: Some("opus".into()),
                lead: true,
            }],
            run_dir: None,
            remaining_failures: vec![],
            process: Default::default(),
        };
        let md = markdown(&m, &opts);
        for part in [
            "# Billing\n",
            "*Written with cadre by claude, 1 January 2027*",
            "**Mock UI:** A web app in a browser, 3 screens.",
            "Plans and the danger zone.",
            "## Screens\n\n1. **Plan** (`/billing`): The current plan.\n",
            "2. **Cancel**: \\# Confirm \\| cancel.\n",
            "3. **Empty** (`/billing/invoices`): No invoices yet.\n",
            "drawn in the mock's HTML page",
            "\n---\n\ncadre run r1 · 1 January 2027 · claude (opus)\n",
        ] {
            assert!(md.contains(part), "missing {part} in\n{md}");
        }
        let html = render(TEMPLATE, &m, &opts);
        assert_eq!(crate::share::external_refs(&html), Vec::<String>::new());
        assert!(html.contains("class=\"share\"") && html.contains("cadre-file"));
    }

    #[test]
    fn renders_into_the_shell() {
        let m: Mock = serde_json::from_value(mock("<div class=app>Pro plan</div>")).unwrap();
        let opts = EmitOpts {
            format: Format::Html,
            template: None,
            date: "1 January 2027".into(),
            run: String::new(),
            elapsed_secs: None,
            participants: vec![],
            run_dir: None,
            remaining_failures: vec![],
            process: Default::default(),
        };
        let html = render(TEMPLATE, &m, &opts);
        assert!(html.contains("data-shell=\"web\""));
        assert!(html.contains("<div class=app>Pro plan</div>"));
        assert!(html.contains("value=\"1\" checked"));
        assert!(!html.contains("{{"));
    }
}
