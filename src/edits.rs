//! Targeted edits to text that already exists: each is a search/replace
//! proposal against the base, so text no accepted edit touches stays byte for
//! byte. Also the one way cadre writes a path an agent chose: relative, inside
//! the destination, never through a symlink.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// One proposed change. `find` empty means a new file whose text is `replace`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Edit {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub find: String,
    #[serde(default)]
    pub replace: String,
    #[serde(default)]
    pub why: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Edits {
    #[serde(default)]
    pub edits: Vec<Edit>,
}

/// What became of one edit.
#[derive(Clone, Debug, PartialEq)]
pub enum Fate {
    Applied,
    /// It overlaps an edit applied before it (named).
    Conflict(String),
    /// It cannot be applied: the reason.
    Failed(String),
}

/// Where an edit lands in its file's base text.
#[derive(Clone, Debug)]
struct Span {
    start: usize,
    end: usize,
    replace: String,
}

/// The file an edit means: its own `file` when that is a base or a new file,
/// else the only base there is.
pub fn target(e: &Edit, files: &BTreeMap<String, String>) -> String {
    let f = e.file.trim();
    if files.contains_key(f) || (e.find.is_empty() && !f.is_empty()) {
        return f.to_string();
    }
    if files.len() == 1 && !e.find.is_empty() {
        return files.keys().next().cloned().unwrap_or_default();
    }
    f.to_string()
}

/// Where `find` occurs exactly once in `text`, trying it as written and then
/// trimmed (agents often add or drop a newline at either end). The second
/// value says whether the trimmed form matched.
fn locate(text: &str, find: &str) -> Result<(usize, usize, bool), String> {
    let count = |needle: &str| text.match_indices(needle).count();
    match count(find) {
        1 => {
            let s = text.find(find).expect("counted once");
            return Ok((s, s + find.len(), false));
        }
        n if n > 1 => {
            return Err(format!(
                "the text to replace occurs {n} times; quote more of it so it occurs once"
            ))
        }
        _ => {}
    }
    let t = find.trim();
    if !t.is_empty() && t != find {
        match count(t) {
            1 => {
                let s = text.find(t).expect("counted once");
                return Ok((s, s + t.len(), true));
            }
            n if n > 1 => {
                return Err(format!(
                    "the text to replace occurs {n} times; quote more of it so it occurs once"
                ))
            }
            _ => {}
        }
    }
    Err("the text to replace is not in the file, word for word".into())
}

/// Whether an edit could be applied to `files` on its own.
pub fn check(e: &Edit, files: &BTreeMap<String, String>) -> Result<(), String> {
    let file = target(e, files);
    if e.find.is_empty() {
        if e.replace.is_empty() {
            return Err("the edit changes nothing".into());
        }
        if files.contains_key(&file) {
            return Err(format!("{file} exists; edit it with find and replace"));
        }
        return safe_rel(&file).map(|_| ());
    }
    let Some(text) = files.get(&file) else {
        return Err(format!("there is no file `{file}` to edit"));
    };
    if e.find == e.replace {
        return Err("the edit changes nothing".into());
    }
    locate(text, &e.find).map(|_| ())
}

/// Applies `edits`, in order, to `files`. Each edit is located in its file's
/// text as it was before any of these edits, so an edit never matches text
/// another one wrote; two that overlap are a conflict, and the later one is
/// not applied. Returns the new files and each edit's fate, in input order.
pub fn apply(
    files: &BTreeMap<String, String>,
    edits: &[(String, Edit)],
) -> (BTreeMap<String, String>, Vec<(String, Fate)>) {
    let mut spans: BTreeMap<String, Vec<(Span, String)>> = BTreeMap::new();
    let mut created: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut fates = Vec::new();
    for (id, e) in edits {
        let file = target(e, files);
        if let Err(why) = check(e, files) {
            fates.push((id.clone(), Fate::Failed(why)));
            continue;
        }
        if e.find.is_empty() {
            if let Some((_, by)) = created.get(&file) {
                fates.push((id.clone(), Fate::Conflict(by.clone())));
                continue;
            }
            created.insert(file, (e.replace.clone(), id.clone()));
            fates.push((id.clone(), Fate::Applied));
            continue;
        }
        let text = &files[&file];
        let (start, end, trimmed) = locate(text, &e.find).expect("checked");
        let replace = if trimmed {
            e.replace.trim().to_string()
        } else {
            e.replace.clone()
        };
        let list = spans.entry(file).or_default();
        if let Some((_, by)) = list.iter().find(|(s, _)| start < s.end && s.start < end) {
            fates.push((id.clone(), Fate::Conflict(by.clone())));
            continue;
        }
        list.push((
            Span {
                start,
                end,
                replace,
            },
            id.clone(),
        ));
        fates.push((id.clone(), Fate::Applied));
    }
    let mut out = files.clone();
    for (file, mut list) in spans {
        list.sort_by_key(|(s, _)| s.start);
        let text = &files[&file];
        let mut next = String::with_capacity(text.len());
        let mut at = 0;
        for (s, _) in &list {
            next.push_str(&text[at..s.start]);
            next.push_str(&s.replace);
            at = s.end;
        }
        next.push_str(&text[at..]);
        out.insert(file, next);
    }
    for (file, (text, _)) in created {
        out.insert(file, text);
    }
    (out, fates)
}

/// An agent-chosen path, checked: relative, no `..`, no root or drive, no
/// backslash, no NUL. `./` parts are dropped.
pub fn safe_rel(path: &str) -> Result<PathBuf, String> {
    let p = path.trim();
    if p.is_empty() {
        return Err("a file has no path".into());
    }
    if p.contains('\0') || p.contains('\\') {
        return Err(format!("`{p}` is not a plain relative path"));
    }
    if p.len() > 1 && p.as_bytes()[1] == b':' {
        return Err(format!(
            "`{p}` is an absolute path; give one relative to --out"
        ));
    }
    let mut out = PathBuf::new();
    for c in Path::new(p).components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(format!(
                    "`{p}` climbs out with `..`; give a path inside --out"
                ))
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "`{p}` is an absolute path; give one relative to --out"
                ))
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(format!("`{p}` names no file"));
    }
    Ok(out)
}

/// Writes `text` to `root/rel`, creating folders, refusing any path that is
/// not safe, passes through a symlink, or is one of `protect` (files that must
/// never change, such as a run's sources).
pub fn write_under(
    root: &Path,
    rel: &str,
    text: &str,
    protect: &[PathBuf],
) -> Result<PathBuf, String> {
    let rel = safe_rel(rel)?;
    std::fs::create_dir_all(root).map_err(|e| format!("creating {}: {e}", root.display()))?;
    let base = std::fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut at = base.clone();
    let parts: Vec<_> = rel.components().collect();
    for (i, c) in parts.iter().enumerate() {
        at.push(c);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!(
                    "`{}` passes through a symlink; cadre writes only inside --out",
                    rel.display()
                ))
            }
            Ok(m) if i + 1 < parts.len() && !m.is_dir() => {
                return Err(format!(
                    "`{}`: {} is not a folder",
                    rel.display(),
                    at.display()
                ))
            }
            Ok(m) if i + 1 == parts.len() && m.is_dir() => {
                return Err(format!("`{}` is a folder", rel.display()))
            }
            Ok(_) => {}
            Err(_) if i + 1 < parts.len() => {
                std::fs::create_dir(&at).map_err(|e| format!("creating {}: {e}", at.display()))?
            }
            Err(_) => {}
        }
    }
    let parent = at.parent().map(Path::to_path_buf).unwrap_or(base.clone());
    let real = std::fs::canonicalize(&parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    if !real.starts_with(&base) {
        return Err(format!("`{}` would land outside --out", rel.display()));
    }
    if protect.iter().any(|p| p == &at) {
        return Err(format!(
            "`{}` is a source file; cadre never changes its sources, so give --out another folder",
            at.display()
        ));
    }
    std::fs::write(&at, text).map_err(|e| format!("writing {}: {e}", at.display()))?;
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> BTreeMap<String, String> {
        BTreeMap::from([(
            "README.md".to_string(),
            "# Tool\n\nIt does things.\n\n## Install\n\nRun make.\n".to_string(),
        )])
    }

    fn e(find: &str, replace: &str) -> Edit {
        Edit {
            file: String::new(),
            find: find.into(),
            replace: replace.into(),
            why: String::new(),
        }
    }

    #[test]
    fn untouched_text_is_byte_identical() {
        let (out, fates) = apply(
            &base(),
            &[("A1".into(), e("It does things.", "It sorts photos."))],
        );
        assert_eq!(fates[0].1, Fate::Applied);
        assert_eq!(
            out["README.md"],
            "# Tool\n\nIt sorts photos.\n\n## Install\n\nRun make.\n"
        );
    }

    #[test]
    fn overlapping_edits_conflict_and_the_later_one_is_kept_out() {
        let (out, fates) = apply(
            &base(),
            &[
                ("A1".into(), e("It does things.", "It sorts photos.")),
                ("B1".into(), e("does things", "does many things")),
                ("B2".into(), e("Run make.", "Run `make install`.")),
            ],
        );
        assert_eq!(fates[1].1, Fate::Conflict("A1".into()));
        assert_eq!(fates[2].1, Fate::Applied);
        assert!(
            out["README.md"].contains("It sorts photos.")
                && out["README.md"].contains("make install")
        );
    }

    #[test]
    fn missing_and_ambiguous_text_fail_to_apply() {
        let mut b = base();
        b.insert("x.txt".into(), "a a".into());
        let (_, fates) = apply(
            &b,
            &[
                (
                    "A1".into(),
                    Edit {
                        file: "README.md".into(),
                        ..e("Not there.", "x")
                    },
                ),
                (
                    "A2".into(),
                    Edit {
                        file: "x.txt".into(),
                        ..e("a", "b")
                    },
                ),
                (
                    "A3".into(),
                    Edit {
                        file: "nope.md".into(),
                        ..e("a", "b")
                    },
                ),
            ],
        );
        assert!(matches!(&fates[0].1, Fate::Failed(w) if w.contains("not in the file")));
        assert!(matches!(&fates[1].1, Fate::Failed(w) if w.contains("2 times")));
        assert!(matches!(&fates[2].1, Fate::Failed(w) if w.contains("no file")));
    }

    #[test]
    fn a_find_with_an_extra_newline_still_lands() {
        let (out, fates) = apply(
            &base(),
            &[("A1".into(), e("\nRun make.\n\n", "Run make twice.\n"))],
        );
        assert_eq!(fates[0].1, Fate::Applied);
        assert!(out["README.md"].ends_with("## Install\n\nRun make twice.\n"));
    }

    #[test]
    fn new_files_are_created_once() {
        let mut b = base();
        b.insert("a.txt".into(), "x".into());
        let (out, fates) = apply(
            &b,
            &[
                (
                    "A1".into(),
                    Edit {
                        file: "notes/b.txt".into(),
                        ..e("", "hi")
                    },
                ),
                (
                    "B1".into(),
                    Edit {
                        file: "notes/b.txt".into(),
                        ..e("", "ho")
                    },
                ),
            ],
        );
        assert_eq!(out["notes/b.txt"], "hi");
        assert_eq!(fates[1].1, Fate::Conflict("A1".into()));
    }

    #[test]
    fn unsafe_paths_are_refused() {
        for p in [
            "/etc/passwd",
            "../x",
            "a/../../x",
            "C:\\x",
            "a\\b",
            "",
            "./",
        ] {
            assert!(safe_rel(p).is_err(), "{p}");
        }
        assert_eq!(safe_rel("./a/b.txt").unwrap(), PathBuf::from("a/b.txt"));
    }

    #[test]
    fn writes_stay_inside_the_root_and_never_follow_a_symlink() {
        let dir = std::env::temp_dir().join(format!("cadre-edits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("out");
        let outside = dir.join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let p = write_under(&root, "a/b.txt", "x", &[]).unwrap();
        assert_eq!(std::fs::read_to_string(p).unwrap(), "x");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
            assert!(write_under(&root, "link/c.txt", "x", &[]).is_err());
            assert!(!outside.join("c.txt").exists());
            std::os::unix::fs::symlink(outside.join("t.txt"), root.join("t.txt")).unwrap();
            assert!(write_under(&root, "t.txt", "x", &[]).is_err());
            assert!(!outside.join("t.txt").exists());
        }
        assert!(write_under(&root, "../escape.txt", "x", &[]).is_err());
        let src = std::fs::canonicalize(&root)
            .unwrap()
            .join("a")
            .join("b.txt");
        assert!(write_under(&root, "a/b.txt", "y", std::slice::from_ref(&src)).is_err());
        assert_eq!(std::fs::read_to_string(src).unwrap(), "x");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
