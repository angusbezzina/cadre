//! How long a debate's answers may be, and how much of a result is shown.
//! Limits are defaults a user overrides in `[limits]` or with `--limit`; an
//! answer over one is sent back once, then trimmed at a sentence boundary.

use serde::{Deserialize, Serialize};

/// How much of a debate's result the terminal and the report show. Each level
/// holds the one before it; the JSON always carries the whole brief.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Length {
    /// The decision and its paragraph, the three strongest arguments and the
    /// top counterargument.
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
    pub question_summary: usize,
    pub decision: usize,
    pub detail: usize,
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
            question_summary: 15,
            decision: 25,
            detail: 60,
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

pub const KEYS: &str = "question_summary, decision, detail, arguments, argument, counterarguments, counterargument, position, claims, claim, response, reason";

impl Limits {
    pub fn set(&mut self, key: &str, value: usize) -> Result<(), String> {
        let slot = match key {
            "question_summary" => &mut self.question_summary,
            "decision" => &mut self.decision,
            "detail" => &mut self.detail,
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

/// Where the first sentence of `s` ends when another follows it: a stop, a
/// space, then a capital, a digit or bold. A stop after a common abbreviation
/// does not end one, and neither does one inside a name like `AGENTS.md`.
pub fn first_sentence_end(s: &str) -> Option<usize> {
    const ABBREVIATIONS: [&str; 8] = ["e.g", "i.e", "vs", "etc", "cf", "approx", "no", "incl"];
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        if !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let mut m = k + 1;
        if !chars.get(m).is_some_and(|(_, n)| n.is_whitespace()) {
            continue;
        }
        while chars.get(m).is_some_and(|(_, n)| n.is_whitespace()) {
            m += 1;
        }
        let &(_, next) = chars.get(m)?;
        if !(next.is_uppercase() || next.is_ascii_digit() || next == '*') {
            continue;
        }
        let word = s[..i]
            .rsplit(|ch: char| ch.is_whitespace() || ch == '(')
            .next()
            .unwrap_or("")
            .to_lowercase();
        if ABBREVIATIONS.contains(&word.as_str()) {
            continue;
        }
        return Some(i + c.len_utf8());
    }
    None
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

    /// `s` must be one sentence. Strict, a second one is sent back; relaxed,
    /// it moves to the front of `rest`, the paragraph that follows `s`.
    pub fn one_sentence(&mut self, name: &str, s: &mut String, rest_name: &str, rest: &mut String) {
        let Some(end) = first_sentence_end(s.trim()) else {
            return;
        };
        if self.relaxed {
            let head = s.trim()[..end].to_string();
            let tail = s.trim()[end..].trim().to_string();
            *rest = format!("{tail} {}", rest.trim()).trim().to_string();
            *s = head;
            self.trimmed
                .push(format!("{name} (its second sentence moved to {rest_name})"));
        } else {
            self.over.push(format!(
                "{name} is more than one sentence: keep the one that answers and move the rest to {rest_name}"
            ));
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
    fn finds_where_the_first_sentence_ends() {
        assert_eq!(first_sentence_end("Use it. Then stop."), Some(7));
        assert_eq!(first_sentence_end("Use AGENTS.md plus Ruff."), None);
        assert_eq!(first_sentence_end("Pick one, e.g. Ruff, now."), None);
        assert_eq!(first_sentence_end("Ship v2. 3 teams wait."), Some(8));
        assert_eq!(first_sentence_end("One sentence only."), None);
        let (mut s, mut rest) = ("Do A. Then B.".to_string(), "More.".to_string());
        let mut f = Fit::new(false);
        f.one_sentence("decision", &mut s, "detail", &mut rest);
        assert!(f.done().unwrap_err().contains("more than one sentence"));
        let mut f = Fit::new(true);
        f.one_sentence("decision", &mut s, "detail", &mut rest);
        assert_eq!((s.as_str(), rest.as_str()), ("Do A.", "Then B. More."));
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
