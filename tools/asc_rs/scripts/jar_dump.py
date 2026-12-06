#!/usr/bin/env python3
# This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
# compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
# Apache Software Foundation (ASF) under the Apache License, Version 2.0;
# see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.
"""Jar oracle (WP0g, DESIGN.md §0.9, §5): compare tools/asc_rs/reference/asc.jar with the Java source.

No JVM is used: the jar is read with `zipfile` and a small classfile parser, the Java
source with a small tokenizer and member scanner. The jar was built with full debug
info (`-g`, class version 51), so every instruction carries a source line. That makes a
line-exact comparison possible:

  * class set          classes in the jar vs. top-level/nested/anonymous classes in the source
  * members            methods (name + erased simple parameter types) and fields
  * constants          `static final` ConstantValue attributes vs. the source initializers
  * per source region  (method body, field initializer, initializer block), using the
                       LineNumberTable to attribute every jar instruction to a source region:
      - jar code on a source line that is blank/comment, outside every region, or inside a
        region of another method
      - statement lines that have code in the source but no instruction in the jar
      - string constants (ldc) vs. string literals (with constant folding / constant refs)
      - invoked method names and `new X` vs. the calls written in the source
      - bytecode length vs. an empty/non-empty source body

Usage:
  jar_dump.py diff     [--jar JAR] [--java DIR] [--all] [--class SUBSTR] [--verbose]
  jar_dump.py dump     [--jar JAR] [--class SUBSTR]          # JSON: classes, methods, code lengths
  jar_dump.py classes  [--jar JAR] [--java DIR]              # class-set comparison only
  jar_dump.py dead     [--java DIR] [--class SUBSTR]          # source javac drops (constant conditions)
  jar_dump.py metadata [--repo ROOT]                         # metadata surviving in reference ABCs

`diff` prints candidates; a human triages them into PORTING.md "JAR divergences".
"""

import argparse
import json
import os
import re
import struct
import sys
import zipfile
import zlib
import lzma
from collections import Counter, defaultdict

HOME = os.path.expanduser("~")
DEFAULT_REPO = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", ".."))
DEFAULT_JAR = os.path.join(DEFAULT_REPO, "tools", "asc_rs", "reference", "asc.jar")
DEFAULT_JAVA = os.path.join(HOME, "Code", "ref", "flex-sdk", "modules", "asc", "src", "java")

# Java files (top-level class names, by binary-name prefix) that DESIGN.md §3 leaves out of
# scope. `diff` skips them unless --all is given.
OUT_OF_SCOPE = (
    "adobe/",
    "macromedia/asc/embedding/LintEvaluator",
    "macromedia/asc/embedding/BatchCompiler",
    "macromedia/asc/embedding/Shell",
    "macromedia/asc/embedding/SanityCompilerHandler",
    "macromedia/asc/embedding/CompilerPlug",
    "macromedia/asc/embedding/SwfMaker",
    "macromedia/abc/Printer",
    "macromedia/abc/Scanner",
    "macromedia/asc/util/CompilerProfiler",
    "macromedia/asc/util/ProfileController",
    "macromedia/asc/util/Decimal128",
    "macromedia/asc/util/DenselyPackedDecimal",
)


def in_scope(binary_name):
    # Prefix match: also covers nested classes and Decimal128Context.
    return not any(binary_name.startswith(p) for p in OUT_OF_SCOPE)


# ---------------------------------------------------------------------------------------------
# Classfile parser
# ---------------------------------------------------------------------------------------------

ACC_STATIC = 0x0008
ACC_FINAL = 0x0010
ACC_BRIDGE = 0x0040
ACC_SYNTHETIC = 0x1000
ACC_INTERFACE = 0x0200


def decode_mutf8(b):
    """Java 'modified UTF-8' to a Python str (lone surrogates kept as code points)."""
    b = b.replace(b"\xc0\x80", b"\x00")
    s = b.decode("utf-8", errors="surrogatepass")
    # Pair up surrogates encoded as two 3-byte sequences, as Java's String would.
    return s.encode("utf-16-le", errors="surrogatepass").decode("utf-16-le", errors="surrogatepass")


class Reader:
    def __init__(self, data, pos=0):
        self.d = data
        self.p = pos

    def u1(self):
        v = self.d[self.p]
        self.p += 1
        return v

    def u2(self):
        v = struct.unpack_from(">H", self.d, self.p)[0]
        self.p += 2
        return v

    def u4(self):
        v = struct.unpack_from(">I", self.d, self.p)[0]
        self.p += 4
        return v

    def take(self, n):
        v = self.d[self.p:self.p + n]
        self.p += n
        return v


class ClassFile:
    """Just enough of JVMS §4 for the oracle."""

    def __init__(self, data):
        r = Reader(data)
        if r.u4() != 0xCAFEBABE:
            raise ValueError("not a class file")
        self.minor, self.major = r.u2(), r.u2()
        n = r.u2()
        cp = [None] * n
        i = 1
        while i < n:
            tag = r.u1()
            if tag == 1:
                cp[i] = ("Utf8", decode_mutf8(r.take(r.u2())))
            elif tag == 3:
                cp[i] = ("Integer", struct.unpack(">i", r.take(4))[0])
            elif tag == 4:
                cp[i] = ("Float", struct.unpack(">f", r.take(4))[0])
            elif tag == 5:
                cp[i] = ("Long", struct.unpack(">q", r.take(8))[0])
                i += 1
            elif tag == 6:
                cp[i] = ("Double", struct.unpack(">d", r.take(8))[0])
                i += 1
            elif tag == 7:
                cp[i] = ("Class", r.u2())
            elif tag == 8:
                cp[i] = ("String", r.u2())
            elif tag in (9, 10, 11):
                cp[i] = ({9: "Fieldref", 10: "Methodref", 11: "InterfaceMethodref"}[tag], r.u2(), r.u2())
            elif tag == 12:
                cp[i] = ("NameAndType", r.u2(), r.u2())
            elif tag == 15:
                cp[i] = ("MethodHandle", r.u1(), r.u2())
            elif tag == 16:
                cp[i] = ("MethodType", r.u2())
            elif tag == 18:
                cp[i] = ("InvokeDynamic", r.u2(), r.u2())
            else:
                raise ValueError("constant pool tag %d" % tag)
            i += 1
        self.cp = cp
        self.access = r.u2()
        self.name = self.class_name(r.u2())
        sup = r.u2()
        self.super_name = self.class_name(sup) if sup else None
        self.interfaces = [self.class_name(r.u2()) for _ in range(r.u2())]
        self.fields = [self._member(r) for _ in range(r.u2())]
        self.methods = [self._member(r) for _ in range(r.u2())]
        self.attributes = self._attributes(r)
        self.source_file = None
        if "SourceFile" in self.attributes:
            self.source_file = self.utf8(struct.unpack(">H", self.attributes["SourceFile"])[0])
        for m in self.methods:
            m["code"] = self._code(m["attributes"].get("Code"))
        for f in self.fields:
            cv = f["attributes"].get("ConstantValue")
            f["constant"] = self.constant_value(struct.unpack(">H", cv)[0]) if cv else None

    def utf8(self, i):
        return self.cp[i][1]

    def class_name(self, i):
        return self.utf8(self.cp[i][1])

    def constant_value(self, i):
        e = self.cp[i]
        if e[0] == "String":
            return self.utf8(e[1])
        return e[1]

    def ref(self, i):
        """(owner, name, descriptor) of a Fieldref/Methodref/InterfaceMethodref."""
        _, ci, nti = self.cp[i]
        _, ni, di = self.cp[nti]
        return self.class_name(ci), self.utf8(ni), self.utf8(di)

    def _attributes(self, r):
        out = {}
        for _ in range(r.u2()):
            name = self.utf8(r.u2())
            out[name] = r.take(r.u4())
        return out

    def _member(self, r):
        access = r.u2()
        name = self.utf8(r.u2())
        desc = self.utf8(r.u2())
        return {"access": access, "name": name, "desc": desc, "attributes": self._attributes(r)}

    def _code(self, raw):
        if raw is None:
            return None
        r = Reader(raw)
        max_stack, max_locals = r.u2(), r.u2()
        code = r.take(r.u4())
        r.take(8 * r.u2())  # exception table
        lnt = []
        for _ in range(r.u2()):
            name = self.utf8(r.u2())
            body = r.take(r.u4())
            if name == "LineNumberTable":
                br = Reader(body)
                for _ in range(br.u2()):
                    lnt.append((br.u2(), br.u2()))
        lnt.sort()
        return {"max_stack": max_stack, "max_locals": max_locals, "bytes": code, "lnt": lnt,
                "insns": list(walk_bytecode(code))}


# Operand byte counts for fixed-length opcodes (JVMS §6.5). -1 = variable (switches, wide).
_OPLEN = [0] * 256
for _op in list(range(0x10, 0x11)) + [0x12, 0xbc] + list(range(0x15, 0x1a)) + list(range(0x36, 0x3b)) + [0xa9]:
    _OPLEN[_op] = 1
for _op in [0x11, 0x13, 0x14, 0x84, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xbb, 0xbd, 0xc0, 0xc1,
            0xc6, 0xc7] + list(range(0x99, 0xa9)):
    _OPLEN[_op] = 2
_OPLEN[0xc5] = 3  # multianewarray
for _op in (0xb9, 0xba, 0xc8, 0xc9):  # invokeinterface, invokedynamic, goto_w, jsr_w
    _OPLEN[_op] = 4
for _op in (0xaa, 0xab, 0xc4):
    _OPLEN[_op] = -1


def walk_bytecode(code):
    """Yield (pc, opcode, cp_index_or_None)."""
    pc = 0
    n = len(code)
    while pc < n:
        op = code[pc]
        ln = _OPLEN[op]
        idx = None
        if op == 0xaa:  # tableswitch
            p = (pc + 4) & ~3
            lo, hi = struct.unpack_from(">ii", code, p + 4)
            nxt = p + 12 + 4 * (hi - lo + 1)
        elif op == 0xab:  # lookupswitch
            p = (pc + 4) & ~3
            npairs = struct.unpack_from(">i", code, p + 4)[0]
            nxt = p + 8 + 8 * npairs
        elif op == 0xc4:  # wide
            nxt = pc + (6 if code[pc + 1] == 0x84 else 4)
        else:
            nxt = pc + 1 + ln
            if op == 0x12:
                idx = code[pc + 1]
            elif op == 0x10:  # bipush: the immediate value
                idx = struct.unpack_from(">b", code, pc + 1)[0]
            elif op == 0x11:  # sipush
                idx = struct.unpack_from(">h", code, pc + 1)[0]
            elif op in (0x13, 0x14, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xbb, 0xbd,
                        0xc0, 0xc1, 0xc5):
                idx = struct.unpack_from(">H", code, pc + 1)[0]
        yield pc, op, idx
        pc = nxt


OP_LDC = (0x12, 0x13, 0x14)
OP_INVOKE = (0xb6, 0xb7, 0xb8, 0xb9)
OP_FIELD = (0xb2, 0xb3, 0xb4, 0xb5)
OP_NEW = 0xbb


def line_of(lnt, pc):
    line = None
    for start, ln in lnt:
        if start <= pc:
            line = ln
        else:
            break
    return line


def simple_type(t):
    """Descriptor component or Java source type -> erased simple name, e.g. `Map`, `int[]`."""
    t = t.replace("/", ".")
    t = t.split(".")[-1]
    return t.split("$")[-1]


_PRIM = {"B": "byte", "C": "char", "D": "double", "F": "float", "I": "int", "J": "long", "S": "short",
         "Z": "boolean", "V": "void"}


def desc_params(desc):
    """`(ILjava/lang/String;[I)V` -> ['int', 'String', 'int[]']"""
    out = []
    i = 1
    while desc[i] != ")":
        dims = 0
        while desc[i] == "[":
            dims += 1
            i += 1
        if desc[i] == "L":
            j = desc.index(";", i)
            name = simple_type(desc[i + 1:j])
            i = j + 1
        else:
            name = _PRIM[desc[i]]
            i += 1
        out.append(name + "[]" * dims)
    return out


def desc_field_type(desc):
    return desc_params("(" + desc + ")V")[0]


def load_jar(path):
    classes = {}
    with zipfile.ZipFile(path) as z:
        for n in z.namelist():
            if n.endswith(".class"):
                cf = ClassFile(z.read(n))
                classes[cf.name] = cf
    return classes


# ---------------------------------------------------------------------------------------------
# Java source reader
# ---------------------------------------------------------------------------------------------

JAVA_KEYWORDS = set("""abstract assert boolean break byte case catch char class const continue default do
double else enum extends final finally float for goto if implements import instanceof int interface long
native new package private protected public return short static strictfp super switch synchronized this
throw throws transient try void volatile while true false null""".split())
MODIFIERS = set("public private protected static final abstract native synchronized transient volatile "
                "strictfp".split())

_TOKEN_RE = re.compile(r"""
    (?P<ws>[ \t\f\r]+)
  | (?P<nl>\n)
  | (?P<lc>//[^\n]*)
  | (?P<bc>/\*.*?\*/)
  | (?P<str>"(?:[^"\\\n]|\\.)*")
  | (?P<chr>'(?:[^'\\\n]|\\.)+')
  | (?P<num>(?:0[xX][0-9a-fA-F]+[lL]?)|(?:(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?[fFdDlL]?))
  | (?P<id>[A-Za-z_$][A-Za-z0-9_$]*)
  | (?P<op>>>>=|<<=|>>=|>>>|\.\.\.|==|!=|<=|>=|&&|\|\||\+\+|--|\+=|-=|\*=|/=|%=|&=|\|=|\^=|<<|[-+*/%=<>!~?:;,.(){}\[\]&|^@])
""", re.S | re.X)


def decode_java_literal(body):
    out = []
    i = 0
    while i < len(body):
        c = body[i]
        if c != "\\":
            out.append(c)
            i += 1
            continue
        i += 1
        c = body[i]
        if c == "u":
            while body[i] == "u":
                i += 1
            out.append(chr(int(body[i:i + 4], 16)))
            i += 4
        elif c in "01234567":
            j = i
            lim = 3 if c in "0123" else 2
            while j < len(body) and j - i < lim and body[j] in "01234567":
                j += 1
            out.append(chr(int(body[i:j], 8)))
            i = j
        else:
            out.append({"b": "\b", "t": "\t", "n": "\n", "f": "\f", "r": "\r", '"': '"', "'": "'",
                        "\\": "\\"}[c])
            i += 1
    return "".join(out)


class Tok:
    __slots__ = ("kind", "text", "line", "value", "anon")

    def __init__(self, kind, text, line, value=None):
        self.kind, self.text, self.line, self.value = kind, text, line, value
        self.anon = False  # `new` that starts an anonymous class

    def __repr__(self):
        return "%s@%d" % (self.text, self.line)


def tokenize(src):
    toks = []
    line = 1
    pos = 0
    comment_lines = set()
    while pos < len(src):
        m = _TOKEN_RE.match(src, pos)
        if not m:
            # Unknown character (e.g. a Unicode identifier char); skip it.
            pos += 1
            continue
        kind = m.lastgroup
        text = m.group()
        if kind == "nl":
            line += 1
        elif kind in ("lc", "bc"):
            for k in range(text.count("\n") + 1):
                comment_lines.add(line + k)
            line += text.count("\n")
        elif kind != "ws":
            val = None
            if kind == "str":
                val = decode_java_literal(text[1:-1])
            toks.append(Tok(kind, text, line, val))
        pos = m.end()
    return toks, comment_lines, line


def match_close(toks, i):
    """toks[i] is an opening bracket; return the index of its partner."""
    o = toks[i].text
    c = {"(": ")", "{": "}", "[": "]"}[o]
    depth = 0
    for j in range(i, len(toks)):
        t = toks[j].text
        if toks[j].kind != "op":
            continue
        if t == o:
            depth += 1
        elif t == c:
            depth -= 1
            if depth == 0:
                return j
    raise ValueError("unbalanced %s at line %d" % (o, toks[i].line))


def skip_angles(toks, i):
    """toks[i] is '<' of a type argument/parameter list; return index after the matching '>'."""
    depth = 0
    j = i
    while j < len(toks):
        t = toks[j].text
        if t == "<":
            depth += 1
        elif t == ">":
            depth -= 1
        elif t == ">>":
            depth -= 2
        elif t == ">>>":
            depth -= 3
        j += 1
        if depth <= 0:
            return j
    return j


def erase_type(tokens):
    """Tokens of a source type -> erased simple name (`java.util.List<String>[]` -> `List[]`)."""
    parts = []
    depth = 0
    for t in tokens:
        if t.text == "<":
            depth += 1
        elif t.text == ">":
            depth -= 1
        elif t.text == ">>":
            depth -= 2
        elif t.text == ">>>":
            depth -= 3
        elif depth == 0 and (t.kind == "id" and t.text != "final" or t.text in ("[", "]", "...", ".")):
            parts.append(t.text)
    s = "".join(parts).replace("...", "[]")
    base = s.split("[")[0]
    dims = s.count("[")
    return simple_type(base) + "[]" * dims


class SrcClass:
    def __init__(self, binary, simple, kind, decl_line, static, outer):
        self.binary = binary
        self.simple = simple
        self.kind = kind  # 'class' | 'interface' | 'anon' | 'local'
        self.decl_line = decl_line
        self.static = static
        self.outer = outer
        self.start = self.end = decl_line
        self.methods = []  # Region
        self.fields = []   # dict(name, type, static, final, init_tokens, line)
        self.regions = []  # every Region (methods, field inits, init blocks)
        self.anon_counter = 0
        self.local_counter = Counter()
        self.type_params = set()
        self.supers = []   # simple names after extends/implements
        self.has_ctor = False
        self.file = None


class Region:
    def __init__(self, cls, kind, name, params, decl_line, start, end, tokens, static=False):
        self.cls = cls
        self.kind = kind  # 'method' | 'ctor' | 'field' | 'init' | 'clinit'
        self.name = name
        self.params = params
        self.decl_line = decl_line
        self.start = start
        self.end = end
        self.tokens = tokens  # own tokens, nested class bodies excluded
        self.static = static
        self.abstract = False

    def jar_method(self):
        if self.kind in ("ctor", "init", "field") and not self.static:
            return "<init>"
        if self.kind in ("clinit", "field"):
            return "<clinit>"
        return self.name

    def label(self):
        if self.kind in ("method", "ctor"):
            return "%s(%s)" % (self.name, ",".join(self.params))
        return "%s %s" % (self.kind, self.name)


class SourceFile:
    def __init__(self, path, binary_prefix):
        self.path = path
        with open(path, encoding="utf-8", errors="surrogateescape") as f:
            self.text = f.read()
        self.lines = self.text.split("\n")
        self.toks, self.comment_lines, self.nlines = tokenize(self.text)
        self.lines_with_tokens = {t.line for t in self.toks}
        self.prefix = binary_prefix  # e.g. "macromedia/asc/parser/"
        self.classes = []
        self.static_imports = []  # simple class names
        self._parse()

    # -- top level --------------------------------------------------------------------------
    def _parse(self):
        toks = self.toks
        i = 0
        while i < len(toks):
            t = toks[i]
            if t.text in ("package", "import"):
                if t.text == "import" and toks[i + 1].text == "static":
                    names = []
                    k = i + 2
                    while toks[k].text != ";":
                        if toks[k].kind == "id":
                            names.append(toks[k].text)
                        k += 1
                    # `import static a.b.C.*;` -> C ; `import static a.b.C.NAME;` -> C
                    star = toks[k - 1].text == "*"
                    if names:
                        self.static_imports.append(names[-1] if star else names[-2] if len(names) > 1 else names[-1])
                while toks[i].text != ";":
                    i += 1
                i += 1
                continue
            if t.text in ("class", "interface", "enum"):
                i = self._type_decl(i, None, static=True)
                continue
            i += 1

    def _type_decl(self, i, outer, static):
        toks = self.toks
        kind = toks[i].text
        name = toks[i + 1].text
        binary = (outer.binary + "$" + name) if outer else self.prefix + name
        c = SrcClass(binary, name, kind, self._decl_start_line(i), static or kind == "interface" or
                     (outer is not None and outer.kind == "interface"), outer)
        c.file = self
        self.classes.append(c)
        j = i + 2
        if toks[j].text == "<":
            j2 = skip_angles(toks, j)
            c.type_params |= {t.text for t in toks[j:j2] if t.kind == "id"}
            j = j2
        while toks[j].text != "{":
            if toks[j].kind == "id" and toks[j].text not in ("extends", "implements") and \
                    toks[j + 1].text not in (".",):
                c.supers.append(toks[j].text)
            if toks[j].text == "<":
                j = skip_angles(toks, j)
                continue
            j += 1
        return self._body(j, c)

    def _decl_start_line(self, i):
        """Line of the first modifier/annotation before toks[i] (javac positions a class there)."""
        toks = self.toks
        j = i - 1
        while j >= 0:
            if toks[j].text in MODIFIERS:
                j -= 1
                continue
            if toks[j].text == ")":
                d = 0
                k = j
                while k >= 0:
                    if toks[k].text == ")":
                        d += 1
                    elif toks[k].text == "(":
                        d -= 1
                        if d == 0:
                            break
                    k -= 1
                k -= 1
            else:
                k = j
            if k >= 1 and toks[k].kind == "id" and toks[k - 1].text == "@":
                j = k - 2
                continue
            break
        return toks[j + 1].line

    def _body(self, i, c):
        """toks[i] == '{' of a class body. Parses members; returns the index after '}'."""
        toks = self.toks
        end = match_close(toks, i)
        c.start, c.end = toks[i].line, toks[end].line
        j = i + 1
        if c.kind == "enum":
            # Enum constants (no bodies in asc) up to the first ';' at depth 0; javac
            # initialises them in <clinit>.
            s0 = j
            while j < end and toks[j].text != ";":
                if toks[j].kind == "id" and toks[j - 1].text in ("{", ","):
                    c.fields.append({"name": toks[j].text, "type": c.simple, "static": True, "final": True,
                                     "init": [], "line": toks[j].line})
                if toks[j].text in ("(", "{"):
                    j = match_close(toks, j)
                j += 1
            if j > s0:
                c.regions.append(Region(c, "clinit", "enum constants", [], toks[s0].line, toks[s0].line,
                                        toks[j - 1].line, [], static=True))
        while j < end:
            t = toks[j]
            if t.text == ";":
                j += 1
                continue
            mods = set()
            k = j
            while True:
                if toks[k].text == "@" and toks[k + 1].text != "interface":
                    k += 2
                    while toks[k].text == "." :
                        k += 2
                    if toks[k].text == "(":
                        k = match_close(toks, k) + 1
                    continue
                if toks[k].text in MODIFIERS:
                    mods.add(toks[k].text)
                    k += 1
                    continue
                break
            if toks[k].text in ("class", "interface", "enum"):
                j = self._type_decl(k, c, static="static" in mods)
                continue
            if toks[k].text == "{":
                close = match_close(toks, k)
                kind = "clinit" if "static" in mods else "init"
                own = self._scan_code(k + 1, close, c)
                c.regions.append(Region(c, kind, "{}", [], toks[k].line, toks[k].line, toks[close].line, own,
                                        static="static" in mods))
                j = close + 1
                continue
            # Member: [<T>] Type name (  |  Type name [= init] [, name [= init]] ;
            type_params = set()
            if toks[k].text == "<":
                k2 = skip_angles(toks, k)
                type_params = {x.text for x in toks[k:k2] if x.kind == "id"}
                k = k2
            m = k
            while toks[m].text not in ("(", "=", ";", ","):
                if toks[m].text == "<":
                    m = skip_angles(toks, m)
                    continue
                m += 1
            if toks[m].text == "(":
                j = self._method(c, k, m, mods, type_params)
            else:
                j = self._fields(c, k, m, mods)
        return end + 1

    def _method(self, c, k, m, mods, type_params):
        toks = self.toks
        name = toks[m - 1].text
        is_ctor = (m - 1 == k) and name == c.simple
        close = match_close(toks, m)
        params = []
        tparams = c.type_params | type_params
        cur = []
        depth = 0
        for t in toks[m + 1:close]:
            if t.text == "<":
                depth += 1
            elif t.text in (">", ">>", ">>>"):
                depth -= len(t.text)
            if t.text == "," and depth == 0:
                params.append(cur)
                cur = []
            else:
                cur.append(t)
        if cur:
            params.append(cur)
        ptypes = []
        for p in params:
            p = [t for t in p if t.text != "final"]
            # drop annotations
            while p and p[0].text == "@":
                p = p[2:]
            name_idx = len(p) - 1
            while p[name_idx].text in ("[", "]"):
                name_idx -= 1
            ty = p[:name_idx] + p[name_idx + 1:]
            et = erase_type(ty)
            base = et.split("[")[0]
            if base in tparams:
                et = "Object" + et[len(base):]
            ptypes.append(et)
        j = close + 1
        while toks[j].text not in ("{", ";"):
            j += 1
        decl_line = toks[k].line
        if is_ctor:
            c.has_ctor = True
        if toks[j].text == ";":
            r = Region(c, "ctor" if is_ctor else "method", "<init>" if is_ctor else name, ptypes,
                       decl_line, decl_line, toks[j].line, [], static="static" in mods)
            r.abstract = True
            c.methods.append(r)
            return j + 1
        bclose = match_close(toks, j)
        own = self._scan_code(j + 1, bclose, c)
        r = Region(c, "ctor" if is_ctor else "method", "<init>" if is_ctor else name, ptypes,
                   decl_line, toks[j].line, toks[bclose].line, own, static="static" in mods)
        r.body_open = j
        r.body_close = bclose
        c.methods.append(r)
        c.regions.append(r)
        return bclose + 1

    def _fields(self, c, k, m, mods):
        toks = self.toks
        # type = toks[k : m-1], first name = toks[m-1]
        n = m - 1
        while toks[n].text == "]":
            n -= 2
        type_toks = toks[k:n]
        ty = erase_type(type_toks)
        static = "static" in mods or c.kind == "interface"
        final = "final" in mods or c.kind == "interface"
        j = n
        while True:
            name_tok = toks[j]
            j += 1
            dims = 0
            while toks[j].text == "[":
                dims += 1
                j += 2
            init = []
            if toks[j].text == "=":
                s = j + 1
                e = s
                while toks[e].text not in (",", ";"):
                    if toks[e].text == "new":
                        e += 1
                        while toks[e].kind == "id" or toks[e].text == ".":
                            e += 1
                        if toks[e].text == "<":
                            e = skip_angles(toks, e)
                        continue
                    if toks[e].text in ("(", "{", "["):
                        e = match_close(toks, e)
                    e += 1
                own = self._scan_code(s, e, c)
                init = toks[s:e]
                c.regions.append(Region(c, "field", name_tok.text, [], name_tok.line, name_tok.line,
                                        toks[e - 1].line, own, static=static))
                j = e
            c.fields.append({"name": name_tok.text, "type": ty + "[]" * dims, "static": static,
                             "final": final, "init": init, "line": name_tok.line})
            if toks[j].text == ",":
                j += 1
                continue
            return j + 1

    def _scan_code(self, s, e, c):
        """Collect own tokens of toks[s:e]; parse anonymous and local classes inside."""
        toks = self.toks
        own = []
        j = s
        while j < e:
            t = toks[j]
            if t.text == "new" and toks[j + 1].kind == "id":
                # new X<..>(...) { ... }  -> anonymous class
                k = j + 1
                while toks[k].kind == "id" or toks[k].text == ".":
                    k += 1
                if toks[k].text == "<":
                    k = skip_angles(toks, k)
                if toks[k].text == "(":
                    pc = match_close(toks, k)
                    if pc + 1 < e and toks[pc + 1].text == "{":
                        # Arguments are evaluated in the enclosing region.
                        t.anon = True
                        own.append(t)
                        own.extend(self._scan_code(j + 1, pc + 1, c))
                        c.anon_counter += 1
                        anon = SrcClass(c.binary + "$" + str(c.anon_counter), "", "anon", t.line, False, c)
                        anon.file = self
                        anon.base = erase_type(toks[j + 1:k])
                        self.classes.append(anon)
                        j = self._body(pc + 1, anon)
                        continue
            if t.text in ("class", "interface") and toks[j + 1].kind == "id" and \
                    (j == s or toks[j - 1].text in (";", "{", "}", "final", "abstract")):
                # Local class: Outer$1Name (javac 7 numbering per enclosing top class name).
                c.local_counter[toks[j + 1].text] += 1
                name = toks[j + 1].text
                lc = SrcClass(c.binary + "$" + str(c.local_counter[name]) + name, name, "local", t.line, False, c)
                lc.file = self
                self.classes.append(lc)
                b = j + 2
                while toks[b].text != "{":
                    b += 1
                j = self._body(b, lc)
                continue
            own.append(t)
            j += 1
        return own


def load_sources(java_root):
    files = {}
    for root, _, names in os.walk(os.path.join(java_root, "macromedia")):
        for n in sorted(names):
            if not n.endswith(".java"):
                continue
            path = os.path.join(root, n)
            rel = os.path.relpath(path, java_root)
            prefix = os.path.dirname(rel).replace(os.sep, "/") + "/"
            files[rel] = SourceFile(path, prefix)
    return files


# ---------------------------------------------------------------------------------------------
# Compile-time constants (JLS §15.28), enough for string folding and ConstantValue checks
# ---------------------------------------------------------------------------------------------

class Consts:
    """Static final constants of all source classes, evaluated on demand."""

    def __init__(self, sources):
        self.by_class = {}       # binary -> {name: field}
        self.by_simple = defaultdict(list)  # simple class name -> [SrcClass]
        self.by_name = defaultdict(list)    # field name -> [(SrcClass, field)]
        self.classes = {}
        for sf in sources.values():
            for c in sf.classes:
                self.classes[c.binary] = c
                self.by_simple[c.simple].append(c)
                d = {}
                for f in c.fields:
                    if f["final"] and f["init"]:
                        d[f["name"]] = f
                        self.by_name[f["name"]].append((c, f))
                self.by_class[c.binary] = d
        self.cache = {}

    def lookup(self, c, name, _seen=None):
        """Resolve a simple field name from class `c`: own class and its supertypes, then the
        outer classes (an approximation of JLS scoping that is good enough for constants)."""
        seen = _seen if _seen is not None else set()
        k = c
        while k is not None:
            if k.binary not in seen:
                seen.add(k.binary)
                f = self.by_class.get(k.binary, {}).get(name)
                if f is not None:
                    return k, f
                for sup in k.supers:
                    for sc in self.by_simple.get(sup, []):
                        hit = self.lookup(sc, name, seen)
                        if hit is not None:
                            return hit
            if k.outer is None:
                for imp in k.file.static_imports:
                    for sc in self.by_simple.get(imp, []):
                        hit = self.lookup(sc, name, seen)
                        if hit is not None:
                            return hit
            k = k.outer
        return None

    def value(self, c, f):
        key = (c.binary, f["name"])
        if key in self.cache:
            return self.cache[key]
        self.cache[key] = None  # cycle guard
        v = self.eval(c, f["init"])
        if v is not None and f["type"] in ("int", "short", "byte", "char", "long") and isinstance(v, float):
            v = None
        if v is not None:
            v = coerce_const(v, f["type"])
        self.cache[key] = v
        return v

    def eval(self, c, toks):
        try:
            p = _ConstParser(self, c, toks)
            v = p.expr()
            if p.i != len(toks):
                return None
            return v
        except _NotConst:
            return None


class _NotConst(Exception):
    pass


class JChar(str):
    """A Java char constant (concatenates as a character, arithmetic as an int)."""


def coerce_const(v, ty):
    if ty == "String":
        return v if isinstance(v, str) and not isinstance(v, JChar) else None
    if ty == "boolean":
        return v if isinstance(v, bool) else None
    if isinstance(v, bool) or (isinstance(v, str) and not isinstance(v, JChar)):
        return None
    if isinstance(v, JChar):
        v = ord(v)
    if ty in ("int", "short", "byte", "char"):
        bits = {"int": 32, "short": 16, "byte": 8, "char": 16}[ty]
        v = int(v) & ((1 << bits) - 1)
        if ty != "char" and v >= 1 << (bits - 1):
            v -= 1 << bits
        return v
    if ty == "long":
        v = int(v) & ((1 << 64) - 1)
        return v - (1 << 64) if v >= 1 << 63 else v
    if ty in ("double", "float"):
        v = float(v)
        if ty == "float":
            v = struct.unpack(">f", struct.pack(">f", v))[0]
        return v
    return None


def java_str(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        return repr(v)  # approximation of Double.toString; only used to explain folded strings
    return str(v)


# JDK constants asc refers to (javac inlines them).
JDK_CONSTS = {
    "MAX_VALUE": {"Integer": 2147483647, "Long": 9223372036854775807, "Short": 32767, "Byte": 127,
                  "Character": 65535, "Double": 1.7976931348623157e308, "Float": 3.4028234663852886e38},
    "MIN_VALUE": {"Integer": -2147483648, "Long": -9223372036854775808, "Short": -32768, "Byte": -128,
                  "Character": 0, "Double": 5e-324, "Float": 1.401298464324817e-45},
    "POSITIVE_INFINITY": {"Double": float("inf"), "Float": float("inf")},
    "NEGATIVE_INFINITY": {"Double": float("-inf"), "Float": float("-inf")},
    "NaN": {"Double": float("nan"), "Float": float("nan")},
    "SIZE": {"Integer": 32, "Long": 64, "Byte": 8, "Short": 16, "Character": 16},
}


class _ConstParser:
    BIN = [("||",), ("&&",), ("|",), ("^",), ("&",), ("==", "!="), ("<", ">", "<=", ">="),
           ("<<", ">>", ">>>"), ("+", "-"), ("*", "/", "%")]

    def __init__(self, consts, c, toks):
        self.k, self.c, self.t, self.i = consts, c, toks, 0

    def peek(self):
        return self.t[self.i].text if self.i < len(self.t) else None

    def expr(self):
        v = self.binary(0)
        if self.peek() == "?":
            self.i += 1
            a = self.expr()
            if self.peek() != ":":
                raise _NotConst
            self.i += 1
            b = self.expr()
            return a if v else b
        return v

    def binary(self, lvl):
        if lvl == len(self.BIN):
            return self.unary()
        v = self.binary(lvl + 1)
        while self.peek() in self.BIN[lvl]:
            op = self.peek()
            self.i += 1
            w = self.binary(lvl + 1)
            v = self.apply(op, v, w)
        return v

    def apply(self, op, a, b):
        if op == "+" and (isinstance(a, str) and not isinstance(a, JChar) or
                          isinstance(b, str) and not isinstance(b, JChar)):
            return java_str(a) + java_str(b)
        if isinstance(a, JChar):
            a = ord(a)
        if isinstance(b, JChar):
            b = ord(b)
        if isinstance(a, str) or isinstance(b, str):
            raise _NotConst
        isint = isinstance(a, int) and isinstance(b, int)
        if op == "+": return a + b
        if op == "-": return a - b
        if op == "*": return a * b
        if op == "/":
            if isint:
                if b == 0:
                    raise _NotConst
                q = abs(a) // abs(b)
                return q if (a >= 0) == (b >= 0) else -q
            if b == 0:
                raise _NotConst
            return a / b
        if op == "%" and b == 0:
            raise _NotConst
        if op == "%": return a - b * int(a / b) if isint else a % b
        if op == "|": return a | b
        if op == "&": return a & b
        if op == "^": return a ^ b
        if op == "<<": return (a << (b & 63)) & 0xFFFFFFFFFFFFFFFF if a >= 0 else a << (b & 63)
        if op == ">>": return a >> (b & 63)
        if op == ">>>": return (a & 0xFFFFFFFF) >> (b & 31)
        if op == "==": return a == b
        if op == "!=": return a != b
        if op == "<": return a < b
        if op == ">": return a > b
        if op == "<=": return a <= b
        if op == ">=": return a >= b
        if op == "&&": return a and b
        if op == "||": return a or b
        raise _NotConst

    def unary(self):
        t = self.peek()
        if t == "-":
            self.i += 1
            v = self.unary()
            if isinstance(v, JChar):
                v = ord(v)
            return -v
        if t == "+":
            self.i += 1
            return self.unary()
        if t == "~":
            self.i += 1
            return ~self.unary()
        if t == "!":
            self.i += 1
            return not self.unary()
        if t == "(":
            # cast to a primitive or String?
            nt = self.t[self.i + 1].text if self.i + 1 < len(self.t) else None
            if nt in ("int", "long", "short", "byte", "char", "double", "float", "String") and \
                    self.i + 2 < len(self.t) and self.t[self.i + 2].text == ")":
                self.i += 3
                v = self.unary()
                v = coerce_const(v, nt)
                if v is None:
                    raise _NotConst
                return JChar(chr(v)) if nt == "char" else v
            self.i += 1
            v = self.expr()
            if self.peek() != ")":
                raise _NotConst
            self.i += 1
            return v
        return self.primary()

    def primary(self):
        if self.i >= len(self.t):
            raise _NotConst
        tok = self.t[self.i]
        self.i += 1
        if tok.kind == "str":
            return tok.value
        if tok.kind == "chr":
            return JChar(decode_java_literal(tok.text[1:-1]))
        if tok.kind == "num":
            return parse_java_number(tok.text)
        if tok.text == "true":
            return True
        if tok.text == "false":
            return False
        if tok.kind == "id":
            names = [tok.text]
            while self.peek() == "." and self.i + 1 < len(self.t) and self.t[self.i + 1].kind == "id":
                names.append(self.t[self.i + 1].text)
                self.i += 2
            if self.peek() in ("(", "["):
                raise _NotConst
            if len(names) == 2 and names[1] in JDK_CONSTS and names[0] in JDK_CONSTS[names[1]]:
                return JDK_CONSTS[names[1]][names[0]]
            return self.resolve(names)
        raise _NotConst

    def resolve(self, names):
        if len(names) == 1:
            hit = self.k.lookup(self.c, names[0])
            if hit is None:
                raise _NotConst
            v = self.k.value(*hit)
        else:
            cls_name, field = names[-2], names[-1]
            v = None
            for cc in self.k.by_simple.get(cls_name, []):
                f = self.k.by_class.get(cc.binary, {}).get(field)
                if f is not None and f["static"]:
                    v = self.k.value(cc, f)
                    break
        if v is None:
            raise _NotConst
        return v


def parse_java_number(text):
    t = text.lower()
    if t.startswith("0x"):
        v = int(t[2:].rstrip("l"), 16)
        if not t.endswith("l") and v >= 1 << 31:
            v -= 1 << 32
        if t.endswith("l") and v >= 1 << 63:
            v -= 1 << 64
        return v
    if t.endswith("l"):
        return int(t[:-1], 8 if len(t) > 2 and t[0] == "0" else 10)
    if t.endswith("f") or t.endswith("d") or "." in t or "e" in t:
        return float(t.rstrip("fd"))
    if len(t) > 1 and t[0] == "0":
        return int(t, 8)
    return int(t)


# ---------------------------------------------------------------------------------------------
# Statement walker: expected code lines, dead code, calls, literals of a source region
# ---------------------------------------------------------------------------------------------

NON_CALLS = JAVA_KEYWORDS | {"super", "this"}


def close_in(toks, i):
    o = toks[i].text
    c = {"(": ")", "{": "}", "[": "]"}[o]
    d = 0
    for j in range(i, len(toks)):
        if toks[j].kind != "op":
            continue
        if toks[j].text == o:
            d += 1
        elif toks[j].text == c:
            d -= 1
            if d == 0:
                return j
    return len(toks) - 1


class RegionFacts:
    """What the source says a region does (dead code removed)."""

    def __init__(self, region, consts):
        self.expected = []   # (first_line, last_line, kind)
        self.dead = set()    # token indices in dead code
        self.consts = consts
        self.region = region
        toks = region.tokens
        self.toks = toks
        self._walk(0, len(toks))
        live = [t for k, t in enumerate(toks) if k not in self.dead]
        self.literals = [t.value for t in live if t.kind == "str"]
        self.calls = Counter()
        self.news = Counter()
        self.const_strings = set()
        self.folded = set()
        for k, t in enumerate(live):
            nxt = live[k + 1].text if k + 1 < len(live) else None
            prv = live[k - 1].text if k > 0 else None
            if t.kind == "id" and nxt == "(" and t.text not in NON_CALLS:
                # `new a.b.C(` : the id before '(' preceded by '.' chain started by new
                j = k
                while j >= 2 and live[j - 1].text == "." and live[j - 2].kind == "id":
                    j -= 2
                if j > 0 and live[j - 1].text == "new":
                    continue
                self.calls[t.text] += 1
            if t.text == "new" and k + 1 < len(live) and live[k + 1].kind == "id":
                j = k + 1
                while j + 2 < len(live) and live[j + 1].text == "." and live[j + 2].kind == "id":
                    j += 2
                after = j + 1
                if after < len(live) and live[after].text == "<":
                    after = skip_angles(live, after)
                if after < len(live) and live[after].text == "(":
                    self.news["<anon>" if t.anon else simple_type(live[j].text)] += 1
            if t.kind == "id" and prv != "." and nxt not in ("(", "."):
                hit = consts.lookup(region.cls, t.text)
                if hit is not None:
                    v = consts.value(*hit)
                    if isinstance(v, str):
                        self.const_strings.add(v)
            if t.kind == "id" and prv == "." and k >= 2 and live[k - 2].kind == "id" and nxt != "(":
                for cc in consts.by_simple.get(live[k - 2].text, []):
                    f = consts.by_class.get(cc.binary, {}).get(t.text)
                    if f is not None:
                        v = consts.value(cc, f)
                        if isinstance(v, str):
                            self.const_strings.add(v)
        self._fold(live)
        self.idents = {t.text for t in live if t.kind == "id"}
        if region.kind == "field":
            self.idents.add(region.name)
        # `{ a, b, c }` array initializers: javac pushes sizes and indices
        self.has_array_init = False
        self.max_array_init = 0
        for k, t in enumerate(live):
            if t.text == "{" and (k == 0 or live[k - 1].text in ("=", "]", ",", "{", "return", "(")):
                self.has_array_init = True
                c2 = close_in(live, k)
                d, cnt = 0, 1
                for x in live[k + 1:c2]:
                    if x.text in ("(", "{", "["):
                        d += 1
                    elif x.text in (")", "}", "]"):
                        d -= 1
                    elif x.text == "," and d == 0:
                        cnt += 1
                self.max_array_init = max(self.max_array_init, cnt)
        self.numbers = set()
        self._numbers(live)
        self.max_args = 0
        for k, t in enumerate(live):
            if t.text == "(" and k > 0 and live[k - 1].kind == "id":
                c2 = close_in(live, k)
                d, cnt = 0, (1 if c2 > k + 1 else 0)
                for x in live[k + 1:c2]:
                    if x.text in ("(", "{", "["):
                        d += 1
                    elif x.text in (")", "}", "]"):
                        d -= 1
                    elif x.text == "," and d == 0:
                        cnt += 1
                self.max_args = max(self.max_args, cnt)

    def _numbers(self, live):
        """Every numeric value a constant subexpression of the region can produce."""
        nums = self.numbers
        n = len(live)
        for k in range(n):
            t = live[k]
            if t.kind == "num":
                v = parse_java_number(t.text)
                nums.add(v)
                nums.add(-v)
            elif t.kind == "chr":
                v = ord(decode_java_literal(t.text[1:-1])[0])
                nums.add(v)
                nums.add(-v)
            elif t.text in ("true", "false"):
                nums.add(1 if t.text == "true" else 0)
            if t.kind == "id" and t.text in JDK_CONSTS and k > 1 and live[k - 1].text == ".":
                v = JDK_CONSTS[t.text].get(live[k - 2].text)
                if v is not None:
                    nums.add(v)
            if t.kind in ("num", "chr", "id") or t.text in ("(", "-", "~"):
                if t.kind == "id" and t.text in JAVA_KEYWORDS:
                    continue
                for e in range(k + 1, min(k + 14, n + 1)):
                    last = live[e - 1]
                    if last.kind == "str":
                        break
                    if last.kind == "id" and last.text in JAVA_KEYWORDS and last.text not in (
                            "true", "false", "int", "long", "short", "byte", "char", "double", "float"):
                        break
                    v = self.consts.eval(self.region.cls, live[k:e])
                    if isinstance(v, bool):
                        v = int(v)
                    if isinstance(v, JChar):
                        v = ord(v)
                    if isinstance(v, (int, float)):
                        nums.add(v)
                        nums.add(-v)
                        if isinstance(v, int):
                            nums.add(coerce_const(v, "int"))
                            nums.add(float(v))

    def _operand(self, live, k):
        """Constant operand at live[k] -> (value, next_index) or None."""
        t = live[k]
        if t.kind == "str":
            return t.value, k + 1
        if t.kind == "chr":
            return decode_java_literal(t.text[1:-1]), k + 1
        if t.kind == "num":
            return java_str(parse_java_number(t.text)), k + 1
        if t.kind == "id":
            names = [t.text]
            j = k + 1
            while j + 1 < len(live) and live[j].text == "." and live[j + 1].kind == "id":
                names.append(live[j + 1].text)
                j += 2
            if j < len(live) and live[j].text in ("(", "["):
                return None
            try:
                v = _ConstParser(self.consts, self.region.cls, []).resolve(names)
            except _NotConst:
                return None
            return java_str(v), j
        return None

    def _fold(self, live):
        for k in range(len(live)):
            op = self._operand(live, k)
            if op is None:
                continue
            acc, j = op
            self.folded.add(acc)
            while j + 1 < len(live) and live[j].text == "+":
                nxt = self._operand(live, j + 1)
                if nxt is None:
                    break
                acc += nxt[0]
                j = nxt[1]
                self.folded.add(acc)

    def _cond_value(self, toks):
        """(value or None, pure). javac drops the branch of a condition that folds to a
        constant through `&&`/`||` even when an operand is not a constant expression
        (Gen.genCond); `pure` tells whether the condition emits no code at all."""
        def split(ts, op):
            parts, cur, d = [], [], 0
            for t in ts:
                if t.text in ("(", "[", "{"):
                    d += 1
                elif t.text in (")", "]", "}"):
                    d -= 1
                if d == 0 and t.text == op:
                    parts.append(cur)
                    cur = []
                else:
                    cur.append(t)
            parts.append(cur)
            return parts

        def ev(ts):
            ors = split(ts, "||")
            if len(ors) > 1:
                vals = [ev(x) for x in ors]
                if any(v is True for v, _ in vals):
                    first = next(k for k, (v, _) in enumerate(vals) if v is True)
                    return True, all(p for _, p in vals[:first + 1])
                if all(v is False for v, _ in vals):
                    return False, all(p for _, p in vals)
                return None, False
            ands = split(ts, "&&")
            if len(ands) > 1:
                vals = [ev(x) for x in ands]
                if any(v is False for v, _ in vals):
                    first = next(k for k, (v, _) in enumerate(vals) if v is False)
                    return False, all(p for _, p in vals[:first + 1])
                if all(v is True for v, _ in vals):
                    return True, all(p for _, p in vals)
                return None, False
            if len(ts) >= 2 and ts[0].text == "(" and close_in(ts, 0) == len(ts) - 1:
                return ev(ts[1:-1])
            if ts and ts[0].text == "!":
                v, p = ev(ts[1:])
                return (None if v is None else not v), p
            v = self.consts.eval(self.region.cls, ts)
            return (v, True) if isinstance(v, bool) else (None, False)

        return ev(toks)

    def _block_end(self, i, end):
        """Index of the `}` closing the block that contains toks[i] (or `end`)."""
        d = 0
        for j in range(i, end):
            t = self.toks[j].text
            if t == "{":
                d += 1
            elif t == "}":
                d -= 1
                if d < 0:
                    return j
        return end

    def _ends_abruptly(self, s, e):
        """Does the statement toks[s:e] end with return/throw?"""
        toks = self.toks
        if toks[s].text == "{":
            e -= 1
            s += 1
        k = e - 1
        if k < s or toks[k].text != ";":
            return False
        # find start of the last simple statement
        j = k - 1
        while j >= s and toks[j].text not in (";", "{", "}"):
            j -= 1
        return toks[j + 1].text in ("return", "throw") if j + 1 <= k else False

    def _stmt_end(self, i, end):
        """Index after the statement that starts at toks[i]."""
        toks = self.toks
        t = toks[i].text
        if t == "{":
            return close_in(toks, i) + 1
        if t in ("if", "while", "for", "switch", "synchronized", "catch"):
            j = close_in(toks, i + 1) + 1
            if t == "switch" or t == "synchronized":
                return close_in(toks, j) + 1
            j = self._stmt_end(j, end)
            if t == "if" and j < end and toks[j].text == "else":
                j = self._stmt_end(j + 1, end)
            return j
        if t in ("do",):
            j = self._stmt_end(i + 1, end)  # body
            # while ( ... ) ;
            j = close_in(toks, j + 1) + 1
            return j + 1
        if t in ("try",):
            j = close_in(toks, i + 1) + 1
            while j < end and toks[j].text in ("catch", "finally"):
                if toks[j].text == "catch":
                    j = close_in(toks, j + 1) + 1
                else:
                    j += 1
                j = close_in(toks, j) + 1
            return j
        if toks[i].kind == "id" and i + 1 < end and toks[i + 1].text == ":":
            return self._stmt_end(i + 2, end)
        j = i
        while j < end and toks[j].text != ";":
            if toks[j].text in ("(", "{", "["):
                j = close_in(toks, j)
            j += 1
        return j + 1

    def _walk(self, i, end):
        toks = self.toks
        while i < end:
            t = toks[i]
            tx = t.text
            if tx in ("{", "}", ";"):
                i += 1
                continue
            if tx in ("if", "while", "switch", "synchronized"):
                pc = close_in(toks, i + 1)
                cv, pure = self._cond_value(toks[i + 2:pc]) if tx in ("if", "while") else (None, False)
                if not pure:
                    self.expected.append((t.line, toks[pc].line, tx))
                if tx == "if" and cv is not None:
                    then_end = self._stmt_end(pc + 1, end)
                    has_else = then_end < end and toks[then_end].text == "else"
                    else_end = self._stmt_end(then_end + 1, end) if has_else else then_end
                    if cv is False:
                        self.dead.update(range(i, then_end))
                        if has_else:
                            self.dead.add(then_end)
                            self._walk(then_end + 1, else_end)
                    else:
                        if pure:
                            self.dead.update(range(i, pc + 1))
                        self._walk(pc + 1, then_end)
                        if has_else:
                            self.dead.update(range(then_end, else_end))
                        elif self._ends_abruptly(pc + 1, then_end):
                            # Code after `if (true) return;` is not generated (!code.isAlive()).
                            be = self._block_end(else_end, end)
                            self.dead.update(range(else_end, be))
                            else_end = be
                    i = else_end
                    continue
                if tx == "while" and cv is False:
                    j = self._stmt_end(i, end)
                    self.dead.update(range(i, j))
                    i = j
                    continue
                i = pc + 1
                continue
            if tx == "for":
                pc = close_in(toks, i + 1)
                if any(x.text != ";" for x in toks[i + 2:pc]):  # `for (;;)` has no header code
                    self.expected.append((t.line, toks[pc].line, tx))
                i = pc + 1
                continue
            if tx in ("else", "do", "try", "finally"):
                i += 1
                continue
            if tx == "catch":
                i = close_in(toks, i + 1) + 1
                continue
            if tx in ("case", "default"):
                while i < end and toks[i].text != ":":
                    i += 1
                i += 1
                continue
            if t.kind == "id" and i + 1 < end and toks[i + 1].text == ":" and tx not in JAVA_KEYWORDS:
                i += 2
                continue
            if tx == "assert":
                k = i + 1
                while k < end and toks[k].text not in (":", ";"):
                    if toks[k].text in ("(", "{", "["):
                        k = close_in(toks, k)
                    k += 1
                if self._cond_value(toks[i + 1:k])[0] is True:  # javac drops `assert true`
                    j = self._stmt_end(i, end)
                    self.dead.update(range(i, j))
                    i = j
                    continue
            if t.text == "@" and i + 1 < end and toks[i + 1].kind == "id":
                # annotation on a local declaration
                self.dead.update((i, i + 1))
                if i + 2 < end and toks[i + 2].text == "(":
                    c2 = close_in(toks, i + 2)
                    self.dead.update(range(i + 2, c2 + 1))
                    i = c2 + 1
                else:
                    i += 2
                continue
            j = i
            # `break`/`continue` are left out: javac omits a goto to the next instruction.
            code = tx in ("return", "throw", "assert")
            while j < end and toks[j].text != ";":
                if toks[j].text in ("(", "=", "++", "--", "+=", "-=", "*=", "/=", "|=", "&=", "^=", "%=",
                                    "<<=", ">>=", ">>>="):
                    code = True
                if toks[j].text in ("(", "{", "["):
                    j = close_in(toks, j)
                j += 1
            if code:
                self.expected.append((t.line, toks[min(j, end - 1)].line, "return" if tx == "return" else "stmt"))
            i = j + 1


# ---------------------------------------------------------------------------------------------
# The diff
# ---------------------------------------------------------------------------------------------

BOXING = {"java/lang/Integer", "java/lang/Double", "java/lang/Boolean", "java/lang/Long",
          "java/lang/Character", "java/lang/Byte", "java/lang/Short", "java/lang/Float"}


def is_generated_call(owner, name, facts):
    """Calls javac inserts by itself (concatenation, boxing, for-each, string switch, asserts)."""
    if owner == "java/lang/StringBuilder" and name in ("append", "toString"):
        return True
    if owner in BOXING and (name == "valueOf" or name.endswith("Value")):
        return True
    if name in ("iterator", "hasNext", "next") and owner in ("java/util/Iterator",) or name == "iterator":
        return True
    if owner == "java/lang/Object" and name == "getClass":
        return True
    if owner == "java/lang/String" and name in ("hashCode", "equals"):
        return True
    if name in ("ordinal", "values") and owner and "$" in owner:  # switch on an enum
        return True
    if name == "desiredAssertionStatus":
        return True
    return False


class ClassDiff:
    def __init__(self, name):
        self.name = name
        self.items = []  # (category, line, text)

    def add(self, cat, line, text):
        self.items.append((cat, line, text))


def jar_simple_class(name):
    s = name.split("/")[-1].split("$")[-1]
    if s.isdigit():
        return "<anon>"
    return s.lstrip("0123456789") or s


def accessor_targets(cf):
    """access$NNN synthetic method -> name of what it reaches (method name, or None for fields)."""
    out = {}
    for m in cf.methods:
        if m["name"].startswith("access$") and m["code"]:
            tgt = None
            for _, op, idx in m["code"]["insns"]:
                if op in OP_INVOKE:
                    tgt = cf.ref(idx)[1]
                    break
                if op in OP_FIELD:
                    break
            out[m["name"]] = tgt
    return out


STATS = Counter()
ACCESSORS = {}  # filled by cmd_diff: access$NNN name -> target (per jar, names are unique enough)


def diff_class(cf, sc, consts, verbose=False):
    d = ClassDiff(cf.name)
    sf = sc.file
    # --- members -----------------------------------------------------------------------------
    jar_methods = {}
    for m in cf.methods:
        if m["access"] & (ACC_SYNTHETIC | ACC_BRIDGE) or m["name"] == "<clinit>":
            continue
        params = desc_params(m["desc"])
        if sc.kind == "enum":
            if m["name"] in ("values", "valueOf"):
                continue
            if m["name"] == "<init>":
                params = params[2:]  # synthetic (String name, int ordinal)
        if m["name"] == "<init>":
            if sc.kind in ("anon", "local"):
                continue
            if not sc.static and sc.outer is not None and params and params[0] == sc.outer.simple:
                params = params[1:]
        jar_methods[(m["name"], tuple(params))] = m
    src_methods = {}
    for r in sc.methods:
        src_methods[(r.name, tuple(r.params))] = r
    if not sc.has_ctor and sc.kind not in ("anon", "local", "interface"):
        src_methods[("<init>", ())] = None
    for key in sorted(set(src_methods) - set(jar_methods)):
        r = src_methods[key]
        d.add("member", r.decl_line if r else sc.decl_line,
              "method only in source: %s(%s)" % (key[0], ",".join(key[1])))
    for key in sorted(set(jar_methods) - set(src_methods)):
        d.add("member", 0, "method only in jar: %s(%s) %s" % (key[0], ",".join(key[1]), jar_methods[key]["desc"]))
    jar_fields = {f["name"]: f for f in cf.fields if not f["access"] & ACC_SYNTHETIC}
    src_fields = {f["name"]: f for f in sc.fields}
    for n in sorted(set(src_fields) - set(jar_fields)):
        d.add("member", src_fields[n]["line"], "field only in source: %s %s" % (src_fields[n]["type"], n))
    for n in sorted(set(jar_fields) - set(src_fields)):
        d.add("member", 0, "field only in jar: %s %s" % (desc_field_type(jar_fields[n]["desc"]), n))
    for n in sorted(set(jar_fields) & set(src_fields)):
        jt = desc_field_type(jar_fields[n]["desc"])
        st = src_fields[n]["type"]
        if jt != st and not (st.split("[")[0] in sc.type_params and jt.startswith("Object")):
            d.add("member", src_fields[n]["line"], "field type differs: %s: source %s, jar %s" % (n, st, jt))
        jv = jar_fields[n]["constant"]
        if jv is not None and jar_fields[n]["access"] & ACC_STATIC:
            sv = consts.value(sc, src_fields[n]) if src_fields[n]["final"] and src_fields[n]["init"] else None
            if sv is None:
                if verbose:
                    d.add("const", src_fields[n]["line"], "cannot evaluate source constant %s (jar %r)" % (n, jv))
            elif isinstance(jv, float) and isinstance(sv, float):
                if not (jv == sv or (jv != jv and sv != sv)):
                    d.add("const", src_fields[n]["line"], "constant %s: source %r, jar %r" % (n, sv, jv))
            elif (jt == "boolean" and bool(jv) != sv) or (jt != "boolean" and jv != sv):
                d.add("const", src_fields[n]["line"], "constant %s: source %r, jar %r" % (n, sv, jv))

    # --- per-instruction attribution ----------------------------------------------------------
    regions = sc.regions
    facts = {id(r): RegionFacts(r, consts) for r in regions}

    def region_at(line):
        best = None
        for r in regions:
            if r.start <= line <= r.end and (best is None or r.end - r.start < best.end - best.start):
                best = r
        return best

    acc = ACCESSORS
    seen_lines = defaultdict(set)      # jar method name -> lines
    jar_strings = defaultdict(list)    # region id -> [(line, str)]
    jar_calls = defaultdict(Counter)   # region id -> name -> count
    jar_call_owner = defaultdict(dict)
    jar_news = defaultdict(Counter)
    jar_nums = defaultdict(list)       # region id -> [(line, number)]
    jar_fields_used = defaultdict(set)
    jar_anewarray = defaultdict(int)
    for m in cf.methods:
        code = m["code"]
        if code is None:
            continue
        synthetic = bool(m["access"] & (ACC_SYNTHETIC | ACC_BRIDGE))
        lnt = code["lnt"]
        bad_lines = set()
        for pc, op, idx in code["insns"]:
            STATS["insns"] += 1
            line = line_of(lnt, pc)
            if line is None:
                STATS["no line"] += 1
                continue
            seen_lines[m["name"]].add(line)
            if synthetic:
                STATS["synthetic"] += 1
                continue
            if line in (sc.decl_line, sc.start) and m["name"] in ("<init>", "<clinit>", "values", "valueOf"):
                continue  # default constructor, captured-variable stores, assertion setup
            r = region_at(line)
            if line > len(sf.lines) or line not in sf.lines_with_tokens:
                if line not in bad_lines:
                    bad_lines.add(line)
                    what = "comment" if line in sf.comment_lines else "blank"
                    d.add("line", line, "jar %s has code on a %s source line" % (m["name"], what))
                continue
            if r is None:
                if line not in bad_lines:
                    bad_lines.add(line)
                    d.add("line", line, "jar %s has code on line outside every source member: %s" %
                          (m["name"], sf.lines[line - 1].strip()[:80]))
                continue
            if r.jar_method() != m["name"] and not (r.kind == "field" and m["name"] in ("<init>", "<clinit>")):
                if line not in bad_lines:
                    bad_lines.add(line)
                    d.add("line", line, "jar %s has code on a line of source %s" % (m["name"], r.label()))
                continue
            num = None
            if 0x02 <= op <= 0x08:
                num = op - 0x03
            elif op in (0x09, 0x0a):
                num = op - 0x09
            elif 0x0b <= op <= 0x0d:
                num = float(op - 0x0b)
            elif op in (0x0e, 0x0f):
                num = float(op - 0x0e)
            elif op in (0x10, 0x11):
                num = idx
            STATS["attributed"] += 1
            if op in OP_LDC:
                e = cf.cp[idx]
                if e[0] == "String":
                    jar_strings[id(r)].append((line, cf.utf8(e[1])))
                elif e[0] in ("Integer", "Float", "Long", "Double"):
                    num = e[1]
            if num is not None:
                jar_nums[id(r)].append((line, num))
            if op == 0xbd:
                jar_anewarray[id(r)] += 1
            if op in OP_FIELD:
                owner, name, desc = cf.ref(idx)
                if not (name.startswith("this$") or name.startswith("val$") or name.startswith("$")):
                    jar_fields_used[id(r)].add(name)
            elif op in OP_INVOKE:
                owner, name, desc = cf.ref(idx)
                if name.startswith("access$"):
                    name = acc.get((owner, name))
                    owner = None
                    if name is None:
                        continue
                if name == "<init>":
                    continue
                jar_calls[id(r)][name] += 1
                jar_call_owner[id(r)].setdefault(name, set()).add(owner)
            elif op == OP_NEW:
                cname = cf.class_name(idx)
                jar_news[id(r)][jar_simple_class(cname)] += 1

    # --- per-region comparison -----------------------------------------------------------------
    for r in regions:
        f = facts[id(r)]
        jm = r.jar_method()
        lines = seen_lines.get(jm, set())
        if r.kind == "field":
            lines = seen_lines.get("<init>", set()) | seen_lines.get("<clinit>", set())
        # jar static-final constants need no code
        if r.kind == "field":
            jf = next((x for x in cf.fields if x["name"] == r.name), None)
            if jf is not None and jf["constant"] is not None and jf["access"] & ACC_STATIC:
                continue
        expected = f.expected
        if r.kind == "field" and expected:
            # javac gives a whole field initializer (even a multi-line array) the field's line.
            expected = [(r.start, r.end, "initializer")]
        for (a, b, kind) in expected:
            if not any(a <= ln <= b for ln in lines):
                d.add("missing", a, "%s: source %s line has no code in jar: %s" %
                      (r.label(), kind, sf.lines[a - 1].strip()[:90]))
        # strings
        js = jar_strings.get(id(r), [])
        jset = {s for _, s in js}
        for line, s in js:
            if s in f.literals or s in f.folded or s in f.const_strings:
                continue
            if r.name == "enum constants" and any(x["name"] == s for x in sc.fields):
                continue
            d.add("string", line, "%s: string only in jar: %r" % (r.label(), s))
        for s in sorted(set(f.literals)):
            if s in jset or any(s in x for x in jset):
                continue
            d.add("string", r.start, "%s: string only in source: %r" % (r.label(), s))
        # numeric constants pushed by the jar (0/1 are everywhere: booleans, conditions)
        enum_init = r.name == "enum constants"
        for line, v in jar_nums.get(id(r), []):
            if v in (0, 1, -1, 0.0, 1.0) or v in f.numbers or v != v or enum_init:
                continue
            if isinstance(v, int) and 2 <= v <= f.max_args and jar_anewarray.get(id(r)):
                continue  # varargs array size and indices
            if isinstance(v, float) and v == v and any(isinstance(x, (int, float)) and
                                                       abs(float(x) - v) <= 1e-6 * max(1.0, abs(v))
                                                       for x in f.numbers):
                continue  # float constants written as double literals etc.
            if f.has_array_init and isinstance(v, int) and 0 <= v <= f.max_array_init:
                continue  # array initializer sizes and indices
            d.add("number", line, "%s: constant %r only in jar: %s" %
                  (r.label(), v, sf.lines[line - 1].strip()[:80]))
        # field references
        idents = set(f.idents)
        if r.kind == "field":
            idents |= {x["name"] for x in sc.fields if x["line"] == r.start}
        if enum_init:
            idents |= {x["name"] for x in sc.fields}
        for name in sorted(jar_fields_used.get(id(r), set()) - idents):
            d.add("field", r.start, "%s: field `%s` used only in jar" % (r.label(), name))
        # calls
        jc = jar_calls.get(id(r), Counter())
        for name in sorted(set(f.calls) - set(jc)):
            d.add("call", r.start, "%s: call only in source: %s()" % (r.label(), name))
        for name in sorted(set(jc) - set(f.calls)):
            owners = jar_call_owner[id(r)][name]
            if all(o is not None and is_generated_call(o, name, f) for o in owners):
                continue
            d.add("call", r.start, "%s: call only in jar: %s.%s()" %
                  (r.label(), "|".join(sorted(simple_type(o) for o in owners if o)), name))
        jn = jar_news.get(id(r), Counter())
        sn = Counter(f.news)
        if r.name == "enum constants":
            sn[sc.simple] += 1
        for name in sorted(set(sn) - set(jn)):
            if name == "<anon>":
                continue
            d.add("call", r.start, "%s: `new %s` only in source" % (r.label(), name))
        for name in sorted(set(jn) - set(sn)):
            if name in ("StringBuilder", "AssertionError", "<anon>"):
                continue
            d.add("call", r.start, "%s: `new %s` only in jar" % (r.label(), name))
    # --- bytecode length vs. body ------------------------------------------------------------
    for r in sc.methods:
        if r.abstract:
            continue
        m = jar_methods.get((r.name, tuple(r.params)))
        if m is None or m["code"] is None:
            continue
        n = len(m["code"]["bytes"])
        stmts = sum(1 for e in facts[id(r)].expected if e[2] != "return")
        if n <= 1 and stmts >= 1:
            d.add("length", r.decl_line, "%s: jar body is %d bytes but source has %d statements" %
                  (r.label(), n, stmts))
        if not facts[id(r)].expected and n > 16 and r.kind == "method":
            d.add("length", r.decl_line, "%s: source body has no statements but jar has %d bytes" %
                  (r.label(), n))
    return d


def match_classes(jar, sources):
    """jar binary name -> SrcClass (anonymous classes re-matched by line overlap)."""
    src = {}
    for sf in sources.values():
        for c in sf.classes:
            src[c.binary] = c
    pairs = {}
    for name, cf in jar.items():
        if not name.startswith("macromedia/"):
            continue
        sc = src.get(name)
        lines = {ln for m in cf.methods if m["code"] for _, ln in m["code"]["lnt"]}
        if sc is not None and sc.kind == "anon" and lines and not any(sc.start <= ln <= sc.end for ln in lines):
            sc = None
        if sc is None and lines and "$" in name:
            outer = name.rsplit("$", 1)[0]
            for c in src.values():
                if c.kind == "anon" and c.outer is not None and c.outer.binary == outer and \
                        all(c.decl_line <= ln <= c.end for ln in lines):
                    sc = c
        pairs[name] = sc
    return pairs, src


def cmd_classes(args):
    jar = load_jar(args.jar)
    sources = load_sources(args.java)
    pairs, src = match_classes(jar, sources)
    for name in sorted(pairs):
        cf = jar[name]
        if pairs[name] is None:
            code = sum(1 for m in cf.methods if m["code"])
            why = ""
            if code == 0:
                why = ", javac access-constructor tag class"
            elif any(f["name"].startswith("$SwitchMap$") for f in cf.fields):
                why = ", javac enum-switch map"
            print("jar only: %s (%d methods with code%s)" % (name, code, why))
    matched = {id(c) for c in pairs.values() if c is not None}
    for b, c in sorted(src.items()):
        if id(c) not in matched:
            print("source only: %s (%s, line %d)" % (b, c.file.path.split("/java/")[-1], c.decl_line))


def cmd_diff(args):
    jar = load_jar(args.jar)
    sources = load_sources(args.java)
    consts = Consts(sources)
    pairs, _ = match_classes(jar, sources)
    for cf in jar.values():
        for k, v in accessor_targets(cf).items():
            ACCESSORS[(cf.name, k)] = v
    total = Counter()
    ncmp = 0
    for name in sorted(pairs):
        if args.cls and args.cls not in name:
            continue
        if not args.all and not in_scope(name):
            continue
        sc = pairs[name]
        if sc is None:
            continue
        ncmp += 1
        d = diff_class(jar[name], sc, consts, args.verbose)
        if not d.items:
            continue
        rel = os.path.relpath(sc.file.path, args.java)
        print("== %s  (%s)" % (name, rel))
        for cat, line, text in sorted(d.items, key=lambda x: (x[1], x[0])):
            total[cat] += 1
            print("  [%s] %s:%d %s" % (cat, os.path.basename(rel), line, text))
    print("-- totals: " + (", ".join("%s=%d" % kv for kv in sorted(total.items())) or "no findings"))
    print("-- %d classes compared; jar instructions: %s" % (ncmp, ", ".join("%s=%d" % kv for kv in sorted(STATS.items()))))


def cmd_dead(args):
    """Source code javac does not compile (constant-false branches, code after a constant
    `if (true) return`, `assert true`). Not divergences, but the port drops them too."""
    sources = load_sources(args.java)
    consts = Consts(sources)
    n = 0
    for rel in sorted(sources):
        sf = sources[rel]
        for c in sf.classes:
            if not args.all and not in_scope(c.binary):
                continue
            if args.cls and args.cls not in c.binary:
                continue
            for r in c.regions:
                f = RegionFacts(r, consts)
                if not f.dead:
                    continue
                idx = sorted(f.dead)
                runs = []
                for k in idx:
                    if runs and k == runs[-1][1] + 1:
                        runs[-1][1] = k
                    else:
                        runs.append([k, k])
                for a, b in runs:
                    la, lb = r.tokens[a].line, r.tokens[b].line
                    if all(t.text in ("{", "}", ";") for t in r.tokens[a:b + 1]) or r.tokens[a].text == "@":
                        continue  # braces only, or a local-variable annotation
                    n += 1
                    print("%s:%d-%d %s: %s" % (rel, la, lb, r.label(), sf.lines[la - 1].strip()[:90]))
    print("-- %d dead ranges" % n)


def cmd_dump(args):
    jar = load_jar(args.jar)
    out = {}
    for name, cf in sorted(jar.items()):
        if args.cls and args.cls not in name:
            continue
        methods = []
        for m in cf.methods:
            code = m["code"]
            strings = []
            calls = []
            if code:
                for pc, op, idx in code["insns"]:
                    if op in OP_LDC and cf.cp[idx][0] == "String":
                        strings.append(cf.utf8(cf.cp[idx][1]))
                    elif op in OP_INVOKE:
                        o, n, dsc = cf.ref(idx)
                        calls.append("%s.%s%s" % (o, n, dsc))
            methods.append({
                "name": m["name"], "desc": m["desc"], "access": m["access"],
                "code_length": len(code["bytes"]) if code else None,
                "max_stack": code["max_stack"] if code else None,
                "max_locals": code["max_locals"] if code else None,
                "lines": sorted({ln for _, ln in code["lnt"]}) if code else [],
                "strings": strings, "calls": calls,
            })
        out[name] = {
            "version": [cf.major, cf.minor], "source_file": cf.source_file, "super": cf.super_name,
            "interfaces": cf.interfaces,
            "fields": [{"name": f["name"], "desc": f["desc"], "access": f["access"], "constant": f["constant"]}
                       for f in cf.fields],
            "methods": methods,
        }
    json.dump(out, sys.stdout, indent=1, ensure_ascii=True, default=repr)
    print()


# ---------------------------------------------------------------------------------------------
# Reference ABCs: which metadata survives
# ---------------------------------------------------------------------------------------------

class AbcReader(Reader):
    def u30(self):
        v = 0
        shift = 0
        for _ in range(5):
            b = self.u1()
            v |= (b & 0x7F) << shift
            shift += 7
            if not b & 0x80:
                break
        return v & 0xFFFFFFFF

    def u16le(self):
        v = struct.unpack_from("<H", self.d, self.p)[0]
        self.p += 2
        return v


def parse_abc(data):
    """Return {'strings', 'metadata': [(name, [(key, value)])], 'uses': Counter(md index), ...}."""
    r = AbcReader(data)
    minor, major = r.u16le(), r.u16le()
    for _ in range(max(r.u30() - 1, 0)):
        r.u30()  # int
    for _ in range(max(r.u30() - 1, 0)):
        r.u30()  # uint
    r.take(8 * max(r.u30() - 1, 0))  # double
    strings = [None]
    for _ in range(max(r.u30() - 1, 0)):
        strings.append(r.take(r.u30()).decode("utf-8", errors="surrogateescape"))
    for _ in range(max(r.u30() - 1, 0)):
        r.u1()
        r.u30()
    for _ in range(max(r.u30() - 1, 0)):
        for _ in range(r.u30()):
            r.u30()
    for _ in range(max(r.u30() - 1, 0)):
        k = r.u1()
        if k in (0x07, 0x0D):
            r.u30(); r.u30()
        elif k in (0x0F, 0x10):
            r.u30()
        elif k in (0x11, 0x12):
            pass
        elif k in (0x09, 0x0E):
            r.u30(); r.u30()
        elif k in (0x1B, 0x1C):
            r.u30()
        elif k == 0x1D:
            r.u30()
            for _ in range(r.u30()):
                r.u30()
        else:
            raise ValueError("multiname kind 0x%x" % k)
    nmethods = r.u30()
    for _ in range(nmethods):
        pc = r.u30()
        r.u30()
        for _ in range(pc):
            r.u30()
        r.u30()
        flags = r.u1()
        if flags & 0x08:
            for _ in range(r.u30()):
                r.u30(); r.u1()
        if flags & 0x80:
            for _ in range(pc):
                r.u30()
    metadata = []
    for _ in range(r.u30()):
        name = strings[r.u30()]
        n = r.u30()
        keys = [r.u30() for _ in range(n)]
        vals = [r.u30() for _ in range(n)]
        metadata.append((name, [(strings[k] if k else None, strings[v] if v else None) for k, v in zip(keys, vals)]))
    uses = Counter()

    def traits():
        for _ in range(r.u30()):
            r.u30()
            kind = r.u1()
            tk = kind & 0x0F
            if tk in (0, 6):
                r.u30(); r.u30()
                if r.u30():
                    r.u1()
            elif tk in (1, 2, 3, 4, 5):
                r.u30(); r.u30()
            else:
                raise ValueError("trait kind %d" % tk)
            if kind & 0x40:
                for _ in range(r.u30()):
                    uses[r.u30()] += 1

    nclasses = r.u30()
    for _ in range(nclasses):
        r.u30(); r.u30()
        fl = r.u1()
        if fl & 0x08:
            r.u30()
        for _ in range(r.u30()):
            r.u30()
        r.u30()
        traits()
    for _ in range(nclasses):
        r.u30()
        traits()
    for _ in range(r.u30()):
        r.u30()
        traits()
    for _ in range(r.u30()):
        r.u30(); r.u30(); r.u30(); r.u30(); r.u30()
        r.take(r.u30())
        for _ in range(r.u30()):
            r.u30(); r.u30(); r.u30(); r.u30(); r.u30()
        traits()
    return {"version": (major, minor), "metadata": metadata, "uses": uses, "methods": nmethods,
            "classes": nclasses, "end": r.p == len(data)}


def swf_abcs(path):
    with open(path, "rb") as f:
        data = f.read()
    sig = data[:3]
    if sig == b"FWS":
        body = data[8:]
    elif sig == b"CWS":
        body = zlib.decompress(data[8:])
    elif sig == b"ZWS":
        # SWF LZMA: 4 bytes compressed length, 5 bytes properties, then raw LZMA1 data.
        props = data[12:17]
        filt = lzma._decode_filter_properties(lzma.FILTER_LZMA1, props)
        body = lzma.decompress(data[17:], format=lzma.FORMAT_RAW, filters=[filt])
    else:
        raise ValueError("not a SWF: %s" % path)
    r = Reader(body)
    nbits = r.d[0] >> 3
    r.p = (5 + 4 * nbits + 7) // 8 + 4
    out = []
    while r.p < len(body):
        code_len = struct.unpack_from("<H", body, r.p)[0]
        r.p += 2
        code, ln = code_len >> 6, code_len & 0x3F
        if ln == 0x3F:
            ln = struct.unpack_from("<I", body, r.p)[0]
            r.p += 4
        tag = body[r.p:r.p + ln]
        r.p += ln
        if code == 82:  # DoABC: flags u32, name, abc
            name_end = tag.index(b"\0", 4)
            out.append(tag[name_end + 1:])
        elif code == 72:  # DoABC (no header)
            out.append(tag)
        elif code == 0:
            break
    return out


def asc_tests(repo):
    """(dir, target swf, scripts) of every test.toml [[compilers]] type = "Asc"."""
    try:
        import tomllib
    except ImportError:  # pragma: no cover
        tomllib = None
    root = os.path.join(repo, "tests", "tests", "swfs")
    for d, _, names in os.walk(root):
        if "test.toml" not in names:
            continue
        with open(os.path.join(d, "test.toml"), "rb") as f:
            raw = f.read()
        try:
            comps = tomllib.loads(raw.decode("utf-8")).get("compilers", [])
        except Exception:  # noqa: BLE001 - TOML 1.1 syntax tomllib rejects: parse the tables by hand
            comps = []
            for block in re.split(r"(?m)^\[\[compilers\]\]\s*$", raw.decode("utf-8"))[1:]:
                block = re.split(r"(?m)^\[", block)[0]
                try:
                    comps.append(tomllib.loads(block))
                except Exception:  # noqa: BLE001
                    pass
        for comp in comps:
            if comp.get("type") == "Asc":
                yield d, comp.get("target", "test.swf"), comp.get("scripts", [])


_AS_META_RE = re.compile(r"^\s*\[\s*([A-Za-z_$][\w$]*)\s*(?:\(|\])", re.M)


def source_metadata(paths):
    """Metadata tag names written in AS3 sources (line-leading `[Name(` or `[Name]`)."""
    names = Counter()
    for p in paths:
        try:
            with open(p, encoding="utf-8", errors="replace") as f:
                text = f.read()
        except OSError:
            continue
        text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
        text = re.sub(r"//[^\n]*", "", text)
        for m in _AS_META_RE.finditer(text):
            names[m.group(1)] += 1
    return names


def cmd_metadata(args):
    repo = args.repo
    # Playerglobal.
    pg = os.path.join(repo, "tools", "asc_rs", "reference", "playerglobal_avm2.abc")
    if os.path.exists(pg):
        with open(pg, "rb") as f:
            abc = parse_abc(f.read())
        print("== playerglobal_avm2.abc: abc %d.%d, %d metadata entries, %d classes, parsed to end: %s" %
              (abc["version"][0], abc["version"][1], len(abc["metadata"]), abc["classes"], abc["end"]))
        names = Counter(n for n, _ in abc["metadata"])
        keys = defaultdict(Counter)
        for n, items in abc["metadata"]:
            for k, _ in items:
                keys[n][k] += 1
        refs = Counter()
        for idx, cnt in abc["uses"].items():
            refs[abc["metadata"][idx][0]] += cnt
        for n in sorted(names):
            print("  %-22s entries=%-4d trait refs=%-5d keys=%s" %
                  (n, names[n], refs[n], ", ".join("%s:%d" % (k if k is not None else "<none>", c)
                                                    for k, c in sorted(keys[n].items(), key=lambda x: str(x[0])))))
            vals = sorted({"%s=%s" % (k, v) if k is not None else str(v)
                           for nn, items in abc["metadata"] if nn == n for k, v in items})
            print("      values: " + ", ".join(vals))
        src_root = os.path.join(repo, "core", "src", "avm2", "globals")
        as_files = [os.path.join(d, n) for d, _, ns in os.walk(src_root) for n in ns if n.endswith(".as")]
        sm = source_metadata(as_files)
        print("  source tags under core/src/avm2/globals (line-leading [Name ...]):")
        for n in sorted(sm):
            print("    %-22s %5d in source, %s" % (n, sm[n], "kept (%d)" % names[n] if n in names else "DROPPED"))
    # Asc tests.
    seen = Counter()
    src_seen = Counter()
    per_name_tests = defaultdict(list)
    dropped = defaultdict(list)
    ntests = 0
    unparsed = []
    for d, target, scripts in sorted(asc_tests(repo)):
        path = os.path.join(d, target)
        if not os.path.exists(path):
            unparsed.append((d, "missing " + target))
            continue
        ntests += 1
        try:
            abcs = swf_abcs(path)
        except Exception as e:  # noqa: BLE001
            unparsed.append((d, str(e)))
            continue
        names = Counter()
        for a in abcs:
            try:
                parsed = parse_abc(a)
            except Exception as e:  # noqa: BLE001
                unparsed.append((d, "abc: %s" % e))
                continue
            names.update(n for n, _ in parsed["metadata"])
        rel = os.path.relpath(d, os.path.join(repo, "tests", "tests", "swfs"))
        for n in names:
            seen[n] += 1
            per_name_tests[n].append(rel)
        sm = source_metadata([os.path.join(d, x) for x in scripts])
        for n in sm:
            src_seen[n] += 1
            if n not in names:
                dropped[n].append(rel)
    print("== Asc test SWFs: %d tests with a target" % ntests)
    for n in sorted(set(seen) | set(src_seen)):
        print("  %-22s in %3d ABCs, written in %3d tests' sources%s" %
              (n, seen[n], src_seen[n],
               ("; source but not in ABC: " + ", ".join(dropped[n][:6]) + (" ..." if len(dropped[n]) > 6 else ""))
               if dropped[n] else ""))
        if args.verbose:
            for t in per_name_tests[n]:
                print("      " + t)
    for d, e in unparsed:
        print("  unparsed: %s: %s" % (os.path.relpath(d, repo), e))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("diff", "dump", "classes", "dead"):
        p = sub.add_parser(name)
        p.add_argument("--jar", default=DEFAULT_JAR)
        p.add_argument("--java", default=DEFAULT_JAVA)
        p.add_argument("--class", dest="cls", default=None, help="only classes whose name contains this")
        p.add_argument("--all", action="store_true", help="include out-of-scope classes")
        p.add_argument("--verbose", action="store_true")
    p = sub.add_parser("metadata")
    p.add_argument("--repo", default=DEFAULT_REPO)
    p.add_argument("--verbose", action="store_true")
    args = ap.parse_args()
    {"diff": cmd_diff, "dump": cmd_dump, "classes": cmd_classes, "dead": cmd_dead,
     "metadata": cmd_metadata}[args.cmd](args)


if __name__ == "__main__":
    # Constant chains (Tokens.java: `X = Y - 1` hundreds deep) recurse deeply.
    import threading
    sys.setrecursionlimit(200000)
    threading.stack_size(512 * 1024 * 1024)
    t = threading.Thread(target=main)
    t.start()
    t.join()
