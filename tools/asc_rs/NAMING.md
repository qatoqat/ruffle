# asc-rs naming rules (Java → Rust)

Status: **frozen at C0** (DESIGN.md §2.1 rule F1, §4). Owner: the WP0 lead/integrator.
A translator who meets an overload family that these rules do not settle files a request
with the integrator; the answer is added to the table in §6. Do not invent suffixes locally:
parallel agents must arrive at the same name for the same Java method.

`cargo xtask lint-asc` checks the mechanical parts (§1, §2, the `HashMap` ban).

---

## 1. File header (every new `.rs` file)

Every `.rs` file under `tools/asc_rs/` (generated ones too; generators emit it) starts with:

```rust
// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.
```

The lint requires the phrase `Apache License, Version 2.0` in the first 12 lines. Python
scripts under `scripts/` carry the same text as `#` comments.

## 2. Zone F markers and `// java:` tags

- A Zone F file has, near the top (first 40 lines): `//! ZONE F: faithful port of <Java file(s)>`.
- Every `fn` item in a Zone F file (outside the trailing `#[cfg(test)]` module) is preceded by a
  tag. Attributes, doc comments and other `//` comments may sit between tag and `fn`; blank
  lines may not.

  ```rust
  // java: FlowAnalyzer.java:1522 evaluate(Context, IfStatementNode)
  fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> { … }
  ```

  Format: `// java: <File>.java:<line> <name>(<param types>)`. The line is that of the
  declaration in `~/Code/ref/flex-sdk/modules/asc/src/java`. Inner classes: `<Outer>.java:<line>
  <Inner>.<name>(…)`. Merged forwarding overloads (§5 R3) list the others after a `+`:
  `// java: Context.java:254 error(int,int,String,String,String) + :251-253`.
- A Rust-only helper in a Zone F file (no Java original) is tagged
  `// java: n/a — <why it exists>`. Keep these rare.
- Other markers (DESIGN.md F6): `// QUIRK:` (asc bug reproduced), `// NONDET-IN-JAVA` (Java
  order was JVM-dependent, ours is insertion order), `// JAR:` (the shipped jar differs from the
  source; the jar wins), `// ORDERING: mirrors <Java X.y>; do not reorder` (doc comment on the
  Rust home of an ordering decision, DESIGN.md §2.12).
- Zone F files never name `HashMap`/`HashSet` (std, hashbrown, Fx, AHash). Use
  `asc_abc::idx::LookupMap`/`LookupSet` (lookup only, cannot be iterated),
  `asc_abc::jvm::JavaHashMap`/`JavaHashSet` (iterated, value-hashed keys), or
  `IndexMap`/`IndexSet` + `// NONDET-IN-JAVA` (iterated, identity-hashed keys). Escape hatch,
  with a reason, on the same line: `// lint-asc: allow(hash) <reason>`.

## 3. Case and spelling

- **N1.** Methods, functions, fields, locals, modules: `snake_case` of the Java name, splitting at
  every lower→upper boundary and before the last capital of an acronym run:
  `GetMethodInfo` → `get_method_info`, `addVariableSlot` → `add_variable_slot`,
  `XMLListType` → `xml_list_type`, `getNSKind` → `get_ns_kind`, `isAS3` → `is_as3`.
  Java names that are already `snake_case` (`push_args_first`, `fun_name_stack`) stay as they are.
- **N2.** Emitter opcode helpers keep the Java spelling of the mnemonic, lowercased:
  `Getproperty(ByteList, int)` → `op_getproperty`, `Iftrue` → `op_iftrue`,
  `Dxnslate` → `op_dxnslate`, `ApplyType(ByteList, int)` → `op_apply_type` (§5 R5).
- **N3.** Types: `UpperCamelCase`, Java suffixes dropped where the Rust module already says it:
  `IfStatementNode` → payload `IfStmt`/tag `NodeTag::If` (fixed by WP0b's `ast_kinds!`),
  `ObjectValue` → `ObjectValue` (struct) / `ObjId` (handle), `*Builder` → `BuilderKind::*`.
- **N4.** Constants: `SCREAMING_SNAKE_CASE`, same spelling as Java where Java already uses it
  (`OP_getproperty` → `op::GETPROPERTY` inside `asc_abc::consts::op`, `CONSTANT_Qname` →
  `CONSTANT_QNAME`). Groups of `int` constants that are really an enum (`*_TOKEN`, namespace
  kinds, `IKIND_*`) become a `#[repr(…)]` enum whose discriminants equal the Java values.
- **N5.** Rust keywords:
  - functions get a trailing underscore: `If` → `if_`, `Else` → `else_`, `Return` → `return_`,
    `Break` → `break_`, `Continue` → `continue_`, `LoopBegin` stays `loop_begin`,
    `Super`/`super` → `super_`, `Type` → `type_`, `Use` → `use_`, `Match` → `match_`;
  - fields and locals use raw identifiers, as in DESIGN.md: `ref` → `r#ref`, `type` → `r#type`,
    `in` → `r#in`; a local may instead be renamed (`ty`, `reference`) if the port stays readable.

## 4. Fields, accessors, constructors

- **A1.** Java fields keep their (snake_cased) names: `node.thenactions` → `then_actions`,
  `slot.var_index` → `var_index`. Flag `boolean` fields packed into a `bitflags` type keep the
  Java name as the flag constant (`is_attr` → `NodeFlags::IS_ATTR`).
- **A2.** A Java getter/setter that only reads/writes a field is **not ported as a fn**: use the
  field (`getVarIndex()` → `.var_index`). A Java getter with logic, side effects, or a lookup
  keeps its mechanical name: `getSlot(cx)` → `get_slot`, `GetMethodId` → `get_method_id`. Do not
  drop or add `get_`: the mechanical name is what other agents will search for.
- **A3.** Predicates keep `is_`/`has_`: `isFinal()` → `is_final`.
- **A4.** Constructors: the main one is `new`; arena-allocated objects are created by a fn
  on the owning arena (`Sema::new_object`, `Ast::if_statement` in NodeFactory) that returns the
  id. Further Java constructors get `new_<distinction>` per §5.
- **A5.** Java `toString()` used for output → a named fn (`to_java_string`, or the specific
  `jvm` helper); for debugging only → `impl Display`/`Debug`.

## 5. Overloads

Java chooses an overload by the **static** types and arity of the arguments. Rust has one name
per fn, so every Java overload family becomes one or more Rust fns by these rules, applied in
order:

- **R1. Single declaration** → the plain name.
- **R2. Visitor overloads** `evaluate(Context, XxxNode)` (and `checkFeature`) → one method per
  node type on the pass struct, named after the Java node class without `Node`, snake_cased:
  `IfStatementNode` → `if_statement`, `VariableBindingNode` → `variable_binding`,
  `BinaryClassDefNode` → `binary_class_def`, `ListNode` → `list`, `ProgramNode` → `program`.
  Keyword clashes per N5 (`super_expression` needs none, `ReturnStatementNode` →
  `return_statement`). WP0d's dispatch tables are generated from exactly this rule.
- **R3. Forwarding overloads merge.** When an overload only forwards to another one with
  constant arguments (defaults), port **only the most complete overload** under the plain name;
  callers pass the defaults explicitly (Java `-1`/`null` → `None`, empty `Namespaces` → `&[]`,
  `pos = -1` → `None` or the synthetic position). Examples:
  `Context.error(pos, code[, a1[, a2[, a3]]])` → `error(pos, code, &[args])`;
  `Context.coerce(…)` (5 overloads) → one `coerce(expr, actual, expected, is_explicit, force)`
  (the `TypeValue expected` overloads pass `expected.default_ti`);
  `NodeFactory.xxx(…)` / `xxx(…, int pos)` pairs → one fn with `pos`;
  `Iftrue(ByteList)` → `op_iftrue(offset)` with `0`;
  `StartMethod()` → `start_method("", 0, 0, 0, false, 0)`;
  `GetPackageInfo(name)` → `get_package_info(name, false)`;
  `ReferenceValue.getSlot(cx)` → `get_slot(cx, kind)` with `GET_TOKEN`;
  `getType(cx)` → `get_type(cx, kind)` with `self.kind`; `Builder.Explicit*(…)` without
  `method_id`/`var_id` → the full fn with `None`.
  If the forwarding overload does anything beyond supplying constants (a null check, a
  conversion, a different call), it is **not** forwarding: apply R4–R8.
- **R4. Arity families that are genuinely different** (one or two operand types):
  `_unary`/`_binary`. `Slot.overload(t1, …)`/`overload(t1, t2, …)` → `overload_unary`,
  `overload_binary`; same for `dispatch`, `ObjectValue.addSlotOverload`, `getOverloadIndex`.
- **R5. Emitter levels.** In `ActionBlockEmitter`, the raw writers whose first parameter is
  `ByteList code` become `op_<n2 name>` and live in `emitter::ops`; the high-level emitters (no
  `ByteList` parameter) keep the plain name. `Pop()`/`Pop(ByteList)` → `pop` / `op_pop`,
  `Dup()`/`Dup(ByteList)` → `dup` / `op_dup`, `Kill(int)`/`Kill(ByteList,int)` → `kill` /
  `op_kill`, `DebugLine(int)`/`DebugLine(ByteList,int)` → `debug_line` / `op_debugline`,
  `ApplyType(int)`/`ApplyType(ByteList,int)` → `apply_type` / `op_apply_type`,
  `Throw()`/`Throw(ByteList)` → `throw` / `op_throw`. Two raw writers with one name:
  `Descendants(ByteList,int)` → `op_descendants`, `Descendants(ByteList)` →
  `op_descendants_late`. Static (`ByteCodeFactory`) vs instance overloads of the same encoder
  (`VarInfo`, `InstanceInfo`, `ClassInfo`, `MethodBody`): the static one is the plain
  `var_info`, …; the instance wrapper is merged into it if it only forwards (R3).
- **R6. Property-access triads** (`GetProperty`, `SetProperty`, `DeleteProperty`,
  `GetDescendants`, `DeleteDescendants`, `FindProperty`) by multiname shape:
  - `(String name, Namespaces qualifiers, …)` → plain name (`get_property`): compile-time
    name + namespace set (QName/Multiname);
  - `(String name, boolean is_super, boolean is_attr)` → `_rt_ns` (`get_property_rt_ns`): the
    namespace is on the stack (RTQName);
  - `(boolean is_qualified, …, Namespaces used_def_namespaces)` → `_late` (`get_property_late`):
    the name is on the stack (MultinameL/RTQNameL).
  `LoadGlobal(int var_index, int type_id)` / `LoadGlobal(String)` → `load_global` /
  `load_global_named`; same for `StoreGlobal`. `DefaultXMLNamespace()` /
  `DefaultXMLNamespace(String)` → `default_xml_namespace_late` / `default_xml_namespace`.
- **R7. One namespace vs a namespace set.** Builder and ObjectValue overloads that take an
  `ObjectValue ns` next to ones taking `Namespaces` are *not* merged when their bodies call
  different code (`defineName` vs `defineNames`): the `Namespaces` one is the plain name with
  `nss: &[NsId]` (DESIGN.md §2.5), the single-namespace one gets `_single_ns`
  (`explicit_var_single_ns`, `explicit_get_single_ns`, `explicit_set_single_ns`,
  `explicit_call_single_ns`, `implicit_var` has only the single form → plain).
  Likewise `Names.get(name, ns, type) -> int` → `get`, `Names.get(name, type) -> Qualifiers` →
  `get_qualifiers`; `Names.containsKey(name, type)` → `contains_key`,
  `containsKey(name, ns, type)` → `contains_key_in_ns`; `Names.find(name, ty)` → `find`,
  `find(name, ns, type, enter)` → `find_in_ns`.
- **R8. Overloads chosen by the static AST node type** (NodeFactory and friends take
  `IdentifierNode` vs `Node`, `GetExpressionNode` vs `Node`, …). In Rust both are `NodeId`, so
  the **caller** must pick: the `Node` (most general) overload is the plain name, the one for the
  subtype gets `_from_<subtype>`: `getExpression(IdentifierNode…)` → `get_expression_from_ident`,
  `setExpression(GetExpressionNode…)` → `set_expression_from_get`,
  `identifier(IdentifierNode, int)` → `identifier_from_ident`, `packageName(PackageIdentifiersNode…)`
  → `package_name_from_ids` (the `LiteralStringNode` one is plain `package_name`),
  `statementList(StatementListNode, StatementListNode)` → `statement_list_concat`,
  `literalNumber(int, …)` → `literal_number_int` (the `String` one is plain),
  `literalString(String, boolean intern)` → `literal_string_interned`,
  `identifier(String, boolean intern, int)` → `identifier_interned`,
  `parameter(kind, id, type, Node init, …)` → plain `parameter` (`init: Option<NodeId>`; the
  no-`init` overload forwards with `null`), `addMetadata(Slot)` / `addMetadata(ArrayList)` →
  `add_metadata_for_slot` / `add_metadata`. **When porting a call site, check the Java static
  type of the argument**, not the runtime type: Java picks the overload at compile time.
- **R9. Otherwise**: suffix by the distinguishing parameter, `_<param name>` in Java's
  snake_case (`Context.scope()` / `scope(int n)` → `scope` / `scope_at`,
  `getNamespace(name)` / `getNamespace(name, kind)` → R3 if forwarding, else
  `get_namespace_kind`). Add the decision to §6 before C0.

## 6. Decided overload families

Keep this table sorted by Java class. "R3" means merged into the plain name.

| Java | Rust |
|---|---|
| `ActionBlockEmitter.GetProperty/SetProperty/DeleteProperty/GetDescendants/DeleteDescendants/FindProperty` | R6: `x`, `x_rt_ns`, `x_late` |
| `ActionBlockEmitter.<Op>(ByteList, …)` | R5: `op_<op>` |
| `ActionBlockEmitter.Descendants(ByteList)` | `op_descendants_late` |
| `ActionBlockEmitter.If<cond>(ByteList[, int offset])` | R3: `op_if<cond>(offset)` |
| `ActionBlockEmitter.LoadGlobal/StoreGlobal(String)` | `load_global_named` / `store_global_named` |
| `ActionBlockEmitter.DefaultXMLNamespace()` / `(String)` | `default_xml_namespace_late` / `default_xml_namespace` |
| `ActionBlockEmitter.addMetadata(Slot)` / `(ArrayList<MetaData>)` | `add_metadata_for_slot` / `add_metadata` |
| `ActionBlockEmitter.StartMethod()`, `GetPackageInfo(String)` | R3 |
| `ActionBlockEmitter.addNamespace(ObjectValue)` / `(ObjectValue, int)` | R3: `add_namespace(cx, ns, -1)` (WP0d) |
| `ActionBlockEmitter.<Op>(ByteList, …)` spelling | the Java name lowercased (`Convert_s` → `op_convert_s`, `Deletedescendants` → `op_deletedescendants`, `finddef` → `op_finddef`), except `ApplyType` → `op_apply_type` (§5 R5); the `ByteList code` parameter is dropped (always `ab.code`) (WP0d) |
| `ActionBlockEmitter.<init>` (3 constructors) | one `AbcEmitter::new(cx, scriptname, emit_debug_info, emit_code_hints)` (R3; listing arguments dropped) (WP0d) |
| `ActionBlockEmitter.getValueOfNumberLiteral/getDoubleValueOrInt/unHex` | moved to `asc_sema::numeric::{get_value_of_number_literal, get_double_value_or_int, un_hex}` (DESIGN §0.6) (WP0d) |
| `ActionBlockEmitter.ActionBlock.add*Constant(ByteList)`, `addBody` | `Pool::add` on the typed pool (`ab.pools.utf8.add(…)`, `ab.bodies.add(…)`) (WP0d) |
| `Builder.Explicit{Var,Get,Set,Call}(…, ObjectValue ns, …)` | R7: `explicit_*_single_ns`; R3 for the id-less forms |
| `ByteCodeFactory.Constant*(…)` without `ByteList bytes` | R3 (allocating wrapper of the `bytes` form) |
| `ByteCodeFactory.allocBytes()` / `(int)` | not ported (`Vec::with_capacity`) |
| `ByteCodeFactory.Constant{,Private,Package,Internal,Protected,StaticProtected}Namespace(int)` | `NsKey::encode` (WP0d) |
| `ByteCodeFactory.Constant{QualifiedName,Multiname,MultinameLate,RuntimeQualifiedName,RuntimeQualifiedLate,TypeName}` | `MnKey::encode` (WP0d) |
| `ByteCodeFactory` encoders `Xxx(ByteList bytes, …)` | free fns `xxx(out: &mut Vec<u8>, …)` returning `()` (WP0d) |
| `Context.error/coerce` | R3 |
| `Context.localizedError/localizedWarning(pos, …)` / `(filename, pos, …)` / `(filename, ln, col, …)` | `localized_error` / `localized_error_file` / `localized_error_at` (same for warnings) (WP0c, C0) |
| `Context.isNamespace(String)` / `(ObjectValue)` | `is_namespace` / `is_namespace_obj` (WP0c, C0) |
| `Context.scope()` / `scope(int)` | `scope` / `scope_at` |
| `MetaData.getValue(String)` / `(int)` | `get_value` / `get_value_at` (WP0c, C0) |
| `NodeFactory.literalString(String, int, boolean)`, `box(…)`, `startPackage` short form | `literal_string_quoted`, `box_`, merged into `start_package` (caller passes the position) (WP0b, C0) |
| `Decoder.<Section>.decode(int, Visitor)` / `decode(int, int pass, Visitor)` | R3 (`pass` as a parameter) |
| `Encoder.ByteArrayPool2/BytecodeBuffer2/BytecodeBuffer3` | structs `buffer::{ByteArrayPool2, BytecodeBuffer2, BytecodeBuffer3}`; `BytecodeBuffer3.updateOffset(long)` / `(long, long, long)` → `update_offset` / `update_offset_range` (WP0d) |
| `BytecodeBuffer.readU8()/readU8(int)`, `readU32()/readU32(int)`, `writeU8(int)/writeU8(int,int)`, `writeS24(int)/writeS24(int,int)` | `x` / `x_at` (WP0d) |
| `Evaluator.evaluate(Context, XxxNode)` callers: `node.evaluate(cx, this)` | `self.eval(cx, node)` (checkFeature + overload choice); a direct Java `evaluate(cx, (XxxNode) n)` is a direct call of the arm `self.xxx(cx, n)` (WP0d) |
| `FlowGraphEmitter` interface declarations | not ported (the class methods are the port) |
| `FlowGraphEmitter.GetBlock()` / `getBlock()` | `get_block_index` (→ `i32`) / `get_block` (→ `BlockId`) (WP0d) |
| `FlowGraphEmitter.AddStmtToBlock(String)` | `add_stmt_to_block()` (the text only fed `show_blocks`) (WP0d) |
| `Names.get/containsKey/find` | R7: `get`/`get_qualifiers`, `contains_key`/`contains_key_in_ns`, `find`/`find_in_ns` |
| `NodeFactory.*(…)` / `*(…, int pos)` | R3 (one fn with `pos`) |
| `NodeFactory` subtype overloads | R8 (`_from_ident`, `_from_get`, `_from_ids`, `_concat`, `_int`, `_interned`) |
| `ObjectValue.addSlotOverload/getOverloadIndex`, `Slot.overload/dispatch` | R4: `_unary` / `_binary` |
| `ObjectValue.get(cx, name, qualifier)` / private `get(name, qualifier, type)` | `get` / `get_index` (the private one returns the `int` slot index; confirmed at C0) |
| `ObjectValue`/`ReferenceValue` constructors with one qualifier namespace | `_single_ns` (WP0c, C0) |
| `ReferenceValue.getSlot/getType/getScopeIndex` | R3 |
| `ReferenceValue.bindToSlot(cx, obj, q)` / `(cx, name, obj, q)` | R3: `bind_to_slot(cx, r, name, obj, q)` (the 3-argument form forwards `this.name`; confirmed at C0) |
| `Slot.addMetadata(MetaDataNode)` / `(MetaData)` | `add_metadata_node` / `add_metadata` |
| `ConstantEvaluator.PreprocessDefinitionTypeInfo(Context, ProgramNode)` / other node overloads; `checkClassInterfaceMethods`/`checkInterfaceInterfaceMethods(…, ObjectValue)` / `(…, TypeValue)` | `preprocess_definition_type_info` / `preprocess_definition_type_info_<node>` (R9; the two `ObjectList` overloads merge into `_list` by R3); plain name / `_cframe` (G1, C2) |
| `TypeInfo.*` methods | free fns `ti_*`; `getName()` / `getName(Context)` → `ti_get_name` / `ti_get_name_cx`, **not** merged (whichever runs first fixes the cached name) (WP0c, C0) |

## 7. Statics, globals, singletons

Java statics become fields (DESIGN.md §2.10). The owner of the receiving struct (WP0c for
`Builtins`/`Statics`, WP0d for `Options`) fixes the field name once, snake_cased per N1 and
shortened only where DESIGN.md already does (`ObjectValue.undefinedValue` → `sema.b.undefined`,
`ContextStatics.useVerboseErrors`/`useSanityStyleErrors` → `diags.style.verbose`/`.sanity`, the error count → `diags.error_count()`, see `asc_syntax::diag`). Well-known type accessors keep
their names: `cx.booleanType()` → `cx.boolean_type()`.
