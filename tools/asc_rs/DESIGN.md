# asc-rs: design for an idiomatic Rust port of ASC 1.0

Status: final design, before any crate code exists. Base: Proposal 1 (arena AST of enums, typed
index tables, passes as structs that `match`). Grafted from Proposal 3: the Zone I/F contract,
`// java:` tags, flat `NodeKind`, `NonZeroU32` ids, `JavaHashMap` emulation, HELLO_PATH. Grafted
from Proposal 2: the ordering table, the `--dump-slots` oracle, and decoding the jar and the
references early. Every fatal flaw the judges raised is fixed. §0 records the fixes.

**C0 reached (integrator). C1, C1′ and A1 reached (phase 1 integrator).** Where the code departs
from the sketches below, the code and §9 (the C0 and C1 integration records) win; §9 lists every
such change. Licence headers: NAMING.md §1.

Java reference (read-only): `~/Code/ref/flex-sdk/modules/asc/src/java`. Shipped binary that
produced every reference output: `tools/asc/asc.jar` (manifest "asc 1.0 build cyclone", `Created-By:
18.0.1.1+2`; asc itself prints "version 1.0 build 20220715", from `version.properties`). **When the jar and the source disagree, the jar wins** (§0.9, WP0g).

---

## 0. Facts from the Java that determine the design

Each fact below was checked in the source or the jar. Each one constrains a design decision.

1. **After FlowAnalyzer the AST is a DAG, not a tree.**
   `VariableDefinitionNode.initializerStatement` (VariableDefinitionNode.java:63–95) builds
   `assignmentExpression(binding.variable.identifier, …, binding.initializer)`, so the same
   identifier and initializer nodes hang under both the definition and the new init statement.
   It also replaces `binding.variable.identifier` with a `QualifiedIdentifier` whose qualifier is
   `null`, "filled in correctly when FA evaluates the VariableBindingNode". That write has to be
   visible through the other path. Other aliased nodes: `ProgramNode.fexprs/clsdefs/pkgdefs/imports`,
   `ClassDefinitionNode.instanceinits`, `FunctionCommonNode.def` (a back pointer),
   `ObjectValue.deferredClassMap`, and FA hoisting, which keeps the original in place.
   → **The AST is an arena of enum nodes addressed by `NodeId`.** A `Box` tree is not an option.
2. **Semantic objects cross files and outlive passes.** Imported ABC becomes
   `BinaryProgramNode`/`BinaryClassDefNode`, and FA builds `ObjectValue`/`Slot`s for them that
   other files bind to. `Slot` points back into the AST (`AUX_BaseNode`/`AUX_ImplNode`).
   `ScriptCompiler.inheritSlots` copies slots between files. → One `Session` owns all arenas, and
   ids are global.
3. **Builders are shared.** `TypeValue.java:284` creates `new ObjectValueWrapper(prototype)` for
   the nullable prototype, and the wrapper shares `builder` with the wrapped object.
   → `ObjKind::Wrapper(ObjId)` stays in the model, and builders live in a `BuilderId` arena.
   (Proposal 3 dropped it as "lint only". That is wrong.)
4. **The output order comes from deterministic structures. Do not substitute your own.**
   - `Names` iterates in insertion order (parallel arrays; the hash chain is used only for
     lookup). Lookup equality is `name ==`, `type ==`, **namespace name ==**, and **namespace
     kind ==** (Names.java:145–151). It is *not* namespace object identity.
   - `Qualifiers` is a `TreeMap<ObjectValue,Integer>` ordered by `ObjectValueCompare`
     (ObjectValue.java:954): **descending** `String.compareTo` on the namespace name, with ties
     broken by **namespace kind** (`o2.kind - o1.kind`, also descending). Namespaces with the same
     name and different kinds are **not** merged.
   - Every constant pool, and the method-body table, is `HashMap<ByteList,Integer>` plus an
     insertion list, using "existing index+1, else append" — this is exactly
     `IndexSet::insert_full`. `addBody` also deduplicates byte-identical bodies.
   - `method_infos_map` / `metadata_infos_map` are `HashMap<String,Integer>` used only for
     lookup; order comes from the lists.
5. **Only playerglobal goes through the optimizer** (corrected at C0, HELLO_PATH.md §2.1).
   `Main` ignores `-optimize` (only `-O` sets the flag, Main.java:266; the jar agrees), so the 166
   Asc test references are **raw ActionBlockEmitter output**: the emitter's own pool order, dead
   pool entries and the exact instruction stream reach the bytes. `ScriptCompiler` does read
   `-optimize` (ScriptCompiler.java:169), so playerglobal is optimized: `Optimizer.optimize`
   decodes and re-encodes it, rebuilds pools in **first-reference order** (`IndexHistory`), strips
   debug opcodes and runs the peephole. The optimizer can be ported and tested on its own (§6.3);
   it is on the M2 path, not the C2 path.
6. **Semantics calls into the emitter.** `Builder.Method` calls
   `cx.getEmitter().GetMethodId(name)` (`global_method_names`, linear search, 1-based) during FA.
   ConfigurationEvaluator/ConstantEvaluator call `getValueOfNumberLiteral`. → These tables and
   pure helpers move into `asc_sema` (`EmitUnit`, `numeric`), so sema does not depend on codegen.
7. **How the passes chain.** `Compiler.compile` runs: parse → ConfigurationEvaluator →
   FlowAnalyzer **twice on the same ProgramNode** (`ProgramNode.state`: `Inheritance → Else →
   Done`; Compiler.java:223–226) → MetaDataEvaluator (with `-md`) → ConstantEvaluator →
   CodeGenerator → `emitter.emit` → `Optimizer.optimize`. `ScriptCompiler` (playerglobal) does the
   same per file, with a shared main emitter and per-file Contexts. Between FA part 1 and part 2 it
   resolves inheritance: the `fa_unresolved` sets become `Pair`s, then a `DependencyGraph`, then a
   BFS topological sort whose successor lists are filled by iterating a `HashSet<Pair>` with
   `hashCode = ((17+i)*17)+where` (ScriptCompiler.java:1034; the set order decides the vertex id
   order that seeds the sort and the order of `inheritSlots` calls, PORTING.md §1.2). It then reorders files and, with
   `-builtin`, calls `reorderMainScript()`. Ruffle passes only `Toplevel.as` and `globals.as` and
   `include`s everything else.
8. **Java string and number semantics reach the bytes.**
   - `String.compareTo` compares UTF-16 code units. The `-apiversioning` marks are U+E000..U+F8FF.
   - `getBytes("UTF8")` turns a lone surrogate into `?`.
   - Constant folding goes through `Double.toString`. The jar was built by JDK 18, so use the
     pre-JDK-19 `FloatingDecimal`, which is not always the shortest representation. The runtime JDK
     is unknown; confirm it from folded constants in the corpus.
   - `int` arithmetic wraps, and `(byte)` truncates.
   - `InputBuffer` positions count UTF-16 units.
9. **The jar is not the source.** In `tools/asc/asc.jar`, `macromedia/abc/Optimizer.class` does
   **not** reference `removeMetadata` or `addMetadataToKeep`, although `Optimizer.java:136` calls
   `encoder.removeMetadata()`. The reference `playerglobal_avm2.abc` keeps `Ruffle`, `API`,
   `NativeAccessible` and `InstanceAllocator` metadata, and `build_playerglobal` relies on that.
   → Port the jar's behaviour. WP0g diffs every in-scope class of the jar against the source
   (methods, constant strings, bytecode lengths) without a JVM, and records each divergence in
   `PORTING.md`.
10. **Identity-hashed sets are nondeterministic in Java.** `ReferenceValue` and `ObjectValue` do
    not override `hashCode`, and `ObjectValue.equals` is `==`. Iterating a
    `HashSet<ReferenceValue>` or a `HashMap<TypeValue,…>` therefore gives JVM-run-dependent order,
    so asc's byte-stable output cannot depend on it. Such sets become `IndexSet`/`IndexMap`, marked
    `// NONDET-IN-JAVA`. Value-hashed iterated collections (`String`, `Pair`, `Integer`) are emulated
    exactly (§2.7).

---

## 1. Goals, non-goals, acceptance milestones

### Goals
- A pure-Rust library and CLI that replace `asc.jar` for Ruffle (playerglobal, the test suite,
  swfasm) and glacier. Ruffle builds and tests must no longer need Java.
- **Behaviourally identical output.** Byte-identical ABC compared with the real asc is the
  measuring stick, so reference outputs can be diffed automatically.
- Idiomatic Rust (the user's directive): owned data, enums plus `match`, `Option`/`Result`, typed
  ids and arenas, iterators. This is a port of asc's *behaviour*, not of its class structure.
  Fidelity is required where bytes are decided (Zone F, §2.1), but it is still written as Rust.
- Built so many agents can port in parallel against frozen interfaces, with a green build from the
  first day onward.

### Non-goals
- `adobe.abc` GlobalOptimizer (`-o2`…), LintEvaluator, and the warning-only analyses beyond what
  the error/warning tables need. Warning texts are kept as data.
- Decimal128 / `use decimal` / es4 numerics: stubbed as an "unsupported" diagnostic. The corpus
  does not use them.
- Non-English message tables. Shell, BatchCompiler, SanityCompilerHandler, CompilerPlug, profilers,
  `show_instructions`/IL listings, `.h`/`.cpp` native table output (build_playerglobal deletes it;
  a stub flag reports "unsupported"). (SwfMaker / `-swf` was a non-goal until glacier needed it
  without Java: ported in §9.4.)
- Fixing asc bugs. Quirks are reproduced and marked `// QUIRK:`.

### Acceptance milestones (user-defined)
| Milestone | Definition |
|---|---|
| **M1** | All 162 Asc test programs compile with asc-rs, and the SWF test suite passes when every Asc test uses **our** output. The framework runs with recompilation forced, ignoring the `source_sha256` shortcut. |
| **M2** | Playerglobal (`Toplevel.as`+`globals.as`, `-optimize -builtin -apiversioning -version 9`) compiles with asc-rs, and the **full** Ruffle test suite passes with our playerglobal plus our test SWFs. |
| **M3** | The glacier launcher (`~/Code/rust/glacier/launcher/*.as`) compiles with zero errors and runs in Ruffle. |

**Measuring stick:** `asc-corpus` reports a level per item (§6.2). L4 means byte-identical. M1 and
M2 need at least L2 ("runs correctly"). The project target is L4 on all 162 tests and on
playerglobal. A ratchet in CI ensures no item's level ever drops.

### Internal checkpoints (on the way to M1)
- **C0** Skeleton: `cargo check` is green on all crates, every Java method exists as a stub, and
  the `asc` CLI runs and reports `unported` diagnostics. This is the first compiling milestone.
- **C1** Lexer and parser: the whole corpus parses with zero diagnostics, and the
  parse → dump → snapshot round trip is stable.
- **C1'** (in parallel with C1) The optimizer fixpoint holds on the reference ABCs (§6.3).
- **C2** First end to end: `hello` (the smallest Asc test, `avm2/uncaught_error_basic`: `throw new
  Error("hello")`, HELLO_PATH.md) is L4.
- **C3** `--dump-slots` matches the reference slot/disp ids for playerglobal *before* CodeGenerator
  is complete (§6.4).
- **C4** At least 50% of the tests are L4, and routing by first divergence takes over (§6.5).

---

## 2. Data model and Rust idioms

### 2.1 Two zones

| Zone | What | Rules |
|---|---|---|
| **I (idiomatic)** | lexer internals, parser driver (grammar functions), diagnostics rendering, options/CLI/IO, utility containers, debug dumps, abcdiff, the corpus runner, integration | Free rewrite, judged by observable results: token stream, AST shape, diagnostics, and which passes and files run. |
| **F (faithful)** | anything that decides an **index, id, order, register, offset, opcode choice, coercion, folded value, or pool entry**: NodeFactory, all passes, builders, ObjectValue/Names/Qualifiers, Context.coerce, emitter, ByteCodeFactory, the optimizer, AbcParser, the ScriptCompiler ordering | A close algorithmic port inside idiomatic syntax (rules F1–F8 below). |

Zone F files begin with `//! ZONE F: faithful port of <Java file(s)>`. `cargo xtask lint-asc`
checks that every `fn` in a Zone F file is preceded by a tag such as
`// java: FlowAnalyzer.java:3180 evaluate(Context, VariableBindingNode)`. It also checks that Zone F
files never iterate a `std::collections::HashMap`/`HashSet`.

**Zone F rules**
- **F1.** One Rust fn per Java method. Overloads use the suffixes fixed in the skeleton's naming
  table (`tools/asc_rs/NAMING.md`, frozen at C0).
- **F2.** Keep the order of every side-effecting call: anything that allocates an id, pool entry,
  register, label, slot, name, node, or diagnostic. Do not merge, reorder, or "simplify"
  conditions, even when they look redundant.
- **F3.** Keep container iteration order (§2.7). Where a list is mutated during iteration, keep
  the index loop.
- **F4.** Java `null` becomes `Option` at struct and function boundaries. Inside a function body,
  `i32` arithmetic that depends on `-1` may stay when that keeps the port line for line; leave a
  comment.
- **F5.** Numbers and strings that reach the output go through `asc_abc::jvm` (§2.8).
- **F6.** Mark quirks with `// QUIRK:`, write `// NONDET-IN-JAVA` where Java order was
  nondeterministic, and `// JAR:` where the jar differs from the source.
- **F7.** Only the owner changes frozen shared types (§4). A translator who needs a field files a
  request.
- **F8.** No `unwrap()` on paths that depend on input. Use `expect("asc: <java invariant>")` only
  where Java would hit an NPE or internal error.

### 2.2 Ids, arenas, strings

```rust
// asc_abc::idx (smallest crate; re-exported everywhere)
macro_rules! define_id { ($($n:ident),*) => { $(
    #[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
    pub struct $n(NonZeroU32);       // Option<$n> is 4 bytes
)* } }
pub struct IndexVec<I, T> { raw: Vec<T>, _p: PhantomData<fn(I)> }  // push -> I, Index<I>, iter_enumerated()

define_id!(NodeId, ObjId, SlotId, RefId, BuilderId, TypeInfoId, NsSetId, MetaId, BlockId, FileId, UnitId, Atom);
```

- `Atom` is an interned string. Java relies on `intern()` and `==` everywhere, so `Atom ==`
  replaces both `==` and `.equals` on names. `sess.str(a) -> &str`. The interner stores strings as
  WTF-8 so lone surrogates from `\uD800` escapes survive until they are encoded.
- `TypeId(ObjId)` and `NsId(ObjId)` are newtypes. They are checked views (`ObjKind::Type` /
  `ObjKind::Namespace`), created only by `sema.as_type(o)` / `sema.as_ns(o)`.
- Arenas are append-only for the whole session. Nothing is freed, and there is no `Rc`,
  `RefCell`, or `Weak` anywhere.

### 2.3 AST: one flat `NodeKind` enum in an arena

```rust
// asc_syntax::ast
pub struct Ast { nodes: IndexVec<NodeId, Node> }   // one per Session, all files

pub struct Node {
    pub pos: u32,                   // Node.position (UTF-16 offset in its file); u32::MAX = synthetic
    pub file: FileId,
    pub flags: NodeFlags,           // bitflags: IS_ATTR, IS_ANY, VAR_STATEMENT, IN_TERMINAL_BLOCK…
    pub block: Option<BlockId>,     // Node.block (set by FlowAnalyzer)
    pub kind: NodeKind,
}

ast_kinds! {                        // ONE macro generates: enum NodeKind, enum NodeTag (Copy),
                                    // Node::tag(), typed accessors, is_* predicates, children()
    Program(Box<Program>),          // also BinaryProgram via Program.binary: bool
    StatementList(StatementList),
    If(IfStmt),
    While(WhileStmt),
    Identifier(Identifier),
    QualifiedIdentifier(QualifiedIdentifier),
    MemberExpression(MemberExpr),
    GetExpression(Selector<GetData>),       // SelectorNode fields shared via generic payload
    SetExpression(Selector<SetData>),
    CallExpression(Selector<CallData>),     // is_new inside
    FunctionCommon(Box<FunctionCommon>),
    ClassDefinition(Box<ClassDef>),         // ClassDefKind::{Class, Interface, BinaryClass, BinaryInterface}
    Coerce(CoerceExpr), LoadRegister(..), StoreRegister(..), …   // exactly one variant per concrete *Node.java
}

pub struct IfStmt { pub condition: NodeId, pub then_actions: Option<NodeId>,
                    pub else_actions: Option<NodeId>, pub is_true: bool, pub is_false: bool }   // Copy
pub struct WhileStmt { pub expr: Option<NodeId>, pub statement: Option<NodeId>, pub loop_index: i32 }
pub struct MemberExpr { pub base: Option<NodeId>, pub selector: NodeId, pub r#ref: Option<RefId> }
pub struct Selector<D> { pub expr: NodeId, pub base: Option<ObjId>, pub r#ref: Option<RefId>,
                         pub mode: SelMode, pub is_package: bool, pub data: D }
pub struct DefCommon { pub attrs: Option<NodeId>, pub pkgdef: Option<NodeId>, pub metadata: Vec<NodeId> }

pub struct FunctionCommon {
    // syntax
    pub def: Option<NodeId>, pub identifier: NodeId, pub signature: NodeId, pub body: Option<NodeId>,
    pub internal_name: Atom, pub use_stmts: Option<NodeId>, pub kind: TokenKind, pub fn_flags: FunFlags,
    // semantic annotations, written by passes (Java keeps them on the node; so do we)
    pub sem: FunctionSem,
}
pub struct FunctionSem { pub fun: Option<ObjId>, pub r#ref: Option<RefId>, pub fexprs: Vec<NodeId>,
    pub var_count: u32, pub temp_count: u32, pub with_depth: i32, pub scope_chain: Vec<ObjId>,
    pub debug_name: Option<Atom>, pub needs_arguments: u32, pub blocks: Vec<BlockId>, /* … every Java field */ }
```

Rules:
- **Java subclass to variant.** Each concrete `*Node.java` class becomes one variant. Abstract
  bases become shared payload structs that are embedded in the variants:
  - `DefinitionNode` → `DefCommon`
  - `SelectorNode` → `Selector<D>`
  - `ClassDefinitionNode`, `InterfaceDefinitionNode` and the Binary variants share `ClassDef` plus
    a kind enum.
- **Virtual methods become `ast/query.rs`.** Node virtual methods (`isDefinition`, `isConst`,
  `first/last`, `hasSideEffect`, `initializerStatement`, …) become free functions in that file,
  one `match` each.
- **Pass-written annotations stay on the node** as `Copy` id fields, grouped in `*Sem` structs.
  This keeps porting mechanical: `node.ref` becomes `node.r#ref`. A side table would add nothing
  here, because ConstantEvaluator rewrites the tree anyway.
- **Rewrites allocate and overwrite.** `node.expr = cx.coerce(node.expr, …)` becomes
  `let c = cx.coerce(e, …); cx.ast.binary_mut(id).rhs = c;`. Old nodes stay in the arena.
- **NodeFactory** becomes `impl Ast` constructor functions. It is Zone F, because it drives
  desugarings and synthetic nodes.
- **Borrowing rule (normative).** Never hold an `&Ast` across a recursive `eval`. Copy the ids
  out first: small payloads derive `Copy`, so `let IfStmt { condition, .. } = *cx.ast.if_(id);`
  works. Walk lists by index:
  `for i in 0..cx.ast.stmt_list(id).items.len() { let it = cx.ast.stmt_list(id).items[i]; … }`.
  The typed accessors panic on a kind mismatch, which matches a Java `ClassCastException` and is
  an ICE.

### 2.4 Semantic graph: index tables

```rust
pub struct Sema {
    pub objects:   IndexVec<ObjId, ObjectValue>,
    pub slots:     IndexVec<SlotId, Slot>,
    pub refs:      IndexVec<RefId, ReferenceValue>,
    pub builders:  IndexVec<BuilderId, Builder>,
    pub type_infos: IndexVec<TypeInfoId, TypeInfo>,
    pub metadata:  IndexVec<MetaId, MetaData>,
    pub ns_sets:   NsSetTable,            // NamespacesTable intern: IndexSet<Box<[ObjId]>> -> NsSetId
    pub b:         Builtins,              // well-known objects, created in Java init order (§3)
    pub statics:   Statics,               // ContextStatics fields (dialect, es4 flags, user_defined, …)
    pub units:     IndexVec<UnitId, EmitUnit>,  // per emitter: global_method_names, method/metadata info maps
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Value { Obj(ObjId), Ref(RefId) }   // Java abstract Value; MetaDataEvaluator's
                                            // KeylessValue/KeyValuePair become its own local enum
pub struct ObjectValue {
    pub name: Atom, pub value: Option<Atom>, pub flags: ObjFlags,
    pub builder: Option<BuilderId>,          // shared by Wrapper (fact 3)
    pub ty: Option<TypeInfoId>,
    pub slots: Vec<SlotId>,                  // position = Java slot index
    pub names: Names,
    pub proto: Option<ObjId>, pub base_objs: Vec<ObjId>,
    pub method_info: Option<u32>, pub var_count: u32, pub activation: Option<ObjId>,
    pub number_usage: Option<NumberUsage>,
    pub protected_ns: Option<NsId>, pub base_protected_ns: Option<NsId>,
    pub deferred_classes: IndexMap<ObjId, NodeId>,   // NONDET-IN-JAVA (identity-keyed HashMap)
    pub kind: ObjKind,
}
pub enum ObjKind { Plain, Type(Box<TypeData>), Namespace(NamespaceData), Wrapper(ObjId) }
pub struct TypeData { pub qname: QName, pub prototype: Option<ObjId>, pub baseclass: Option<TypeId>,
    pub indexed_type: Option<TypeId>, pub type_id: i32, pub resolved: bool, pub is_parameterized: bool,
    pub is_nullable: bool, pub default_ti: TypeInfoId, pub nullable_ti: Option<TypeInfoId>,
    pub nonnullable_ti: Option<TypeInfoId>, pub parameterized: IndexMap<Atom, TypeId> }
pub struct NamespaceData { pub ns_kind: NsKind /* repr(u8) = Java byte */, pub is_config: bool,
    pub unresolved: Option<UnresolvedNs>, pub version: Option<u8> }

pub struct Slot {
    pub id: Option<u32>,                 // slot/disp id: BYTE-DECIDING
    pub declared_by: Option<ObjId>,
    pub kind: SlotKind,                  // Variable { var_index: i32 } | Method { method_id: i32, … }
    pub flags: SlotFlags,                // bitflags; default OVERRIDE as in Java
    pub call_seq: CallSeq, pub dispatch: DispatchKind,
    pub value: Option<Value>, pub ty: Option<TypeInfoId>, pub types: Vec<TypeInfoId>,
    pub def_bits: Option<BitSet>, pub version: u8,
    pub aux: Option<Box<SlotAux>>,       // Object[] auxDataItems -> typed fields
}
pub struct SlotAux { pub overridden: Option<SlotId>, pub embedded_data: Option<Atom>, pub metadata: Vec<MetaId>,
    pub base_node: Option<NodeId>, pub impl_node: Option<NodeId>,
    pub unary_overloads: Vec<(TypeId, u32)>, pub binary_overloads: Vec<(TypeId, TypeId, u32)>,
    pub debug_name: Option<Atom>, pub implicit_call: Option<u32>, pub implicit_construct: Option<u32>,
    pub method_name: Option<Atom> }

pub struct ReferenceValue { pub name: Atom, pub namespaces: NsSetRef, pub slot: Option<SlotId>,
    pub base: Option<ObjId>, pub kind: NameKind, pub type_params: Vec<RefId>,
    pub scope_index: i32, pub slot_index: i32, pub flags: RefFlags }

// Names: insertion-ordered, lookup by (name, kind, ns NAME, ns KIND)  — fact 4
pub struct Names { entries: Vec<NameEntry>, index: HashMap<(Atom, NameKind), SmallVec<[u32; 2]>> }
pub struct NameEntry { pub name: Atom, pub kind: NameKind, pub ns: NsId, pub slot: i32 }
impl Names { pub fn get(&self, sema: &Sema, name: Atom, kind: NameKind, ns: NsId) -> Option<i32>  // compares ns name+kind
             pub fn iter(&self) -> impl Iterator<Item = &NameEntry>  /* Java order */ }

// Qualifiers: TreeMap<ObjectValue,Integer> with ObjectValueCompare
pub struct Qualifiers(Vec<(NsId, i32)>);     // kept sorted by qual_cmp
pub fn qual_cmp(s: &Sema, a: NsId, b: NsId) -> Ordering {
    jvm::utf16_cmp(s.name(b), s.name(a))                     // DESCENDING by name
        .then_with(|| (s.ns_kind(b) as i32 - s.ns_kind(a) as i32).cmp(&0))  // then DESCENDING kind
}
```

`Names.removeName` and collision behaviour are ported exactly; they get dedicated unit tests.
`Multinames` (`TreeMap<String,Namespaces>`) becomes a `BTreeMap<JavaStr, NsSetRef>` with the
UTF-16 `Ord`.

### 2.5 Builders: data plus a kind enum, overrides as match arms

```rust
pub struct Builder { pub c: BuilderCommon, pub kind: BuilderKind }
pub struct BuilderCommon { pub classname: Option<QName>, pub pkgname: Atom, pub var_offset: u32,
    pub method_offset: u32, pub method_count: u32, pub local_method_count: u32, pub reg_offset: u32,
    pub temp_reg: Option<u32>, pub context_id: u32, pub is_intrinsic: bool, pub is_dynamic: bool,
    pub is_final: bool, pub remove_builder_names: bool }
pub enum BuilderKind { Global(GlobalB), Package(PackageB), Class(ClassB), Instance(InstanceB),
    Activation(ActivationB), Function(FunctionB), Catch, With(WithB), Import(ImportB),
    Ordinary, Configuration(ConfigurationB) }
```

Each Java virtual method (`ExplicitVar`, `ImplicitVar`, `Method`, `Variable`, `InheritVar`, `build`,
…) becomes **one dispatcher** in `builder/mod.rs`. Each override **body** goes in the file named
after its Java class, so translators never edit the same file:

```rust
// builder/mod.rs  ZONE F
// java: Builder.java:292 ExplicitVar(Context,ObjectValue,String,Namespaces,TypeValue,int,int,int)
pub fn explicit_var(cx: &mut Cx, ob: ObjId, name: Atom, nss: &[NsId], ty: Option<TypeId>,
                    expected: Option<u32>, method_id: Option<u32>, var_id: Option<i32>) -> i32 {
    match cx.sema.builder_tag(ob) {                          // copy discriminant, no borrow held
        BuilderTag::Instance => instance::explicit_var(cx, ob, name, nss, ty, expected, method_id, var_id),
        BuilderTag::Class    => class::explicit_var(cx, ob, name, nss, ty, expected, method_id, var_id),
        _                    => base::explicit_var(cx, ob, name, nss, ty, expected, method_id, var_id),
    }
}
```

The walkers (`PrototypeWalker`, `InterfaceWalker`, `ObjectValueWalker`) become `impl Iterator`
structs over `&Sema` that keep Java's visit order.

### 2.6 Context: `Session` plus `Cx`

```rust
pub struct Session {                        // ContextStatics + all Java statics, one per compilation
    pub atoms: Interner, pub ast: Ast, pub sema: Sema, pub diags: Diagnostics,
    pub files: IndexVec<FileId, FileState>, pub opts: Options,
}
pub struct FileState { pub input: InputBuffer, pub path: PathBuf, pub script_name: Atom, pub unit: UnitId,
    pub config_vars: Vec<ConfigVar>, pub program: Option<NodeId>, pub error_count: u32,
    pub def_types: …, pub unresolved_namespaces: … /* per-file Context fields */ }

/// Java `Context`: a split-borrow view of the session for one file plus its scope stack.
pub struct Cx<'s> {
    pub ast: &'s mut Ast, pub sema: &'s mut Sema, pub atoms: &'s mut Interner,
    pub diags: &'s mut Diagnostics, pub files: &'s mut IndexVec<FileId, FileState>,
    pub opts: &'s Options, pub file: FileId, pub scopes: Vec<ObjId>,
}
impl Cx<'_> {
    pub fn scope(&self) -> ObjId;  pub fn push_scope(&mut self, o: ObjId);  pub fn pop_scope(&mut self);
    pub fn error(&mut self, pos: u32, code: ErrorCode, args: &[&str]);   // Context.error(...)
    pub fn coerce(&mut self, expr: NodeId, actual: &[Option<TypeInfoId>], expected: Option<TypeInfoId>,
                  is_explicit: bool, force: bool) -> NodeId;            // ZONE F
    pub fn with_file<R>(&mut self, f: FileId, k: impl FnOnce(&mut Cx) -> R) -> R;  // cx.switchToContext
    pub fn boolean_type(&self) -> TypeId { self.sema.b.boolean }        // every cx.xxxType()
    // … every other Context method under its snake_case name
}
```

Java `node.cx` (FunctionCommonNode/ClassDefinitionNode) is replaced by `Node.file`. Passes take
`cx: &mut Cx` as a parameter and keep their own state in `&mut self`.

### 2.7 Containers: Java to Rust

| Java | Rust |
|---|---|
| `ObjectList<T>`, `Slots`, `Values`, `Namespaces` | `Vec<T>` (`SmallVec` where hot) |
| `IntList`, `ByteList`, `IntegerPool` | `Vec<i32>`, `Vec<u8>`, deleted |
| `LinkedHashMap`/`LinkedHashSet`, "map+list" pools | `IndexMap`/`IndexSet` |
| `TreeMap`/`TreeSet` with a comparator | `BTreeMap` keyed by a newtype whose `Ord` ports the comparator (`JavaStr` = UTF-16 order), or a sorted `Vec` |
| `HashMap`/`HashSet`, lookup only | `std::collections::HashMap` |
| `HashMap`/`HashSet` **iterated**, value-hashed (`String`, `Integer`, `Pair`) | `jvm::JavaHashMap`/`JavaHashSet`: Java 8 bucket emulation (spread `h ^ (h>>>16)`, power-of-two table, 0.75 load factor, resize split order, linked-list buckets; treeification does not occur below 64 entries, so assert the size) with the ported `hashCode` |
| `HashMap`/`HashSet` **iterated**, identity-hashed | `IndexMap`/`IndexSet` + `// NONDET-IN-JAVA` |
| `BitSet` (asc.util) | `asc_sema::flow::BitSet`, exact op semantics ported |

WP0f produces the audit: about 76 `HashMap`/`HashSet` sites in semantics/avmplus/util/abc and the
drivers, each classified into one of the last three rows.

### 2.8 `jvm` compat helpers (`asc_abc::jvm`, unit-tested against JDK tables)

- `utf16_cmp(&str,&str)` (`String.compareTo`), `string_hash` (`String.hashCode`), `JavaStr`.
- `utf8_java(&Wtf8) -> Vec<u8>` (lone surrogate → `?`), `utf16_len`, `char_at`.
- `double_to_string(f64)`: pre-JDK-19 `FloatingDecimal` (§0.8).
- `parse_double` (`Double.parseDouble`).
- ECMA `ToString`/`ToInt32`/`ToUint32` (from `NumericConversions`).
- `wrapping_*` and `>>>` helpers.
- `JavaHashMap`/`JavaHashSet`.

### 2.9 Visitor → pass struct with a `match` dispatcher

The `Evaluator` interface (99 overloads plus `checkFeature`) is removed. Each pass is a struct
holding exactly the Java fields:

```rust
pub struct FlowAnalyzer { pub(crate) fg: FlowGraph, default_namespaces: Vec<NsId>, fun_name_stack: Vec<Atom>,
    used_def_namespaces_sets: Vec<Vec<NsId>>, instanceinits_sets: Vec<Vec<NodeId>>, this_contexts: Vec<ThisCtx>,
    rt_unresolved_sets: Vec<IndexSet<RefId>> /* NONDET-IN-JAVA */, loop_index: i32, inside_switch: i32, /* … */ }

impl FlowAnalyzer {
    pub fn eval(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        use NodeTag as T;
        match cx.ast[id].tag() {                       // Copy tag: no borrow held
            T::If => self.if_statement(cx, id),
            T::VariableBinding => self.variable_binding(cx, id),
            T::GetExpression => self.get_expression(cx, id),
            // one arm per Java evaluate(Context, XNode) overload, generated in the skeleton
            t => unported!(cx, "FlowAnalyzer", t, id),  // internal diagnostic, returns None, never panics
        }
    }
}
```

Java's `Node.evaluate(cx, ev)` (`if (ev.checkFeature(cx,this)) return ev.evaluate(cx,this)`)
**is** `eval`: it calls `check_feature`, then a private `dispatch` match. Java code that calls an
overload directly calls the arm fn directly (C0, §9). The few nodes whose `evaluate` contains real logic have that logic moved
into the arm.

`Emitter` is a delegating base class in Java. In Rust it is **gone**:
- FlowAnalyzer owns `FlowGraph`, a port of FlowGraphEmitter.
- CodeGenerator borrows `&mut AbcEmitter`.
- ConstantEvaluator calls the pure `numeric` helpers.
- The `doing_method`/`doing_class` state becomes a small `EmitState` struct, shared by composition.

The trivial passes (MetaDataEvaluator, ConfigurationEvaluator) use a generated
`ast.children(id) -> SmallVec<[NodeId; 4]>` walk for their pass-through arms.

### 2.10 Diagnostics, exceptions, statics

- **Error codes.** `ErrorCode`/`WarningCode` are `#[repr(u32)]` enums plus English text, generated
  once by `tools/asc_rs/scripts/gen_diag.py` from `ErrorConstants.java`/`WarningConstants.java`
  into a committed `diag/codes.rs`.
- **The sink stays a sink.** `cx.error(..)` records `Diagnostic { code, severity, file, pos, args }`
  and bumps the **session-wide** error count (`Diagnostics::error_count()`; Java's `errCount`
  lives in the shared ContextStatics). The driver gates each pass on it, as Java does. `Display`
  reproduces `Main`'s `CompilerHandler` output (blank line, `[Compiler] Error #N: msg`,
  `   path, Ln L, Col C: `, the truncated source line, a `...^` pointer);
  `render_missing_handler` reproduces ScriptCompiler's `Context.missingHandler` form.
- **`Result` replaces exceptions where Java aborts:** IO (`AscError::Io`), bad import ABC
  (`AscError::InvalidAbc`), `DecoderException` (`DecodeError`), option errors, and parser give-up
  points (`Result<_, ParseAbort>` with `?`).
- **Internal errors.** NPE or `cx.internalError` paths become `Diagnostic::internal` (ICE), so one
  bad file does not kill a corpus run. `panic!` is used only for arena/kind invariant bugs, and the
  corpus runner catches those (`catch_unwind`).
- **Statics.** Every Java static moves into `Session`/`Sema::statics`/`Options`/`Builtins`, or is
  deleted. Deleted: `Node.tally`, profilers, `IntegerPool`, the `ByteCodeFactory` caches. No
  `static mut`, `thread_local!` or mutable `lazy_static`. `Session: Send`. Immutable tables (char
  classes, opcode info, messages) are `static` arrays.
- **Deep recursion.** Every compile runs on a thread with a 256 MiB stack.

### 2.11 Before and after examples

**Visitor overload → match arm with a copied payload** (FlowAnalyzer.java:1522):

```java
public Value evaluate(Context cx, IfStatementNode node) {
    Value val = node.condition.evaluate(cx, this);
    val = val != null ? val.getValue(cx) : null;
    if (val != null && val.getType(cx).getTypeValue() == cx.booleanType()) {
        node.is_true = ((ObjectValue)val).booleanValue(); node.is_false = !node.is_true;
        if (node.is_true) { if (node.thenactions != null) node.thenactions.evaluate(cx,this); } else …
    } else { If(IfStatementNode.kind); … Else(); PatchIf(getIP()); … PatchElse(getIP()); }
    return null; }
```
```rust
// java: FlowAnalyzer.java:1522 evaluate(Context, IfStatementNode)
fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
    let IfStmt { condition, then_actions, else_actions, .. } = *cx.ast.if_(id);
    let val = self.eval(cx, condition).and_then(|v| cx.sema.get_value(v));
    match val.filter(|&v| cx.sema.type_value_of(v) == cx.boolean_type()) {
        Some(v) => {
            let b = cx.sema.boolean_value(v);
            let n = cx.ast.if_mut(id); (n.is_true, n.is_false) = (b, !b);
            if let Some(body) = if b { then_actions } else { else_actions } { self.eval(cx, body); }
        }
        None => {
            self.fg.if_(IfKind::False);
            if let Some(t) = then_actions { self.eval(cx, t); }
            self.fg.else_();
            let ip = self.fg.ip(); self.fg.patch_if(ip);
            if let Some(e) = else_actions { self.eval(cx, e); }
            let ip = self.fg.ip(); self.fg.patch_else(ip);
        }
    }
    None
}
```

**`instanceof` + null → `Option` + combinator:**
`ReferenceValue ref = val instanceof ReferenceValue ? (ReferenceValue)val : null;` becomes
`let r = val.and_then(Value::as_ref);`.

**Aux array → typed field:** `(Slot) slot.getAuxData(AUX_OverriddenSlot)` becomes
`slot.aux().and_then(|a| a.overridden)`.

**Pool map+list → `IndexSet`:**

```java
int addUtf8Constant(ByteList bytes){ Integer i = constant_utf8_map.get(bytes);
  if (i != null) return i+1; constant_utf8_pool.add(bytes); constant_utf8_map.put(bytes, constant_utf8_pool.size()-1);
  return constant_utf8_pool.size(); }
```
```rust
pub struct Pool<K: Hash + Eq>(IndexSet<K>);
impl<K: Hash + Eq> Pool<K> { pub fn add(&mut self, k: K) -> u32 { self.0.insert_full(k).0 as u32 + 1 } }
```

**Emitter jump patching** (ActionBlockEmitter.java `If`/`PatchIf`):

```rust
// java: ActionBlockEmitter.java:4216 If(int)
pub fn if_(&mut self, cx: &Cx, kind: IfKind) {
    self.show_line_number(cx); self.flush_debug_info();
    self.op_branch(kind.opcode());             // opcode + s24 placeholder, stack effect as Java
    self.if_addrs.push(self.ip() - 3);
    self.save_stack_depth();
    self.last_in = InstrKind::Other;
}
// java: ActionBlockEmitter.java PatchIf(int)
pub fn patch_if(&mut self, target: usize) {
    self.flush_debug_info(); self.restore_stack_depth();
    let at = self.if_addrs.pop().expect("asc: PatchIf without If");
    let off = (target as i32).wrapping_sub(at as i32) + 1 - 4;
    self.code.patch_s24(at, off);
    self.last_in = InstrKind::Other;
}
```

**Static → session field:** `ObjectValue.undefinedValue` becomes `cx.sema.b.undefined`, and
`ContextStatics.useVerboseErrors` becomes `cx.diags.style.verbose`.

### 2.12 Behaviours that must follow asc exactly (output bytes depend on them)

| Output property | Decided by (Java) | Rust home |
|---|---|---|
| Slot ids, var indices, `var_offset` | `ObjectValue.addVar`/`addSlot`, `Builder.Variable`, FA visit order (hoisting rules in `StatementListNode`) | `sema::object`, `sema::builder`, `passes::flow` |
| Disp ids / method ids, `method_offset` | `Builder.Method` → `GetMethodId` (global list, linear search, 1-based) | `sema::unit::EmitUnit::method_id` |
| Expected slot ids from imports | `AbcParser` + `ContextStatics` expected_slot_id | `sema::abc_import` |
| Trait order | `Names` insertion order, filtered in `FinishTraits` | `sema::names`, `codegen::emitter::traits` |
| Qualifier order within a name | `Qualifiers`/`ObjectValueCompare`: descending UTF-16 name, then descending kind | `sema::names::qual_cmp` |
| Namespace-set contents | `TreeSet<Integer>` of ns indices (sorted ascending) + intern | `codegen::emitter::pools` |
| method_info order | `GetMethodInfo(internal_name)` first-call order in CG (walking `fexprs`) | `codegen::emitter::infos` |
| class/instance order | `GetClassInfo` first call | `codegen::emitter::infos` |
| metadata order | `GetMetadataInfo` first call; **kept by the jar's optimizer** | `codegen::emitter::infos`, `abc::optimize` |
| script order | `FinishProgram` order; `-builtin` → `reorderMainScript` | `codegen::emitter::finish`, `compiler::script` |
| body order + dedup | `addBody` (byte-identical bodies shared) | `abc::block::ActionBlock::bodies: Pool<Box<[u8]>>` |
| File order (ScriptCompiler) | `HashSet<Pair>` iteration → `DependencyGraph` → BFS tsort | `compiler::script::tsort` with `JavaHashSet` |
| Unoptimized pool order | first `add*Constant` call, dedup by encoded bytes | `codegen::emitter::pools` |
| Optimized pool order | Encoder first use (`IndexHistory.getIndex`/`decodeOnDemand`) | `abc::optimize::pool` |
| Registers / temps | `allocateTemp`/`freeTemp`, `reg_offset`, `temp_count` from FA | `codegen::emitter::regs` |
| Jump layout | `if_addrs`/`else_addrs`/loop/break/continue/case stacks, patch arithmetic | `codegen::emitter::control` |
| max_stack / scope depth | `stack(n)` bookkeeping per op | `codegen::emitter::ops` |
| Coercions inserted | `Context.coerce`, def-use (`setDefType`/`getDefType`, FlowGraph gen/kill) | `sema::session::Cx::coerce`, `sema::flow` |
| Folded constants | `ConstantEvaluator`/`ConfigurationEvaluator` + `Double.toString`, int wrap | `passes::constant`, `jvm` |
| Peephole | Encoder op window (`opat`, `setOpcodeAt`, `rewind`), `mapOffsets` | `abc::optimize::peephole` |
| Debug opcodes | stripped by `disableDebugging` (also blanks private ns names) | `abc::optimize` |
| API version marks | `-apiversioning` U+E000+ suffixes, versioned ns-sets | `sema::api_versions`, `codegen::emitter::traits` |
| String bytes | `getBytes("UTF8")` | `jvm::utf8_java` |
| Node-id-free synthetic names | NodeFactory counters (anonymous fn names, temp names) | `syntax::ast::factory` |

Each Rust home carries a doc comment `ORDERING: mirrors <Java X.y>; do not reorder`.

---

## 3. Crates, layout, and the file-by-file map

The crates sit under `tools/asc_rs/` and are added to the root workspace `members`. The existing
crate name `asc` belongs to `tools/asc`, so the driver crate is `asc_compiler`. The dependency DAG
is `asc_abc ← asc_syntax ← asc_sema ← asc_codegen ← asc_compiler`. `asc_abcdiff` depends on `swf`,
`asc_abc` and (for the in-process `asc-corpus` runner) `asc_compiler`. Module files sit under each
crate's `src/` (e.g. `abc/src/idx.rs`). Since C0, `diag/` lives in `asc_syntax` (re-exported as
`asc_sema::diag`) so the scanner and parser report `ErrorCode`s, and asc.util.graph is
`asc_sema::tsort` (FlowAnalyzer needs it; `asc_compiler::tsort` re-exports it).

External dependencies: `indexmap`, `bitflags`, `smallvec`. `swf` is used only in abcdiff and the
integration glue. Keep this list small, because `asc_compiler` becomes a build-dependency of
`ruffle_core`. Give the asc crates `opt-level = 2` in `[profile.*.build-override]`.

```
tools/asc_rs/
  DESIGN.md  PORTING.md (audits, jar divergences)  NAMING.md (overload suffixes)  HELLO_PATH.md  CORPUS.md
  scripts/   gen_diag.py, gen_ast_fields.py, jar_dump.py (classfile dumper, no JVM)
  abc/       asc_abc      idx.rs, jvm.rs, consts.rs (ActionBlockConstants/Opcodes data), bytes.rs (WriteExt/Reader),
                          optimize/{mod, decoder, buffer, pool, encoder, peephole, names}
  syntax/    asc_syntax   chars.rs, input.rs, token.rs, scanner.rs, ast/{mod, kinds (ast_kinds!), expr, stmt, def,
                          directive, synthetic, query, factory}, parser/{mod, expr, xml, stmt, defs, directives},
                          dump.rs, features.rs, parser/{stmt_tests, c3_tests, tests}
  sema/      asc_sema     diag/{mod, codes (generated)}, session.rs, cx.rs, value.rs, object.rs, types.rs,
                          namespace.rs, slot.rs, reference.rs, names.rs, walkers.rs, metadata.rs, builtins.rs,
                          unit.rs, numeric.rs, api_versions.rs, runtime.rs, tsort.rs,
                          builder/{mod, base, ordinary, configuration, global, package, class, instance,
                                   activation, function, catch, with, import},
                          flow/{bitset, graph, defuse},
                          passes/{config, metadata, flow_analyzer/{mod, program, package_import, namespaces,
                                  class, function, inherit, stmt, expr, vars},
                                  constant/{mod, preprocess, expr, ops, call_member, defs, stmt, dataflow}},
                          abc_import.rs, abc_import/data.rs
  codegen/   asc_codegen  factory.rs, block.rs (ActionBlock, ConstPools, keys), runtime (re-export of asc_sema's),
                          emitter/{mod (state), pools, infos, traits, finish, method, regs, ops, property, call,
                                   control, exceptions, debug},
                          generator/{mod, program, class, function, expr, member_call, stmt, control}
  compiler/  asc_compiler options.rs, loader.rs, compile.rs, script.rs, hooks.rs, render.rs, lib.rs, bin/asc.rs
  abcdiff/   asc_abcdiff  model.rs, disasm.rs, diff.rs, extract.rs, layout.rs, triage.rs, corpus.rs,
                          bin/abcdiff.rs, bin/asc-corpus.rs
```

### File map: every in-scope Java file
(I = Zone I, F = Zone F. Paths relative to `macromedia/`.)

**asc/parser**
| Java | Z | Rust |
|---|---|---|
| CharacterClasses.java | I | `asc_syntax::chars` (generated static tables) |
| InputBuffer.java | I | `asc_syntax::input` (UTF-16 buffer, line table, `getInputLine`) |
| Scanner.java, States.java | I | `asc_syntax::scanner` (`State` enum, token stream incl. regexp/XML modes) |
| Token.java, Tokens.java | I | `asc_syntax::token` (`TokenKind` `#[repr(i32)]` = Java constants, text table) |
| Parser.java | I (AST contract) | `asc_syntax::parser::{mod, expr, xml, stmt, defs, directives}` |
| NodeFactory.java | F | `asc_syntax::ast::factory` (`impl Ast`, `pkg_names`/`pkg_defs`/`compound_names`, counters) |
| Node.java | I | `asc_syntax::ast::{mod (Node, NodeFlags), query}` |
| Evaluator.java | — | removed; `NodeTag` match + `ast.children()` |
| NodePrinter.java | I | `asc_syntax::dump` (deterministic S-expr dump for snapshots) |
| MetaDataEvaluator.java | F | `asc_sema::passes::metadata` |
| ProgramNode, BinaryProgramNode, StatementListNode, BlockNode, ListNode, EmptyStatementNode, EmptyElementNode, ErrorNode, ListErrorNode, IdentifierErrorNode, CommentNode, DocCommentNode, MetaDataNode, IncludeDirectiveNode | I | `ast::stmt` / `ast::directive` variants |
| IdentifierNode, QualifiedIdentifierNode, QualifiedExpressionNode, TypeIdentifierNode, TypeExpressionNode, ThisExpressionNode, SuperExpressionNode, MemberExpressionNode, SelectorNode, GetExpressionNode, SetExpressionNode, CallExpressionNode, InvokeNode, DeleteExpressionNode, IncrementNode, ApplyTypeExprNode, ArgumentListNode, UnaryExpressionNode, BinaryExpressionNode, ConditionalExpressionNode, ParenExpressionNode, ParenListExpressionNode, RestExpressionNode, DefaultXMLNamespaceNode, LiteralArrayNode, LiteralBooleanNode, LiteralFieldNode, LiteralNullNode, LiteralNumberNode, LiteralObjectNode, LiteralRegExpNode, LiteralStringNode, LiteralVectorNode, LiteralXMLNode | I | `ast::expr` variants (`Selector<D>` shared payload) |
| BoxNode, CoerceNode, HasNextNode, LoadRegisterNode, StoreRegisterNode, RegisterNode, ToObjectNode | I | `ast::synthetic` variants |
| IfStatementNode, WhileStatementNode, DoStatementNode, ForStatementNode, SwitchStatementNode, CaseLabelNode, LabeledStatementNode, BreakStatementNode, ContinueStatementNode, ReturnStatementNode, ThrowStatementNode, TryStatementNode, CatchClauseNode, FinallyClauseNode, WithStatementNode, ExpressionStatementNode, SuperStatementNode | I | `ast::stmt` variants |
| DefinitionNode, VariableDefinitionNode, VariableBindingNode, UntypedVariableBindingNode, TypedIdentifierNode, FunctionDefinitionNode, BinaryFunctionDefinitionNode, FunctionCommonNode, FunctionNameNode, FunctionSignatureNode, ParameterListNode, ParameterNode, RestParameterNode, ClassDefinitionNode, InterfaceDefinitionNode, BinaryClassDefNode, BinaryInterfaceDefinitionNode, ClassNameNode, InheritanceNode, NamespaceDefinitionNode, ConfigNamespaceDefinitionNode, PackageDefinitionNode, PackageIdentifiersNode, PackageNameNode, AttributeListNode | I (`initializerStatement` etc. in `query.rs`: F) | `ast::def` variants (`DefCommon`, `ClassDef{kind}`, `FunctionCommon{sem}`) |
| ImportDirectiveNode, ImportNode, UseDirectiveNode, UseNumericNode, UsePragmaNode, UsePrecisionNode, UseRoundingNode, PragmaNode, PragmaExpressionNode | I | `ast::directive` variants |

**asc/semantics**
| Java | Z | Rust |
|---|---|---|
| Value.java | F | `asc_sema::value::Value` |
| ObjectValue.java | F | `asc_sema::object` (struct in `value.rs`, methods in `object.rs`) |
| ObjectValueWrapper.java | F | `ObjKind::Wrapper(ObjId)` + delegation in `object.rs` |
| TypeValue.java, Type.java, TypeInfo.java, ParameterizedName.java | F | `asc_sema::types` (`TypeData`, `TypeInfo`, `TypeId`) |
| NamespaceValue.java, UnresolvedNamespace.java | F | `asc_sema::namespace` |
| QName.java | I | `asc_sema::value::QName { ns: NsId, name: Atom }` |
| Slot.java, VariableSlot.java, MethodSlot.java | F | `asc_sema::slot` |
| ReferenceValue.java | F | `asc_sema::reference` |
| MetaData.java | F | `asc_sema::metadata` |
| Builder.java | F | `asc_sema::builder::{mod (dispatch), base}` |
| OrdinaryBuilder.java, ConfigurationBuilder.java | F | `builder::{ordinary, configuration}` |
| PrototypeWalker, InterfaceWalker, ObjectValueWalker | F | `asc_sema::walkers` (iterators) |
| Emitter.java | — | dissolved: `EmitState` + inherent methods on `FlowGraph`/`AbcEmitter`; number-literal helpers → `numeric` |
| FlowGraphEmitter.java | F | `asc_sema::flow::graph` |
| FlowAnalyzer.java | F | `asc_sema::passes::flow_analyzer::*` |
| ConfigurationEvaluator.java | F | `asc_sema::passes::config` |
| ConstantEvaluator.java | F | `asc_sema::passes::constant::*` |
| CodeGenerator.java | F | `asc_codegen::generator::*` |

**asc/embedding and avmplus**
| Java | Z | Rust |
|---|---|---|
| avmplus/GlobalBuilder, PackageBuilder, ClassBuilder, InstanceBuilder, ActivationBuilder, FunctionBuilder, CatchBuilder, WithBuilder, ImportBuilder | F | `asc_sema::builder::{global, package, class, instance, activation, function, catch, with, import}` |
| avmplus/ActionBlockEmitter.java (8.7k) | F | `asc_codegen::emitter::{mod, pools, infos, traits, finish, method, regs, ops, property, call, control, exceptions, debug}`; the `ActionBlock` inner class → `asc_codegen::block` |
| avmplus/ByteCodeFactory.java | F | `asc_codegen::factory` (encoders over `&mut Vec<u8>`; `Constant*` → typed `NsKey`/`MnKey` + `encode`) |
| avmplus/ActionBlockConstants.java | I | `asc_abc::consts` |
| avmplus/RuntimeConstants.java | I | `asc_sema::runtime` (re-exported as `asc_codegen::runtime`) |
| avmplus/Features.java | I | `asc_syntax::features` (re-exported as `asc_sema::features`) |
| avmplus/DebugInfo.java | F | `asc_codegen::emitter::debug` |
| Compiler.java | F (order) | `asc_compiler::compile` |
| ScriptCompiler.java | F (order) | `asc_compiler::{script, tsort}` |
| Main.java | I | `asc_compiler::options` + `bin/asc.rs` |
| CompilerHandler.java, IncludeInfo.java, ConfigVar.java, CompilerState.java | I | `asc_compiler::loader` (`SourceLoader`), `asc_sema::session::ConfigVar`, `asc_compiler::render` |
| ErrorConstants.java, WarningConstants.java | I (data) | `asc_syntax::diag::codes` = `asc_sema::diag::codes` (generated, EN only) |
| SwfMaker.java, `Compiler.makeSwf` | F | `asc_compiler::swf` (§9.4) |
| LintEvaluator, BatchCompiler, Shell, SanityCompilerHandler, CompilerPlug | — | out of scope |

**asc/util**
| Java | Z | Rust |
|---|---|---|
| Context.java | F (coerce, def types, scopes) / I (errors) | `asc_sema::cx` + `diag` |
| ContextStatics.java | F | `asc_sema::{session, builtins}` (`Statics`, `Builtins` in Java init order) |
| Names.java | F | `asc_sema::names::Names` |
| Qualifiers.java | F | `asc_sema::names::Qualifiers` |
| Multinames.java | F | `asc_sema::names::Multinames` |
| Namespaces.java, NamespacesTable.java | F | `Vec<NsId>`, `asc_sema::names::NsSetTable` |
| BitSet.java | F | `asc_sema::flow::bitset` |
| Block.java | F | `asc_sema::flow::graph::Block` (`BlockId`) |
| graph/Algorithms, DependencyGraph, Graph, Vertex, Edge, Visitor | F | `asc_sema::tsort` (FA `sortClassDefinitions` and ScriptCompiler) |
| NumberConstant, IntNumberConstant, UintNumberConstant, DoubleNumberConstant, DecimalNumberConstant, NumberUsage, NumericConversions, Boxing | F | `asc_sema::numeric` (`enum NumberConstant`), conversions in `asc_abc::jvm` |
| Decimal128.java, Decimal128Context.java, DenselyPackedDecimal.java | — | stub `numeric::decimal` → "unsupported" diagnostic |
| APIVersions.java, Version.java | F | `asc_sema::api_versions` (APIVersions.java is empty; the versioning code is in Context, ActionBlockEmitter, ScriptCompiler and AbcData) |
| ObjectList, IntList, ByteList, Slots, Values, IntegerPool, StringPrintWriter | I | removed (`Vec`, `String`) |
| CompilerProfiler, ProfileController | — | dropped |

**abc (macromedia.abc)**
| Java | Z | Rust |
|---|---|---|
| Optimizer.java | F (**jar behaviour**: no `removeMetadata`) | `asc_abc::optimize::optimize(&[u8]) -> Result<Vec<u8>, DecodeError>` |
| Decoder.java, DecoderException.java | F | `asc_abc::optimize::decoder` |
| BytecodeBuffer.java | F | `asc_abc::bytes` + `optimize::buffer` (offset maps) |
| ConstantPool.java (IndexHistory, *Pool) | F | `asc_abc::optimize::pool` |
| Encoder.java | F | `asc_abc::optimize::{encoder, peephole}` |
| Visitor.java, OpcodeVisitor.java, DefaultVisitor.java | I | `asc_abc::optimize::visit` (`trait AbcVisitor` with default no-ops; a justified trait, because Decoder drives the Encoder through two opcode passes) |
| Opcodes.java | I (data) | `asc_abc::consts::op` |
| MultiName.java, QName.java | I | `asc_abc::optimize::names` |
| AbcParser.java, AbcData.java | F | `asc_sema::abc_import` (uses `asc_abc::bytes::Reader`) |
| Printer.java, Scanner.java | — | not ported (`asc_abcdiff` disassembler) |
| (new) | I | `asc_abc::jvm`, `asc_abcdiff` |

`adobe/abc/*` is out of scope.

---

## 4. Shared core interfaces (frozen before fan-out)

| Interface | File(s) | Owner (WP) | Contents |
|---|---|---|---|
| ids, `IndexVec`, `Atom`/`Interner`, `jvm` signatures | `asc_abc::{idx, jvm}` | WP0a lead | §2.2, §2.8 |
| Diagnostics + codes | `asc_sema::diag` | WP0e | `Diagnostic`, `ErrorCode`, `unported!`, `ice!` |
| AST | `asc_syntax::ast::{kinds, expr, stmt, def, directive, synthetic}` | WP0b | all ~110 payload structs with every Java field (script-assisted from `*Node.java`), `NodeTag`, accessors, `children()`, `query.rs` signatures, `factory` signatures |
| Token | `asc_syntax::token` | WP0b | `TokenKind` |
| Semantic model | `asc_sema::{value, slot, reference, names, types, namespace, metadata, builtins (names), unit}` | WP0c | §2.4 structs with every field; method signatures as stubs |
| Builder dispatch | `builder/mod.rs` | WP0c | one dispatcher per Java virtual, arms pointing at per-file stubs |
| Context | `session.rs`, `cx.rs` | WP0c | `Session`, `FileState`, `Cx` with every Context method signature |
| Pass skeletons | `passes/*/mod.rs`, `generator/mod.rs` | WP0d | state structs (all Java fields) + full dispatch tables, every arm routed to a stub fn in the file that will own it |
| Emitter API | `asc_codegen::emitter::mod.rs`, `block.rs`, `factory.rs` | WP0d | `AbcEmitter` state + **every** ABE method signature (naming per `NAMING.md`), `ActionBlock`, `Pool`, `NsKey`/`MnKey`, `FlowGraph` method signatures |
| Optimizer API | `asc_abc::optimize::mod.rs` | WP0d | `optimize()`, `Decoder`, `AbcVisitor`, `Encoder`, `ConstantPool` signatures |
| Driver API | `asc_compiler::lib.rs` | WP0d | `Options`, `compile`, `compile_scripts`, `Output`, `Failure`, `SourceLoader` (§7) |

**Pool keys.** Java deduplicates pools on the encoded bytes. The typed keys (`MnKey::{QName,
Multiname, RtqName, RtqNameL, MultinameL, TypeName}` with an `attr` flag, `NsKey { kind, name }`,
doubles as `u64` bits) give the same deduplication as long as encoding is injective, which the
owner verifies per variant. The escape hatch is to switch a pool to `Box<[u8]>` keys; that change
stays local to the pool.

After C0, the WP0 lead is the integrator, and changes to these files go through them. Additive
changes (a new helper) are approved quickly. Field changes are batched.

---

## 5. Work packages

Sizes: S < 1k Java lines; M 1–3k; L > 3k (split as noted). One package fits one agent session.
‖ marks packages that run in parallel. Every agent builds with
`~/.local/bin/buildlock cargo check -p <crate>` and tests with
`~/.local/bin/buildlock cargo test -p <crate>`.

### Phase 0: foundation (serial core plus helpers)
- **WP0a** (S, lead): workspace members, `idx`, `Interner`, `jvm` signatures plus the
  `utf16_cmp`/`string_hash`/`JavaHashMap` bodies with JDK-vector tests, the `xtask lint-asc`
  check, and `NAMING.md`.
- **WP0b** (M) ‖ AST skeleton: `scripts/gen_ast_fields.py` extracts fields from `*Node.java`;
  `ast_kinds!`; `Token`.
- **WP0c** (M) ‖ Semantic skeleton (§4 rows), Builtins names, `Session`/`Cx`.
- **WP0d** (M) ‖ Backend and pass skeletons: AbcEmitter API, `ActionBlock`, the pass dispatch
  tables, the optimizer and driver APIs.
- **WP0e** (S) ‖ `gen_diag.py` → `diag/codes.rs`.
- **WP0f** (S) ‖ Audits into `PORTING.md`: iterated hash containers classified (§2.7), node-aliasing
  sites, number-formatting sites.
- **WP0g** (S) ‖ **Jar oracle**: `scripts/jar_dump.py` (zipfile + a classfile parser, no JVM)
  diffs, for each in-scope class, the methods, string constants and per-method bytecode lengths
  between the jar and a compile-free reading of the source. Results go in `PORTING.md`, "JAR
  divergences" (the first known entry is `Optimizer` without `removeMetadata`). It also decodes the
  metadata tables of the reference ABCs and records which names survive.
- **WP0h** (S, lead, after 0b–0d) `HELLO_PATH.md`: the Java methods reached by compiling the
  smallest Asc test, traced by reading the code from `Compiler.compile`.
- **→ C0** (first compiling milestone): `cargo check` is green, `asc --help` works, and
  `asc-corpus` runs with every item failed.

### Phase 1: independent tracks (start at C0, all ‖)
| WP | Content | Size | Depends | Acceptance |
|---|---|---|---|---|
| A1 | `asc_abc::bytes`, Decoder, `AbcVisitor`, ConstantPool + IndexHistory | M | C0 | decodes all references |
| A2 | Encoder, peephole, Optimizer (jar behaviour) | L (1–2 agents) | A1 types | **C1'**: `optimize(ref) == ref` on the 163 references, or every exception documented |
| L | `asc_abcdiff`: extraction, model, disassembler, diff, verdicts, corpus runner skeleton | M | C0 + `swf` | self-diff of references is IDENTICAL |
| B | Lexer: InputBuffer, CharacterClasses, Scanner, States | M | WP0b | token dumps for the whole corpus without errors |
| C4 | NodeFactory (F) | M | WP0b | unit tests per desugaring |
| C1–C3 | Parser: C1 expressions + XML/regexp/vector literals; C2 statements; C3 definitions/classes/packages/directives/metadata/config namespaces/include | L (3) | B, C4 | **C1**: corpus parses with zero diagnostics; AST snapshots committed |
| D1 | object, types, namespace, names (incl. `removeName`), Qualifiers, NsSetTable, walkers, TypeInfo | M | WP0c | unit tests for comparators and Names |
| D2 | builders (base + 11) + Builtins init in Java order | M | WP0c | |
| D3 | reference lookup, `Cx` methods (scopes, `coerce`, def types), numeric + `double_to_string` | M | WP0c | `double_to_string` JDK vectors |
| D4 | api_versions, features, metadata model, EmitUnit | S | WP0c | |

### Phase 2: passes and backend (start when their inputs exist; all ‖; every agent ports its HELLO_PATH methods first, then the rest of its files in Java order)
| WP | Content | Size | Depends |
|---|---|---|---|
| J | AbcParser import (`playerglobal_import.abc` → Binary* nodes + objects/slots) | M | A1, D1, D2, C4 |
| E | ConfigurationEvaluator + MetaDataEvaluator | M | D*, C1–C3 |
| F1 | FlowGraph (FlowGraphEmitter, Block, BitSet, def-use) + FA state/helpers | M | D1 |
| F2–F5 | FlowAnalyzer: F2 expressions/references; F3 statements/hoisting/vars; F4 functions/signatures/params/activation/fexprs; F5 program/package/import/namespaces/class/interface/inheritance/two-state driver/`inherit_slots` | L (4) | D*, F1 |
| G1–G3 | ConstantEvaluator: G1 preprocess + definitions; G2 expressions/operators/folding; G3 member/call/new + statements + dataflow | L (3) | D*, F1 |
| I1–I4 | AbcEmitter: I1 pools, factory encode, `emit`, `reorderMainScript`; I2 method/metadata/class/script infos, traits, finish, api versioning; I3 property/call/ns/multiname ops; I4 control flow, jumps, switch, try/exceptions, with, registers/temps, stack/scope depth, debug info | L (4) | WP0d, D1 |
| H1–H3 | CodeGenerator: H1 expressions/operators/literals; H2 member/get/set/call/new/delete/increment; H3 statements, loops, switch, try, functions/classes/packages/program | L (3) | WP0d, I* API |
| K | Driver: options (Main + ScriptCompiler argv), `compile`, `compile_scripts` (multi-file phases, inheritance resolution, tsort with `JavaHashSet<Pair>`), includes, `-import`, rendering, CLI, 256 MiB thread | M | WP0d |
| S | `--dump-slots` sema dump + comparator against reference trait slot/disp ids | S | D*, L |

**C2** (first real end-to-end run): `hello` reaches L4. Needs the HELLO_PATH slices of C*, D*, E,
F*, G*, H*, I*, J, K (not A2: the Asc tests are not optimized, §0.5).

**C3**: the playerglobal `--dump-slots` matches the reference, which happens before full codegen.

Peak parallelism after C0 is about 25 agents (A×2–3, L, B, C×4, D×4, J, E, F×5, G×3, I×4, H×3, K, S).
Critical path: WP0 → C0 → D* → F* → G* → H*/I* → C2 → convergence. A2 and L finish long before C2,
so the first front-end output is diffed with a proven optimizer and a proven diff tool.

### Phase 3: convergence and integration
- **WP-R: routing and convergence** (many agents, continuous). `asc-corpus --triage` groups
  failures by first-divergence category and routes them to the owning WP (§6.5). Owners fix their
  buckets, and the ratchet locks in each gain. **C4**: at least 50% of tests at L4.
  **M1**: 162 tests at ≥ L2 and the suite passes with our output. Then L4 everywhere.
- **WP-P: playerglobal** (K + the owners): `-builtin`, `-apiversioning`, natives metadata,
  `reorderMainScript`. **M2**.
- **WP-G: glacier**: compile the launcher, fix gaps. **M3**.
- **WP-X: integration** (M, 1 agent; may start at C2 behind a cargo feature): §7.

### First milestones that compile and run
1. **C0**: everything compiles, and the CLI prints `unported` diagnostics.
2. **Lexer+parser round trip** (B+C done): `asc --dump-ast file.as` on every corpus file gives
   zero diagnostics and stable snapshots.
3. **Optimizer** (A2): `abcdiff ref optimize(ref)` is IDENTICAL.
4. **Trivial program** (C2): `hello` is byte-identical.

---

## 6. Verification

### 6.1 `abcdiff` (structural ABC diff on the `swf` crate's reader)
- **Input**: `.abc` or `.swf` (DoAbc/DoAbc2 extracted with `swf`).
- **Step 1, bytes.** If the files are identical, the verdict is IDENTICAL. Otherwise report the
  first differing offset mapped to a section (`cpool.utf8[17]`, `method_body[42].code+0x1c`).
- **Step 2, symbolic model.** Parse both with `swf::avm2::read::Reader` and resolve every index:
  - multinames become strings such as `QName(Package("flash.display"),"Sprite")`;
  - private namespaces are numbered `Private#k` in order of first appearance;
  - bodies are disassembled to `(label, Op)` with jumps resolved to labels;
  - exceptions and traits are resolved.
- **Step 3, compare in order.** Version; scripts; classes (name, super, flags, protected ns,
  interfaces, init methods, traits with kind/slot_id/disp_id/type/value/metadata); method infos;
  bodies (max_stack, locals, scope depths, code, exceptions, traits); metadata. Pool contents are
  compared as sets, and pool order separately, so one order bug gives one finding instead of a
  cascade.
- **Output.** Paths such as `class[12 flash.display:Sprite].itrait["x" getter].disp_id: 7 ≠ 6`.
  Options: `--max N`, `--only`, `--json`.
- **Verdict.** `IDENTICAL | POOL_ORDER_ONLY | STRUCTURAL(n)`, plus a first-divergence **category**:
  `pool_order`, `slot_id`, `disp_id`, `trait_order`, `method_order`, `code`, `coerce`, `max_stack`,
  `exceptions`, `metadata`, `optimizer`, and (added by WP L) `pool_contents`, `traits`,
  `class_order`, `method_info`, `structure`, `encoding`. The diff never assigns `optimizer` itself;
  a caller that knows the item is optimized does.
- **Pre-check.** The diff tool is read-only, and byte comparison is the final arbiter, so the `swf`
  crate never has to round-trip.

### 6.2 `asc-corpus` (scoreboard and ratchet)
- **Execution.** Items are compiled in-process through the `asc_compiler` API, in parallel. Each
  item is isolated with `catch_unwind` on its own 256 MiB-stack thread.
- **Tests.** Every `tests/tests/swfs/**/test.toml` with `[[compilers]] type = "Asc"` (only those
  whose `source_sha256` matches count as references). Compile with the framework's arguments
  (`-AS3 -md -import playerglobal_import.abc [-optimize] [-d]`, `scripts` and `class`) and diff
  against the DoAbc2 in the committed `target` SWF.
- **Playerglobal.** `Toplevel.as`+`globals.as`, `-optimize -builtin -apiversioning -version 9`, vs
  `core/playerglobal_cache/playerglobal_avm2.abc`. This is the raw asc ABC from before
  `write_native_table`. Assert first that `playerglobal_avm2.key` matches the sources.
- **Glacier.** No reference. Compile with zero errors, and the ABC loads in Ruffle.
- **Levels.** L0 parses · L1 sema clean · L2 our SWF passes the test in Ruffle · L3 structurally
  equal ignoring pool order · L4 byte-identical.
- **Ratchet.** `tools/asc_rs/CORPUS.md` + `corpus.toml` (item → level). CI fails on any drop.
- **Profiles.** Run the runner in `dev` or `ci` (`--profile ci`). The workspace `release` profile
  has `panic = "abort"`, so `catch_unwind` cannot isolate a panicking item there.
- **L2.** `--l2-cmd "tools/asc_rs/scripts/l2_ruffle_test.sh <bin>"`, where `<bin>` is printed by
  `cargo test -p tests --test tests --no-run` (the runner's `--root-dir` option points the
  regression tests at the copies). An ignored test does not count; 18 items (the ones that
  had no reference before §9.3) are image/stage3d/video tests, ignored unless the test binary
  is built with a renderer.
- **Extra parser corpus**: flex-sdk `frameworks/**/*.as`, if available locally. It is not in the
  current checkout, so this is optional.

### 6.3 Oracles that need no front end
- **Optimizer fixpoint.** `optimize(ref) == ref` for every reference. This is probably true but
  unproven. Each mismatch is either a port bug or genuine non-idempotence; the latter is explained
  once and listed.
- **Decoder→Encoder without peephole.** Structure is preserved (abcdiff L3).
- **Import oracle.** The `AbcParser` result on `playerglobal_import.abc` matches a `swf` walk of the
  same file (classes, names, slot ids).

### 6.4 `--dump-slots` (FA oracle before codegen)
`asc --dump-slots` prints `object, name, ns, kind, slot_id, disp_id, var_index` in trait order.
`abcdiff --slots` extracts the same table from the reference ABC. A match localises FlowAnalyzer
and builder bugs without CodeGenerator.
`abcdiff --slots-diff OURS REF` compares two tables; `asc-slots [--filter S | --all]` runs the
oracle over the corpus (playerglobal by default; also `abcdiff/tests/slots.rs`).

### 6.5 Triage
1. **Ladder.** A failure at L0/L1 is a front-end bug, routed by the pass named in the diagnostic
   (an `unported!` points straight at its owner).
2. **Category routing.** At L2–L3 the first-divergence category routes the failure:
   | Category | Owner |
   |---|---|
   | `slot_id`, `disp_id`, `trait_order` | D2/F* |
   | `method_order` | H3/I2 |
   | `code` | H*/I3–I4 |
   | `coerce` | G*/D3 |
   | `max_stack`, `exceptions` | I4 |
   | `metadata` | E/I2 |
   | `optimizer` | A2 |
   | `pool_order` (L3 only) | I1, or A2 if the item is optimized |
   | `pool_contents` | I1/H* |
   | `traits` | D2/F* |
   | `class_order` | H3/I2 |
   | `method_info` | F4/I2 |
   | `structure` | F5/K |
   | `encoding` | I1/L |
3. **Batching.** `--triage` groups failures by (category, method or opcode) into buckets, one bucket
   per agent task.
4. **No guessing.** A fix must cite the Java line it follows, or the `JAR:` divergence. Do not
   tweak until the bytes happen to match.
5. **Unit tests.** Lexer edge cases (regexp vs divide, XML, numeric literals, `\uD800` → `?`), AST
   snapshots, `jvm` vectors, Names/Qualifiers, JavaHashSet order against known Java outputs, and
   `--dump-slots` on small programs.

---

## 7. Integration

### Library API (`asc_compiler`)
```rust
pub struct Options { pub as3: bool, pub metadata: bool, pub optimize: bool, pub debug: bool, pub builtin: bool,
    pub api_versioning: bool, pub version: Option<u32>, pub strict: bool, pub config_vars: Vec<(String, String)>,
    pub imports: Vec<Source>, pub includes: Vec<Source> /* -in */, pub out_dir: Option<PathBuf>, pub out: Option<String> }
impl Options { pub fn from_main_args(a: &[String]) -> Result<Self, ArgError>;
               pub fn from_script_compiler_args(a: &[String]) -> Result<(Self, Vec<Source>), ArgError>; }
pub trait SourceLoader { fn load(&self, path: &Path) -> io::Result<Vec<u8>>; }   // fs / VFS / memory
pub fn compile(opts: &Options, main: Source, loader: &dyn SourceLoader) -> Result<Output, Failure>;          // Main/Compiler
pub fn compile_scripts(opts: &Options, files: &[Source], loader: &dyn SourceLoader) -> Result<Output, Failure>; // ScriptCompiler
pub struct Output { pub abc: Vec<u8>, pub warnings: Vec<Diagnostic> }
pub struct Failure { pub diagnostics: Vec<Diagnostic> }   // Display = asc's text output
```
The **CLI** `asc` is argv-compatible with `java -jar asc.jar` (`Main`), and
`asc --script-compiler …` matches `macromedia.asc.embedding.ScriptCompiler`.

### Callers
*Done (M1/M2): every Java caller now runs asc-rs in-process; what was actually built differs
from the plan below in places, see §9.5.*

1. **`tools/asc`**
   - `AscConfig`, `custom_main_class`, `working_directory` and `run_asc` keep their signatures.
   - `run_asc` dispatches in-process on the main class to `asc_compiler`, and writes `<out>.abc`
     where asc would. With `-builtin` it also writes empty `.h`/`.cpp` placeholders until
     `build_playerglobal` stops deleting them.
   - The jar and the `java` path stay behind a `java` cargo feature until M2, then `asc.jar` is
     deleted.
2. **`core/build_playerglobal`**
   - Calls `asc_compiler::compile_scripts` directly and gets the bytes in memory (no temp files).
   - Keeps `core/playerglobal_cache` through the transition.
   - CI asserts `asc-rs output == cache` once playerglobal is L4. After that the cache becomes a
     fast path, or is removed.
   - `playerglobal_import.abc` stays the raw ABC.
3. **`tests/framework/src/compiler/asc.rs`**
   - Calls `asc_compiler::compile` through a VFS-backed `SourceLoader`.
   - Adds `RUFFLE_ASC_RECOMPILE=1`, which ignores the `source_sha256` shortcut. This is what M1/M2
     run with.
   - At L4 the committed SWF becomes a guard: "asc-rs output == committed SWF". The README's
     "Running without Java" section is rewritten.
4. **swfasm 0.2.0** (external, shells out to `java` in `src/asc.rs`)
   - Vendor it into `tools/asc_rs/vendor/swfasm` with
     `[patch.crates-io] swfasm = { path = … }`, and switch `asc.rs` to `asc_compiler::compile`
     with the same `-AS3 -md -import … [-optimize] [-d] -in …` arguments.
   - Later, send an optional `native-asc` feature upstream.
5. **glacier**: `build.sh` calls the `asc` binary with its existing arguments.

### Rollout
| Checkpoint | Step |
|---|---|
| C2 | feature-gated in-process path |
| M1 | tests framework default |
| M2 | build_playerglobal default; jar removed |
| M3 | glacier switched |

---

## 8. Risks

| Risk | Mitigation |
|---|---|
| Jar ≠ source in more places | WP0g jar diff, `// JAR:` tags; references are the arbiter |
| Hash-order leaks | §2.7 audit, `JavaHashSet` emulation tests, NONDET classification, lint |
| `Double.toString` vintage | pre-JDK-19 algorithm, confirmed against folded corpus constants |
| A parser that is "free" but builds a different AST | the parser is behaviourally bound by the AST contract; NodeFactory is faithful; snapshots; divergences surface as `code` diffs routed to C* |
| Borrow friction | copy-out payloads, index loops, `Cx` split borrows (normative) |
| Huge files and merge conflicts | frozen state structs; bodies split into per-owner files; NAMING.md |
| Optimizer not idempotent | documented exceptions; front-end diffs still at L3 |
| Deep recursion | 256 MiB thread; `stacker` if needed |
| Build cost as a core build-dependency | minimal deps, build-override opt-level |

---

## 9. C0 integration record

C0 holds: `cargo check`/`clippy --all-targets` are clean on all seven asc_rs crates, `cargo xtask
lint-asc` has no findings, the unit tests pass, `asc --help` works, `asc <file>` exits 1 with an
`asc-rs: unported: …` diagnostic, and `asc-corpus` (abcdiff/src/bin/asc-corpus.rs) runs over the
167 items (166 Asc compilations + playerglobal; 149 with a valid reference) with every item at
`fail`, writing `corpus.toml` and `CORPUS.md`. The rules below are frozen with the code; they
replace the earlier sketches where they differ.

**Unported policy.** Pass arms (`eval` fallbacks and every `evaluate` stub) and the drivers report
an `Unported` diagnostic and return. Pure helpers without a `Cx` (emitter, ByteCodeFactory,
NodeFactory constructors, optimizer, `jvm` number formatting) `asc_abc::unported_panic!`; the
corpus runner and the CLI catch panics, so neither ever reports success for unported work.

**AST (WP0b).** Tags and payloads are the Java class name without `Node` (`NodeTag::IfStatement`,
payload `IfStatement`; `BoxExpr`, `BlockStmt`, `ParseError`). Accessors are generic
(`ast.get::<IfStatement>(id)`), superclasses are embedded payload fields (`sel`, `def`, `ident`,
…), shared mutable collections are handles into `Ast` side arenas (`NsListId`, `NodeListId`,
`RefSetId`) or sema arenas (`NumberUsageId`, `MultinamesId`). `Node.pos == 0` means unknown.
NodeFactory constructors are on `Nf { ast, atoms, env, host }`.

**Parser ↔ semantics (decided at C0).** The factory and the parser call back into `Context`
through `asc_syntax::ast::factory::FactoryHost` (`error`, `parser_error` with `ErrorCode`, and
`as3_reference` for `Parser.generateAs3UseDirective`, which creates the AS3 namespace during
parsing). `asc_sema` implements it for `Cx` (D3); the calls stay where Java makes them, so the
allocation order is kept. Parser and scanner messages use `diag::shell_error_string` +
`fill_template` with their own argument counts and `Diagnostic::coded(..).with_loc(..)`.

**Semantics (WP0c).** Well-known types/namespaces are lazy `&mut self` accessors (creation
allocates ids). `coerce` takes `actual: &mut Option<TypeInfoId>`. The scope chain, `emitter`,
`pathspec` and `scriptname` live in `sema.statics` (shared ContextStatics). Builder dispatchers
take `bui: BuilderId`. Token kinds are `i32` in sema (ReferenceValue stores a Java byte; QUIRK
EMPTY_TOKEN → 123). `Names.index` and other lookup-only Java maps are `LookupMap`/`LookupSet`;
`ObjectValue.deferredClassMap` and `TypeData.parameterized` are lookup-only (`LookupMap`, not
`IndexMap`). TypeInfo methods are free fns `ti_*`.

**Passes and emitter (WP0d).** `eval` = `checkFeature` + private `dispatch` (§2.9). ABE methods
that read the context take `cx: &mut Cx` (computed over the Java call graph); `op_*` write to
`ab.code`; `If(int)` keeps `i32`; ByteCodeFactory encoders return `()`. Disp-id and info name
tables live in `EmitUnit`. `method_infos_map` is `Vec` + `LookupMap` (it has a `remove("$init")`);
`metadata_infos_map` may stay an `IndexSet`. Double pool keys go through
`jvm::double_to_long_bits` (canonical NaN).

**Diagnostics (WP0e).** Rendering and the session-wide error count: §2.10. `Unported`/`Ice` count
as errors and map to `kError_InternalError`; `Diagnostic::is_port_failure` tells them apart.

**Open, with owners.**
- K: `JavaHashSet` needs a `for_each_key_mut_keep_hash` (ScriptCompiler mutates `Pair`s in place
  and keeps their stale hash, PORTING.md §1.2). Main's flags must be parsed exactly (`-optimize` is
  a no-op). Playerglobal runs MetaDataEvaluator unconditionally, `Compiler.compile` only with
  `-md` (PORTING.md §5, item 3).
- D3: `Cx::with_file` (per-file unresolved namespaces), `impl FactoryHost for Cx`,
  `jvm::double_to_string`/`parse_double`/`number_to_string`.
- WP-X: the `opt-level = 2` build-override (only once asc_compiler is a build-dependency of
  ruffle_core).
- L: everything in `asc_abcdiff` beyond the C0 runner (abcdiff, L0/L2/L3, `--triage`).

### 9.1 C1 integration record (end of phase 1)

**Checkpoints.** All measured on the integrated tree (branch `asc-rs`), with `cargo check`,
`clippy --all-targets`, `cargo xtask lint-asc` and every asc_rs test green.
- **C1** holds. `syntax/tests/parser_corpus.rs` parses the whole corpus (playerglobal from
  `Toplevel.as`/`globals.as` with its 486 includes, every playerglobal file alone, every `.as` of
  the 166 Asc compilations, the glacier launcher when present) with zero diagnostics; AST
  snapshots are committed (`syntax/tests/snapshots/*.ast`). Through the real driver
  (`asc_compiler::parse_only`, the corpus L0 hook) all 167 corpus items parse clean.
- **C1′** holds. `optimize(playerglobal_avm2.abc)` is byte-identical (the only optimized
  reference). The 170 other Asc DoABC blocks are raw emitter output, so they change, and a second
  optimize is stable on all of them; `avm2/verify_illegal_opcode` (a deliberately illegal opcode)
  is rejected, as Java's Decoder rejects it.
- **A1** holds: every reference ABC decodes (`abc/tests/decode_references.rs`).
- **L** holds: the byte and model self-diff of all 149 valid references is IDENTICAL.
- **Corpus**: 167/167 items at **L0**. Each compile now gets through `-import` (AbcParser, WP J),
  the parse and the global object, and stops at the first unported pass,
  `ConfigurationEvaluator.evaluate(ProgramNode)` (WP E).

**Accepted deviations and interface changes (integrator).**
- `FactoryHost::report` (C1) is `report_diagnostic`: the name clashed with `DiagContext::report`
  on `Cx`. `Cx` and `CxHost` implement it and `error_count`.
- `Diagnostic::loc` is `Option<Box<SourceLoc>>`, so that `Result<_, Diagnostic>` stays small
  (`clippy::result_large_err`); `with_loc` is unchanged.
- `Sema::ns_kind` is Java's virtual `getNamespaceKind()`: a plain `ObjectValue` used as a
  qualifier answers `NS_PUBLIC` (ObjectValue.java:917). This is what GlobalBuilder's `_cv` under
  the builtins' `internalNamespace` needs (D2/J/F1 blocker); D2's slot-id tests now run.
- `CxHost.files` is `&mut` (included files get contexts). `CxHost::as3_reference` creates the
  AS3 namespace when needed through the new `builtins::get_namespace_unversioned` (`""` needs no
  interner).
- `features.rs` moved from asc_sema to `asc_syntax::features` (the parser reads `HAS_*`);
  `asc_sema::features` re-exports it. The parser's private copy and the driver's duplicate
  `TARGET_*`/`DIALECT_*` constants are gone. `asc_codegen::runtime` re-exports `asc_sema::runtime`.
- `reference::calc_use_definitions` takes `rch_bits: Option<&BitSet>` (Java's may be null); the
  private BitSet helpers in cx.rs/reference.rs are replaced by `flow::bitset`.
- Driver wiring (compiler/src/hooks.rs): `parse_program` runs `asc_syntax::parser` with a
  `ParseHost` (CxHost + `IncludeHost` over `ContextStatics.pathspec`/`includePaths` and the
  driver's `SourceLoader`); included files' origins are interned after the parse. `parse_abc`
  calls `asc_sema::abc_import::parse_abc` (a decode error is an ICE, as Java's uncaught throw).
  New public `asc_compiler::parse_only` (tooling, used by asc-corpus' `PARSE_HOOK`).
- Docs: DESIGN §6.1/§6.5 list abcdiff's extra categories; HELLO_PATH §3.1's constructor internal
  name is `Test$0`; asc prints build `20220715`.

**Open, with owners (carried into phase 2).**
- K/D3: `Cx::factory_env` creates `noType`/`intType` eagerly before every parse. In `Compiler.compile`
  they already exist (the global object is built first), but in ScriptCompiler (playerglobal, M2)
  Java creates them lazily at the first for-in/filter/side-effecting compound assignment. If the
  type-creation order turns out to matter for playerglobal slot ids (C3), make the factory's
  types lazy (e.g. a `FactoryHost` callback).
- F5: `FlowAnalyzer.inheritClassSlotsStatic` (blocks D1's `instantiate_parameterized_type`) and
  `inheritSlots` (hooks.rs); G1: `PreprocessDefinitionTypeInfo` (hooks.rs).
- G1–G3: reproduce the `rch_bits = node.block.in_bits` alias (F1 issue, see `bitset::reset_set`).
- D1: `value::dispatch::boolean_value` / `get_printable_name` need the interner.
- I1/I2: use `api_versions`, `EmitUnit::lookup_*`/`forget_method_info` (D4 notes).
- E: MetaDataEvaluator stores `MetaValue::Null`; `isVersionMetadata` uses `api_versions::parse_int`.
- Outside asc_rs: `swf::avm2::write` writes metadata items interleaved (key, value) while the
  reader and asc use all keys then all values (swf/src/avm2/write.rs); abcdiff's re-encode check
  skips metadata until fixed. `ruffle_core`'s `debug_ui/avm2.rs` does not build at this base
  (pre-existing, unrelated).
- L2 needs a test-runner root override (WP-X) before `--l2-cmd` can be used.

### 9.2 C2 integration record (end of phase 2)

**Checkpoints.** Measured on the integrated tree (branch `asc-rs`): `cargo clippy --all-targets
-D warnings` on the seven asc_rs crates, every asc_rs test (no `#[ignore]` left except the
optimizer-fixpoint bench), `cargo xtask lint-asc` (0 findings), `swf` `avm2::write` tests and
`cargo check -p tests --test tests` are green.
- **C2** holds: `avm2/uncaught_error_basic` is L4 (byte-identical).
- **C3** holds: `asc-slots --all` matches on all 149 items with a reference, playerglobal on
  5622/5622 traits.
- **Corpus**: **L4 149**, L1 18, L0 0, fail 0. Every item with a valid reference is
  byte-identical, playerglobal included. The 18 L1 items have no reference (unknown
  `source_sha256`); they compile clean, and L2 cannot be scored for them yet (their regression
  tests need a renderer, see §6.2).

**Integrator changes.**
- D1/D2: `slot::dispatch_unary`/`dispatch_binary` (Slot.java:268/:313) ported (the blocker of
  146 items): first compatible key, a binary miss records `t1 → {t2: 0}`, and a `debug_assert!`
  checks PORTING.md §1.3's order-independence claim (it holds on the whole corpus). G2's five
  ignored tests and I3's eight now run.
- D3: `reference::is_config_ref` uses `object::is_config_ns` (Java's virtual `isConfigNS()` is
  false for a plain `ObjectValue`; it used to panic on the cast).
- H3: `StoreDefaultValue` pushes a `noType` slot's namespace value through
  `NsId::from_qualifier`: `cx.isNamespace` accepts the builtins' plain-object internal namespace
  (§9.1), and Java's `PushNamespace` takes an `ObjectValue` (it was an ICE on
  `stage3d/sampler_odd_size`).
- K: the three driver tests that expected `package {}` to be unported now check that it
  compiles (and that `-AS3` without the builtins reports Java's #1004, not a port failure).

**Accepted interface changes (non-additive ones signed off here).**
- F3: `FlowAnalyzer` `CaseList.exprs` and H3: `CodeGenerator.case_exprs` are
  `Vec<Option<NodeId>>` (Java stores `null` for `default:`).
- I4: `AbcEmitter::catch(cx, ty, name: Option<&QName>)` (CodeGenerator.java:3396 passes `null`).
- K2: `value::dispatch::boolean_value` / `get_printable_name` take the interner.
- F5: `hooks::inherit_slots` takes `&FlowAnalyzer`; `types::instantiate_parameterized_type`
  returns the instance. S: `Options::dump_slots`, `Output::slots`, `asc --dump-slots`.
- Additive: `include_prev`/`include_prev_cx`/`include_switches` on MetaDataEvaluator,
  FlowAnalyzer, ConstantEvaluator and CodeGenerator (stand-ins for
  `IncludeDirectiveNode.prev_cx`); `passes::{this_ctx, super_ctx}`; `NsId::from_qualifier`
  (unchecked view of a Java `Namespaces` element); `AbcEmitter::add_utf8`,
  `add_metadata_info_opt`; `CodeGenerator::if_` (H1, the only port of `If(Context, Node)`);
  `isClassInitializerReference` is ported once, as a free fn in `generator/member_call.rs`.

**Accepted deviations.**
- `Context cx = node.cx` is modelled by switching `cx.file` to the node's file and back
  (`with_node_cx`/`switch_to_node_cx`/`FileGuard`), not by `switchToContext`. It differs only for
  a main-file node evaluated while an include is active; not seen in the corpus.
- Java shares some lists by reference where the port copies: `slot.setTypes(list)` with the
  `ParameterListNode`, a slot's `types`/`decl_styles` with an argument list's
  `expected_types`/`decl_styles`, `fexpr.namespace_ids` (F4 mirrors the appends). No reader can
  observe the difference (G1/G3 notes in the module docs).
- `getRegisterOffset` exists on both CodeGenerator (H3) and the emitter; H1/H2 call the
  emitter's. The bodies are identical (CodeGenerator.java:4948, ActionBlockEmitter.java:8447).
- Empty `Vec`/slice stands for Java `null` for `add_metadata` results, `trait_info` metadata and
  `finish_method`'s `arg_names` (a 0-item `ParameterListNode` would set METHOD_HASPARAMNAMES in
  Java; the parser never builds one).
- A metadata entry with a null id and no values is keyed `"null"` (I2); QualifiedIdentifier
  with no namespace found interns an empty set instead of `[null]` (F2). Both only after an
  error has already been reported or on inputs no compile reaches.
- Java NPE/ClassCastException/IndexOutOfBounds sites are `expect("asc: …")` panics (F8),
  reported as ICEs.

**Closed from §9.1.** The swf metadata write order (K2; abcdiff's re-encode check covers
metadata again), the L2 test-runner root override (K2), D1's `boolean_value`/
`get_printable_name` (K2), F5's `inheritClassSlotsStatic`/`inheritSlots`, G1's
`PreprocessDefinitionTypeInfo`, the `rch_bits` alias (G3's `reset_rch_bits`), I1/I2's use of
`api_versions`/`EmitUnit::lookup_*`, E's metadata items. The lazy `noType`/`intType` question is
closed without a change: C3 matches on playerglobal and every reference (S).

**Open, with owners.**
- D4: `api_versions::parse_int` panics on non-ASCII digits in `[Version(n)]`.
- Decimal (`use decimal`, `TYPE_decimal`) stays `unported` (non-goal).
- S/K: the lazy-types corner case (ScriptCompiler whose first file is an `-import`ed `.as` with
  its own emitter) would need a non-additive FactoryHost callback; no caller does this.
- S: `--dump-slots` strips API version marks and compares private namespaces by kind only.
- WP-X/L: score L2 for the 18 no-reference items (renderer-enabled test binary; references added in §9.3) and the glacier
  launcher; M2 (playerglobal byte-identical) is already met by the corpus.
- H3/I4: coverage of switch, finally, `with`, labeled break/continue, interfaces, deferred
  base classes and `-d` debug info by the L4 items is unmeasured (phase-2 agents saw none of
  them reach codegen before `Slot.dispatch` landed); es4_nullability is unreachable (Statics).

### 9.3 Convergence round 1 record

**Checkpoints.** Same gates as §9.2, all green: `cargo fmt --check` and `cargo clippy
--all-targets -D warnings` on the seven asc_rs crates, every asc_rs test, `cargo xtask lint-asc`
(168 files, 0 findings), `swf` `avm2::write` tests, `cargo check -p tests --test tests`.
- **C2** holds: `avm2/uncaught_error_basic` is L4 (byte-identical).
- **C3** holds: `asc-slots --all` matches on all 167 items, playerglobal on 5622/5622 traits.
- **Corpus**: **L4 167**, L3/L2/L1/L0 0, fail 0; all 167 items have a valid reference.
  `--triage`: nothing to triage.

**Change.** No compiler code changed. The 18 former L1 items (image, stage3d and video tests
that only run with a renderer, so the `RUFFLE_RECORD_PRECOMPILED=1` run of 05f814c0c never
recorded them) got their `source_sha256` line in `test.toml`. Before recording, git history
showed each committed `test.swf` was built from the current `.as` sources, and the later
`test.toml` edits of 8 of them touch only `num_ticks`, tolerances and `known_failure` (not the
hashed compiler options). The hash follows `tests/framework/src/compiler/precompiled.rs`;
`asc-corpus` recomputes it independently and accepts all 18, and asc-rs output is
byte-identical to all 18 committed SWFs. Side effect: without Java, the Ruffle tests now use
these committed SWFs instead of failing for want of a hash (the intent of 05f814c0c).

**Accepted deviations.** None new.

**Open, with owners.** As §9.2, except that the 18 items now have references: their L2 still
needs a renderer-enabled test binary (WP-X/L), but they are already at L4.

### 9.4 `-swf` (SwfMaker) record

**Change.** `-swf classname,width,height[,fps][,-g][,-usenetwork][,-brokerLocalConnection]
[,-brokerProductManager]` is ported (`asc_compiler::swf`, Zone F: SwfMaker.java and
`Compiler.makeSwf`; `jar_dump.py diff --all` on SwfMaker, Compiler and Main: no findings).
`Options::swf` holds the text; `Output::swf` the `SwfFile` (path, bytes) or `SwfError`.
- `Main`: the ABC is still written; the `.abc, N bytes written` line is replaced by
  `<name>.swf, N bytes written` (the blank line stays); `-swf ""` means no SWF; `-g` anywhere
  in the value sets `-d` (Main.java:219). Version 10 for AVM2 (default), 9 for `-avmtarget 1`.
- `ScriptCompiler`: writes the SWF instead of the ABC to `<outdir>/<out>.swf`.
- Invalid field count: asc's `ERROR: invalid -swf options…`, compile goes on. A non-numeric
  field is Java's uncaught `NumberFormatException`: the CLI prints its first line and exits 1,
  skipping the remaining files (and ScriptCompiler's `Files:` line).
- Quirks kept: `PutBits` never masks (`0xFFFFFFFF >> k` is `-1`), short tag lengths are ORed
  into the code unchecked, `width*20` wraps.

**Acceptance.** In a scratch copy of glacier/launcher, the asc-rs `asc` with build.sh's
arguments produces `Launcher.swf` (10784 bytes) and `Ui.swf` (40669 bytes) byte-identical to
the committed `launcher.swf` and `ui.swf`. Unit tests: `swf::tests` (layout, debug tags, bit
quirks, option parsing), `compile::tests::swf_wraps_the_abc_next_to_it`,
`script::tests::swf_replaces_the_abc`, `options::tests::swf_options_are_kept_as_given`.

**Accepted deviations.** `Integer.parseInt`'s non-ASCII Unicode digits are rejected; a width or
height whose `*20` wraps to `i32::MIN` encodes (Java's `CountBits` never terminates); the
`NumberFormatException` stack trace is one line.

### 9.5 Java callers replaced (§7, M1/M2)

**Change.** Nothing in the build or the tests runs Java any more.
- **`tools/asc`**: `AscConfig` and `run_asc` keep their signatures. `run_asc` runs `Main`
  (default) or `ScriptCompiler` (`custom_main_class`) in-process through `asc_compiler` on the
  compiler stack, resolves relative paths against `working_directory` (a `SourceLoader`, no
  `chdir`), and writes `out_path`. Unlike asc.jar it fails on compile errors (with the rendered
  diagnostics) instead of exiting 0. No `.h`/`.cpp` placeholders: nothing needs them. `jar_path()`
  is gone (its only user was the swfasm config) and there is no `java` feature.
- **`core/build_playerglobal`**: same `ScriptCompiler` arguments through `asc::run_asc`.
  `core/playerglobal_cache` is dropped as a fast path: compiling takes 1.6 s at opt-level 0 (the
  build-script profile; 0.2 s optimized). `playerglobal_avm2.swf` stays byte-identical
  (sha256 `6e59e379…`), the raw ABC equals asc.jar's.
- **Reference files**: the old cache (asc.jar's playerglobal ABC + key) and `asc.jar` (read by
  `jar_dump.py`, never run) moved to `tools/asc_rs/reference/` with a README; corpus, the
  `asc_abc`/`asc_sema` tests and the scripts point there. The key was recomputed once, for the
  globals `README.md` edit (not a compiler input).
- **`tests/framework`**: `compiler/asc.rs` calls `asc_compiler::compile` with the same `Main`
  arguments and a VFS-backed `SourceLoader` (no temp dir). The precompiled fallback
  (`precompiled.rs`, `RUFFLE_RECORD_PRECOMPILED`) is removed, as redundant: the compiler is
  always there (all 312 compiled tests rebuild in 21 s serially, debug) and the planned
  `RUFFLE_ASC_RECOMPILE` is moot. `source_sha256` stays in the `Asc` entries as asc.jar
  provenance only (the runner ignores it; `asc-corpus` uses it to pick references); the three
  `Swfasm` entries lost theirs (nothing reads them). `tests/README.md` "The AS3 compiler"
  replaces "Running without Java".
- **swfasm**: vendored at `vendor/swfasm` (not under `tools/asc_rs`: it is a Ruffle dependency),
  a workspace member, `[patch.crates-io]`. `src/asc.rs` hands the scripts to
  `asc_compiler::compile` in a `MemLoader` with the same `-AS3 -md -import … [-optimize] [-d]
  -in …` line; `AscConfig` lost `jar`. `vendor/swfasm/RUFFLE_PATCH.md` lists the patch.
- Docs: `README.md`, `web/README.md`, `core/src/avm2/globals/README.md` no longer ask for Java.

**Acceptance.** `tests compile` (all 312 tests with compilers) rewrites every committed SWF
byte-identically (`git status` clean); the vendored swfasm's own suite (85 tests, exact ABC bytes
for `Asc` data) passes; `asc-corpus --no-write`: L4 167/167; `cargo check --workspace
--all-targets` passes.

### 9.6 M1, M2, M3 accepted

- **M1** (`cargo test --release -p tests --test tests`): `--compile-mode compile-and-verify`
  (every Asc/swfasm test recompiled by asc-rs and compared with its committed SWF), the default
  `compile-silently` and `use-precompiled` all give 4361 passed, 0 failed, 368 ignored, with the
  same ignored set; no committed SWF changes. Recompiling costs ~0.5 s of a 15 s run.
- **M2**: with no playerglobal cache, `ruffle_core`'s build script compiles playerglobal from
  source: `playerglobal_avm2.swf` byte-identical to the cache-based build of b4ad288ec (sha256
  `6e59e379…`), `playerglobal_import.abc` == the old cached ABC. Build-script run 0.13 s → 1.43 s
  (debug), only when `core/src/avm2/globals/` changes; a clean `build_playerglobal` build adds the
  asc-rs crates (~7 s of CPU, on the critical path: 6.9 s → 8.2 s wall).
- **M3**: glacier's `launcher/build.sh` (branch `asc-rs` of glacier) runs `asc` from
  `tools/asc_rs` with its old arguments: `launcher.swf` (10784 B) and `ui.swf` (40669 B)
  byte-identical to the committed asc.jar builds, with either Ruffle's playerglobal.
