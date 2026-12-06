#!/usr/bin/env python3
# This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
# compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
# Apache Software Foundation (ASF) under the Apache License, Version 2.0;
# see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.
"""Extract the fields of every asc `*Node.java` class (WP0b, DESIGN.md §2.3, §4).

Usage:
  gen_ast_fields.py dump   [--java DIR]            # table: class, superclass, line, fields
  gen_ast_fields.py json   [--java DIR]            # the same as JSON
  gen_ast_fields.py check  [--java DIR] [--rust DIR]  # every Java instance field is mapped
  gen_ast_fields.py tokens [--java DIR] > ../syntax/src/token.rs   # Tokens.java -> TokenKind

The Rust AST is written by hand (idiomatic types, shared payloads), so this
script does not emit Rust. It is the completeness oracle instead: `check`
verifies that every instance field of every `*Node.java` class appears in
`tools/asc_rs/syntax/src/ast/*.rs` as a `// java-field: Class.field -> rust`
mapping comment, and that no mapping names a field Java does not have.
"""

import json
import os
import re
import sys

DEFAULT_JAVA = os.path.expanduser(
    "~/Code/ref/flex-sdk/modules/asc/src/java/macromedia/asc/parser")
DEFAULT_RUST = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                            "..", "syntax", "src", "ast")

MODIFIERS = {"public", "private", "protected", "static", "final",
             "transient", "volatile"}


def strip_comments_and_strings(src):
    """Blank out comments and string/char literals, keeping newlines."""
    out = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif src.startswith("/*", i):
            j = src.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append("".join(ch if ch == "\n" else " " for ch in src[i:j]))
            i = j
        elif c in "\"'":
            j = i + 1
            while j < n and src[j] != c:
                j += 2 if src[j] == "\\" else 1
            out.append(c + " " * (j - i - 1) + c)
            i = j + 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def split_top(s, sep=","):
    """Split on `sep` outside <>, (), [], {}."""
    parts, depth, cur = [], 0, []
    for ch in s:
        if ch in "<([{":
            depth += 1
        elif ch in ">)]}":
            depth -= 1
        if ch == sep and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    parts.append("".join(cur))
    return parts


CLASS_RE = re.compile(
    r"\b(?:public\s+|abstract\s+|final\s+)*class\s+(\w+)(?:\s+extends\s+(\w+))?")


def parse_file(path):
    raw = open(path, encoding="utf-8", errors="replace").read()
    src = strip_comments_and_strings(raw)
    m = CLASS_RE.search(src)
    if not m:
        return None
    cls, sup = m.group(1), m.group(2) or None
    body_start = src.index("{", m.end())
    fields = []
    depth = 0
    stmt_start = body_start + 1
    i = body_start
    paren = 0
    while i < len(src):
        ch = src[i]
        if ch == "(":
            paren += 1
        elif ch == ")":
            paren -= 1
        elif ch == "{":
            if depth == 1 and paren == 0:
                # Start of a method/initializer/inner class body, or an
                # array initializer inside a field declaration.
                head = src[stmt_start:i]
                if "=" in head and "(" not in head.split("=")[0]:
                    pass  # array initializer: part of a field declaration
                else:
                    stmt_start = None
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 1 and stmt_start is None:
                stmt_start = i + 1
            if depth == 0:
                break
        elif ch == ";" and depth == 1 and paren == 0 and stmt_start is not None:
            decl = src[stmt_start:i]
            line = raw.count("\n", 0, stmt_start + len(decl) - len(decl.lstrip())) + 1
            fields.extend(parse_decl(decl, line))
            stmt_start = i + 1
        i += 1
    return {"class": cls, "super": sup, "file": os.path.basename(path),
            "fields": fields}


def parse_decl(decl, line):
    decl = " ".join(decl.split())
    if not decl or decl.startswith("import ") or decl.startswith("package "):
        return []
    lhs_all = split_top(decl, "=")[0] if "=" in decl else decl
    # Method declarations without bodies (abstract) contain '('.
    head = decl.split("=")[0]
    if "(" in head:
        return []
    toks = head.split()
    mods = []
    while toks and toks[0] in MODIFIERS:
        mods.append(toks.pop(0))
    if not toks:
        return []
    # The remaining head is "Type name[, name2...]" (initializers removed per name below).
    rest = decl[len(" ".join(mods)):].strip() if mods else decl
    parts = split_top(rest, ",")
    first = parts[0].strip()
    m = re.match(r"^(.*?[\w>\]])\s+(\w+)\s*(\[\])?\s*(=.*)?$", first)
    if not m:
        return []
    jtype = m.group(1).strip() + (m.group(3) or "")
    names = [(m.group(2), (m.group(4) or "")[1:].strip() or None)]
    for p in parts[1:]:
        mm = re.match(r"^\s*(\w+)\s*(=.*)?$", p)
        if mm:
            names.append((mm.group(1), (mm.group(2) or "")[1:].strip() or None))
    static = "static" in mods
    vis = next((x for x in ("public", "private", "protected") if x in mods), "package")
    return [{"name": nm, "type": jtype, "static": static, "final": "final" in mods,
             "vis": vis, "init": init, "line": line} for nm, init in names]


def load(java_dir):
    out = {}
    for fn in sorted(os.listdir(java_dir)):
        if fn.endswith("Node.java") or fn == "Node.java":
            info = parse_file(os.path.join(java_dir, fn))
            if info:
                out[info["class"]] = info
    return out


def instance_fields(info):
    return [f for f in info["fields"] if not f["static"]]


MAP_RE = re.compile(r"^\s*//\s*java-field:\s*(\w+)\.(\w+)\s*->\s*(.+?)\s*$")


def load_mappings(rust_dir):
    maps = {}
    for root, _dirs, files in os.walk(rust_dir):
        for fn in files:
            if fn.endswith(".rs"):
                p = os.path.join(root, fn)
                for ln, text in enumerate(open(p, encoding="utf-8"), 1):
                    m = MAP_RE.search(text)
                    if m:
                        maps.setdefault((m.group(1), m.group(2)), []).append(
                            (os.path.relpath(p, rust_dir), ln, m.group(3)))
    return maps


# ---------------------------------------------------------------------------
# Tokens.java -> syntax/src/token.rs

# Words used to split the run-together Java token names into UpperCamelCase.
TOKEN_WORDS = sorted("""
    minus not equals strict modulus assign bitwise and logical left right paren
    mult comma dot double triple less than div colon semi question mark at sign
    bracket xor brace or plus shift greater unsigned identifier number literal
    regexp string neg min long xml part markup text tag end start attribute doc
    comment block slash eol eos empty error
""".split(), key=len, reverse=True)

FIRST_KEYWORD, LAST_KEYWORD = "ABSTRACT", "WITH"


def camel_token(name, is_keyword):
    low = name.lower()
    if is_keyword:
        return low.capitalize()
    out, i = [], 0
    while i < len(low):
        for w in TOKEN_WORDS:
            if low.startswith(w, i):
                out.append(w.capitalize())
                i += len(w)
                break
        else:
            raise SystemExit(f"gen_ast_fields: cannot split token name {name}")
    return "".join(out)


def gen_tokens(java_dir):
    src = open(os.path.join(java_dir, "Tokens.java"), encoding="utf-8").read()
    values = {}
    order = []
    for name, expr in re.findall(r"public static final int (\w+)\s*=\s*([^;]+);", src):
        expr = " ".join(expr.split())
        m = re.fullmatch(r"(\w+)\s*-\s*(\d+)", expr)
        values[name] = values[m.group(1)] - int(m.group(2)) if m else int(expr)
        order.append(name)

    def str_array(arr_name):
        m = re.search(arr_name + r"\s*=\s*\{(.*?)\};", src, re.S)
        out = []
        for line in m.group(1).split("\n"):
            i = 0
            while i < len(line):
                if line.startswith("//", i):
                    break  # line comment (outside a string literal)
                if line[i] == '"':
                    j = i + 1
                    while line[j] != '"':
                        j += 2 if line[j] == "\\" else 1
                    out.append(json.loads(line[i:j + 1]))
                    i = j + 1
                else:
                    i += 1
        return out

    class_names = str_array("tokenClassNames")
    to_string = str_array("tokenToString")
    assert len(class_names) == len(to_string), "tokenClassNames/tokenToString differ in length"

    kw = False
    variants = []  # (rust, java, value)
    seen = {}
    for name in order:
        if not name.endswith("_TOKEN"):
            continue
        base = name[: -len("_TOKEN")]
        if base == FIRST_KEYWORD:
            kw = True
        v = values[name]
        if base in ("FIRST", "LAST"):
            continue
        variants.append((camel_token(base, kw), name, v))
        if base == LAST_KEYWORD:
            kw = False
        assert v not in seen, f"duplicate token value {v}: {name} and {seen[v]}"
        seen[v] = name
    first, last = values["FIRST_TOKEN"], values["LAST_TOKEN"]
    first_v = next(r for r, _j, v in variants if v == first)
    last_v = next(r for r, _j, v in variants if v == last)

    o = []
    w = o.append
    w(RUST_HEADER)
    w("// @generated by tools/asc_rs/scripts/gen_ast_fields.py tokens from Tokens.java;\n")
    w("// the `Token` struct at the end is part of the template in that script.\n")
    w("// Do not edit; re-run the script.\n\n")
    w("//! Token classes (`Tokens.java`) and token instances (`Token.java`).\n//!\n")
    w("//! [`TokenKind`] discriminants are the Java `*_TOKEN` constants, so a\n")
    w("//! `TokenKind as i32` is the Java `int` (DESIGN.md §3, NAMING.md N4). AST\n")
    w("//! fields that hold a token class in Java (`op`, `kind`, selector modes)\n")
    w("//! store a `TokenKind`.\n\n")
    w("use asc_abc::jvm::{Wtf8, Wtf8Buf};\n\n")
    w("/// A token class (`Tokens.*_TOKEN`).\n")
    w("#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]\n#[repr(i32)]\npub enum TokenKind {\n")
    for r, j, v in variants:
        w(f"    /// `{j}`\n    {r} = {v},\n")
    w("}\n\n")
    w("impl TokenKind {\n")
    w(f"    /// `Tokens.FIRST_TOKEN` (= `EOS_TOKEN`).\n    pub const FIRST: TokenKind = TokenKind::{first_v};\n")
    w(f"    /// `Tokens.LAST_TOKEN` (= `ERROR_TOKEN`).\n    pub const LAST: TokenKind = TokenKind::{last_v};\n\n")
    w("    /// Every token class, in Java declaration order (`EOS_TOKEN` first).\n")
    w("    pub const ALL: &'static [TokenKind] = &[\n")
    for r, _j, _v in variants:
        w(f"        TokenKind::{r},\n")
    w("    ];\n\n")
    w("    /// The Java `int` value.\n    #[inline]\n    pub const fn value(self) -> i32 {\n        self as i32\n    }\n\n")
    w("    /// The token class with Java value `v`, if any.\n    pub const fn from_i32(v: i32) -> Option<TokenKind> {\n        Some(match v {\n")
    for r, _j, v in variants:
        w(f"            {v} => TokenKind::{r},\n")
    w("            _ => return None,\n        })\n    }\n\n")
    w("    /// The Java constant name, for dumps.\n    pub const fn java_name(self) -> &'static str {\n        match self {\n")
    for r, j, _v in variants:
        w(f"            TokenKind::{r} => \"{j}\",\n")
    w("        }\n    }\n\n")
    w("    /// `Token.getTokenClassName(int)`: the entry of `Tokens.tokenClassNames`.\n")
    w("    // java: Token.java:73 getTokenClassName(int)\n")
    w("    pub fn class_name(self) -> &'static str {\n        token_class_name(self as i32)\n    }\n\n")
    w("    /// The entry of `Tokens.tokenToString` (source text of the token class).\n")
    w("    pub fn to_source_string(self) -> &'static str {\n        TOKEN_TO_STRING[(-(self as i32)) as usize]\n    }\n}\n\n")
    w("/// `Token.getTokenClassName(int)` on a raw Java value. Like Java, it\n")
    w("/// indexes `tokenClassNames` with `-token_class`; values outside the table\n")
    w("/// are an internal error (Java: `ArrayIndexOutOfBoundsException`).\n")
    w("// java: Token.java:73 getTokenClassName(int)\n")
    w("pub fn token_class_name(token_class: i32) -> &'static str {\n")
    w("    let index = usize::try_from(-i64::from(token_class)).ok();\n")
    w("    index\n        .and_then(|i| TOKEN_CLASS_NAMES.get(i))\n")
    w("        .expect(\"asc: token class out of range\")\n}\n\n")
    for arr, data in (("TOKEN_CLASS_NAMES", class_names), ("TOKEN_TO_STRING", to_string)):
        java = "tokenClassNames" if arr == "TOKEN_CLASS_NAMES" else "tokenToString"
        w(f"/// `Tokens.{java}`, indexed by `-token_class`.\n")
        w(f"pub static {arr}: [&str; {len(data)}] = [\n")
        for x in data:
            w(f"    {json.dumps(x)},\n")
        w("];\n\n")
    w(TOKEN_TEMPLATE)
    return "".join(o)


RUST_HEADER = """// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

"""

TOKEN_TEMPLATE = """/// Java `Token`: a token class plus its lexeme.
///
/// The lexeme is WTF-8 because string literal escapes can produce lone
/// surrogates (DESIGN.md §2.2).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Token {
    // java-field: Token.tokenClass -> class
    pub class: TokenKind,
    // java-field: Token.lexeme -> lexeme
    pub lexeme: Option<Wtf8Buf>,
}

impl Token {
    // java: Token.java:31 Token(int,String)
    pub fn new(class: TokenKind, lexeme: Option<Wtf8Buf>) -> Self {
        Token { class, lexeme }
    }

    /// `set(int, String)` and `set(int)` (the latter with `None`).
    // java: Token.java:22 set(int,String) + :28
    pub fn set(&mut self, class: TokenKind, lexeme: Option<Wtf8Buf>) {
        self.class = class;
        self.lexeme = lexeme;
    }

    /// `getTokenText()`: the lexeme, without the quotes for string literals.
    ///
    /// Java takes `substring(1, length() - 1)` in UTF-16 units; a string
    /// literal lexeme starts and ends with a quote, so this drops one unit at
    /// each end.
    // java: Token.java:48 getTokenText()
    pub fn token_text(&self) -> Option<Wtf8Buf> {
        let lexeme = self.lexeme.as_deref()?;
        if self.class != TokenKind::StringLiteral {
            return Some(lexeme.to_owned());
        }
        let units: Vec<u16> = lexeme.code_units().collect();
        Some(if units.len() <= 1 {
            Wtf8Buf::new()
        } else {
            Wtf8Buf::from_utf16(&units[1..units.len() - 1])
        })
    }

    /// `getTokenSource()`: the raw lexeme.
    // java: Token.java:57 getTokenSource()
    pub fn token_source(&self) -> Option<&Wtf8> {
        self.lexeme.as_deref()
    }
}
"""


def main(argv):
    mode = argv[1] if len(argv) > 1 else "dump"
    java_dir, rust_dir = DEFAULT_JAVA, DEFAULT_RUST
    if "--java" in argv:
        java_dir = argv[argv.index("--java") + 1]
    if "--rust" in argv:
        rust_dir = argv[argv.index("--rust") + 1]
    classes = load(java_dir)
    if mode == "json":
        json.dump(classes, sys.stdout, indent=1)
        print()
    elif mode == "dump":
        for cls, info in classes.items():
            print(f"{cls} : {info['super'] or '-'}  ({info['file']})")
            for f in info["fields"]:
                st = "static " if f["static"] else ""
                init = f" = {f['init']}" if f["init"] else ""
                print(f"    {f['line']:4} {f['vis']:9} {st}{f['type']} {f['name']}{init}")
    elif mode == "check":
        maps = load_mappings(rust_dir)
        errors = 0
        want = set()
        for cls, info in classes.items():
            for f in instance_fields(info):
                want.add((cls, f["name"]))
                if (cls, f["name"]) not in maps:
                    print(f"MISSING  {cls}.{f['name']}  ({info['file']}:{f['line']} {f['type']})")
                    errors += 1
        for key, sites in sorted(maps.items()):
            if key not in want:
                for (p, ln, _r) in sites:
                    print(f"UNKNOWN  {key[0]}.{key[1]}  ({p}:{ln})")
                    errors += 1
        total = len(want)
        print(f"{total} Java instance fields in {len(classes)} classes; "
              f"{total - sum(1 for k in want if k not in maps)} mapped; {errors} problem(s)")
        return 1 if errors else 0
    elif mode == "tokens":
        sys.stdout.write(gen_tokens(java_dir))
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
