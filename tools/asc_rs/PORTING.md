<!--
This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
Apache Software Foundation (ASF) under the Apache License, Version 2.0;
see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.
-->

# asc-rs porting audits

Reference: DESIGN.md §0, §2.7, §2.12. Java paths are relative to
`~/Code/ref/flex-sdk/modules/asc/src/java/macromedia/`; `file:line` is the line in that tree.

| Section | Owner | Content |
|---|---|---|
| §1 Hash containers | WP0f | every `HashMap`/`HashSet` (and `Hashtable`-like subclass) in the in-scope Java, classified per §2.7 |
| §2 Node aliasing | WP0f | every place where one AST node is reachable along two paths, plus side lists, back pointers and shared containers |
| §3 Numbers ↔ strings | WP0f | every number-formatting and number-parsing site whose result can reach the output, and the Java cast quirks next to them |
| §4 Incidental quirks | WP0f | quirks found during the audit that belong to no section above |
| §5 JAR divergences | WP0g | jar vs source (to be filled by WP0g) |

**Scope** is the DESIGN §3 file map. Excluded (out of scope, not audited): `LintEvaluator`,
`BatchCompiler`, `Shell`, `SanityCompilerHandler`, `CompilerPlug`, `SwfMaker`, `abc/Printer`,
`abc/Scanner`, `CompilerProfiler`, `ProfileController`, `Decimal128*`, `DenselyPackedDecimal`,
`adobe/abc/*`. Sites inside excluded classes are not listed even when they mention in-scope
fields (for example `BatchCompiler` iterating `ProgramNode.*_unresolved`).

**Re-run the hash scan** with:

```sh
cd ~/Code/ref/flex-sdk/modules/asc/src/java/macromedia
grep -rnE '\b(Hash(Map|Set|table)|IdentityHashMap|WeakHashMap|LinkedHash(Map|Set)|TreeMap|TreeSet)\b' --include=*.java . \
  | grep -vE 'LintEvaluator|BatchCompiler|Shell\.java|SanityCompilerHandler|CompilerPlug|SwfMaker|Printer\.java|abc/Scanner\.java|Profil|Decimal' \
  | grep -v ':import '
```

No in-scope file uses `LinkedHashMap`, `LinkedHashSet`, `IdentityHashMap`, `WeakHashMap` or
`Hashtable`. `java.util.Properties` appears only in `util/Version.java:55` (reads a build
properties file; Zone I).

---

## 1. Hash containers (DESIGN §2.7)

### 1.0 Classes

| Class | Meaning | Rust |
|---|---|---|
| **L** | lookup only (`get`/`put`/`contains`/`remove`/`size`/`clear`); never iterated, or iterated only in dead/debug code | `asc_abc::idx::LookupMap`/`LookupSet` in Zone F, `std` `HashMap`/`HashSet` (or a `match`) in Zone I |
| **J** | iterated, value-hashed, and the iteration order can reach the output | `jvm::JavaHashMap`/`JavaHashSet` with the ported `hashCode` |
| **N** | iterated, identity-hashed (`Object.hashCode`), so the Java order is not reproducible | `IndexMap`/`IndexSet` (insertion order) + `// NONDET-IN-JAVA` |
| **O** | iterated, but the result provably does not depend on the iteration order | any ordered container (`Vec`, `IndexMap`); mark `// ORDER-INSENSITIVE: <reason>` |
| **D** | deleted: cache, profiling, write-only, or only feeds out-of-scope output | nothing |

Identity hashes: `ObjectValue`, `TypeValue`, `NamespaceValue`, `ReferenceValue`, `Slot`,
`ClassDefinitionNode` (every `Node`), `Edge` and `Block` do not override `hashCode`
(`ObjectValue.equals` is `==`, ObjectValue.java:797). Value hashes in scope: `String`,
`Integer`, `Pair` (ScriptCompiler.java:1034), `Vertex` (its `String` weight, Vertex.java:124),
`ByteList` (ByteList.java:239, `31*h+b`), `ByteArray` (BytecodeBuffer.java:488),
`Namespaces` (ArrayList hash over **identity** element hashes, so effectively identity).

Caveat on **N**: HotSpot identity hashes come from a thread-local xorshift generator, so two runs
of the same jar on the same JVM with the same input often do produce the same order. "N" means
"we cannot reproduce it", not "the reference output is random". Every N site below is argued to
be order-insensitive for the output, or confined to one documented effect. If a corpus diff is
ever traced to an N site, re-analyse that site; do not guess an order.

### 1.1 Table (71 sites)

Columns: site (declaration/construction) · key → value · class · where it is iterated · Rust
home and note.

**asc/semantics**

| # | Site | Type | Cl | Iterated at | Rust / note |
|---|---|---|---|---|---|
| 1 | FlowAnalyzer.java:106 `unresolved` | `HashSet<ReferenceValue>` | N | `addAll` into the `*_unresolved_sets` tops: :311 :317 :2114 :2128 :2132 :2365 :2370 :2725 :2754 :3293 :3304 :3308 :4541 :4546 :4588 :4593 :5390 :5395 :6019 :6026 | `IndexSet<RefId>`; only effect: insertion order into the ProgramNode sets (#11), see §1.2 |
| 2 | FlowAnalyzer.java:4700 `seen_interfs` | `HashSet<TypeValue>` | L | — | `LookupSet<ObjId>` (or a short `Vec`) |
| 3 | FlowAnalyzer.java:6435 `namespacesContains` | `HashSet<ObjectValue>` | L | — | `nss.contains` on a slice is enough |
| 4 | InterfaceWalker.java:30 `set` | `HashSet<TypeValue>` | L | — | visit order comes from the `LinkedList` queue; `LookupSet<ObjId>` |
| 5 | ObjectValue.java:814/820 `deferredClassMap` | `HashMap<TypeValue,ClassDefinitionNode>` | L | — (put CodeGenerator.java:3999 :4408, get :4328) | **DESIGN §2.4 correction**: `LookupMap<ObjId, NodeId>`, not `IndexMap` + NONDET |
| 6 | ObjectValueWrapper.java:202/208 `deferredClassMap` | same | L | — | the wrapper owns its **own** map (not delegated to the wrapped object); with `ObjKind::Wrapper` keep it per `ObjId` |
| 7 | TypeValue.java:292/298 `parameterizedTypes` | `HashMap<String,TypeValue>` | L | — | **DESIGN §2.4**: `TypeData.parameterized` can be `LookupMap<Atom, TypeId>` |
| 8 | Slot.java:262 / :346 `binary_overloads` (aux `AUX_BinaryOverloads`) | `HashMap<TypeValue,Overload>` | N (O) | Slot.java:318 `dispatch(t1,t2)` | `Vec<(TypeId, Vec<(TypeId,u32)>)>` in insertion order; order-insensitive, see §1.3 |
| 9 | Slot.java:463 `Overload` (unary overloads, and the inner map of #8) | `HashMap<TypeValue,Integer>` | N (O) | Slot.java:277 `dispatch(t1)`, :328 | same; §1.3 |
| 10 | ConfigurationEvaluator.java:47 `config_namespaces` | `HashSet<String>` | L | — | `LookupSet<Atom>` |

**asc/parser** (NodeFactory is Zone F; the rest is Zone I)

| # | Site | Type | Cl | Iterated at | Rust / note |
|---|---|---|---|---|---|
| 11 | ProgramNode.java:58 `ns_unresolved` | `HashSet<ReferenceValue>` | N | ScriptCompiler.java:699 | `IndexSet<RefId>`; §1.2 |
| 12 | ProgramNode.java:59 `fa_unresolved` | same | N | ScriptCompiler.java:424 | §1.2 |
| 13 | ProgramNode.java:60 `ce_unresolved` | same | N | ScriptCompiler.java:625; `addAll` FlowAnalyzer.java:2543 | §1.2; also filled by AbcParser.java:164 |
| 14 | ProgramNode.java:61 `body_unresolved` | same | N | ScriptCompiler.java:662 | §1.2 |
| 15 | ProgramNode.java:62 `rt_unresolved` | same | N | ScriptCompiler.java:902 | §1.2 |
| 16 | ProgramNode.java:56 `import_def_unresolved` | same | D | never read in scope (written FlowAnalyzer.java:5767) | keep the field only if a pass reads it; write-only today |
| 17 | ProgramNode.java:57 `package_unresolved` | same | D | never read in scope (written FlowAnalyzer.java:5734) | same |
| 18 | NodeFactory.java:70 `compound_names` | `HashSet<String>` | L | — | `LookupSet<Atom>`; `addAll` at :84 is order-free |
| 19 | Parser.java:249 / :6242 / :6423 `config_namespaces` | `ObjectList<HashSet<String>>` | L | the copy at :6243 (`addAll`) is order-free | `Vec<LookupSet<Atom>>`; the include sub-parser shares the stack object (Parser.java:4874/:4880, see §2.3) |
| 20 | Scanner.java:57/60 `reservedWord` | `HashMap<String,Integer>` | L | — | a `match` on `&str` |
| 21 | Node.java:47/64 `nodecounts` | `HashMap<Class,Integer>` | D | Node.java:69 (tally dump) | profiling, `Node.tally` is deleted (DESIGN §2.10) |

**asc/embedding**

| # | Site | Type | Cl | Iterated at | Rust / note |
|---|---|---|---|---|---|
| 22 | ScriptCompiler.java:329 `inheritance` | `HashSet<Pair>` | **J** | :477 (`inheritSlots` order), :499 (dependency graph), :585 (index remap) | `JavaHashSet<Pair>`, `Pair::java_hash = ((17+i)*17)+where`; **see §1.2 for the stale-hash quirk** |
| 23 | ScriptCompiler.java:330 `type` | `HashSet<Pair>` | **J** | :564 (index remap), :737 `importType` (`inheritSlots` order) | same |
| 24 | ScriptCompiler.java:331 `expr` | `HashSet<Pair>` | **J** | :753 `importExpr` (`inheritSlots` order) | same |
| 25 | ActionBlockEmitter.java:83 `bodies_map` | `HashMap<ByteList,Integer>` | L | — | `Pool<Box<[u8]>>` (`IndexSet::insert_full`), DESIGN §2.11 |
| 26 | ActionBlockEmitter.java:85 `constant_utf8_map` | same | L | — | `Pool` |
| 27 | ActionBlockEmitter.java:88 `constant_mn_map` | same | L | — | `Pool` |
| 28 | ActionBlockEmitter.java:91 `constant_nss_map` | same | L | — | `Pool` |
| 29 | ActionBlockEmitter.java:94 `constant_ns_map` | same | L | — | `Pool` |
| 30 | ActionBlockEmitter.java:97 `constant_double_map` | same | L | — | `Pool` (keys are the 8 encoded bytes, so NaN canonicalisation matters, §3.3) |
| 31 | ActionBlockEmitter.java:100 `constant_uint_map` | same | L | — | `Pool` |
| 32 | ActionBlockEmitter.java:103 `constant_int_map` | same | L | — | `Pool` |
| 33 | ActionBlockEmitter.java:106 `constant_decimal_map` | same | L | — | decimal is stubbed; keep an empty pool for the section count |
| 34 | ActionBlockEmitter.java:512 `nsConstants` | `HashMap<ObjectValue,Integer>` | D | — | **write-only** (single `put` at :608, never read) |
| 35 | ActionBlockEmitter.java:1171 `method_infos_map` | `HashMap<String,Integer>` | L | — | **has a `remove`** (:960, `"$init"` at each new script) and the new id is `method_infos.size()` (list size), so use `Vec<Atom>` + `LookupMap<Atom,u32>`, **not** an `IndexSet` (whose remove would shift indices) |
| 36 | ActionBlockEmitter.java:1191 `metadata_infos_map` | `HashMap<String,Integer>` | L | — | id = `map.size()`; no remove, so `IndexSet<Atom>` is exact |
| 37 | ActionBlockEmitter.java:8589 `dumpCpoolVars.done` | `HashSet<String>` | D | — | feeds the native `.h` output, out of scope |
| 38–46 | ByteCodeFactory.java:57–65 `utfConstants`, `nsConstants`, `nsPackageConstants`, `nsPrivateConstants`, `nsInternalConstants`, `nsProtectedConstants`, `nsStaticProtectedConstants`, `intConstants`, `uintConstants` | `HashMap<String/Integer,ByteList>` | D | — | encode caches, deleted (DESIGN §2.10). They return the **same** `ByteList` object on a hit; the Rust encoders return fresh bytes, which is equivalent as long as no caller mutates a returned `ByteList` (none found) |

**asc/util**

| # | Site | Type | Cl | Iterated at | Rust / note |
|---|---|---|---|---|---|
| 47 | Context.java:106 `statics.builtins` | `HashMap<String,TypeValue>` | O | ContextStatics.java:351 `cleanSlots` (only nulls `implNode`) | `LookupMap<Atom,TypeId>`; `cleanSlots` is session teardown, drop it |
| 48 | Context.java:107 `statics.userDefined` | same | O | same | same |
| 49 | Context.java:108 `statics.namespaces` | `HashMap<String,ObjectValue>` | L | — | ContextStatics.java:386 `getNamespace` interning; `LookupMap<Atom,NsId>` per kind |
| 50 | Context.java:109 `statics.internal_namespaces` | same | L | — | same |
| 51 | Context.java:110 `statics.protected_namespaces` | same | L | — | same |
| 52 | Context.java:111 `statics.static_protected_namespaces` | same | L | — | same |
| 53 | Context.java:112 `statics.private_namespaces` | same | L | — | same |
| 54 | Context.java:114 / :1436 `statics.validImports` | `HashSet<String>` | L | — | `LookupSet<Atom>` |
| 55 | Context.java:1682 `getConfigVarCode.namespaces` | `HashSet<String>` | L | — | the generated text follows `config_vars` order |
| 56 | ContextStatics.java:94 `errorCodeMap` | `HashMap<Number,String>` | D | — | message lookup becomes the generated `diag::codes` table |
| 57 | NamespacesTable.java:25 (`extends HashMap<Namespaces,Namespaces>`) | identity-element list hash | L | — | `NsSetTable` (`IndexSet<Box<[ObjId]>>`), DESIGN §2.4 |
| 58 | graph/DependencyGraph.java:28 `map` | `HashMap<String,T>` | L | `keySet()` accessor (:52) has no in-scope caller | `LookupMap` |
| 59 | graph/DependencyGraph.java:29 `vertices` | `HashMap<String,Vertex>` | L | — | `LookupMap<String, VertexId>` |
| 60 | graph/Graph.java:28 `vertices` | `HashSet<Vertex>` (String-hashed) | O | graph/Algorithms.java:32 (fills `vertices[v.id]`, order-free); `normalize()` :67 has no caller | `Vec<Vertex>` indexed by id |
| 61 | graph/Graph.java:29 `edges` | `HashSet<Edge>` (identity) | D | never read (`getEdges()` has no caller) | drop |
| 62 | graph/Vertex.java:50 `incidentEdges` | `HashSet<Edge>` (identity) | L | only `size()` (`inDegrees`) | a counter. **Duplicates count**: two `Edge`s between the same vertices are `equals` but have different identity hashes, so both are kept; the Rust counter must increment per `addEdge`, never dedupe |
| 63 | graph/Vertex.java:64 `emanatingEdges` | same | D | only `size()` in `outDegrees`, which has no caller | drop |
| 64 | graph/Vertex.java:78 `predecessors` | `HashSet<Vertex>` | D | `getPredecessors()` has no caller | drop |

**abc** (optimizer + import)

| # | Site | Type | Cl | Iterated at | Rust / note |
|---|---|---|---|---|---|
| 65 | BytecodeBuffer.java:375 `ByteArrayPool.map` (also the base of `NSPool` ConstantPool.java:1026, `NSSPool` :1099, `MultiNamePool` :1179, and Encoder.java:2886 `ByteArrayPool2`) | `HashMap<ByteArray,Integer>` | O | :425 `clear` (recycles wrappers; order-free), :439 / Encoder.java:2941 `writeTo` (re-sorted by index through a `TreeMap`) | `IndexSet<Box<[u8]>>` / `Pool`; `writeTo` = iterate in index order |
| 66 | Encoder.java:53 `keep_metadata` | `HashSet<String>` | L | — | **JAR**: the jar's Optimizer never calls `removeMetadata`, so this set is dead in the shipped behaviour (DESIGN §0.9, §5) |
| 67 | Encoder.java:2891 `ByteArrayPool2.indexes` | `HashMap<Integer,Integer>` | L | — | `LookupMap<u32,u32>` (or a `Vec` by dense index) |
| 68 | Encoder.java:2996 `BytecodeBuffer3.offsets` | `HashMap<Integer,Integer>` | L | printed whole by `System.out.println(offsets)` at :3021/:3046 on an internal mismatch (stdout diagnostics only) | `LookupMap<u32,u32>`; on a mismatch emit an ICE, the map dump is not reproduced |
| 69 | Decoder.java:668 `targetSet` | `HashSet<Integer>` | L | — | `LookupSet<u32>` |
| 70 | AbcParser.java:58 `fun_names` | `HashMap<String,Integer>` | L | — | `LookupMap<Atom,u32>` |
| 71 | AbcData.java:151 `cache` | `HashMap<String,AbcData>` | L | (Java-serialised to disk) | the persistent import cache is not ported |

One row per field or local (rows 38–46 are nine fields). Row #65 also covers the subclasses of
`ByteArrayPool`.

Totals over 71 sites: **J 3** (all in ScriptCompiler), **N 6** plus **2 N/O** (Slot, order-
insensitive), **O 4**, **L 38**, **D 18**. Nothing else needs `JavaHashMap`/`JavaHashSet`.

### 1.2 ScriptCompiler `HashSet<Pair>` (owner K, `asc_compiler::{script, tsort}`)

What the Java order actually decides (this refines DESIGN §0.7 / §2.12 "File order"):

1. **`inheritSlots` call order.** `sortInheritance` (:477), `importType` (:737) and
   `importExpr` (:753) call `FlowAnalyzer.inheritSlots(where.frame, i.frame, …)` in set order.
   `inheritSlots` (FlowAnalyzer.java:5592) appends names/slots of the other file's global into
   this file's global frame, so set order decides the order in which those names and slots are
   added (slot positions in the importing frame).
2. **Vertex ids of the file graph.** In `sortInheritance` (:487–:509) the outer loop is over
   files `i` in order; the inner loop walks the whole set and calls
   `addDependency(path_i, path_where)` for each pair with `p.i == i`. `addDependency` creates the
   `where` vertex if it does not exist yet, and `Graph.addVertex` hands out ids in creation
   order. So when file `i` depends on several not-yet-created files, **set order decides their
   vertex ids**, and `Algorithms.topologicalSort` seeds its queue by ascending id
   (Algorithms.java:40–47).
3. **Not decided by set order:** successor lists. `Vertex.successors` is an `ArrayList`; for a
   fixed tail `where` the heads are appended in outer-loop order of `i`, and pairs are unique.
   (DESIGN §0.7 says the successor lists are "filled by iterating a `HashSet<Pair>`": true, but
   their order does not depend on it.)
4. **Insertion order is NONDET upstream.** Pairs are inserted while iterating
   `ProgramNode.fa_unresolved` / `ce_unresolved` / `body_unresolved` / `ns_unresolved` /
   `rt_unresolved` (identity-hashed, #11–#15). For a fixed `i`, two pairs `(i,w1)`, `(i,w2)` have
   hashes `289+17i+w1` and `289+17i+w2`; they share a bucket only when `w1 ≡ w2 (mod table
   size)` (≥16), i.e. with at least 17 files. Ruffle's playerglobal passes 2 files. So for
   Ruffle the NONDET upstream order cannot change the bucket iteration order; the
   `IndexSet<RefId>` insertion order is a safe stand-in.
5. **QUIRK: stale hashes after the remap.** After the topological sort, :564–:603 rewrite
   `p.i` / `p.where` **in place** on elements of `type` and `inheritance`. Java's `HashMap.Node`
   caches the hash from insertion, so the elements stay in their old buckets with old cached
   hashes. Later `inheritance.contains(p)` in `importType` (:742) and `importExpr` (:758)
   computes the **new** hash, looks in the new bucket, and also requires `node.hash == hash`, so
   it returns false unless the remap left that pair unchanged. The consequence is extra
   `inheritSlots` calls. Also: `sortInheritance` can run more than once (the outer `while` loop in
   `main`, :81–:120, when `searchClasspath` adds files), and new pairs inserted after a remap
   go into buckets by their new hash while old ones stay stale.

   → **Integrator action (asc_abc::jvm)**: `JavaHashSet` needs an additive API to mutate a key in
   place while keeping its cached hash and bucket, for example
   `fn for_each_key_mut_keep_hash(&mut self, f: impl FnMut(&mut K))` documented `// QUIRK:`. The
   map already caches `hash: i32` per node (hash_map.rs:118), so this is cheap. `contains`
   must keep comparing the cached hash first, as Java does.
6. `processed` is mutated too, but it is not part of `equals`/`hashCode`.

### 1.3 `Slot` overload maps (owner D2/D3)

`dispatch(t1)` (Slot.java:268) returns the first key `equals` to `t1`, else the value of the
single key with `isCompatible(t, t1)` (`(t.type_id & t1.type_id) != 0`), else 0 when two keys are
compatible. That would be order-sensitive, but the keys are only the builtin types used by
`GlobalBuilder` (`UnaryOverload`/`BinaryOverload`, GlobalBuilder.java:101–246): `int`, `uint`,
`Number`(double), `Boolean`, `String`, `void`, `decimal`, each with its own single `TYPE_*` bit
(RuntimeConstants.java:72–91). So at most one key is compatible with any `t1`, and the result is
order-independent.

`dispatch(t1,t2)` has a side effect on a miss (Slot.java:339–352): it inserts `t1 → {t2: 0}`, or
adds `t2: 0` to the existing inner map. Those 0 entries can share a type bit with other inserted
keys (two classes both `TYPE_object`), but every such entry maps to 0, and a real overload key
never shares a bit with an inserted one. So the result is still order-independent. Port the
insertion anyway (F2), keep insertion order, and add a `debug_assert!` that at most one compatible
key has a non-zero value.

### 1.4 Ordered containers (not hash; listed so nobody "simplifies" them)

| Site | Java | Order | Rust |
|---|---|---|---|
| util/Qualifiers.java:27 | `TreeMap<ObjectValue,Integer>`, `ObjectValueCompare` | descending UTF-16 name, then descending ns kind | sorted `Vec` (`qual_cmp`), DESIGN §2.4 |
| util/Multinames.java:28 | `TreeMap<String,Namespaces>` | UTF-16 `compareTo` | `BTreeMap<JavaStr,…>` |
| util/Names.java:242 `entrySet(type)` | `TreeMap<String,Qualifiers>` | by name | used only by ActionBlockEmitter.java:2923–2942, the `removeBuilderNames == false` branch, which is hard-wired off (Names.java:238 comment). Port as `BTreeMap<JavaStr,…>` or leave `unported!` |
| util/Context.java:86/1525 `unresolved_namespaces` | `TreeMap<UnresolvedNamespace,…>`, `ObjectValueCompare` | descending name `"__unresolved__ns__N"` (string order, so `…10` sorts before `…9` in ascending terms), then kind | sorted `Vec`; `processUnresolvedNamespaces` (:1557) walks a snapshot of the keys, and that order decides the order of `kError_Unknown_Namespace` diagnostics. The entry is removed **before** its name/kind change (:1584), keep that |
| ActionBlockEmitter.java:615, :634, :2476 | `TreeSet<Integer>` | ascending | `BTreeSet<u32>` / sorted `Vec`, DESIGN §2.12 |
| ActionBlockEmitter.java:3081 | `TreeSet<String>` | IL listing only | not ported |
| BytecodeBuffer.java:437, Encoder.java:2939 | `TreeMap` index→bytes | ascending index | iterate the `IndexSet` in order |
| AbcData.java:448 | `TreeSet<Integer>` (one API version) | ascending | `BTreeSet<u32>` |
| NodeFactory.java:708 `fun_names`, :709 `pkg_names`, :1413 `namespace_names` | `TreeMap<String,…>` | String order | lookup only in scope (the `pkg_names.keySet()` loop in Compiler.java:125 is commented out); `LookupMap` is fine, `BTreeMap<JavaStr>` if someone iterates |
| Node.java:68 | `TreeMap<Integer,Class>` | tally dump | deleted |

### 1.5 Custom hash tables (not `java.util`)

`util/Names.java` has its own chained table (`hashTable`/`next`, Names.java:52–130,
`name.hashCode() & mask`). Iteration is over the parallel arrays in insertion order (DESIGN §0.4);
the chains are lookup only, but `find` returns the **first** match in its chain, and chains are
prepended (:117–:120), so with duplicate entries the newest one wins. The D1 port must keep that
(DESIGN §2.4 `Names.index` → `LookupMap<(Atom,NameKind), SmallVec<[u32;2]>>`, searched newest
first).

---

## 2. Node aliasing (DESIGN §0.1)

In the arena every alias below is simply the same `NodeId` stored twice. What matters for the
port: (a) a write through one path must be visible through the other (arena: automatic);
(b) passes visit an aliased node once per path, and their behaviour on the second visit depends
on state written by the first; never dedupe and never "mark visited"; (c) generic walkers
(`ast.children()`, the dump in `asc_syntax::dump`) must treat back pointers and the cyclic
`init` fields (§2.1 A5) as references, not children.

### 2.1 One node under two parents (DAG edges and one cycle)

| # | Site | What is shared | Notes |
|---|---|---|---|
| A1 | parser/VariableDefinitionNode.java:63 `initializerStatement` | `binding.variable.identifier` and `binding.initializer` sit under the `VariableBindingNode` **and** under the new `assignmentExpression` (:89). For an untyped, unattributed binding the identifier is first **replaced** by a new `QualifiedIdentifierNode(qualifier=null)` (:84) and that new node is shared | callers: FlowAnalyzer.java:1217 (block hoisting: the def goes to `hoisted_defs`, the init replaces it in `items`), :1297/:1309 (class/instance inits), :1795 (`for` init), ConstantEvaluator.java:2468 (same, normally dead after FA). The FA write of the qualifier (VariableBinding evaluation) must be visible from the init statement |
| A2 | parser/FunctionDefinitionNode.java:79 `initializerStatement` returns **`this`** (with `needs_init = true`) for closures | FlowAnalyzer.java:1304 pushes `def`, then :1309 pushes `def.initializerStatement(cx)`: the **same `FunctionDefinitionNode` twice** in `inits`, inserted at the head of the block (:1320), so it appears twice in one `StatementListNode.items` | passes see it twice; the second visit is told apart by node state (`needs_init`, `init`) |
| A3 | parser/NamespaceDefinitionNode.java:70 `initializerStatement` returns `this` (`needs_init = true`) | inside a class (`inside_class` makes `needs_init` true, FlowAnalyzer.java:1290) the same node is pushed twice, into `inits` or into `instance_inits` (:1294–:1297) | as A2 |
| A4 | parser/ClassDefinitionNode.java:71 `initializerStatement` returns `this` | FlowAnalyzer.java:1302 special-cases `ClassDefinitionNode && needs_init` so it is pushed once | keep the special case |
| A5 | FlowAnalyzer.java:4487–4488 `ClassDefinitionNode.init = expressionStatement(assignmentExpression(qualifiedIdentifier(node.attrs, …), CONST, node))` | **cycle**: `node.init` contains `node` itself; also `node.attrs` becomes the qualifier of a second node | `init` is a reference field: no generic walk may descend into it |
| A6 | FlowAnalyzer.java:3575–3576 `FunctionDefinitionNode.init = …assignmentExpression(qualifiedIdentifier(node.attrs, …), CONST, node.fexpr)` | `node.fexpr` under `def.fexpr` and under `def.init`; `node.attrs` as qualifier | as A5 (not a cycle, but treat `init` the same way) |
| A7 | NodeFactory.java:400, :426, :443, :464 (class/binary class/interface definitions), :720, :731 (function names), :2342 (variable bindings): `qualifiedIdentifier(attrs, …)` | the definition's `AttributeListNode` is also the `qualifier` of its name | FA evaluates attrs once per path |
| A8 | FlowAnalyzer.java:1170–1188 `IncludeDirectiveNode`/`ImportDirectiveNode` | "Hoist a copy of the ID node, leave the original": it is **not** a copy, the same node goes to `hoisted_defs` and stays at its original index | evaluated in both positions |
| A9 | NodeFactory.java:125 `assignmentExpression`, compound operators (`+=` etc.) | `lhs` goes into `rhs = binaryExpression(op, lhs, rhs)` (:166) and its `member.base` and `get.expr` go into the new set expression (:179/:187 via `setExpression(get,…)`, :1901/:1917). So for `a.b += c`, `a` sits under both member expressions and the `b` identifier under both the `GetExpression` and the `SetExpression` | when `get.expr.hasSideEffect()` (:1905), the original expr moves under a `StoreRegister` and **`get.expr` is overwritten in place** with a `LoadRegister` (:1912) |
| A10 | NodeFactory.java:562 `forInStatement` | `expr1` (the loop variable: `var.identifier` of the binding, or the last list item) is the assignment target in `incr` (:604–:618) while the `VariableDefinitionNode` stays in the enclosing statement list (:623) | **order-sensitive**: when the def is later hoisted, A1 may replace `binding.variable.identifier` with a new node, but `incr` keeps the old `IdentifierNode` |
| A11 | RegisterNode sharing: NodeFactory.java:585–:618 `forInStatement` (`ndx_reg`, `obj_reg` in two `StoreRegister`, the `HasNext`, two `LoadRegister`), :1907–:1912 `setExpression` (`reg`), :2532–:2581 `filterOperator` (`var_reg`, `tmp_reg`, `ndx_reg`, `obj_reg`; `tmp_reg` is even put **as a statement** first, :2580, "force alloc of tmp_reg") | one `RegisterNode` referenced by several nodes | **byte-deciding**: CodeGenerator.java:4171–:4176 allocates the temp lazily on the **first visit** of the shared `RegisterNode` (`index < 0`), so the first path visited decides the register number |
| A12 | NodeFactory.java:1702 `postfixExpression`, :2157 `unaryExpression` (`++`/`--`/`delete`) | `member.selector` is replaced in place, then a new `MemberExpressionNode(member.base, member.selector)` is built. When `expr` was a `ListNode` the old member stays inside the discarded list | orphaned old member; harmless in an arena |
| A13 | MetaDataNode / DocCommentNode | each `MetaDataNode` is in the statement list **and** in `def.metaData` (`DefinitionNode.addMetaDataNode`): NodeFactory.java:1968, ConfigurationEvaluator.java:864/:881, Parser.java:6448, AbcParser.java:994. The default `DocCommentNode` (NodeFactory.java:1986–:1994) goes to `def.metaData[0]` **and** is appended to the list | MetaDataEvaluator reaches them both ways |
| A14 | AbcParser.java:903 `cdn.instanceinits.addAll(instance_stmts.items)`, :909 | imported instance-init statements are both in `instance_stmts` and in `instanceinits` | |
| A15 | NodeFactory.java:2518 `dxns`, Parser.java:1686/:1712 | the enclosing function's `DefaultXMLNamespaceNode` (a statement in the outer body) is stored as `default_dxns` of every nested `FunctionCommonNode` that has no own `default xml namespace` | reference field |

### 2.2 Back pointers and cross pointers (reference fields, never children)

| Field | Set at | Rust |
|---|---|---|
| `FunctionCommonNode.def` | FunctionDefinitionNode.java:51; AbcParser.java:459 | `Option<NodeId>` |
| `MetaDataNode.def`, `DocCommentNode.def` | see A13; cleared ConfigurationEvaluator.java:940 | `Option<NodeId>` |
| `DefinitionNode.pkgdef` | DefinitionNode.java:41 (from `NodeFactory.current_package`), FlowAnalyzer.java:4881 | `Option<NodeId>` |
| `ImportDirectiveNode.pkg_node` | ImportDirectiveNode.java:41, from `NodeFactory.pkg_names` (:1060) | `Option<NodeId>` |
| `FunctionDefinitionNode.init`, `ClassDefinitionNode.init` | A5, A6 | `Option<NodeId>`, reference |
| `ret.def` of imported `MetaData`/definitions | AbcParser.java:203, :230, :459, :930 | |
| `Slot` aux `AUX_BaseNode` / `AUX_ImplNode` | DESIGN §0.2 | `SlotAux.base_node/impl_node` |
| `ObjectValue.deferredClassMap` values | CodeGenerator.java:3999, :4408 | `LookupMap<ObjId,NodeId>` (§1 #5) |
| node identity tests: `n == endpoint_dominator` (FlowAnalyzer.java:1329), `tsort.contains(clsdef)` (FlowAnalyzer.java:2873, `ObjectList.contains` with identity `equals`) | | `NodeId ==` |

### 2.3 Side lists that hold tree nodes, and shared container objects

Side lists (the nodes also live in the tree; passes walk the list instead of, or in addition to,
the tree):

| List | Filled at |
|---|---|
| `ProgramNode.fexprs`, `clsdefs` | FlowAnalyzer.java:2641–:2642 (from the FA stacks), :2537 (imported `BinaryClassDefNode`s), re-sorted :2739 (`sortClassDefinitions`, uses `DependencyGraph`; order is deterministic, see §1 #58–#62); NodeFactory.java:409/:413/:450; AbcParser.java:100, :839 |
| `ProgramNode.pkgdefs`, `imports` | NodeFactory.java:1775, :1800 (`pkg_defs`), Compiler.java:131/:139/:204, FlowAnalyzer.java:2565 (merges imported programs' pkgdefs) |
| `ClassDefinitionNode.fexprs`, `instanceinits`, `staticfexprs` | FlowAnalyzer.java:4808–:4810; `staticfexprs` :2285, `fexprs` :2301 |
| `ClassDefinitionNode.clsdefs` | NodeFactory.java:409; re-sorted FlowAnalyzer.java:4953 |
| `ClassDefinitionNode.deferred_subclasses` | CodeGenerator.java:4343, nulled :4358 |
| `FunctionCommonNode.fexprs` | FlowAnalyzer.java:2471 |
| `PackageDefinitionNode.fexprs`, `clsdefs` | field initialisers PackageDefinitionNode.java:32–33 |

**Shared container objects** (Java list/set identity; the Rust port must pick an owner):

- FlowAnalyzer.java:2630–:2636 pushes the **ProgramNode's own** `*_unresolved` sets onto the FA
  stacks; every later `xxx_unresolved_sets.last().add…` writes straight into the ProgramNode.
  AbcParser.java:92 does the same for `ce_unresolved`.
- FlowAnalyzer.java:2471, :2641–:2642, :4808–:4810 and NodeFactory.java:409 assign
  `node.fexprs/clsdefs/instanceinits/staticfexprs = xxx_sets.last()`: node field and stack top are
  one list, and items added through the stack after the assignment show up on the node.
- Parser.java:4874/:4880: the include sub-parser shares the parent's `config_namespaces` stack.

Rust options (owner F*/C*/J decides per site): keep the `Vec` on the stack and move it into the
node field when the stack pops, after checking that **nothing reads the node field before the
pop**; or keep a stack of `NodeId`s and write through `cx.ast` each time. Pick the second
whenever a read-before-pop exists.

---

## 3. Numbers ↔ strings (DESIGN §0.8, §2.8)

All folded constants are stored as **strings** in `ObjectValue.value` / `LiteralNumberNode.value`
and parsed again by `getValueOfNumberLiteral` whenever they are used. So two helpers decide
the bytes: `jvm::double_to_string` (JDK ≤18 `Double.toString`, e.g. `3.0`, `1.0E21`,
`-0.0`, `NaN`, `Infinity`) and the parse in `getDoubleValueOrInt`. Because every non-es4 fold goes
through `use_double` (ConstantEvaluator.java:1938–1939), `1+2` is folded to the string `"3.0"`,
which is reparsed as a **double** and then pushed via the int-valued-double path (§3.3). Without
`es4_numerics` (the corpus never sets it), the `use_int`/`use_uint`/`use_decimal` branches are
reachable only through `NumberUsage` pragmas.

### 3.1 Formatting sites (number → string) that can reach the output

| Site | Java | Reaches |
|---|---|---|
| ConstantEvaluator.java:1992 | `Double.toString(d)` (`use_double` fold) | folded value → reparsed |
| ConstantEvaluator.java:2029 / :2031 | `Integer.toString(i)` / `Double.toString(d)` (`use_int`) | same |
| ConstantEvaluator.java:2072 / :2082 | `Long.toString(d)` / `Double.toString(dval)` (`use_uint`) | same |
| ConstantEvaluator.java:2021, :2064, :2051–:2056 | literal `"NaN"`, `"Infinity"`, `"-Infinity"` | same |
| ConstantEvaluator.java:3148 / :3172 | `Long.toString(uval)` / `Long.toString(ival)` (constant coercion to uint/int) | same; input parsed from `from.toString()` (:3138, :3162) |
| ConstantEvaluator.java:1967 | `Decimal128.toString() + "m"` | decimal: stubbed |
| ConfigurationEvaluator.java:477, :511 | `Double.toString(d)` (config `+ - * / %`) | config constants → `literalNumber(value)` (:1047) → reparsed |
| ConfigurationEvaluator.java:603, :605, :642 | `String.valueOf(int)` (`<< >> & | ^`) | same |
| ConfigurationEvaluator.java:616 | `String.valueOf(long)` for `>>>`, typed **int** | QUIRK, §3.3 |
| ConfigurationEvaluator.java:754 `numberObjVal` | `String.valueOf(double)` | same |
| ConfigurationEvaluator.java:343 `toString(cx,obj)` → `NumberConstant.toString` | DoubleNumberConstant.java:62 (`"NaN"`, else `String.valueOf(double)`), IntNumberConstant.java:58, UintNumberConstant.java:61 (`String.valueOf(long)`) | **QUIRK: Java formatting reaches string constants**: config string concatenation (:483 `ls+rs`) turns `1.5e21` into `"1.5E21"`, `-0` into `"-0.0"`, where ECMA would give `"1.5e+21"` and `"0"` |
| AbcParser.java:495 | `literalNumber(String.valueOf(double))` for imported int/uint/double default values | **QUIRK**: an imported `int` default `5` becomes the literal `"5.0"` (double path on reparse) |
| AbcParser.java:545 / :549 / :553 | `new ObjectValue(String.valueOf(double), int/uint/double type)` | **QUIRK**: imported `const X:int = 5` has the value string `"5.0"` with type `int`; CE folds and inlines it through `getValueOfNumberLiteral` |
| NodeFactory.java:1215 | `"" + i` | int; same in Rust |
| parser/LiteralNumberNode.java:83 `negate`, NodeFactory.java:2262 | textual `-` prefix toggle (`"-5"` ↔ `"5"`) | the literal text (so `-0x10` is the string `"-0x10"`) |
| parser/MetaDataEvaluator.java:863, :868 | `String.valueOf(def.pos())` | metadata `pos` value (int; identical) |
| ReferenceValue.java:293, :567 | `String.valueOf(int)` | diagnostic text only |
| debug/IL only, not ported: ByteCodeFactory.java:1376 `IL_FormatDoubleAsString`, ActionBlockEmitter.java:5766 and the `Integer.toHexString` IL lines 7699–8117, Compiler.java:76/:829 hex dumps, ConfigVar.java:41 `String.format` (`toString` only) | | |

### 3.2 Parsing sites (string → number)

| Site | Java | Notes for `jvm::parse_double` / the port |
|---|---|---|
| ActionBlockEmitter.java:1547 `getDoubleValueOrInt` | `"NaN"`, `"Infinity"`, `"-Infinity"` matched literally first (:1550–:1561); then `Double.valueOf(str)` (:1568) when the text has `.`, `e`, `E` or is longer than 10 chars and has no `x`/`X` | `Double.valueOf` accepts leading/trailing whitespace, a trailing `d`/`D`/`f`/`F`, `+Infinity`, and throws `NumberFormatException` otherwise. The only caller that catches it is ConfigurationEvaluator.java:368 `toNumber`; elsewhere an exception is an ICE |
| same, integral path :1571–:1658 | manual decimal/hex accumulation; **no validation**: non-digit characters contribute `c - '0'` | **QUIRK**: reached from ConfigurationEvaluator `toNumber` on **string** config values (:360–:366): a short string without `.eE` (e.g. `"abc"`) yields a garbage number instead of an error |
| same, decimal overflow :1613–:1617 | `sum > 2147483647` → `Double.valueOf(str2)` where `str2` has **no sign and no leading zeros**; the sign is applied afterwards (:1646–:1656) | |
| same, hex :1619–:1643 | first 13 digits exact, then manual round-half-even on bit 54 | port bit-exactly |
| same, `-0` :1648–:1653 | `Double.valueOf("-0")`, `isInt = false` | |
| same, int narrowing :1658– | `(long)sum` range check → `IntNumberConstant` / `UintNumberConstant` | |
| ActionBlockEmitter.java:1687 `getValueOfNumberLiteral` | type suffixes `i`/`u`/`m`/`d` only with `es4_numerics` (:1690) | |
| ActionBlockEmitter.java:1855 `stringToDouble`, :1885 `stringToInt` | | **dead** (no callers): do not port |
| ActionBlockEmitter.java:2484 | `Integer.parseInt` of `[API("…")]` values; any exception → `cx.internalError` | ICE diagnostic |
| parser/LiteralNumberNode.java:77 `intValue` | `Integer.parseInt` | only UsePrecisionNode (decimal): stubbed |
| embedding/Main.java:159, :325; ScriptCompiler.java:224 | `Integer.parseInt` of CLI arguments | Zone I; keep the error behaviour of `NumberFormatException` |

### 3.3 Casts and encodings next to these sites (byte-deciding)

- **NaN bits.** ByteCodeFactory.java:1362 `Double(…)` writes `Double.doubleToLongBits(v)`, which
  canonicalises every NaN to `0x7ff8000000000000`. Rust `f64::to_bits` keeps the payload, and
  x86 arithmetic NaNs are `0xfff8…`. The double pool key is the encoded bytes (§1 #30).
  → Add `jvm::double_to_long_bits` (canonicalising) and use it in `factory`. (BytecodeBuffer.java:180
  `writeDouble` does the same but the optimizer copies pool bytes raw, so it is not on the
  optimizer path.)
- **PushNumber** (ActionBlockEmitter.java:5772–:5830):
  - `int`: `(byte)ival == ival` → `pushbyte`, `(short)ival == ival` → `pushshort`, else `pushint`.
  - `uint`: **QUIRK** `(ival & 0x7FFFF) == ival` (19 bits, :5801) selects `pushshort` for values
    up to 524287; `(ival & 0x7F)` for `pushbyte`.
  - `double`: NaN → `pushnan`; `(dval != -0)` is `dval != 0` (int literal `-0`), so **both
    `0.0` and `-0.0` skip the int shortcut** and go to the double pool; otherwise
    `dval == val.intValue()` picks the int encodings.
- `DoubleNumberConstant.intValue` (util/DoubleNumberConstant.java:42) is `(int)val`
  (**saturating** `jvm::d2i`, NaN → 0), but `uintValue` (:52–:58) is `(int)(long)val` widened
  back to `long` (wraps modulo 2^32 for |val| < 2^63, sign-extended): `jvm::d2l`, `jvm::l2i`,
  then `as i64`. PushNumber's double path compares `dval == val.intValue()`, so the saturation
  matters for large doubles.
- ConfigurationEvaluator.java:383–386 `toInt`: Inf/NaN/0 → 0, else `(int)d` (**saturating**
  `d2i`, not ECMA `ToInt32`); :400 `toUInt`: `(long)d` (negative stays negative). QUIRK, with
  :616 `ll >>> rl` on a `long` (64-bit shift) stored as an `int`-typed value.
- ConstantEvaluator.java:2027 `((int)d) == i` (`d2i`).
- ConstantEvaluator.java:2016 `use_int` `DIV`: `li / ri` with `ri == 0` throws
  `ArithmeticException` in Java (only `MODULUS` is guarded, :2020). Port as an ICE.
- `NumericConversions.toUint32/toInt32` (util/NumericConversions.java:30–45): already ported in
  `jvm` (WP0a, QUIRK noted there).

---

## 4. Incidental quirks found during the audit

- ConfigurationEvaluator.java:489–512: the `MINUS/MULT/DIV/MODULUS` case `break`s only inside
  the numeric `if`, so for non-numeric operands it **falls through** into `case LOGICALOR_TOKEN`.
- FlowAnalyzer.java:2798 `sortClassDefinitions`: duplicate class names overwrite each other in
  `DependencyGraph.map` (`g.put`, :2815), so the sorted list is shorter and every class reports
  `kError_CircularReference` (:2870–:2874).
- ActionBlockEmitter.java:958–960: `method_infos_map.remove("$init")` before each script's
  `$init` (see §1 #35).
- ObjectValueWrapper keeps its own `deferredClassMap` (§1 #6) although most other state is
  delegated.

---

## 5. JAR divergences

Owned by WP0g (`scripts/jar_dump.py`, no JVM). **Result: the jar matches the source line for
line, with one exception (§5.2 #1).** When a port detail is unclear, the Java source can be
trusted as the jar's source except at the lines listed here.

### 5.1 How it was checked

```sh
cd tools/asc_rs/scripts
python3 jar_dump.py diff            # in-scope classes; --all adds the out-of-scope ones
python3 jar_dump.py classes         # class-set comparison
python3 jar_dump.py dead            # source javac drops (constant conditions), see §5.4
python3 jar_dump.py dump [--class X]  # JSON: members, code lengths, max_stack, lines, ldc strings, calls
python3 jar_dump.py metadata        # §5.5
```

- **Jar facts.** Class files are version 51.0 (`-target 7`), built by JDK 18.0.1.1+2 with Ant
  1.10.12, with full debug info (`LineNumberTable`, `LocalVariableTable`). `version.properties`
  says `build=20220715`. The source tree is flex-sdk at commit `1e1208c`. Java 7 target means
  string `+` compiles to `StringBuilder`, private access from nested classes goes through
  `access$NNN`, and there are no lambdas or `invokedynamic`.
- **Method.** Because every instruction has a source line, the script parses the Java source
  (tokenizer plus member scanner: methods, constructors, field initializers, initializer
  blocks, nested, local and anonymous classes) and assigns **every jar instruction** to the
  source member that owns its line. It then reports:
  - jar code on a blank or comment line, outside every member, or inside a different member;
  - source statements with no instruction in the jar. Code that javac drops is modelled and
    excluded: constant-false branches, including those folded through `&&`/`||`, code after
    `if (true) return`, `assert true`, `break`, and `for (;;)`;
  - per member, the string constants (`ldc`) against the literals. Constant folding and
    references to `static final` constants are resolved, including through supertypes and
    `import static`;
  - per member, the numeric constants pushed against the source's literals and constant
    subexpressions, and the field references against the identifiers;
  - per member, the invoked method names and `new X` against the source calls. Calls javac
    generates itself (StringBuilder, boxing, for-each, string and enum switch, asserts) are
    filtered out, and `access$NNN` is resolved to its target;
  - the member set (name + erased parameter types), the field set and types, and every
    `static final` `ConstantValue` against the source initializer evaluated per JLS §15.28;
  - bytecode length against the source body: a 1-byte stub where the source has statements,
    or a source body with no statements where the jar has code.
- **Coverage.** 267 in-scope classes. 255,910 of 256,438 jar instructions were attributed to a
  source member. The rest are 110 instructions in synthetic methods and the default
  constructors and anonymous-class constructors that javac places on the class declaration
  line. With `--all`: 291 classes, same result.
- **Self-test.** On a mutated copy of the source (`--java DIR`), the script caught each of six
  edits: a changed string literal, a changed arithmetic constant, a changed `static final int`
  (also caught at every use site in other classes), a deleted statement, an added method, and
  one inserted blank line (every later line in that file is flagged).
- **Blind spots.** It cannot see an operator change (`<` to `<=`, `+` to `-`) or a reordering
  of statements on the same lines that leaves the same strings, numbers, fields and calls.
  Seeing those would need a compiler. Since every line, call, field, constant and literal
  agrees, such an edit is unlikely, but it is not excluded.

### 5.2 Divergences (the jar wins)

| # | Source | Jar | What the port does |
|---|---|---|---|
| 1 | Optimizer.java:136 `encoder.removeMetadata();` inside `optimize(BytecodeBuffer[])` | No instruction on line 136 and no call to `removeMetadata` in `Optimizer.class`. Lines 135 and 137 have their code, so the line was blanked or commented out in place. `Encoder.removeMetadata()`, `addMetadataToKeep()` and `keep_metadata` are still in `Encoder.class`, but nothing calls them (Optimizer never called `addMetadataToKeep` in the source either). | `asc_abc::optimize::optimize` never sets the flag. `Encoder.metadataInfo` (Encoder.java:436) therefore never drops an entry, and every `metadata_info` survives `-optimize` (confirmed by §5.5). Tag the spot with `// JAR: Optimizer.java:136 removeMetadata() not called`. The flag and the keep set may be ported as dead state or left out (Zone F rule F1 still applies to `Encoder.removeMetadata`/`addMetadataToKeep` if they are ported). |

No other in-scope class differs: no member, field, constant, string, call, line or length
finding.

### 5.3 Class set (javac artefacts, not divergences)

- Jar-only classes: `abc/AbcParser$1`, `parser/Scanner$1` (and `embedding/LintEvaluator$1`,
  out of scope) are javac access-constructor tag classes with no code. `parser/Parser$1` is the
  enum-switch map (`$SwitchMap$…Parser$ParseError`) for `switch` on `Parser.ParseError`
  (Parser.java:312). There is nothing to port.
- Source-only class: `parser/Node$1` (Node.java:66, an anonymous `Thread`). It sits in Node's
  static block under `if (profiling_on==true)` with `profiling_on = false`, so javac never
  generates it.
- `util/APIVersions.java` contains only the license header and no class. DESIGN §3 maps
  "APIVersions.java, Version.java" to `asc_sema::api_versions`, but the API-versioning code
  lives in `Context.java`, `ActionBlockEmitter.java`, `ScriptCompiler.java` and `AbcData.java`.
  (`Version.java` is the build-string reader.)
- `ConstantPool.java` declares 9 extra top-level classes: `ByteArray`, `ByteArrayPool`,
  `IndexHistory`, `MN`, `MultiNamePool`, `NS`, `NSPool`, `NSS`, `NSSPool`. All of them are in the
  jar and agree with the source.

### 5.4 Source javac drops (constant conditions; port these as constants too)

These are not divergences. The jar has no code for them, so porters must not port them as live
behaviour. `jar_dump.py dead` lists all 390 ranges. The switches involved:

| Constant | Value | Effect |
|---|---|---|
| `Builder.removeBuilderNames` | `true` | The `!removeBuilderNames` branches and the `else` of `if (removeBuilderNames)` are dead: Builder.java:117–129, 184–282, 453–486; ActionBlockEmitter.java:2921–2943 (`FinishTraits`); FlowAnalyzer.java:3710, 6363–6383; ConstantEvaluator.java:3724, 3810 |
| `GlobalBuilder.useStaticBuiltins` | `true` | GlobalBuilder.java:76–78 and Context.java:895 (`builtinScope`) `else` branches are dead |
| `RuntimeConstants.AVMPLUS` | `true` | Parser.java:1694 `if (!AVMPLUS)` (the implicit `return` appended to function bodies) is dead |
| `RuntimeConstants.HAS_IF_*` | all `true` | CodeGenerator.java:2586–2632 (`If`) and 2917–2963 (`LoopEnd`): only the `then` arms exist |
| `debug` in Parser, Scanner, CodeGenerator, AbcParser | `false` | every `if (debug)` trace block |
| `Node.useDebugToStrings` | `false` | debug `toString()` branches in the `*Node` classes |
| `Node.profiling_on` | `false` | `Node.tally` is a bare `return`; the static profiling block is gone |
| literal `if (true)`/`if (false)` | | Context.java:611–626 (`getDefType` keeps the first arm), FlowAnalyzer.java:3790/3841, FlowGraphEmitter.java:500–508, ActionBlockEmitter.java:6389, Main.java:425–441 |

`Names.profile` is `private static boolean` but **not final**, so its branches are compiled
(they are dead only at run time).

### 5.5 Metadata in the reference ABCs

`python3 jar_dump.py metadata` decodes the `metadata_info` table and every trait's metadata
references.

- **`core/playerglobal_cache/playerglobal_avm2.abc`** (abc 46.16, 474 classes, parsed to the
  end). It has 40 `metadata_info` entries:
  - `API` ×32: keyless, with values `661`…`724`;
  - `Ruffle` ×8: keyless, with values `Abstract`, `CallHandler`, `ConstructOnCall`,
    `CustomConstructor`, `FastCall`, `InstanceAllocator`, `NativeAccessible`,
    `NativeCallable`.

  Traits reference them 588 (`API`) and 445 (`Ruffle`) times. Those are exactly the numbers of
  `[API(…)]` and `[Ruffle(…)]` tags in `core/src/avm2/globals/**/*.as` outside comments. So
  **every tag survives**, and identical tags share one `metadata_info`. No other metadata name
  appears.

  playerglobal is compiled **without `-md`** (`-optimize -builtin -apiversioning`). Metadata
  still appears because `ScriptCompiler.md()` (ScriptCompiler.java:766–778) runs
  `MetaDataEvaluator` unconditionally. `Compiler.compile` runs it only with `-md`
  (Compiler.java:231, `emit_metadata`).
- **Asc test SWFs** (`[[compilers]] type = "Asc"`, 166 compilations with a target):
  - Every DoABC is abc 46.16 and parses to the end. 149 have no metadata.
  - 17 have one entry each: `SWF` ×16 (keys `width`/`height`/`backgroundColor`/`frameRate` in
    5 combinations) and `Embed` ×1 (`avm2/textline_has_tabs`: `source`, `fontName`,
    `embedAsCFF`, `unicodeRange`).
  - Every metadata tag written in the compiled `scripts` appears in the ABC, and nothing is
    dropped. With the source's `removeMetadata()` and an empty keep set, all of them would be
    gone. That confirms §5.2 #1.
  - asc adds no synthetic metadata (for example no `__go_to_definition_help`).
