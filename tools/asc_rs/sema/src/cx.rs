// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of Context.java
//!
//! [`Cx`] is Java's `Context`: a split-borrow view of the [`Session`] for
//! one current file (DESIGN.md §2.6). Passes take `cx: &mut Cx` and keep
//! their own state in `&mut self`. Every `Context` method is here under its
//! NAMING.md name; the well-known-type accessors (`cx.booleanType()` →
//! [`Cx::boolean_type`]) create their object on first call, as Java does,
//! because creation allocates slot and disp ids (see `crate::builtins`).
//!
//! Positions: Java `int pos`, with `-1` for "no position", is `u32` here
//! with [`NO_POS`] (`u32::MAX`, also the AST's synthetic position) for `-1`.
//! The `localized*` sinks clamp it to `0`, as Java does.
//!
//! Owners of the bodies: WP D3 (scopes, `coerce`, def types, namespaces,
//! unresolved namespaces), D2 (lazy builtins), WP0e/diag (error text).
//!
//! [`Session`]: crate::session::Session

use crate::diag::{DiagContext, Diagnostic, Diagnostics, ErrorCode};
use crate::flow::bitset::BitSet;
use crate::idx::{
    Atom, BlockId, FileId, IndexVec, Interner, NodeId, ObjId, RefId, TypeInfoId, UnitId,
};
use crate::namespace::{NsId, NsKind};
use crate::session::{FileState, Options, Sema};
use crate::types::TypeId;
use crate::value::QName;
use asc_syntax::ast::Ast;

/// Java `pos = -1`.
pub const NO_POS: u32 = u32::MAX;

/// `Context.NS_INTERNAL_SUFFIX`
pub const NS_INTERNAL_SUFFIX: &str = "$internal";
/// `Context.NS_PRIVATE_SUFFIX`
pub const NS_PRIVATE_SUFFIX: &str = "$private";
/// `Context.NS_PROTECTED_SUFFIX`
pub const NS_PROTECTED_SUFFIX: &str = "$protected";
/// `Context.NS_STATIC_PROTECTED_SUFFIX`
pub const NS_STATIC_PROTECTED_SUFFIX: &str = "$staticprotected";
/// `Context.MIN_API_MARK` (first `-apiversioning` mark, U+E000)
pub const MIN_API_MARK: u32 = 0xE000;
/// `Context.MAX_API_MARK` (U+F8FF)
pub const MAX_API_MARK: u32 = 0xF8FF;

/// Java `Context`: the session seen from one file.
pub struct Cx<'s> {
    pub ast: &'s mut Ast,
    pub sema: &'s mut Sema,
    pub atoms: &'s mut Interner,
    pub diags: &'s mut Diagnostics,
    pub files: &'s mut IndexVec<FileId, FileState>,
    pub opts: &'s Options,
    /// The current file (`switchToContext` changes it, see [`Cx::with_file`]).
    pub file: FileId,
}

impl Cx<'_> {
    // ---- identity and files ----

    /// The current file's state.
    // java: n/a — the per-file fields of `this`
    pub fn fs(&self) -> &FileState {
        &self.files[self.file]
    }

    /// The current file's state, mutably.
    // java: n/a — the per-file fields of `this`
    pub fn fs_mut(&mut self) -> &mut FileState {
        &mut self.files[self.file]
    }

    /// `contextId`: Java numbers contexts with a static counter and
    /// `makeCopyOf` keeps the id; the file id plays that role.
    // java: Context.java:147 getId()
    pub fn get_id(&self) -> FileId {
        self.file
    }

    /// `switchToContext(other)` … `switchToContext(saved)`: run `k` with
    /// `f` as the current file (include files). Java also merges the
    /// include's unresolved namespaces into the outer context and shares
    /// `def_types`.
    // java: Context.java:153 switchToContext(Context)
    pub fn with_file<R>(&mut self, f: FileId, k: impl FnOnce(&mut Cx) -> R) -> R {
        let _ = (f, k);
        asc_abc::unported_panic!("Context.java:153 switchToContext(Context)")
    }

    /// `statics.nodeFactory.init(compound_names)`.
    // java: Context.java:185 setCompoundNames(ObjectList<String>)
    pub fn set_compound_names(&mut self, compound_names: Vec<Atom>) {
        let _ = compound_names;
        asc_abc::unported_panic!("Context.java:185 setCompoundNames(ObjectList<String>)")
    }

    /// `base + "$" + ticket_count++`, interned. Java passes a second
    /// `Context` whose statics are the same; it is `self`.
    // java: Context.java:190 getUniqueNamespaceName(String, Context)
    pub fn get_unique_namespace_name(&mut self, base: &str) -> Atom {
        let _ = base;
        asc_abc::unported_panic!("Context.java:190 getUniqueNamespaceName(String, Context)")
    }

    // java: Context.java:196 getFileInternalNamespaceName()
    pub fn get_file_internal_namespace_name(&mut self) -> Atom {
        asc_abc::unported_panic!("Context.java:196 getFileInternalNamespaceName()")
    }

    // ---- diagnostics ----

    /// The English message template for `error`.
    // java: Context.java:205 errorString(int)
    pub fn error_string(&self, error: ErrorCode) -> &'static str {
        error.message()
    }

    /// `"[Compiler] Error #N: "` (with `diags.style.verbose`) + the template.
    // java: Context.java:246 shellErrorString(int)
    pub fn shell_error_string(&self, err_code: ErrorCode) -> String {
        crate::diag::shell_error_string(err_code, self.diags.style)
    }

    /// `error(pos, code[, arg1[, arg2[, arg3]]])` (R3): at most three
    /// arguments, missing ones are `""`. The line/column are resolved by the
    /// driver (`Diagnostics::resolve_locations`), not at report time.
    // java: Context.java:254 error(int,int,String,String,String) + :251-253
    pub fn error(&mut self, pos: u32, code: ErrorCode, args: &[&str]) {
        let pos = (pos != NO_POS).then_some(pos);
        let d = Diagnostic::error(Some(self.file), pos, code, args, self.diags.style);
        self.report(d);
    }

    /// An already-formatted error at `pos` of the current file; `code = -1`
    /// means "logged from elsewhere".
    // java: Context.java:289 localizedError(int, String, int) + :284
    pub fn localized_error(&mut self, pos: u32, msg: &str, code: i32) {
        let _ = (pos, msg, code);
        asc_abc::unported_panic!("Context.java:289 localizedError(int, String, int)")
    }

    // java: Context.java:307 localizedWarning(int, String, int) + :302
    pub fn localized_warning(&mut self, pos: u32, msg: &str, code: i32) {
        let _ = (pos, msg, code);
        asc_abc::unported_panic!("Context.java:307 localizedWarning(int, String, int)")
    }

    /// As [`Cx::localized_error`] with an explicit file name (line and column
    /// still come from the current input).
    // java: Context.java:325 localizedError(String, int, String, int) + :320
    pub fn localized_error_file(&mut self, filename: &str, pos: u32, msg: &str, code: i32) {
        let _ = (filename, pos, msg, code);
        asc_abc::unported_panic!("Context.java:325 localizedError(String, int, String, int)")
    }

    // java: Context.java:338 localizedWarning(String, int, String, int)
    pub fn localized_warning_file(&mut self, filename: &str, pos: u32, msg: &str, code: i32) {
        let _ = (filename, pos, msg, code);
        asc_abc::unported_panic!("Context.java:338 localizedWarning(String, int, String, int)")
    }

    /// The sink: records the diagnostic and bumps `statics.errCount`.
    // java: Context.java:492 localizedError(String, int, int, String, String, int) + :486
    pub fn localized_error_at(
        &mut self,
        filename: &str,
        ln: i32,
        col: i32,
        msg: &str,
        source: &str,
        code: i32,
    ) {
        let _ = (filename, ln, col, msg, source, code);
        asc_abc::unported_panic!(
            "Context.java:492 localizedError(String, int, int, String, String, int)"
        )
    }

    /// The warning sink (does not count as an error).
    // java: Context.java:510 localizedWarning(String, int, int, String, String, int)
    pub fn localized_warning_at(
        &mut self,
        filename: &str,
        ln: i32,
        col: i32,
        msg: &str,
        source: &str,
        code: i32,
    ) {
        let _ = (filename, ln, col, msg, source, code);
        asc_abc::unported_panic!(
            "Context.java:510 localizedWarning(String, int, int, String, String, int)"
        )
    }

    /// 1-based line of `pos` in the current input, or `-1` without input.
    // java: Context.java:442 getInputLine(int)
    pub fn get_input_line(&self, pos: u32) -> i32 {
        let _ = pos;
        asc_abc::unported_panic!("Context.java:442 getInputLine(int)")
    }

    // java: Context.java:452 getInputCol(int)
    pub fn get_input_col(&self, pos: u32) -> i32 {
        let _ = pos;
        asc_abc::unported_panic!("Context.java:452 getInputCol(int)")
    }

    // java: Context.java:462 getErrorLineText(int)
    pub fn get_error_line_text(&self, pos: u32) -> String {
        let _ = pos;
        asc_abc::unported_panic!("Context.java:462 getErrorLineText(int)")
    }

    // java: Context.java:472 getErrorOrigin()
    pub fn get_error_origin(&self) -> Atom {
        self.fs().origin
    }

    // java: Context.java:477 getQualifiedErrorOrigin()
    pub fn get_qualified_error_origin(&self) -> String {
        asc_abc::unported_panic!("Context.java:477 getQualifiedErrorOrigin()")
    }

    /// `internalError(msg)` passes `-1` (R3).
    // java: Context.java:527 internalError(int, String) + :534
    pub fn internal_error(&mut self, pos: u32, msg: &str) {
        let pos = (pos != NO_POS).then_some(pos);
        let d = Diagnostic::internal(Some(self.file), pos, msg);
        self.report(d);
    }

    // java: Context.java:798 errorCount()
    pub fn error_count(&self) -> u32 {
        self.diags.error_count()
    }

    // java: Context.java:1669 setOrigin(String)
    pub fn set_origin(&mut self, origin: &str) {
        let a = self.atoms.intern(origin);
        self.fs_mut().origin = a;
    }

    // java: Context.java:1673 setQualifiedOrigin(String)
    pub fn set_qualified_origin(&mut self, qualified_origin: String) {
        self.fs_mut().qualified_origin = qualified_origin;
    }

    // ---- def types (data flow) ----

    // java: Context.java:551 setDefType(BitSet, TypeInfo)
    pub fn set_def_type(&mut self, def: Option<&BitSet>, ty: TypeInfoId) {
        let _ = (def, ty);
        asc_abc::unported_panic!("Context.java:551 setDefType(BitSet, TypeInfo)")
    }

    /// The combined type of all reaching definitions.
    // java: Context.java:593 getDefType(BitSet)
    pub fn get_def_type(&mut self, def: Option<&BitSet>) -> TypeInfoId {
        let _ = def;
        asc_abc::unported_panic!("Context.java:593 getDefType(BitSet)")
    }

    /// Wrap `expr` in a coercion to `expected` where needed; returns the
    /// (possibly new) node. `actual` is Java's one-element `TypeInfo[]`
    /// in/out parameter. The `TypeValue expected` overloads pass
    /// `expected.getDefaultTypeInfo()`, the shorter ones `false` (R3).
    // java: Context.java:670 coerce(Node,TypeInfo[],TypeInfo,boolean,boolean) + :650-668
    pub fn coerce(
        &mut self,
        expr: NodeId,
        actual: &mut Option<TypeInfoId>,
        expected: Option<TypeInfoId>,
        is_explicit: bool,
        force: bool,
    ) -> NodeId {
        let _ = (expr, actual, expected, is_explicit, force);
        asc_abc::unported_panic!(
            "Context.java:670 coerce(Node,TypeInfo[],TypeInfo,boolean,boolean)"
        )
    }

    // ---- scopes ----

    /// Pushes `cframe`'s base classes (outermost first), then `cframe`.
    // java: Context.java:803 pushStaticClassScopesHelper(TypeValue)
    pub fn push_static_class_scopes_helper(&mut self, cframe: TypeId) {
        let _ = cframe;
        asc_abc::unported_panic!("Context.java:803 pushStaticClassScopesHelper(TypeValue)")
    }

    /// Pushes `node.cframe` and its base classes, outermost first.
    // java: Context.java:812 pushStaticClassScopes(ClassDefinitionNode)
    pub fn push_static_class_scopes(&mut self, node: NodeId) {
        let _ = node;
        asc_abc::unported_panic!("Context.java:812 pushStaticClassScopes(ClassDefinitionNode)")
    }

    // java: Context.java:817 popStaticClassScopes(ClassDefinitionNode)
    pub fn pop_static_class_scopes(&mut self, node: NodeId) {
        let _ = node;
        asc_abc::unported_panic!("Context.java:817 popStaticClassScopes(ClassDefinitionNode)")
    }

    /// The first push also sets `statics.global`.
    // java: Context.java:827 pushScope(ObjectValue)
    pub fn push_scope(&mut self, scope: ObjId) {
        let statics = &mut self.sema.statics;
        if statics.scopes.is_empty() {
            statics.global = Some(scope);
        }
        statics.scopes.push(scope);
    }

    /// The last pop also clears `statics.global`.
    // java: Context.java:836 popScope()
    pub fn pop_scope(&mut self) {
        let statics = &mut self.sema.statics;
        statics.scopes.pop();
        if statics.scopes.is_empty() {
            statics.global = None;
        }
    }

    // java: Context.java:845 getScopes()
    pub fn get_scopes(&self) -> &[ObjId] {
        &self.sema.statics.scopes
    }

    // java: Context.java:850 swapScopeChain(ObjectList<ObjectValue>)
    pub fn swap_scope_chain(&mut self, new_scopes: Vec<ObjId>) -> Vec<ObjId> {
        std::mem::replace(&mut self.sema.statics.scopes, new_scopes)
    }

    /// The innermost scope, or `statics.global` (Java's "graceful failure"
    /// path, which is `null` exactly when the chain is empty: an ICE here).
    // java: Context.java:857 scope()
    pub fn scope(&self) -> ObjId {
        let statics = &self.sema.statics;
        statics
            .scopes
            .last()
            .copied()
            .or(statics.global)
            .expect("asc: scope() on an empty scope chain")
    }

    // java: Context.java:869 getScopeDepth()
    pub fn get_scope_depth(&self) -> usize {
        self.sema.statics.scopes.len()
    }

    /// Scope `n`, or `statics.global` when out of range.
    // java: Context.java:874 scope(int)
    pub fn scope_at(&self, n: i32) -> ObjId {
        let statics = &self.sema.statics;
        usize::try_from(n)
            .ok()
            .and_then(|n| statics.scopes.get(n).copied())
            .or(statics.global)
            .expect("asc: scope(n) on an empty scope chain")
    }

    // java: Context.java:886 globalScope()
    pub fn global_scope(&self) -> Option<ObjId> {
        self.sema.statics.global
    }

    /// `statics.globalPrototype` (`GlobalBuilder.useStaticBuiltins` is `true`).
    // java: Context.java:891 builtinScope()
    pub fn builtin_scope(&self) -> Option<ObjId> {
        self.sema.statics.global_prototype
    }

    // ---- statics plumbing ----

    // java: Context.java:899 setEmitter(Emitter)
    pub fn set_emitter(&mut self, unit: UnitId) {
        self.sema.statics.emitter = Some(unit);
    }

    /// The current emit unit (Java returns `null` before `setEmitter`; that
    /// would be an NPE in `Builder.Method`).
    // java: Context.java:904 getEmitter()
    pub fn get_emitter(&self) -> UnitId {
        self.sema
            .statics
            .emitter
            .expect("asc: getEmitter() before setEmitter()")
    }

    // java: Context.java:909 setPath(String)
    pub fn set_path(&mut self, pathspec: String) {
        self.sema.statics.pathspec = Some(pathspec);
    }

    // java: Context.java:914 path()
    pub fn path(&self) -> Option<&str> {
        self.sema.statics.pathspec.as_deref()
    }

    // java: Context.java:919 setScriptName(String)
    pub fn set_script_name(&mut self, scriptname: String) {
        self.sema.statics.scriptname = Some(scriptname);
    }

    // java: Context.java:924 scriptName()
    pub fn script_name(&self) -> Option<&str> {
        self.sema.statics.scriptname.as_deref()
    }

    /// A new flow-graph block (`new Block()`).
    // java: Context.java:1006 newBlock()
    pub fn new_block(&mut self) -> BlockId {
        self.sema.blocks.push(crate::flow::graph::Block::new())
    }

    // ---- well-known namespaces and types (lazy, see crate::builtins) ----

    // java: Context.java:1011 publicNamespace()
    pub fn public_namespace(&mut self) -> NsId {
        if let Some(ns) = self.sema.b.public_namespace {
            return ns;
        }
        asc_abc::unported_panic!("Context.java:1011 publicNamespace()")
    }

    // java: Context.java:1020 AS3Namespace()
    pub fn as3_namespace(&mut self) -> NsId {
        if let Some(ns) = self.sema.b.as3_namespace {
            return ns;
        }
        asc_abc::unported_panic!("Context.java:1020 AS3Namespace()")
    }

    // java: Context.java:1029 anyNamespace()
    pub fn any_namespace(&mut self) -> NsId {
        if let Some(ns) = self.sema.b.any_namespace {
            return ns;
        }
        asc_abc::unported_panic!("Context.java:1029 anyNamespace()")
    }

    // java: Context.java:1038 noType()
    pub fn no_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.no_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1038 noType()")
    }

    // java: Context.java:1054 objectType()
    pub fn object_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.object_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1054 objectType()")
    }

    // java: Context.java:1069 arrayType()
    pub fn array_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.array_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1069 arrayType()")
    }

    // java: Context.java:1084 voidType()
    pub fn void_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.void_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1084 voidType()")
    }

    // java: Context.java:1100 nullType()
    pub fn null_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.null_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1100 nullType()")
    }

    // java: Context.java:1116 booleanType()
    pub fn boolean_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.boolean_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1116 booleanType()")
    }

    // java: Context.java:1131 stringType()
    pub fn string_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.string_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1131 stringType()")
    }

    // java: Context.java:1146 typeType()
    pub fn type_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.type_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1146 typeType()")
    }

    // java: Context.java:1161 functionType()
    pub fn function_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.function_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1161 functionType()")
    }

    // java: Context.java:1176 intType()
    pub fn int_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.int_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1176 intType()")
    }

    // java: Context.java:1191 uintType()
    pub fn uint_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.uint_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1191 uintType()")
    }

    // java: Context.java:1206 numberType()
    pub fn number_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.number_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1206 numberType()")
    }

    // java: Context.java:1222 doubleType()
    pub fn double_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.double_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1222 doubleType()")
    }

    /// Only created with `es4_numerics` (Java returns `null` otherwise).
    // java: Context.java:1240 decimalType()
    pub fn decimal_type(&mut self) -> Option<TypeId> {
        if let Some(t) = self.sema.b.decimal_type {
            return Some(t);
        }
        asc_abc::unported_panic!("Context.java:1240 decimalType()")
    }

    // java: Context.java:1256 xmlType()
    pub fn xml_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.xml_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1256 xmlType()")
    }

    // java: Context.java:1271 regExpType()
    pub fn reg_exp_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.reg_exp_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1271 regExpType()")
    }

    // java: Context.java:1286 xmlListType()
    pub fn xml_list_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.xml_list_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1286 xmlListType()")
    }

    // java: Context.java:1301 vectorType()
    pub fn vector_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.vector_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1301 vectorType()")
    }

    // java: Context.java:1317 vectorObjType()
    pub fn vector_obj_type(&mut self) -> TypeId {
        if let Some(t) = self.sema.b.vector_obj_type {
            return t;
        }
        asc_abc::unported_panic!("Context.java:1317 vectorObjType()")
    }

    // java: Context.java:1372 booleanTrue()
    pub fn boolean_true(&mut self) -> ObjId {
        if let Some(o) = self.sema.b.boolean_true {
            return o;
        }
        asc_abc::unported_panic!("Context.java:1372 booleanTrue()")
    }

    // java: Context.java:1381 booleanFalse()
    pub fn boolean_false(&mut self) -> ObjId {
        if let Some(o) = self.sema.b.boolean_false {
            return o;
        }
        asc_abc::unported_panic!("Context.java:1381 booleanFalse()")
    }

    // ---- builtin / user-defined type tables ----

    // java: Context.java:1333 isBuiltin(String)
    pub fn is_builtin(&self, name: Atom) -> bool {
        self.sema.statics.builtins.contains_key(&name)
    }

    // java: Context.java:1338 builtin(String)
    pub fn builtin(&self, name: Atom) -> Option<TypeId> {
        self.sema.statics.builtins.get(&name).copied()
    }

    // java: Context.java:1343 userDefined(String)
    pub fn user_defined(&self, name: Atom) -> Option<TypeId> {
        self.sema.statics.user_defined.get(&name).copied()
    }

    // java: Context.java:1356 setUserDefined(String, TypeValue)
    pub fn set_user_defined(&mut self, name: Atom, value: TypeId) {
        self.sema.statics.user_defined.insert(name, value);
    }

    // java: Context.java:1367 removeUserDefined(String)
    pub fn remove_user_defined(&mut self, name: Atom) -> Option<TypeId> {
        self.sema.statics.user_defined.remove(&name)
    }

    // ---- namespaces ----

    /// The namespace object for `(name, kind)`, created on first request
    /// (the API-version mark is stripped from `name` first). `getNamespace(
    /// name)` passes `NS_PUBLIC` (R3); the body is `ContextStatics.
    /// getNamespace`.
    // java: Context.java:1416 getNamespace(String, byte) + :1411 + ContextStatics.java:386
    pub fn get_namespace(&mut self, name: Atom, ns_kind: NsKind) -> NsId {
        let _ = (name, ns_kind);
        asc_abc::unported_panic!("ContextStatics.java:386 getNamespace(String, byte)")
    }

    /// Same as `get_namespace(name, Public)`.
    // java: Context.java:1421 getOpaqueNamespace(String)
    pub fn get_opaque_namespace(&mut self, name: Atom) -> NsId {
        self.get_namespace(name, NsKind::Public)
    }

    // java: Context.java:1427 isValidImport(String)
    pub fn is_valid_import(&self, name: Atom) -> bool {
        self.sema.statics.valid_imports.contains(&name)
    }

    // java: Context.java:1432 addValidImport(String)
    pub fn add_valid_import(&mut self, name: Atom) {
        self.sema.statics.valid_imports.insert(name);
    }

    /// `statics.namespaces.containsKey(ns_name)`.
    // java: Context.java:1491 isNamespace(String)
    pub fn is_namespace(&self, ns_name: Atom) -> bool {
        self.sema.statics.namespaces.contains_key(&ns_name)
    }

    /// Is `obj` one of the namespace objects in the kind-specific tables?
    // java: Context.java:1496 isNamespace(ObjectValue)
    pub fn is_namespace_obj(&self, obj: Option<ObjId>) -> bool {
        let _ = obj;
        asc_abc::unported_panic!("Context.java:1496 isNamespace(ObjectValue)")
    }

    /// An `UnresolvedNamespace` for `r` (reused when an equal one is queued),
    /// queued with a copy of the scope chain. `cx_file` is the Java `cx`
    /// argument whose copy the namespace keeps for error reporting.
    // java: Context.java:1521 getUnresolvedNamespace(Context, Node, ReferenceValue)
    pub fn get_unresolved_namespace(&mut self, cx_file: FileId, node: NodeId, r: RefId) -> NsId {
        let _ = (cx_file, node, r);
        asc_abc::unported_panic!(
            "Context.java:1521 getUnresolvedNamespace(Context, Node, ReferenceValue)"
        )
    }

    // java: Context.java:1557 processUnresolvedNamespaces()
    pub fn process_unresolved_namespaces(&mut self) {
        asc_abc::unported_panic!("Context.java:1557 processUnresolvedNamespaces()")
    }

    /// `region/ns1|ns2:name/get` style debug names (`namespace_ids` in
    /// Java order, visited last to first).
    // java: Context.java:1610 debugName(String, String, ObjectList<String>, int)
    pub fn debug_name(
        &self,
        region_part: &str,
        name: &str,
        namespace_ids: Option<&[Atom]>,
        kind: i32,
    ) -> String {
        let _ = (region_part, name, namespace_ids, kind);
        asc_abc::unported_panic!(
            "Context.java:1610 debugName(String, String, ObjectList<String>, int)"
        )
    }

    // java: Context.java:1648 computeQualifiedName(String, String, ObjectValue, int)
    pub fn compute_qualified_name(
        &mut self,
        region_part: &str,
        name: Atom,
        qualifier: ObjId,
        kind: i32,
    ) -> QName {
        let _ = (region_part, name, qualifier, kind);
        asc_abc::unported_panic!(
            "Context.java:1648 computeQualifiedName(String, String, ObjectValue, int)"
        )
    }

    /// `config namespace NS;` + `NS const name=value;` source for the
    /// `-define`s, or `None` without config vars.
    // java: Context.java:1677 getConfigVarCode()
    pub fn get_config_var_code(&self) -> Option<String> {
        asc_abc::unported_panic!("Context.java:1677 getConfigVarCode()")
    }

    // ---- language level ----

    // java: Context.java:1441 useStaticSemantics()
    pub fn use_static_semantics(&self) -> bool {
        self.sema.statics.use_static_semantics
    }

    // java: Context.java:1446 checkVersion()
    pub fn check_version(&self) -> bool {
        self.sema.statics.check_version
    }

    // java: Context.java:1451 pushVersion(int)
    pub fn push_version(&mut self, v: i32) {
        if self.check_version() {
            self.sema.statics.versions.push(v);
        }
    }

    /// Pops with `check_version` (an empty stack is a Java exception: ICE).
    // java: Context.java:1459 popVersion()
    pub fn pop_version(&mut self) -> i32 {
        if self.check_version() {
            return self
                .sema
                .statics
                .versions
                .pop()
                .expect("asc: popVersion on an empty version stack");
        }
        0
    }

    // java: Context.java:1469 version()
    pub fn version(&self) -> i32 {
        self.sema.statics.versions.last().copied().unwrap_or(0)
    }

    /// `statics.dialect == n` (9 = ES3, 10 = AS3).
    // java: Context.java:1477 dialect(int)
    pub fn dialect(&self, n: i32) -> bool {
        self.sema.statics.dialect == n
    }

    // java: Context.java:1486 abcVersion(int)
    pub fn abc_version(&self, n: i32) -> bool {
        self.sema.statics.abc_version >= n
    }
}

/// The API version encoded in the last character of `uri` (U+E000..U+F8FF),
/// or `-1`.
// java: Context.java:1393 getVersion(String)
pub fn get_version(atoms: &Interner, uri: Atom) -> i32 {
    let _ = (atoms, uri);
    asc_abc::unported_panic!("Context.java:1393 getVersion(String)")
}

/// `uri` without its API version mark, interned.
// java: Context.java:1402 stripVersion(String)
pub fn strip_version(atoms: &mut Interner, uri: Atom) -> Atom {
    let _ = (atoms, uri);
    asc_abc::unported_panic!("Context.java:1402 stripVersion(String)")
}

/// Lets passes use `unported!(cx, …)` / `ice!(cx, …)` (WP0e).
impl DiagContext for Cx<'_> {
    // java: Context.java:492 localizedError(String, int, int, String, String, int) (the sink)
    fn report(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    // java: n/a — the current Context's file
    fn diag_file(&self) -> Option<FileId> {
        Some(self.file)
    }

    // java: n/a — `node.pos()`
    fn node_pos(&self, node: NodeId) -> Option<u32> {
        Some(self.ast[node].pos)
    }
}

// Not ported (Zone I or dead): `makeCopyOf` (a `FileId` is the copy),
// `localizedError2/localizedWarning2` (toolchain hooks; asc core never
// calls them), `missingHandler` (no handler: diagnostics are a sink), `replaceStringArg`
// (`diag::replace_string_arg`),
// `importFile`, `exit`, `getNodeFactory` (`cx.ast`), `getByteCodeFactory`
// (stateless), `setHandler/getHandler/getErrOut/setLanguage/getLanguageID`
// (English-only sink), `getComments` (`fs().comments`), `toString`.
