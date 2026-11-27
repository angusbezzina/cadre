//! How long a debate's answers may be, and how much of a result is shown.
//! Limits are defaults a user overrides in `[limits]` or with `--limit`; an
//! answer over one is sent back once, then trimmed at a sentence boundary.

use serde::{Deserialize, Serialize};

/// How much of a debate's result the terminal and the report show. Each level
/// holds the one before it; the JSON always carries the whole brief.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Length {
    /// The decision, its three strongest arguments and the top counterargument.
    Short,
    /// The whole brief and the scores: one page.
    #[default]
    Page,
    /// The page, then what was conceded, the judges' reasons and every turn.
    Full,
}

/// Word limits, and how many items a list may hold. 0 turns a limit off.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Limits {
    pub decision: usize,
    pub arguments: usize,
    pub argument: usize,
    pub counterarguments: usize,
    pub counterargument: usize,
    pub position: usize,
    pub claims: usize,
    pub claim: usize,
    pub response: usize,
    pub reason: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            decision: 40,
            arguments: 5,
            argument: 30,
            counterarguments: 3,
            counterargument: 30,
            position: 60,
            claims: 4,
            claim: 40,
            response: 80,
            reason: 30,
        }
    }
}

pub const KEYS: &str = "decision, arguments, argument, counterarguments, counterargument, position, claims, claim, response, reason";

impl Limits {
    pub fn set(&mut self, key: &str, value: usize) -> Result<(), String> {
        let slot = match key {
            "decision" => &mut self.decision,
            "arguments" => &mut self.arguments,
            "argument" => &mut self.argument,
            "counterarguments" => &mut self.counterarguments,
            "counterargument" => &mut self.counterargument,
            "position" => &mut self.position,
            "claims" => &mut self.claims,
            "claim" => &mut self.claim,
            "response" => &mut self.response,
            "reason" => &mut self.reason,
            _ => return Err(format!("unknown limit `{key}`. Limits: {KEYS}")),
        };
        *slot = value;
        Ok(())
    }

    /// Applies one `key=number` from `--limit`.
    pub fn set_pair(&mut self, pair: &str) -> Result<(), String> {
        let (k, v) = pair
            .split_once('=')
            .ok_or_else(|| format!("`{pair}` is not key=number, for example decision=60"))?;
        let n = v
            .trim()
            .parse()
            .map_err(|_| format!("`{pair}`: `{}` is not a whole number", v.trim()))?;
        self.set(k.trim(), n)
    }
}

/// " (at most 40 words)", or nothing when the limit is off.
pub fn words_note(limit: usize) -> String {
    if limit == 0 {
        String::new()
    } else {
        format!(" (at most {limit} words)")
    }
}

/// "at most 4", or `otherwise` when the limit is off.
pub fn count_note(limit: usize, otherwise: &str) -> String {
    if limit == 0 {
        otherwise.to_string()
    } else {
        format!("at most {limit}")
    }
}

/// Words in `s`. A markdown link's target does not count, so a citation costs
/// only its label; a path or code span with no spaces is one word.
pub fn words(s: &str) -> usize {
    let mut kept = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("](") {
        kept.push_str(&rest[..=i]);
        rest = match rest[i..].find(')') {
            Some(j) => &rest[i + j + 1..],
            None => "",
        };
    }
    kept.push_str(rest);
    kept.split_whitespace().count()
}

/// Models cannot count words exactly, so a limit has a quarter's slack.
fn ceiling(limit: usize) -> usize {
    limit + limit / 4
}

/// Cuts `s` to its limit: whole sentences while they fit, else the first
/// `limit` words and an ellipsis.
pub fn trim_to(s: &str, limit: usize) -> String {
    let s = s.trim();
    if limit == 0 || words(s) <= ceiling(limit) {
        return s.to_string();
    }
    let mut end = 0;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let closes =
            matches!(c, '.' | '!' | '?') && chars.peek().map_or(true, |(_, n)| n.is_whitespace());
        if closes {
            if words(&s[..=i]) > ceiling(limit) {
                break;
            }
            end = i + 1;
        }
    }
    let mut out = if end > 0 {
        s[..end].to_string()
    } else {
        let cut: Vec<&str> = s.split_whitespace().take(limit).collect();
        format!("{}…", cut.join(" ").trim_end_matches([',', ';', ':', '.']))
    };
    // A cut inside **bold** would leave the marker open.
    if out.matches("**").count() % 2 == 1 {
        if let Some(i) = out.rfind("**") {
            out.replace_range(i..i + 2, "");
        }
    }
    out
}

/// Collects what ran over while a reply is checked. Strict, it reports the
/// overruns so the agent can shorten them; relaxed, it trims them.
pub struct Fit {
    relaxed: bool,
    over: Vec<String>,
    pub trimmed: Vec<String>,
}

impl Fit {
    pub fn new(relaxed: bool) -> Fit {
        Fit {
            relaxed,
            over: vec![],
            trimmed: vec![],
        }
    }

    pub fn text(&mut self, name: &str, s: &mut String, limit: usize) {
        let n = words(s);
        if limit == 0 || n <= ceiling(limit) {
            return;
        }
        if self.relaxed {
            *s = trim_to(s, limit);
            self.trimmed
                .push(format!("{name} ({n} words, limit {limit})"));
        } else {
            self.over
                .push(format!("{name} is {n} words (limit {limit})"));
        }
    }

    /// A list over its count keeps its first items: lists come strongest
    /// first, so this needs no second turn.
    pub fn cap<T>(&mut self, name: &str, items: &mut Vec<T>, max: usize) {
        if max > 0 && items.len() > max {
            self.trimmed
                .push(format!("{name} ({} items, limit {max})", items.len()));
            items.truncate(max);
        }
    }

    /// Something the reply must have; forgiven when relaxed.
    pub fn require(&mut self, ok: bool, what: &str) {
        if !ok && !self.relaxed {
            self.over.push(what.to_string());
        }
    }

    pub fn done(self) -> Result<Vec<String>, String> {
        if self.over.is_empty() {
            Ok(self.trimmed)
        } else {
            Err(format!(
                "it broke the length limits: {}. Say the same in fewer words: keep the answer and its evidence, cut the qualifications",
                self.over.join("; ")
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_targets_do_not_count() {
        assert_eq!(words("see [the spec](/a/very long/path.md) now"), 4);
        assert_eq!(words("one  two\nthree"), 3);
    }

    #[test]
    fn trims_at_a_sentence_then_at_a_word() {
        let s = "One two three. Four five six seven eight nine ten. Eleven.";
        assert_eq!(trim_to(s, 4), "One two three.");
        assert_eq!(trim_to("a b c d e f g h", 4), "a b c d…");
        assert_eq!(trim_to("a **b c d e f g** h", 4), "a b c d…");
        assert_eq!(trim_to(s, 0), s);
        assert_eq!(trim_to("a b c d e", 4), "a b c d e");
    }

    #[test]
    fn strict_reports_and_relaxed_trims() {
        let long = "w ".repeat(30);
        let mut s = long.clone();
        let mut f = Fit::new(false);
        f.text("position", &mut s, 10);
        assert!(f.done().unwrap_err().contains("position is 30 words"));
        let mut f = Fit::new(true);
        f.text("position", &mut s, 10);
        assert_eq!(words(&s), 10);
        assert_eq!(f.done().unwrap().len(), 1);
    }

    #[test]
    fn prime_lists_every_limit_and_its_default() {
        let d = serde_json::to_value(Limits::default()).unwrap();
        for (k, v) in d.as_object().unwrap() {
            let needle = format!("{k} {v}");
            assert!(
                crate::prime::PRIME.contains(&needle),
                "prime lacks `{needle}`"
            );
        }
    }

    #[test]
    fn set_pair_names_the_limits() {
        let mut l = Limits::default();
        l.set_pair("decision = 60").unwrap();
        assert_eq!(l.decision, 60);
        assert!(l.set_pair("nope=1").unwrap_err().contains("claims"));
        assert!(l.set_pair("decision").is_err());
    }
}
