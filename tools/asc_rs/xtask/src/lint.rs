// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `cargo xtask lint-asc`: source rules of asc-rs (DESIGN.md §2.1, NAMING.md).
//!
//! Every `.rs` file under the root (except `target/` and `vendor/`) must
//! carry the Apache-2.0 attribution header within its first lines.
//!
//! A **Zone F** file is one with a `//! ZONE F: faithful port of …` line near
//! the top. Outside its trailing `#[cfg(test)]` section:
//! - every `fn` item is preceded (through attributes, doc comments and other
//!   `//` comments, without blank lines) by a `// java: …` tag;
//! - `HashMap`/`HashSet` (std, hashbrown, fx, ahash) are not named at all:
//!   lookup-only maps are `asc_abc::idx::LookupMap`/`LookupSet`, iterated
//!   value-hashed ones `asc_abc::jvm::JavaHashMap`/`JavaHashSet`, iterated
//!   identity-hashed ones `IndexMap`/`IndexSet` (DESIGN.md §2.7). A line can
//!   opt out with a `lint-asc: allow(hash)` comment and a reason.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// The phrase every file header must contain.
pub const HEADER_MARKER: &str = "Apache License, Version 2.0";
/// How many leading lines may precede the header phrase.
const HEADER_WINDOW: usize = 12;
/// How many leading lines are searched for the Zone F marker.
const ZONE_WINDOW: usize = 40;
pub const ZONE_F_MARKER: &str = "//! ZONE F:";
pub const JAVA_TAG: &str = "// java:";
const ALLOW_HASH: &str = "lint-asc: allow(hash)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub path: PathBuf,
    /// 1-based line, 0 for whole-file findings.
    pub line: usize,
    pub kind: FindingKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindingKind {
    MissingHeader,
    MissingJavaTag { name: String },
    EmptyJavaTag,
    HashContainer { name: String },
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: ", self.path.display(), self.line)?;
        match &self.kind {
            FindingKind::MissingHeader => {
                write!(
                    f,
                    "missing Apache-2.0 attribution header (\"{HEADER_MARKER}\")"
                )
            }
            FindingKind::MissingJavaTag { name } => write!(
                f,
                "Zone F fn `{name}` has no `{JAVA_TAG} <File>.java:<line> <signature>` tag"
            ),
            FindingKind::EmptyJavaTag => write!(f, "empty `{JAVA_TAG}` tag"),
            FindingKind::HashContainer { name } => write!(
                f,
                "Zone F file names `{name}`; use LookupMap/LookupSet, JavaHashMap/JavaHashSet or IndexMap/IndexSet (DESIGN.md §2.7)"
            ),
        }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub files: usize,
    pub zone_f_files: usize,
    pub findings: Vec<Finding>,
}

/// Lints every `.rs` file below `root`, in path order.
pub fn lint_tree(root: &Path) -> io::Result<Report> {
    let mut files = Vec::new();
    collect_rs_files(root, &mut files)?;
    files.sort();
    let mut report = Report::default();
    for path in files {
        let source = std::fs::read_to_string(&path)?;
        let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        report.files += 1;
        if is_zone_f(&source) {
            report.zone_f_files += 1;
        }
        report.findings.extend(lint_source(&rel, &source));
    }
    Ok(report)
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        if entry.file_type()?.is_dir() {
            if name != "target" && name != "vendor" && !name.to_string_lossy().starts_with('.') {
                collect_rs_files(&path, out)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

pub fn is_zone_f(source: &str) -> bool {
    source
        .lines()
        .take(ZONE_WINDOW)
        .any(|l| l.trim_start().starts_with(ZONE_F_MARKER))
}

/// Lints one file's source; `path` is only used in the findings.
pub fn lint_source(path: &Path, source: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    let finding = |line, kind| Finding {
        path: path.to_path_buf(),
        line,
        kind,
    };
    let lines: Vec<&str> = source.lines().collect();

    if !lines
        .iter()
        .take(HEADER_WINDOW)
        .any(|l| l.contains(HEADER_MARKER))
    {
        findings.push(finding(0, FindingKind::MissingHeader));
    }
    if !is_zone_f(source) {
        return findings;
    }

    for (i, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if line == "#[cfg(test)]" {
            break;
        }
        if let Some(rest) = line.strip_prefix(JAVA_TAG)
            && rest.trim().is_empty()
        {
            findings.push(finding(i + 1, FindingKind::EmptyJavaTag));
        }
        if let Some(name) = fn_item_name(line)
            && !has_java_tag(&lines, i)
        {
            findings.push(finding(i + 1, FindingKind::MissingJavaTag { name }));
        }
        if !raw.contains(ALLOW_HASH)
            && let Some(name) = hash_container_in(strip_line_comment(raw))
        {
            findings.push(finding(i + 1, FindingKind::HashContainer { name }));
        }
    }
    findings
}

/// The name of the `fn` item this (trimmed) line declares, if any.
fn fn_item_name(line: &str) -> Option<String> {
    let mut rest = line;
    if let Some(r) = rest.strip_prefix("pub") {
        if let Some(r) = r.strip_prefix('(') {
            rest = r.split_once(')')?.1;
        } else {
            rest = r;
        }
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        rest = rest.trim_start();
    }
    loop {
        let before = rest;
        for kw in ["default ", "const ", "async ", "unsafe "] {
            if let Some(r) = rest.strip_prefix(kw) {
                rest = r.trim_start();
            }
        }
        if let Some(r) = rest.strip_prefix("extern ") {
            rest = r.trim_start();
            if rest.starts_with('"') {
                rest = rest[1..].split_once('"')?.1.trim_start();
            }
        }
        if rest == before {
            break;
        }
    }
    let rest = rest.strip_prefix("fn ")?.trim_start();
    let name: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// Whether the lines above `fn_line` carry a `// java:` tag, looking through
/// attributes (also multi-line ones), doc comments and other line comments.
fn has_java_tag(lines: &[&str], fn_line: usize) -> bool {
    let mut i = fn_line;
    while i > 0 {
        i -= 1;
        let l = lines[i].trim();
        if l.starts_with(JAVA_TAG) {
            return true;
        }
        if l.starts_with("//") || l.starts_with("#[") {
            continue;
        }
        if l.ends_with(']') {
            // The tail of a multi-line attribute: find its `#[` start.
            match (0..i)
                .rev()
                .take(16)
                .find(|&j| lines[j].trim().starts_with("#["))
            {
                Some(j) => {
                    i = j;
                    continue;
                }
                None => return false,
            }
        }
        return false;
    }
    false
}

fn strip_line_comment(line: &str) -> &str {
    match line.find("//") {
        Some(p) => &line[..p],
        None => line,
    }
}

/// A banned hash-container name in this code fragment, if any.
fn hash_container_in(code: &str) -> Option<String> {
    const BANNED: [&str; 5] = ["HashMap", "HashSet", "hashbrown", "FxHash", "AHash"];
    let bytes = code.as_bytes();
    for word in BANNED {
        let mut from = 0;
        while let Some(p) = code[from..].find(word) {
            let start = from + p;
            let end = start + word.len();
            let ident_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
            let boundary_before = start == 0 || !ident_byte(bytes[start - 1]);
            let boundary_after = word == "FxHash"
                || word == "AHash"
                || end == bytes.len()
                || !ident_byte(bytes[end]);
            if boundary_before && boundary_after {
                return Some(word.to_string());
            }
            from = end;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const HDR: &str = "// asc-rs header\n// Apache License, Version 2.0\n";

    fn lint(src: &str) -> Vec<FindingKind> {
        lint_source(Path::new("x.rs"), src)
            .into_iter()
            .map(|f| f.kind)
            .collect()
    }

    #[test]
    fn header_is_required() {
        assert_eq!(lint("fn main() {}\n"), [FindingKind::MissingHeader]);
        assert!(lint(&format!("{HDR}fn main() {{}}\n")).is_empty());
    }

    #[test]
    fn zone_i_files_are_free() {
        let src = format!("{HDR}use std::collections::HashMap;\nfn f() {{}}\n");
        assert!(lint(&src).is_empty());
    }

    #[test]
    fn zone_f_needs_java_tags() {
        let src = format!(
            "{HDR}//! ZONE F: faithful port of X.java\n\
             // java: X.java:10 a()\n\
             fn a() {{}}\n\
             // java: X.java:20 b(int)\n\
             /// Docs.\n\
             #[inline]\n\
             #[allow(\n    clippy::too_many_arguments\n)]\n\
             pub(crate) const fn b() {{}}\n\
             pub fn c() {{}}\n\
             \n\
             // java: X.java:30 d()\n\
             \n\
             pub unsafe extern \"C\" fn d() {{}}\n\
             let f: fn(u32) = g;\n\
             //\n\
             #[cfg(test)]\n\
             mod tests {{ fn untagged() {{}} }}\n"
        );
        assert_eq!(
            lint(&src),
            [
                FindingKind::MissingJavaTag { name: "c".into() },
                FindingKind::MissingJavaTag { name: "d".into() },
            ]
        );
    }

    #[test]
    fn zone_f_bans_hash_containers() {
        let src = format!(
            "{HDR}//! ZONE F: faithful port of X.java\n\
             use std::collections::HashMap;\n\
             use asc_abc::jvm::{{JavaHashMap, JavaHashSet}};\n\
             type M = FxHashMap<u32, u32>; // HashSet in a comment is fine\n\
             let m: HashSet<u32> = x; // lint-asc: allow(hash) reason\n\
             // java: \n"
        );
        assert_eq!(
            lint(&src),
            [
                FindingKind::HashContainer {
                    name: "HashMap".into()
                },
                FindingKind::HashContainer {
                    name: "FxHash".into()
                },
                FindingKind::EmptyJavaTag,
            ]
        );
    }

    #[test]
    fn fn_names() {
        assert_eq!(fn_item_name("pub fn foo_1(x: u32)"), Some("foo_1".into()));
        assert_eq!(
            fn_item_name("pub(in crate::a) fn bar<T>()"),
            Some("bar".into())
        );
        assert_eq!(fn_item_name("const fn baz()"), Some("baz".into()));
        assert_eq!(fn_item_name("const X: fn() = f;"), None);
        assert_eq!(fn_item_name("public fn x()"), None);
        assert_eq!(fn_item_name("let f = |x| fn_call(x);"), None);
    }
}
