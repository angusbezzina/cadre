//! Agent text set into Markdown. Agents write `**bold**`, `` `code` `` and
//! `[text](url)`, which stay; anything that would start a block of its own
//! (a heading, a quote, a list item, a rule, a code fence) or break out of a
//! table cell is escaped, so their text never changes the page's structure.

/// One line of agent text: line breaks become spaces.
pub fn inline(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    escape(&one)
}

/// Agent text as paragraphs: a blank line still separates two, and other
/// line breaks become spaces.
pub fn block(s: &str) -> String {
    s.replace("\r\n", "\n")
        .split("\n\n")
        .map(inline)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Verbatim copy for finished artifacts: preserves paragraphs, lists, quotes,
/// and subheadings while escaping raw HTML tags so agent text cannot inject
/// unsafe HTML into Markdown.
pub fn copy_block(s: &str) -> String {
    let norm = s.replace("\r\n", "\n");
    let lines: Vec<String> = norm.trim().lines().map(escape_html_tags).collect();
    lines.join("\n")
}

fn escape_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '<' && next.is_some_and(|n| n.is_ascii_alphabetic() || n == '/' || n == '!') {
            out.push_str("\\<");
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '|' => out.push_str("\\|"),
            // A fence of three or more backticks would open a code block.
            '`' if next == Some('`') && chars.get(i + 2) == Some(&'`') => {
                while chars.get(i) == Some(&'`') {
                    out.push_str("\\`");
                    i += 1;
                }
                continue;
            }
            // `<div>` or `</p>` would pass through as HTML.
            '<' if next.is_some_and(|n| n.is_ascii_alphabetic() || n == '/' || n == '!') => {
                out.push_str("\\<")
            }
            _ => out.push(c),
        }
        i += 1;
    }
    lead(&out)
}

/// Escapes a block marker at the start of the text.
fn lead(s: &str) -> String {
    let b = s.as_bytes();
    let first = b.first().copied();
    let second = b.get(1).copied();
    match first {
        Some(b'#') | Some(b'>') => return format!("\\{s}"),
        Some(b'-') | Some(b'+') | Some(b'*') | Some(b'=') | Some(b'_')
            if second == Some(b' ')
                || second.is_none()
                || (second == first && b.get(2).copied() == first) =>
        {
            return format!("\\{s}")
        }
        _ => {}
    }
    // An ordered list item: up to nine digits, then `.` or `)` and a space.
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits)
        && matches!(b.get(digits), Some(b'.') | Some(b')'))
        && matches!(b.get(digits + 1), None | Some(b' '))
    {
        return format!("{}\\{}", &s[..digits], &s[digits..]);
    }
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structure_is_escaped_and_emphasis_kept() {
        assert_eq!(inline("# Not a heading"), "\\# Not a heading");
        assert_eq!(inline("> quoted"), "\\> quoted");
        assert_eq!(inline("- item"), "\\- item");
        assert_eq!(inline("---"), "\\---");
        assert_eq!(inline("1. first"), "1\\. first");
        assert_eq!(inline("2026 was fine"), "2026 was fine");
        assert_eq!(inline("a | b"), "a \\| b");
        assert_eq!(inline("```rust"), "\\`\\`\\`rust");
        assert_eq!(inline("<script>x</script>"), "\\<script>x\\</script>");
        assert_eq!(inline("p95 < 40 ms"), "p95 < 40 ms");
        assert_eq!(
            inline("**Use SQLite** with `wal`, see [docs](https://x.y)"),
            "**Use SQLite** with `wal`, see [docs](https://x.y)"
        );
        assert_eq!(inline("line one\n# two"), "line one # two");
    }

    #[test]
    fn paragraphs_survive() {
        assert_eq!(block("one\ntwo\n\n# three"), "one two\n\n\\# three");
    }
}
