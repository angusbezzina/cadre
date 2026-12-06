//! Agent icons for the HTML pages: the agent's own mark where cadre ships one,
//! otherwise Lucide's bot drawn in the agent's colour. Icons are inline SVG so
//! a page stays one self-contained file and single-colour marks follow the
//! light or dark theme through `currentColor`.

/// The mark each preset shows. Hosted APIs share their lab's mark.
const MARK_OF: &[(&str, &str)] = &[
    ("claude", "claude"),
    ("anthropic-api", "claude"),
    ("codex", "codex"),
    ("agy", "antigravity"),
    ("gemini", "gemini"),
    ("gemini-api", "gemini"),
    ("opencode", "opencode"),
    ("copilot", "copilot"),
    ("qwen", "qwen"),
    ("kimi", "kimi"),
    ("moonshot", "kimi"),
    ("ollama", "ollama"),
    ("ollama-cloud", "ollama"),
    ("cursor-agent", "cursor"),
    ("goose", "goose"),
    ("crush", "crush"),
    ("amp", "amp"),
    ("lmstudio", "lmstudio"),
    ("openrouter", "openrouter"),
    ("xai", "xai"),
    ("deepseek", "deepseek"),
    ("mistral", "mistral"),
];

/// The marks cadre ships, as inline SVG from `assets/agents/<mark>.svg`. A
/// mark listed in `MARK_OF` but missing here falls back to the bot. Each
/// `<svg>` carries width="18" height="18" so a page without cadre's CSS still
/// draws it small. Colour marks embed a 64px PNG; single-colour marks are an
/// alpha mask filled with `currentColor`, so they follow the page's ink.
const MARKS: &[(&str, &str)] = &[
    (
        "antigravity",
        include_str!("../assets/agents/antigravity.svg"),
    ),
    ("claude", include_str!("../assets/agents/claude.svg")),
    ("codex", include_str!("../assets/agents/codex.svg")),
    ("copilot", include_str!("../assets/agents/copilot.svg")),
    ("cursor", include_str!("../assets/agents/cursor.svg")),
    ("deepseek", include_str!("../assets/agents/deepseek.svg")),
    ("gemini", include_str!("../assets/agents/gemini.svg")),
    ("goose", include_str!("../assets/agents/goose.svg")),
    ("kimi", include_str!("../assets/agents/kimi.svg")),
    ("mistral", include_str!("../assets/agents/mistral.svg")),
    ("ollama", include_str!("../assets/agents/ollama.svg")),
    ("opencode", include_str!("../assets/agents/opencode.svg")),
    (
        "openrouter",
        include_str!("../assets/agents/openrouter.svg"),
    ),
    ("qwen", include_str!("../assets/agents/qwen.svg")),
    ("xai", include_str!("../assets/agents/xai.svg")),
];

/// Lucide `bot` (https://lucide.dev, ISC License, Copyright (c) Lucide Contributors).
const BOT: &str = r#"<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2"/><path d="M20 14h2"/><path d="M15 13v2"/><path d="M9 13v2"/></svg>"#;

/// Lucide `chevron-down`, for disclosure rows (same licence as `BOT`).
pub const CHEVRON: &str = r#"<svg class="chev" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>"#;

/// Lucide `crown`, beside the lead agent (same licence as `BOT`).
pub const CROWN: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11.562 3.266a.5.5 0 0 1 .876 0L15.39 8.87a1 1 0 0 0 1.516.294L21.183 5.5a.5.5 0 0 1 .798.519l-2.834 10.246a1 1 0 0 1-.956.734H5.81a1 1 0 0 1-.957-.734L2.02 6.02a.5.5 0 0 1 .798-.519l4.276 3.664a1 1 0 0 0 1.516-.294z"/><path d="M5 21h14"/></svg>"#;

/// The mark for an agent name such as `claude`, `codex:gpt-5` or `ollama:qwen3`.
pub fn mark(agent: &str) -> Option<&'static str> {
    let base = agent.split(':').next().unwrap_or(agent).trim();
    let name = MARK_OF.iter().find(|(p, _)| *p == base)?.1;
    MARKS.iter().find(|(m, _)| *m == name).map(|(_, svg)| *svg)
}

/// The raw inline SVG and icon kind (`"mark"` or `"bot"`) for an agent.
pub fn raw_icon(agent: &str) -> (&'static str, &'static str) {
    match mark(agent) {
        Some(svg) => (svg, "mark"),
        None => (BOT, "bot"),
    }
}

/// The icon beside an agent's name. Decorative: the name is always shown too.
pub fn html(agent: &str) -> String {
    match mark(agent) {
        Some(svg) => format!("<span class=\"agent-icon mark\" aria-hidden=\"true\">{svg}</span>"),
        None => format!("<span class=\"agent-icon bot\" aria-hidden=\"true\">{BOT}</span>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_agents_get_the_bot() {
        let h = html("my-local-thing");
        assert!(h.contains("agent-icon bot") && h.contains("<svg"));
    }

    #[test]
    fn every_shipped_mark_is_reachable_and_is_svg() {
        for (m, svg) in MARKS {
            assert!(
                MARK_OF.iter().any(|(_, x)| x == m),
                "{m} is used by no preset"
            );
            assert!(
                svg.trim_start().starts_with("<svg"),
                "{m} is not inline SVG"
            );
            assert!(!svg.contains("<script"), "{m} carries a script");
            assert!(svg.contains("width=\"18\""), "{m} has no default size");
        }
    }

    #[test]
    fn presets_find_their_mark() {
        for agent in [
            "claude",
            "codex:gpt-6.2-astra",
            "agy",
            "ollama:qwen3",
            "anthropic-api",
        ] {
            assert!(
                html(agent).contains("agent-icon mark"),
                "{agent} has no mark"
            );
        }
        assert!(html("openai-api").contains("agent-icon bot"));
    }

    #[test]
    fn marks_point_at_real_presets() {
        let presets: toml::Value = toml::from_str(include_str!("presets.toml")).unwrap();
        let agents = presets["agents"].as_table().unwrap();
        for (p, _) in MARK_OF {
            assert!(agents.contains_key(*p), "{p} is not a preset");
        }
    }
}
