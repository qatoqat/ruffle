#!/usr/bin/env python3
# This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
# compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
# Apache Software Foundation (ASF) under the Apache License, Version 2.0;
# see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.
"""HELLO_PATH appendix generator (WP0h, DESIGN.md §5).

Computes, from the call graph of tools/asc_rs/reference/asc.jar (read with scripts/jar_dump.py, no
JVM), a *superset* of the Java methods reached when `Main` compiles the smallest Asc
test (tests/tests/swfs/avm2/uncaught_error_basic), and maps each one to its Rust stub
through the `// java:` tags of the crates.

How the superset is built (see HELLO_PATH.md §5 for the caveats):
  * The roots of each phase are the methods traced by hand in HELLO_PATH.md: the driver
    entry points, the AbcParser entry, the parser functions, and for every pass the
    `evaluate` arms the hello program reaches.
  * From the roots it follows every `invoke*` in the bytecode. A virtual call also
    reaches every override in a subclass (class-hierarchy analysis), except that a call
    typed `Emitter` only reaches the emitter the phase really uses, and
    `Emitter.GetMethodId` always reaches ActionBlockEmitter (`cx.getEmitter()`).
  * It never follows `Node.evaluate(Context, Evaluator)` (the visitor dispatch), and it
    never enters a pass `evaluate` arm that is not a root: the arms are hand-traced.
  * Branches are not pruned, so an error path or an option that is off for hello still
    pulls its callees in. Out-of-scope code (LintEvaluator, adobe.*, printers, decimal,
    the optimizer, SWF/projector output) is cut off.

Usage:
  hello_path.py [--jar JAR] [--root ASC_RS_DIR] > appendix.md
"""

import argparse
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import jar_dump  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
ASC_RS = os.path.normpath(os.path.join(HERE, ".."))

# Phase name, roots ("Class.method" or "Class.method:Arg1,Arg2" in simple names; a leading
# Context argument may be omitted), allowed Emitter subclasses, extra exclusion regex.
PARSER_FUNCS = """
<init> <clinit> init init_BitSets init_binary_precedence clearUnusedBuffers lookahead getNextToken
shift match matchSemicolon lookaheadSemicolon inStatementTokenSet precedence
parseProgram parseConfigValues parsePackageDefinition generateAs3UseDirective parseBlock
parseDirectives parseDirective parseAnnotatedDirectiveOrStatement parseLabeledOrExpressionStatement
parseExpressionList parseAssignmentExpression parseAssignmentExpressionSuffix
parseConditionalExpression parseBinaryExpression parseUnaryExpression parsePostfixExpression
parseAttributeExpression parseSimpleQualifiedIdentifier parseQualifier parseFullPostfixExpressionPrime
checkAttribute parseAnnotatableDirectiveOrPragmaOrInclude parseImportDirective parsePackageName
parseIdentifier parseIdentifierString parsePropertyIdentifier parsePropertyIdentifierString
parseClassDefinition parseClassName parseInheritance parseTypename parseSimpleTypeIdentifier
parseNonAttributeQualifiedExpression parseFunctionDefinition parseFunctionName parseFunctionCommon
parseFunctionSignature parseParameters parseResultSignature parseStatement parseThrowStatement
parseShortNewExpression parseShortNewSubexpression parseFullNewSubexpression
parseFullNewSubexpressionPrime parseQualifiedIdentifier parseArguments parseArgumentsWithRest
parsePrimaryExpressionOrExpressionQualifiedIdentifier parsePrimaryExpression
""".split()


def arms(cls, kinds):
    return ["%s.evaluate:%s" % (cls, k) for k in kinds.split()]


PHASES = [
    ("1 driver", [
        "Main.main", "Main.handleFile", "CompilerPlug.<init>",
        "Compiler.doCompile:CompilerPlug,ObjectList,Z,Z,Z,Z,Z,Z",
        "Compiler.doCompile:InputStream,String,String,String,String,String,String,ObjectList,"
        "ObjectList,ObjectList,String,ObjectList,ObjectList,CompilerHandler,Z,Z,Z,Z,Z,Z,Z,Z,Z,Z,"
        "Z,Z,I,I,Z,ObjectList,I",
        "Compiler.compile", "Compiler.init", "Compiler.status", "Compiler.fini",
    ], {"ActionBlockEmitter"},
        r"abc/AbcParser|abc/AbcData|ActionBlockEmitter\.emit\(|/NodeFactory\.|parser/Parser\."),
    ("2 import", [
        "AbcParser.<init>:Context,String", "AbcParser.parseAbc",
        "NodeFactory.Import:Context,LiteralStringNode,ProgramNode", "NodeFactory.literalString:String,I",
    ], set(), None),
    ("3 parse", ["Parser.<init>:Context,InputStream,String,String,Z,Z"]
        + ["Parser.%s" % f for f in PARSER_FUNCS if f not in ("<init>", "<clinit>")], set(),
        r"parser/Parser\.(?!(?:%s)\()" % "|".join(re.escape(f) for f in PARSER_FUNCS)),
    ("4 config", ["ConfigurationEvaluator.<init>", "ConfigurationEvaluator.checkFeature"] + arms(
        "ConfigurationEvaluator",
        "ProgramNode StatementListNode ConfigNamespaceDefinitionNode ImportDirectiveNode "
        "UseDirectiveNode PackageDefinitionNode ClassDefinitionNode AttributeListNode ListNode "
        "MemberExpressionNode GetExpressionNode IdentifierNode FunctionDefinitionNode "
        "FunctionCommonNode FunctionSignatureNode ThrowStatementNode CallExpressionNode "
        "ArgumentListNode LiteralStringNode ReturnStatementNode"), set(), None),
    ("5 flow", ["FlowAnalyzer.<init>", "FlowGraphEmitter.<init>", "FlowAnalyzer.checkFeature"] + arms(
        "FlowAnalyzer",
        "ProgramNode ImportNode BinaryProgramNode BinaryClassDefNode BinaryInterfaceDefinitionNode "
        "StatementListNode EmptyStatementNode ConfigNamespaceDefinitionNode ImportDirectiveNode "
        "PackageNameNode PackageIdentifiersNode UseDirectiveNode PackageDefinitionNode "
        "ClassDefinitionNode AttributeListNode ListNode MemberExpressionNode GetExpressionNode "
        "SetExpressionNode IdentifierNode QualifiedIdentifierNode ExpressionStatementNode "
        "ArgumentListNode FunctionDefinitionNode FunctionNameNode FunctionCommonNode "
        "FunctionSignatureNode ThrowStatementNode CallExpressionNode LiteralStringNode "
        "ReturnStatementNode"), {"FlowAnalyzer", "FlowGraphEmitter"}, None),
    ("6 metadata", ["MetaDataEvaluator.<init>:Z", "MetaDataEvaluator.checkFeature"] + arms(
        "MetaDataEvaluator",
        "ProgramNode StatementListNode ConfigNamespaceDefinitionNode EmptyStatementNode "
        "ImportDirectiveNode PackageDefinitionNode ClassDefinitionNode FunctionDefinitionNode"),
        set(), None),
    ("7 constant", ["ConstantEvaluator.<init>", "ConstantEvaluator.checkFeature"] + arms(
        "ConstantEvaluator",
        "ProgramNode StatementListNode BinaryProgramNode VariableDefinitionNode VariableBindingNode "
        "NamespaceDefinitionNode BinaryFunctionDefinitionNode MetaDataNode BinaryClassDefNode "
        "BinaryInterfaceDefinitionNode ConfigNamespaceDefinitionNode EmptyStatementNode "
        "ImportDirectiveNode PackageDefinitionNode ClassDefinitionNode AttributeListNode "
        "ExpressionStatementNode MemberExpressionNode SetExpressionNode GetExpressionNode "
        "QualifiedIdentifierNode IdentifierNode ArgumentListNode ListNode FunctionDefinitionNode "
        "FunctionCommonNode FunctionSignatureNode ThrowStatementNode CallExpressionNode "
        "LiteralStringNode ReturnStatementNode"), {"ConstantEvaluator"}, None),
    ("8 codegen", ["CodeGenerator.<init>", "CodeGenerator.checkFeature"] + arms(
        "CodeGenerator",
        "ProgramNode StatementListNode ConfigNamespaceDefinitionNode EmptyStatementNode "
        "ImportDirectiveNode PackageDefinitionNode ClassDefinitionNode ExpressionStatementNode "
        "MemberExpressionNode SetExpressionNode ArgumentListNode QualifiedIdentifierNode "
        "FunctionDefinitionNode FunctionCommonNode ThrowStatementNode ListNode CallExpressionNode "
        "LiteralStringNode ReturnStatementNode"), {"CodeGenerator", "ActionBlockEmitter"}, None),
    ("9 emit", ["ActionBlockEmitter.emit"], {"ActionBlockEmitter"}, None),
]

# Out of scope for hello, or for the port.
GLOBAL_EXCL = (r"LintEvaluator|CatchBuilder|WithBuilder|^macromedia/abc/Printer|adobe/|Decimal128|"
               r"printParseTrees|makeSwf|createProjector|printIL|printNative|abc/Optimizer|"
               r"GlobalOptimizer|DocCommentNode\.emit|NodePrinter|Profile|SwfMaker|"
               r"abc/Decoder|abc/Encoder|abc/ConstantPool|SanityCompilerHandler|"
               # Node.toString() only feeds FlowGraphEmitter.AddStmtToBlock's show_blocks dump.
               r"parser/\w+Node\.toString\(|parser/Node\.tally\(|DecimalNumberConstant")

EMITTERS = {"FlowAnalyzer", "ConstantEvaluator", "CodeGenerator", "FlowGraphEmitter",
            "ActionBlockEmitter"}
SKIP_CLASSES = re.compile(r"/util/(ObjectList|IntList|ByteList)$")
SKIP_TARGET = re.compile(r"^macromedia/asc/util/(ObjectList|IntList|ByteList)\.")
DISPATCH = re.compile(r"macromedia/asc/parser/\w+\.evaluate\(Lmacromedia/asc/util/Context;"
                      r"Lmacromedia/asc/parser/Evaluator;")
PASS_ARM = re.compile(r"(FlowAnalyzer|ConstantEvaluator|CodeGenerator|ConfigurationEvaluator|"
                      r"MetaDataEvaluator|LintEvaluator)\.evaluate\(")

# Java class (simple, outer) -> (default Rust home, WP) when no `// java:` tag exists yet.
HOME = {
    "Main": ("compiler/src/options.rs", "K"), "Compiler": ("compiler/src/compile.rs", "K"),
    "CompilerPlug": ("compiler/src/options.rs", "K"), "CompilerHandler": ("compiler/src/render.rs", "K"),
    "IncludeInfo": ("compiler/src/loader.rs", "K"), "ConfigVar": ("sema/src/session.rs", "K"),
    "AbcParser": ("sema/src/abc_import.rs", "J"), "AbcData": ("sema/src/abc_import.rs", "J"),
    "BytecodeBuffer": ("abc/src/bytes.rs", "A1"),
    "NodeFactory": ("syntax/src/ast/factory.rs", "C4"),
    "Parser": ("syntax/src/parser/", "C1-C3"), "Scanner": ("syntax/src/scanner.rs", "B"),
    "InputBuffer": ("syntax/src/input.rs", "B"), "CharacterClasses": ("syntax/src/chars.rs", "B"),
    "States": ("syntax/src/scanner.rs", "B"), "Token": ("syntax/src/token.rs", "WP0b"),
    "MetaDataEvaluator": ("sema/src/passes/metadata.rs", "E"),
    "ConfigurationEvaluator": ("sema/src/passes/config.rs", "E"),
    "FlowAnalyzer": ("sema/src/passes/flow_analyzer/", "F2-F5"),
    "FlowGraphEmitter": ("sema/src/flow/graph.rs", "F1"), "Block": ("sema/src/flow/graph.rs", "F1"),
    "BitSet": ("sema/src/flow/bitset.rs", "F1"),
    "Emitter": ("sema/src/passes/mod.rs (EmitState) / flow::graph / codegen::emitter", "F1/I*"),
    "ConstantEvaluator": ("sema/src/passes/constant/", "G1-G3"),
    "CodeGenerator": ("codegen/src/generator/", "H1-H3"),
    "ActionBlockEmitter": ("codegen/src/emitter/", "I1-I4"),
    "ByteCodeFactory": ("codegen/src/factory.rs", "I1"), "DebugInfo": ("codegen/src/emitter/debug.rs", "I4"),
    "ObjectValue": ("sema/src/object.rs", "D1"), "ObjectValueWrapper": ("sema/src/object.rs", "D1"),
    "TypeValue": ("sema/src/types.rs", "D1"), "TypeInfo": ("sema/src/types.rs", "D1"),
    "Type": ("sema/src/types.rs", "D1"), "ParameterizedName": ("sema/src/value.rs", "D1"),
    "NamespaceValue": ("sema/src/namespace.rs", "D1"), "UnresolvedNamespace": ("sema/src/namespace.rs", "D1"),
    "QName": ("sema/src/value.rs", "D1"), "Names": ("sema/src/names.rs", "D1"),
    "Qualifiers": ("sema/src/names.rs", "D1"), "Multinames": ("sema/src/names.rs", "D1"),
    "Namespaces": ("sema/src/names.rs", "D1"), "NamespacesTable": ("sema/src/names.rs", "D1"),
    "PrototypeWalker": ("sema/src/walkers.rs", "D1"), "InterfaceWalker": ("sema/src/walkers.rs", "D1"),
    "ObjectValueWalker": ("sema/src/walkers.rs", "D1"),
    "Builder": ("sema/src/builder/base.rs", "D2"), "OrdinaryBuilder": ("sema/src/builder/ordinary.rs", "D2"),
    "ConfigurationBuilder": ("sema/src/builder/configuration.rs", "D2"),
    "GlobalBuilder": ("sema/src/builder/global.rs", "D2"), "PackageBuilder": ("sema/src/builder/package.rs", "D2"),
    "ClassBuilder": ("sema/src/builder/class.rs", "D2"), "InstanceBuilder": ("sema/src/builder/instance.rs", "D2"),
    "ActivationBuilder": ("sema/src/builder/activation.rs", "D2"),
    "FunctionBuilder": ("sema/src/builder/function.rs", "D2"), "ImportBuilder": ("sema/src/builder/import.rs", "D2"),
    "ContextStatics": ("sema/src/session.rs + builtins.rs", "WP0c/D2"),
    "ReferenceValue": ("sema/src/reference.rs", "D3"), "Context": ("sema/src/cx.rs", "D3 (WP0c ported part)"),
    "Value": ("sema/src/value.rs", "D3"),
    "Slot": ("sema/src/slot.rs", "WP0c"), "VariableSlot": ("sema/src/slot.rs", "WP0c"),
    "MethodSlot": ("sema/src/slot.rs", "WP0c"),
    "NumberUsage": ("sema/src/numeric.rs", "D3"), "NumberConstant": ("sema/src/numeric.rs", "D3"),
    "IntNumberConstant": ("sema/src/numeric.rs", "D3"), "UintNumberConstant": ("sema/src/numeric.rs", "D3"),
    "DoubleNumberConstant": ("sema/src/numeric.rs", "D3"), "NumericConversions": ("abc/src/jvm/mod.rs", "D3"),
    "MetaData": ("sema/src/metadata.rs", "D4"), "Features": ("sema/src/features.rs", "D4"),
    "Version": ("sema/src/api_versions.rs", "D4"),
    "ErrorConstants": ("syntax/src/diag/codes.rs", "WP0e"),
    "Algorithms": ("sema/src/tsort.rs", "K"),
    "DependencyGraph": ("sema/src/tsort.rs", "K"),
    "Graph": ("sema/src/tsort.rs", "K"), "Vertex": ("sema/src/tsort.rs", "K"),
    "Edge": ("sema/src/tsort.rs", "K"),
    "RuntimeConstants": ("codegen/src/runtime.rs (not created yet)", "I1"),
    "Visitor": ("sema/src/tsort.rs", "K"),
    "Slots": ("(removed: Vec)", "-"), "Values": ("(removed: Vec)", "-"),
    "StringPrintWriter": ("(removed)", "-"), "IntegerPool": ("(removed)", "-"),
}


def simple_args(desc):
    inner = desc[1:desc.index(")")]
    out = []
    for obj, prim in re.findall(r"\[*(?:L([\w/$]+);|([IZBJDSCF]))", inner):
        out.append(obj.split("/")[-1].split("$")[-1] if obj else prim)
    return out


class Graph:
    def __init__(self, jar):
        self.meth = {}
        self.sup = {}
        for cname, cf in jar.items():
            self.sup[cname] = cf.super_name
            for m in cf.methods:
                code = m["code"]
                calls = []
                lines = []
                if code:
                    for _pc, op, idx in code["insns"]:
                        if op in jar_dump.OP_INVOKE:
                            o, n, dsc = cf.ref(idx)
                            calls.append("%s.%s%s" % (o, n, dsc))
                    lines = sorted({ln for _, ln in code["lnt"]})
                self.meth["%s.%s%s" % (cname, m["name"], m["desc"])] = {
                    "calls": calls, "line": lines[0] if lines else None}
        self.subs = {}
        for k, s in self.sup.items():
            self.subs.setdefault(s, []).append(k)

    def descendants(self, k):
        out, st = [], [k]
        while st:
            for y in self.subs.get(st.pop(), []):
                out.append(y)
                st.append(y)
        return out

    def resolve(self, cls, nd):
        c = cls
        while c in self.sup:
            key = "%s.%s" % (c, nd)
            if key in self.meth:
                return key
            c = self.sup.get(c)
        return None

    def find(self, spec):
        cls, rest = spec.split(".", 1)
        name, _, args = rest.partition(":")
        out = []
        for k in self.meth:
            kc, kr = k.split(".", 1)
            if kc.split("/")[-1] != cls or not kr.startswith(name + "("):
                continue
            if args:
                sa = simple_args(kr[len(name):])
                if ",".join(sa) != args and ",".join(sa[1:]) != args:
                    continue
            out.append(k)
        if not out:
            raise SystemExit("hello_path.py: no method for root %s" % spec)
        return out

    def closure(self, roots, allowed, excl):
        seen, st = set(), list(roots)
        rootset = set(roots)
        while st:
            k = st.pop()
            if k in seen:
                continue
            seen.add(k)
            for call in self.meth[k]["calls"]:
                if not call.startswith("macromedia/"):
                    continue
                cls, rest = call.split(".", 1)
                if SKIP_CLASSES.search(cls) or DISPATCH.match(call) or "/parser/Evaluator." in call:
                    continue
                if cls.endswith("semantics/Emitter") and rest.startswith("GetMethodId("):
                    cands = [self.resolve("macromedia/asc/embedding/avmplus/ActionBlockEmitter", rest)]
                else:
                    cands = [self.resolve(cls, rest)]
                    if not rest.startswith("<init>"):
                        for sub in self.descendants(cls):
                            short = sub.split("/")[-1]
                            if short in EMITTERS and short not in allowed:
                                continue
                            key = "%s.%s" % (sub, rest)
                            if key in self.meth:
                                cands.append(key)
                for t in cands:
                    if t is None or t in seen or SKIP_TARGET.match(t):
                        continue
                    if excl.search(t):
                        continue
                    if PASS_ARM.search(t) and t not in rootset:
                        continue
                    st.append(t)
        return seen


def load_tags(root):
    """(java file, method name) -> list of (rust file, rust line, tag text)."""
    tags = {}
    for dirpath, _dirs, files in os.walk(root):
        if "/target" in dirpath:
            continue
        for fn in files:
            if not fn.endswith(".rs"):
                continue
            path = os.path.join(dirpath, fn)
            rel = os.path.relpath(path, root)
            with open(path, encoding="utf-8") as f:
                for i, line in enumerate(f, 1):
                    m = re.search(r"// java:\s*([A-Za-z0-9_$]+)\.java:(\d+)\s+(.*)$", line)
                    if not m:
                        continue
                    jfile, jline, text = m.group(1), int(m.group(2)), m.group(3)
                    nm = re.match(r"([\w$<>]+)", text)
                    name = nm.group(1) if nm else ""
                    tags.setdefault(jfile, []).append((jline, name, text, rel, i))
    return tags


def match_tag(tags, key, line):
    cname, rest = key.split(".", 1)
    outer = cname.split("/")[-1].split("$")[0]
    inner = cname.split("/")[-1].split("$")[-1]
    name = rest[:rest.index("(")]
    if name == "<init>":
        name = inner
    args = simple_args(rest[len(rest[:rest.index("(")]):])
    cands = [t for t in tags.get(outer, []) if t[1] == name]
    if not cands:
        return None
    exact = [t for t in cands if [a.strip().split(" ")[0].split(".")[-1] for a in
                                  re.sub(r"^[^(]*\(|\).*$", "", t[2]).split(",") if a.strip()] == args]
    if len(exact) == 1:
        return exact[0]
    pool = exact or cands
    if line is not None:
        before = [t for t in pool if t[0] <= line]
        if before:
            return max(before, key=lambda t: t[0])
    return pool[0] if len(pool) == 1 else None


def owner_of(rust_file, root):
    """The 'Owner: WP X' line of a Rust file, if any."""
    try:
        with open(os.path.join(root, rust_file), encoding="utf-8") as f:
            head = f.read(4000)
    except OSError:
        return None
    m = re.search(r"Owners?(?: of the bodies)?: WP ([A-Z0-9][\w/-]*)", head)
    return m.group(1) if m else None


def pretty(key):
    cname, rest = key.split(".", 1)
    name = rest[:rest.index("(")]
    args = ",".join(simple_args(rest[len(name):]))
    return "%s.%s(%s)" % (cname.split("/")[-1], name, args)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jar", default=jar_dump.DEFAULT_JAR)
    ap.add_argument("--root", default=ASC_RS)
    ap.add_argument("--core", action="store_true",
                    help="print only the table of hand-traced roots (HELLO_PATH.md §4)")
    args = ap.parse_args()
    g = Graph(jar_dump.load_jar(args.jar))
    tags = load_tags(args.root)
    first_phase = {}
    root_phase = {}
    core = set()
    for name, roots, allowed, extra in PHASES:
        excl = re.compile(GLOBAL_EXCL + ("|" + extra if extra else ""))
        rkeys = [k for spec in roots for k in g.find(spec)]
        core.update(rkeys)
        for k in rkeys:
            root_phase.setdefault(k, name)
        for k in g.closure(rkeys, allowed, excl):
            first_phase.setdefault(k, name)
    # group: WP -> rust file -> [(java pretty, java line, rust line, phase)]
    groups = {}
    rows = []
    for k, phase in first_phase.items():
        line = g.meth[k]["line"]
        t = match_tag(tags, k, line)
        cshort = k.split(".", 1)[0].split("/")[-1].split("$")[0]
        home = HOME.get(cshort)
        if home is None and "/asc/parser/" in k and cshort.endswith("Node"):
            home = ("syntax/src/ast/ (payload struct, factory alloc or query.rs)", "WP0b/C4")
        home = home or ("(unmapped)", "?")
        if t:
            rfile, rline = t[3], t[4]
            wp = owner_of(rfile, args.root) or home[1]
        else:
            rfile, rline = home[0], None
            wp = home[1]
        groups.setdefault(wp, {}).setdefault(rfile, []).append((pretty(k), line, rline, phase, k in core))
        if k in core:
            rows.append((root_phase[k], line or 0, pretty(k), rfile, rline, wp))
    if args.core:
        print("<!-- generated by scripts/hello_path.py --core; do not edit by hand -->")
        for phase in [p[0] for p in PHASES]:
            sel = sorted(r for r in rows if r[0] == phase)
            if not sel:
                continue
            print()
            print("Phase %s:" % phase)
            print()
            print("| Java (first code line) | Rust stub | WP |")
            print("|---|---|---|")
            for _ph, jl, jp, rf, rl, wp in sel:
                print("| `%s` :%s | `%s`%s | %s |" % (jp, jl or "?", rf, ":%d" % rl if rl else " (no stub)", wp))
        return
    total = len(first_phase)
    tagged = sum(1 for wp in groups.values() for fl in wp.values() for e in fl if e[2])
    print("<!-- generated by scripts/hello_path.py; do not edit by hand -->")
    print()
    print("%d Java methods in the superset; %d of them already have a `// java:` tagged Rust stub."
          % (total, tagged))
    print("`*` marks a hand-traced root (an entry point or a reached `evaluate` arm). The digit")
    print("before each method is the phase that reaches it first (1 driver, 2 import, 3 parse,")
    print("4 config, 5 flow, 6 metadata, 7 constant, 8 codegen, 9 emit). `@N` is the Rust line")
    print("of the stub; no `@` means the method has no tagged stub yet.")
    for wp in sorted(groups):
        files = groups[wp]
        n = sum(len(v) for v in files.values())
        print()
        print("### WP %s (%d)" % (wp, n))
        for rfile in sorted(files):
            ents = sorted(files[rfile], key=lambda e: (e[3], e[0]))
            print()
            print("- `%s`:" % rfile)
            parts = []
            for jp, jl, rl, ph, is_core in ents:
                s = "%s%s %s:%s" % (ph.split()[0], "*" if is_core else "", jp, jl if jl else "?")
                if rl:
                    s += " @%d" % rl
                parts.append(s)
            print("  " + "; ".join(parts))


if __name__ == "__main__":
    main()
