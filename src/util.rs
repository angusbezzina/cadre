use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub struct Utc {
    pub y: i64,
    pub mo: u32,
    pub d: u32,
    pub h: u32,
    pub mi: u32,
    pub s: u32,
    pub ms: u32,
}

pub fn utc_now() -> Utc {
    let ms = now_ms();
    let secs = (ms / 1000) as i64;
    let (y, mo, d) = civil(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    Utc {
        y,
        mo,
        d,
        h: (rem / 3600) as u32,
        mi: ((rem % 3600) / 60) as u32,
        s: (rem % 60) as u32,
        ms: (ms % 1000) as u32,
    }
}

pub fn iso_now() -> String {
    let t = utc_now();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.y, t.mo, t.d, t.h, t.mi, t.s, t.ms
    )
}

pub fn long_date() -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let t = utc_now();
    format!("{} {} {}", t.d, MONTHS[(t.mo - 1) as usize], t.y)
}

static SEED: AtomicU64 = AtomicU64::new(0);

pub fn rand_u64() -> u64 {
    let mut x = SEED.load(Ordering::Relaxed);
    if x == 0 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        x = nanos ^ ((std::process::id() as u64) << 32) | 1;
    }
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    SEED.store(x, Ordering::Relaxed);
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

pub fn hex(len: usize) -> String {
    let mut s = String::new();
    while s.len() < len {
        s.push_str(&format!("{:016x}", rand_u64()));
    }
    s.truncate(len);
    s
}

pub fn run_id() -> String {
    let t = utc_now();
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{}",
        t.y,
        t.mo,
        t.d,
        t.h,
        t.mi,
        t.s,
        hex(4)
    )
}

pub fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Deterministic per-run shuffles, so a resumed run sees the same labels and order.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        if std::env::var("CADRE_SHUFFLE").as_deref() == Ok("0") {
            return;
        }
        for i in (1..v.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn expand_home(p: &str) -> PathBuf {
    if p == "~" {
        home()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(p)
    }
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn which(cmd: &str) -> Option<PathBuf> {
    if cmd.contains('/') {
        let p = expand_home(cmd);
        return is_executable(&p).then_some(p);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(cmd))
        .find(|p| is_executable(p))
}

pub fn truncate(s: &str, n: usize) -> String {
    if s.len() <= n {
        return s.to_string();
    }
    let mut end = n;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

pub fn tail(s: &str, n: usize) -> String {
    if s.len() <= n {
        return s.to_string();
    }
    let mut start = s.len() - n;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &s[start..])
}

/// Single-pass `{name}` substitution: a value is never re-scanned, so a prompt
/// that contains `{model}` stays literal.
pub fn subst(t: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(j) = after.find('}') {
            let name = &after[..j];
            if let Some((_, v)) = vars.iter().find(|(k, _)| *k == name) {
                out.push_str(v);
                rest = &after[j + 1..];
                continue;
            }
        }
        out.push('{');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn balanced_end(b: &[u8], start: usize) -> Option<usize> {
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, &c) in b.iter().enumerate().skip(start) {
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// The JSON object in an agent's reply: the whole reply, else the last fenced
/// block, else the first balanced object that parses.
pub fn extract_json(text: &str) -> Option<Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        if v.is_object() {
            return Some(v);
        }
    }
    let mut blocks = Vec::new();
    let mut rest = t;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let body_start = after.find('\n').map(|i| i + 1).unwrap_or(0);
        let body = &after[body_start..];
        match body.find("```") {
            Some(end) => {
                blocks.push(&body[..end]);
                rest = &body[end + 3..];
            }
            None => break,
        }
    }
    for b in blocks.iter().rev() {
        if let Ok(v) = serde_json::from_str::<Value>(b.trim()) {
            if v.is_object() {
                return Some(v);
            }
        }
    }
    let bytes = t.as_bytes();
    let mut tries = 0;
    for i in 0..bytes.len() {
        if bytes[i] != b'{' {
            continue;
        }
        tries += 1;
        if tries > 64 {
            break;
        }
        if let Some(end) = balanced_end(bytes, i) {
            if let Ok(v) = serde_json::from_str::<Value>(&t[i..=end]) {
                if v.is_object() {
                    return Some(v);
                }
            }
        }
    }
    None
}

pub fn html_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// Turns `[text](https://…)` in already-escaped text into links; other
/// targets stay as written.
fn links(e: &str) -> String {
    let mut out = String::new();
    let mut rest = e;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let parsed = after.find("](").and_then(|close| {
            let target = &after[close + 2..];
            let end = target.find(')')?;
            let url = &target[..end];
            let web = url.starts_with("https://") || url.starts_with("http://");
            // Agents grounded in a repo cite files as /abs/path or /abs/path:line.
            let file = url.starts_with('/') && !url.starts_with("//");
            let ok = (web || file) && !url.contains(char::is_whitespace);
            ok.then(|| (&after[..close], url, open + 1 + close + 2 + end + 1))
        });
        match parsed {
            Some((text, url, used)) => {
                let href = if url.starts_with('/') {
                    let path = url
                        .rsplit_once(':')
                        .filter(|(_, n)| {
                            !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || b == b'-')
                        })
                        .map_or(url, |(p, _)| p);
                    format!("file://{path}")
                } else {
                    url.to_string()
                };
                out.push_str(&rest[..open]);
                out.push_str(&format!("<a href=\"{href}\" title=\"{url}\">{text}</a>"));
                rest = &rest[used..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Escapes, then turns Markdown `**bold**`, `` `code` `` and `[text](url)`
/// into HTML.
pub fn inline_html(s: &str) -> String {
    let e = links(&html_escape(s));
    let mut out = String::new();
    let mut bold = false;
    let mut code = false;
    let mut rest = e.as_str();
    loop {
        let nb = rest.find("**");
        let nc = rest.find('`');
        let next = match (nb, nc) {
            (Some(b), Some(c)) => Some(if b < c { (b, 2) } else { (c, 1) }),
            (Some(b), None) => Some((b, 2)),
            (None, Some(c)) => Some((c, 1)),
            (None, None) => None,
        };
        let Some((i, len)) = next else { break };
        out.push_str(&rest[..i]);
        if len == 2 && !code {
            out.push_str(if bold { "</strong>" } else { "<strong>" });
            bold = !bold;
        } else if len == 1 {
            out.push_str(if code { "</code>" } else { "<code>" });
            code = !code;
        } else {
            out.push_str("**");
        }
        rest = &rest[i + len..];
    }
    out.push_str(rest);
    if code {
        out.push_str("</code>");
    }
    if bold {
        out.push_str("</strong>");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_html_links_only_web_urls() {
        assert_eq!(
            inline_html("see [NIST](https://x.gov/a?b=1&c=2) and [x](javascript:alert(1))"),
            "see <a href=\"https://x.gov/a?b=1&amp;c=2\" title=\"https://x.gov/a?b=1&amp;c=2\">NIST</a> and [x](javascript:alert(1))"
        );
    }

    #[test]
    fn inline_html_links_local_files_without_the_line() {
        assert_eq!(
            inline_html("[Rule](/repo/rules/a.yaml:21) and [Dir](/repo/src) and [x](//evil)"),
            "<a href=\"file:///repo/rules/a.yaml\" title=\"/repo/rules/a.yaml:21\">Rule</a> and <a href=\"file:///repo/src\" title=\"/repo/src\">Dir</a> and [x](//evil)"
        );
    }

    #[test]
    fn extracts_json_from_prose_and_fences() {
        assert_eq!(extract_json("{\"a\":1}").unwrap()["a"], 1);
        let fenced = "Sure.\n```json\n{\"a\": 2}\n```\nDone";
        assert_eq!(extract_json(fenced).unwrap()["a"], 2);
        let prose = "Here you go: {\"a\": {\"b\": \"}\"}} trailing";
        assert_eq!(extract_json(prose).unwrap()["a"]["b"], "}");
        assert!(extract_json("no json here").is_none());
    }

    #[test]
    fn subst_is_single_pass() {
        let out = subst(
            "x {prompt} {model}",
            &[("prompt", "say {model}"), ("model", "m")],
        );
        assert_eq!(out, "x say {model} m");
        assert_eq!(subst("{unknown}", &[]), "{unknown}");
    }

    #[test]
    fn inline_html_escapes_and_bolds() {
        assert_eq!(
            inline_html("a **b** <c> `d`"),
            "a <strong>b</strong> &lt;c&gt; <code>d</code>"
        );
    }
}
