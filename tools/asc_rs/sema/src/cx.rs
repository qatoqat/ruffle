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
//! unresolved namespaces), D2 (lazy builtins and `ContextStatics.getNamespace`,
//! in `crate::builtins`), WP0e/diag (error text).
//!
//! [`Session`]: crate::session::Session

use crate::diag::{DiagCode, DiagContext, Diagnostic, Diagnostics, ErrorCode, Severity, SourceLoc};
use crate::flow::bitset::{self, BitSet};
use crate::idx::{
    Atom, BlockId, FileId, IndexVec, Interner, NodeId, ObjId, RefId, TypeInfoId, UnitId,
};
use crate::namespace::{NsId, NsKind};
use crate::session::{FileState, Options, Sema};
use crate::types::TypeId;
use crate::value::{QName, Value};
use asc_syntax::ast::Ast;
use asc_syntax::ast::factory::{FactoryEnv, FactoryHost, Nf};
use asc_syntax::token::TokenKind;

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
    /// `f` as the current file (include files), then switch back. See
    /// [`Cx::enter_file`] for what moves with the switch.
    // java: Context.java:153 switchToContext(Context)
    pub fn with_file<R>(&mut self, f: FileId, k: impl FnOnce(&mut Cx) -> R) -> R {
        let saved = self.enter_file(f);
        let r = k(self);
        self.leave_file(saved);
        r
    }

    /// The first half of the include protocol (`IncludeDirectiveNode`
    /// arms: `prev_cx.switchToContext(cx); cx.switchToContext(node.cx)`),
    /// for passes that cannot nest a closure: makes `f` the current file and
    /// returns what [`Cx::leave_file`] needs to switch back.
    ///
    /// What Java moves: the origin, input and `def_types` become `f`'s (here:
    /// everything in `f`'s [`FileState`]); the **unresolved namespaces stay
    /// with the switched context object**, i.e. the outer file keeps
    /// collecting them, with `f`'s merged in (insert if absent). So the
    /// outer map is parked in `f`'s slot while `f` is current. (asc never
    /// queues an unresolved namespace on an include's own context, so the
    /// merge is empty in practice.)
    // java: Context.java:153 switchToContext(Context)
    pub fn enter_file(&mut self, f: FileId) -> FileSwitch {
        let prev = self.file;
        let included = self.files[f].unresolved_namespaces.take();
        let mut active = self.files[prev].unresolved_namespaces.take();
        if let Some(inc) = &included {
            match &mut active {
                None => active = Some(inc.clone()),
                Some(map) => {
                    for (ns, scopes) in inc {
                        if unresolved_find(self.sema, self.atoms, map, *ns).is_err() {
                            unresolved_put(self.sema, self.atoms, map, *ns, scopes.clone());
                        }
                    }
                }
            }
        }
        self.files[f].unresolved_namespaces = active;
        self.file = f;
        FileSwitch { prev, included }
    }

    /// The second half of the include protocol
    /// (`cx.switchToContext(node.prev_cx)`): back to the file that was
    /// current before [`Cx::enter_file`], with the unresolved namespaces
    /// collected meanwhile.
    // java: Context.java:153 switchToContext(Context)
    pub fn leave_file(&mut self, saved: FileSwitch) {
        let f = self.file;
        let active = std::mem::replace(&mut self.files[f].unresolved_namespaces, saved.included);
        self.files[saved.prev].unresolved_namespaces = active;
        self.file = saved.prev;
    }

    /// `statics.nodeFactory.init(compound_names)`.
    // java: Context.java:185 setCompoundNames(ObjectList<String>)
    pub fn set_compound_names(&mut self, compound_names: Vec<Atom>) {
        self.ast.nf.init(&compound_names);
    }

    /// `base + "$" + ticket_count++`, interned. Java passes a second
    /// `Context` whose statics are the same; it is `self`.
    // java: Context.java:190 getUniqueNamespaceName(String, Context)
    pub fn get_unique_namespace_name(&mut self, base: &str) -> Atom {
        let ticket = self.sema.statics.ticket_count;
        self.sema.statics.ticket_count += 1;
        self.atoms.intern(&format!("{base}${ticket}"))
    }

    /// The origin's file name (after the last `File.separatorChar`) plus a
    /// unique ticket: `Test.as$1`.
    // java: Context.java:196 getFileInternalNamespaceName()
    pub fn get_file_internal_namespace_name(&mut self) -> Atom {
        let origin = self.atoms.wtf8(self.get_error_origin()).to_owned();
        let bytes = origin.as_bytes();
        // `File.separatorChar` is ASCII, so a byte search is a char search.
        let base = match bytes
            .iter()
            .rposition(|&b| char::from(b) == std::path::MAIN_SEPARATOR)
        {
            Some(idx) => &bytes[idx + 1..],
            None => bytes,
        };
        let mut name = crate::jvm::Wtf8::from_bytes(base)
            .expect("asc: a suffix after an ASCII separator is WTF-8")
            .to_owned();
        let ticket = self.sema.statics.ticket_count;
        self.sema.statics.ticket_count += 1;
        name.push_str(&format!("${ticket}"));
        self.atoms.intern_wtf8(&name)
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
    /// means "logged from elsewhere". Java clamps a negative `pos` to 0.
    // java: Context.java:289 localizedError(int, String, int) + :284
    pub fn localized_error(&mut self, pos: u32, msg: &str, code: i32) {
        let origin = self.atoms.str(self.get_error_origin()).to_owned();
        self.localized_error_file(&origin, pos, msg, code);
    }

    // java: Context.java:307 localizedWarning(int, String, int) + :302
    pub fn localized_warning(&mut self, pos: u32, msg: &str, code: i32) {
        let origin = self.atoms.str(self.get_error_origin()).to_owned();
        self.localized_warning_file(&origin, pos, msg, code);
    }

    /// As [`Cx::localized_error`] with an explicit file name (line and column
    /// still come from the current input).
    // java: Context.java:325 localizedError(String, int, String, int) + :320
    pub fn localized_error_file(&mut self, filename: &str, pos: u32, msg: &str, code: i32) {
        let pos = if pos == NO_POS { 0 } else { pos }; // ISSUE (Java): remove this hack
        let ln = self.get_input_line(pos);
        let col = self.get_input_col(pos);
        let text = self.get_error_line_text(pos);
        self.localized_error_at(filename, ln, col, msg, &text, code);
    }

    // java: Context.java:338 localizedWarning(String, int, String, int)
    pub fn localized_warning_file(&mut self, filename: &str, pos: u32, msg: &str, code: i32) {
        let pos = if pos == NO_POS { 0 } else { pos };
        let ln = self.get_input_line(pos);
        let col = self.get_input_col(pos);
        let text = self.get_error_line_text(pos);
        self.localized_warning_at(filename, ln, col, msg, &text, code);
    }

    /// The sink: records the diagnostic (with its location resolved, as Java
    /// hands it to the handler) and bumps `statics.errCount`. `code` is a
    /// Java error code; `-1` and unknown codes are kept as
    /// [`DiagCode::Internal`] (the message is used verbatim either way).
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
        let code = u32::try_from(code)
            .ok()
            .and_then(ErrorCode::from_code)
            .map_or(DiagCode::Internal, DiagCode::Error);
        self.push_localized(Severity::Error, code, filename, ln, col, msg, source);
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
        let code = u32::try_from(code)
            .ok()
            .and_then(crate::diag::WarningCode::from_code)
            .map_or(DiagCode::Internal, DiagCode::Warning);
        self.push_localized(Severity::Warning, code, filename, ln, col, msg, source);
    }

    // java: n/a — the handler call shared by the localized sinks
    fn push_localized(
        &mut self,
        severity: Severity,
        code: DiagCode,
        filename: &str,
        ln: i32,
        col: i32,
        msg: &str,
        source: &str,
    ) {
        self.report(Diagnostic {
            severity,
            code,
            file: Some(self.file),
            pos: None,
            args: Vec::new(),
            message: msg.to_owned(),
            loc: Some(Box::new(SourceLoc {
                origin: filename.to_owned(),
                line: ln,
                col,
                source: source.to_owned(),
            })),
        });
    }

    /// 1-based line of `pos` in the current input, or `-1` without input.
    // java: Context.java:442 getInputLine(int)
    pub fn get_input_line(&self, pos: u32) -> i32 {
        self.fs()
            .input
            .as_ref()
            .map_or(-1, |input| input.get_ln_num(pos as i32))
    }

    // java: Context.java:452 getInputCol(int)
    pub fn get_input_col(&self, pos: u32) -> i32 {
        self.fs()
            .input
            .as_ref()
            .map_or(-1, |input| input.get_col_pos(pos as i32))
    }

    // java: Context.java:462 getErrorLineText(int)
    pub fn get_error_line_text(&self, pos: u32) -> String {
        self.fs()
            .input
            .as_ref()
            .map_or_else(String::new, |input| input.get_line_text(pos as i32))
    }

    // java: Context.java:472 getErrorOrigin()
    pub fn get_error_origin(&self) -> Atom {
        self.fs().origin
    }

    // java: Context.java:477 getQualifiedErrorOrigin()
    pub fn get_qualified_error_origin(&self) -> String {
        let q = &self.fs().qualified_origin;
        if !q.is_empty() {
            return q.clone();
        }
        self.atoms.str(self.get_error_origin()).to_owned()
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

    /// Records `ty` for the first definition in `def` (a `null` or empty
    /// set does nothing).
    // java: Context.java:551 setDefType(BitSet, TypeInfo)
    pub fn set_def_type(&mut self, def: Option<&BitSet>, ty: Option<TypeInfoId>) {
        if bitset::is_empty(def) {
            return;
        }
        let i = bitset::next_set_bit(def, 0) as usize;
        let def_types = &mut self.fs_mut().def_types;
        if i >= def_types.len() {
            def_types.resize(i + 1, None);
            def_types[i] = ty;
        } else if def_types[i].is_none() || def_types[i] != ty {
            // ISSUE (Java): a different type silently replaces the old one
            // (`TypeInfo` has identity equality).
            def_types[i] = ty;
        }
    }

    /// The combined type of all reaching definitions: `*` when there are
    /// none, when one has no recorded type slot yet, or when two are
    /// incompatible. QUIRK: a recorded `null` type makes the result `null`
    /// (`None`) and keeps it so.
    // java: Context.java:593 getDefType(BitSet)
    pub fn get_def_type(&mut self, def: Option<&BitSet>) -> Option<TypeInfoId> {
        let void_type = self.void_type();
        let mut ty = Some(crate::types::get_default_type_info(self.sema, void_type));
        if bitset::is_empty(def) {
            let no_type = self.no_type();
            return Some(crate::types::get_default_type_info(self.sema, no_type));
        }
        // Iterate over the set bits only.
        let mut i = bitset::next_set_bit(def, 0);
        while i >= 0 {
            let len = self.fs().def_types.len();
            if i as usize >= len {
                // `if (true) return noType()…`; the guessing `else` is dead.
                let no_type = self.no_type();
                return Some(crate::types::get_default_type_info(self.sema, no_type));
            }
            let di = self.fs().def_types[i as usize];
            let void_type = self.void_type();
            if ty.is_some_and(|t| self.sema.type_infos[t].get_type_value() == void_type) {
                ty = di;
            } else if di.is_none() {
                // Two incompatible types: keep using the current type.
            } else if let (Some(t), Some(d)) = (ty, di)
                && (crate::types::ti_get_type_id(self.sema, t)
                    & crate::types::ti_get_type_id(self.sema, d))
                    == 0
            {
                // ISSUE (Java): why don't some definitions have their type set?
                let no_type = self.no_type();
                ty = Some(crate::types::get_default_type_info(self.sema, no_type));
            }
            i = bitset::next_set_bit(def, i + 1);
        }
        ty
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
        use crate::types::{get_default_type_info, get_type_info, ti_get_name_cx, ti_includes};
        use asc_syntax::ast::{BinaryExpression, ConditionalExpression, List};

        match self.ast[expr].tag() {
            asc_syntax::ast::NodeTag::List | asc_syntax::ast::NodeTag::ListError => {
                // Compound expression: only coerce the final expression.
                let last = self
                    .ast
                    .get::<List>(expr)
                    .items
                    .last()
                    .copied()
                    .flatten()
                    .expect("asc: NPE: coerce of an empty or null-ended ListNode");
                let last = self.coerce(last, actual, expected, is_explicit, force);
                let items = &mut self.ast.get_mut::<List>(expr).items;
                items.pop();
                items.push(Some(last));
                return expr;
            }
            asc_syntax::ast::NodeTag::ConditionalExpression => {
                // Coerce each branch so that both produce compatible
                // results; `force`, because the VM cannot compensate at join
                // nodes.
                let c = *self.ast.get::<ConditionalExpression>(expr);
                *actual = match c.thenvalue {
                    Some(v) => crate::value::dispatch::get_type(self, v),
                    None => None,
                };
                let then_expr = self.coerce(c.thenexpr, actual, expected, is_explicit, true);
                self.ast.get_mut::<ConditionalExpression>(expr).thenexpr = then_expr;

                *actual = match c.elsevalue {
                    Some(v) => crate::value::dispatch::get_type(self, v),
                    None => None,
                };
                let else_expr = self.coerce(c.elseexpr, actual, expected, is_explicit, true);
                self.ast.get_mut::<ConditionalExpression>(expr).elseexpr = else_expr;
                return expr;
            }
            asc_syntax::ast::NodeTag::BinaryExpression => {
                let b = self.ast.get::<BinaryExpression>(expr);
                let (op, lhstype, rhstype) = (b.op, b.lhstype, b.rhstype);
                let void_type = self.void_type();
                if matches!(op, TokenKind::LogicalAnd | TokenKind::LogicalOr)
                    && (expected
                        .is_some_and(|e| self.sema.type_infos[e].get_type_value() != void_type)
                        || lhstype != rhstype)
                {
                    // Short-circuit operator: push the coercion down so that
                    // the types match at the join nodes (`force`). Coercing to
                    // void would leave nothing on the stack, so use `*`.
                    let expected2 = match expected {
                        Some(e) if self.sema.type_infos[e].get_type_value() == void_type => {
                            let no_type = self.no_type();
                            Some(get_default_type_info(self.sema, no_type))
                        }
                        e => e,
                    };
                    *actual = lhstype;
                    let lhs = self.ast.get::<BinaryExpression>(expr).lhs;
                    let lhs = self.coerce(lhs, actual, expected2, is_explicit, true);
                    let b = self.ast.get_mut::<BinaryExpression>(expr);
                    b.lhs = lhs;
                    b.lhstype = *actual;

                    *actual = rhstype;
                    let rhs = self.ast.get::<BinaryExpression>(expr).rhs;
                    let rhs = self.coerce(rhs, actual, expected2, is_explicit, true);
                    let b = self.ast.get_mut::<BinaryExpression>(expr);
                    b.rhs = rhs;
                    b.rhstype = *actual;
                    return expr;
                }
            }
            _ => {}
        }

        // Without an expected type it is a type-sniffing operator: keep the
        // actual type.
        let Some(expected) = expected else {
            // But a join node needs some type: `*` (too many coercions, but
            // safe).
            if force {
                let no_type = self.no_type();
                let no_ti = get_default_type_info(self.sema, no_type);
                *actual = Some(no_ti);
                return self.nf_coerce(expr, None, Some(no_ti), is_explicit);
            }
            return expr;
        };

        // First check for the common native types.
        let expected_tv = self.sema.type_infos[expected].get_type_value();
        if expected_tv == self.void_type() {
            *actual = Some(expected);
            asc_syntax::ast::query::void_result(self.ast, expr);
            return expr;
        }
        let Some(act) = *actual else {
            // Actual is unknown: coerce to expected.
            *actual = Some(expected);
            return self.nf_coerce(expr, None, Some(expected), is_explicit);
        };
        if expected == act || ti_includes(self, expected, act) {
            // Expected is undefined or compatible.
            return if force {
                self.nf_coerce(expr, None, Some(expected), is_explicit)
            } else {
                expr
            };
        } else if self.use_static_semantics() {
            // Type compatibility checking (strict mode).
            let actual_tv = self.sema.type_infos[act].get_type_value();
            // null is always valid, everything coerces to Boolean.
            if actual_tv != self.null_type() && expected_tv != self.boolean_type() {
                let widening = get_type_info(self.sema, actual_tv, true);
                if ti_includes(self, widening, expected) {
                    // A widening cast.
                    let vector_obj = self.vector_obj_type();
                    if actual_tv == vector_obj
                        && self.sema.type_data(expected_tv).baseclass == Some(vector_obj)
                    {
                        // Allow coercion from Vector.<*> to Vector.<T>.
                    } else if !is_explicit && actual_tv != self.no_type() {
                        // Always allow coercion from Object: too common a
                        // problem without this.
                        let pos = asc_syntax::ast::query::pos(self.ast, expr);
                        let a = ti_get_name_cx(self, act).to_java_string(self.sema, self.atoms);
                        let e =
                            ti_get_name_cx(self, expected).to_java_string(self.sema, self.atoms);
                        let (a, e) = (self.atoms.str(a).to_owned(), self.atoms.str(e).to_owned());
                        self.error(pos, ErrorCode::ImplicitCoercionToSubtype, &[&a, &e]);
                    }
                } else if expected_tv == self.string_type()
                    && (actual_tv == self.xml_type() || actual_tv == self.xml_list_type())
                {
                    // E4X values are strings transparently.
                } else if !(crate::types::ti_is_numeric(self, expected)
                    && crate::types::ti_is_numeric(self, act))
                {
                    // An unrelated cast (always allowed between number types).
                    let pos = asc_syntax::ast::query::pos(self.ast, expr);
                    let a = ti_get_name_cx(self, act).to_java_string(self.sema, self.atoms);
                    let e = ti_get_name_cx(self, expected).to_java_string(self.sema, self.atoms);
                    let (a, e) = (self.atoms.str(a).to_owned(), self.atoms.str(e).to_owned());
                    self.error(pos, ErrorCode::ImplicitCoercisionOfUnrelatedType, &[&a, &e]);
                }
            }
        }

        if force || is_explicit {
            self.nf_coerce(expr, Some(act), Some(expected), is_explicit)
        } else {
            expr
        }
    }

    /// `statics.nodeFactory.coerce(expr, actual, expected, isExplicit)`
    /// (position `-1`).
    // java: NodeFactory.java:2472 coerce(Node,TypeInfo,TypeInfo,boolean)
    fn nf_coerce(
        &mut self,
        expr: NodeId,
        actual: Option<TypeInfoId>,
        expected: Option<TypeInfoId>,
        is_explicit: bool,
    ) -> NodeId {
        self.nf(|nf| nf.coerce(expr, actual, expected, is_explicit, -1))
    }

    /// Runs `k` with the session's NodeFactory (`cx.getNodeFactory()`): the
    /// AST and interner of this context, the [`FactoryEnv`] values, and a
    /// [`CxHost`] for the factory's callbacks.
    ///
    /// The env needs `noType` and `intType`, so this creates them if they do
    /// not exist yet (Java creates them when the factory first reads them;
    /// every pass after parsing finds them created by the builtins).
    // java: Context.java:929 getNodeFactory()
    pub fn nf<R>(&mut self, k: impl FnOnce(&mut Nf<'_>) -> R) -> R {
        let env = self.factory_env();
        let mut host = CxHost {
            sema: &mut *self.sema,
            diags: &mut *self.diags,
            files: &mut *self.files,
            file: self.file,
        };
        let mut nf = Nf {
            ast: &mut *self.ast,
            atoms: &mut *self.atoms,
            env: &env,
            host: &mut host,
        };
        k(&mut nf)
    }

    /// The `Context` values NodeFactory reads (see [`Cx::nf`]).
    // java: n/a — NodeFactory's reads of its Context
    pub fn factory_env(&mut self) -> FactoryEnv {
        let no_type = self.no_type();
        let no_type_ti = crate::types::get_default_type_info(self.sema, no_type);
        let int_type = self.int_type();
        FactoryEnv {
            no_type: no_type.obj(),
            no_type_ti,
            int_type: int_type.obj(),
            script_assist_parsing: self.fs().script_assist_parsing,
            es4_numerics: self.sema.statics.es4_numerics,
        }
    }

    // ---- scopes ----

    /// Pushes `cframe`'s base classes (outermost first), then `cframe`.
    // java: Context.java:803 pushStaticClassScopesHelper(TypeValue)
    pub fn push_static_class_scopes_helper(&mut self, cframe: TypeId) {
        if let Some(base) = self.sema.type_data(cframe).baseclass {
            self.push_static_class_scopes_helper(base);
        }
        self.push_scope(cframe.obj());
    }

    /// Pushes `node.cframe` and its base classes, outermost first.
    // java: Context.java:812 pushStaticClassScopes(ClassDefinitionNode)
    pub fn push_static_class_scopes(&mut self, node: NodeId) {
        let cframe = class_cframe(self, node);
        self.push_static_class_scopes_helper(cframe);
    }

    /// Pops what [`Cx::push_static_class_scopes`] pushed.
    // java: Context.java:817 popStaticClassScopes(ClassDefinitionNode)
    pub fn pop_static_class_scopes(&mut self, node: NodeId) {
        let mut cframe = Some(class_cframe(self, node));
        while let Some(c) = cframe {
            self.pop_scope();
            cframe = self.sema.type_data(c).baseclass;
        }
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
        crate::builtins::public_namespace(self)
    }

    // java: Context.java:1020 AS3Namespace()
    pub fn as3_namespace(&mut self) -> NsId {
        crate::builtins::as3_namespace(self)
    }

    // java: Context.java:1029 anyNamespace()
    pub fn any_namespace(&mut self) -> NsId {
        crate::builtins::any_namespace(self)
    }

    // java: Context.java:1038 noType()
    pub fn no_type(&mut self) -> TypeId {
        crate::builtins::no_type(self)
    }

    // java: Context.java:1054 objectType()
    pub fn object_type(&mut self) -> TypeId {
        crate::builtins::object_type(self)
    }

    // java: Context.java:1069 arrayType()
    pub fn array_type(&mut self) -> TypeId {
        crate::builtins::array_type(self)
    }

    // java: Context.java:1084 voidType()
    pub fn void_type(&mut self) -> TypeId {
        crate::builtins::void_type(self)
    }

    // java: Context.java:1100 nullType()
    pub fn null_type(&mut self) -> TypeId {
        crate::builtins::null_type(self)
    }

    // java: Context.java:1116 booleanType()
    pub fn boolean_type(&mut self) -> TypeId {
        crate::builtins::boolean_type(self)
    }

    // java: Context.java:1131 stringType()
    pub fn string_type(&mut self) -> TypeId {
        crate::builtins::string_type(self)
    }

    // java: Context.java:1146 typeType()
    pub fn type_type(&mut self) -> TypeId {
        crate::builtins::type_type(self)
    }

    // java: Context.java:1161 functionType()
    pub fn function_type(&mut self) -> TypeId {
        crate::builtins::function_type(self)
    }

    // java: Context.java:1176 intType()
    pub fn int_type(&mut self) -> TypeId {
        crate::builtins::int_type(self)
    }

    // java: Context.java:1191 uintType()
    pub fn uint_type(&mut self) -> TypeId {
        crate::builtins::uint_type(self)
    }

    // java: Context.java:1206 numberType()
    pub fn number_type(&mut self) -> TypeId {
        crate::builtins::number_type(self)
    }

    // java: Context.java:1222 doubleType()
    pub fn double_type(&mut self) -> TypeId {
        crate::builtins::double_type(self)
    }

    /// Only created with `es4_numerics` (Java returns `null` otherwise).
    // java: Context.java:1240 decimalType()
    pub fn decimal_type(&mut self) -> Option<TypeId> {
        crate::builtins::decimal_type(self)
    }

    // java: Context.java:1256 xmlType()
    pub fn xml_type(&mut self) -> TypeId {
        crate::builtins::xml_type(self)
    }

    // java: Context.java:1271 regExpType()
    pub fn reg_exp_type(&mut self) -> TypeId {
        crate::builtins::reg_exp_type(self)
    }

    // java: Context.java:1286 xmlListType()
    pub fn xml_list_type(&mut self) -> TypeId {
        crate::builtins::xml_list_type(self)
    }

    // java: Context.java:1301 vectorType()
    pub fn vector_type(&mut self) -> TypeId {
        crate::builtins::vector_type(self)
    }

    // java: Context.java:1317 vectorObjType()
    pub fn vector_obj_type(&mut self) -> TypeId {
        crate::builtins::vector_obj_type(self)
    }

    // java: Context.java:1372 booleanTrue()
    pub fn boolean_true(&mut self) -> ObjId {
        crate::builtins::boolean_true(self)
    }

    // java: Context.java:1381 booleanFalse()
    pub fn boolean_false(&mut self) -> ObjId {
        crate::builtins::boolean_false(self)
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
        crate::builtins::get_namespace(self, name, ns_kind)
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
    /// (By name: a private/protected/internal object must be named in its
    /// table, anything else in the public one.)
    // java: Context.java:1496 isNamespace(ObjectValue)
    pub fn is_namespace_obj(&self, obj: Option<ObjId>) -> bool {
        let Some(obj) = obj else {
            return false;
        };
        let statics = &self.sema.statics;
        let name = self.sema.objects[obj].name;
        (crate::object::is_private(self.sema, obj)
            && statics.private_namespaces.contains_key(&name))
            || (crate::object::is_protected(self.sema, obj)
                && statics.protected_namespaces.contains_key(&name))
            || (crate::object::is_internal(self.sema, obj)
                && statics.internal_namespaces.contains_key(&name))
            || statics.namespaces.contains_key(&name)
    }

    /// An `UnresolvedNamespace` for `r` (reused when one with the same name
    /// and namespace names is queued), queued with a copy of the scope
    /// chain. `cx_file` is the Java `cx` argument whose copy the namespace
    /// keeps for error reporting.
    ///
    /// ORDERING: mirrors Context.unresolved_namespaces (`TreeMap` with
    /// `ObjectValueCompare`); do not reorder.
    // java: Context.java:1521 getUnresolvedNamespace(Context, Node, ReferenceValue)
    pub fn get_unresolved_namespace(&mut self, cx_file: FileId, node: NodeId, r: RefId) -> NsId {
        let mut map = self
            .fs_mut()
            .unresolved_namespaces
            .take()
            .unwrap_or_default();
        let found = map.iter().map(|&(ns, _)| ns).find(|&ns| {
            let val = self
                .sema
                .ns_data(ns)
                .unresolved
                .as_ref()
                .and_then(|u| u.r#ref)
                .expect("asc: a queued UnresolvedNamespace has its ref");
            let (val, r) = (&self.sema.refs[val], &self.sema.refs[r]);
            let (a, b) = (
                self.sema.ns_sets.get(val.namespaces),
                self.sema.ns_sets.get(r.namespaces),
            );
            val.name == r.name
                && a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(&x, &y)| self.sema.ns_name(x) == self.sema.ns_name(y))
        });
        let ns = match found {
            Some(ns) => ns,
            None => {
                let ns = self.sema.new_unresolved_namespace(cx_file, node, r);
                let count = self.sema.statics.unresolved_ns_count;
                self.sema.statics.unresolved_ns_count += 1;
                let name = self.atoms.intern(&format!("__unresolved__ns__{count}"));
                self.sema.objects[ns.obj()].name = name;
                let scopes = self.sema.statics.scopes.clone();
                unresolved_put(self.sema, self.atoms, &mut map, ns, scopes);
                ns
            }
        };
        self.fs_mut().unresolved_namespaces = Some(map);
        ns
    }

    /// Resolves every queued namespace against the scope chain it was
    /// queued with: a namespace-valued slot gives it its name and kind,
    /// a missing slot is `kError_Unknown_Namespace` (reported against the
    /// file that queued it).
    // java: Context.java:1557 processUnresolvedNamespaces()
    pub fn process_unresolved_namespaces(&mut self) {
        let Some(map) = self.fs().unresolved_namespaces.clone() else {
            return;
        };
        // The key snapshot: entries are removed while walking it.
        let ns_list: Vec<NsId> = map.iter().map(|&(ns, _)| ns).collect();
        for ns in ns_list {
            let u = self
                .sema
                .ns_data(ns)
                .unresolved
                .clone()
                .expect("asc: a queued namespace is an UnresolvedNamespace");
            let r = u.r#ref.expect("asc: NPE: UnresolvedNamespace.ref");
            let scopes = {
                let map = self
                    .fs()
                    .unresolved_namespaces
                    .as_ref()
                    .expect("asc: the map exists while processing");
                // `unresolved_namespaces.get(ns)`: null once removed (never
                // the case: each key is visited once).
                match unresolved_find(self.sema, self.atoms, map, ns) {
                    Ok(i) => map[i].1.clone(),
                    Err(_) => Vec::new(),
                }
            };
            let temp = std::mem::replace(&mut self.sema.statics.scopes, scopes);
            let slot = crate::reference::get_slot(self, r, TokenKind::Get as i32);
            self.sema.statics.scopes = temp;

            match slot {
                Some(slot) => {
                    // A slot without a value: the namespace is defined in a
                    // variable, and stays unresolved.
                    if let Some(Value::Obj(real)) = self.sema.slots[slot].get_value() {
                        // Remove before the name and kind change, which
                        // would change the TreeMap order.
                        let map = self.files[self.file]
                            .unresolved_namespaces
                            .as_mut()
                            .expect("asc: the map exists while processing");
                        if let Ok(i) = unresolved_find(self.sema, self.atoms, map, ns) {
                            map.remove(i);
                        }
                        let real_name = self.sema.objects[real].name;
                        let real_kind = crate::object::get_namespace_kind(self.sema, real);
                        self.sema.objects[ns.obj()].name = real_name;
                        let data = self.sema.ns_data_mut(ns);
                        data.ns_kind = real_kind;
                        if let Some(u) = &mut data.unresolved {
                            u.resolved = true;
                        }
                    }
                }
                None => {
                    // Reported in the context in effect when the namespace
                    // was queued (the node may come from an included file).
                    let node = u.node.expect("asc: NPE: UnresolvedNamespace.node");
                    let pos = asc_syntax::ast::query::pos(self.ast, node);
                    let file = u.cx.unwrap_or(self.file);
                    let d = Diagnostic::error(
                        Some(file),
                        Some(pos),
                        ErrorCode::UnknownNamespace,
                        &[],
                        self.diags.style,
                    );
                    self.report(d);
                }
            }
            // Drop the references: the namespace may outlive the pass.
            if let Some(u) = &mut self.sema.ns_data_mut(ns).unresolved {
                u.cx = None;
                u.node = None;
                u.r#ref = None;
            }
        }
        self.fs_mut().unresolved_namespaces = None;
    }

    /// `region/ns1|ns2:name/get` style debug names (`namespace_ids` in
    /// Java order, visited last to first; empty ids get no `|`).
    // java: Context.java:1610 debugName(String, String, ObjectList<String>, int)
    pub fn debug_name(
        &self,
        region_part: &str,
        name: &str,
        namespace_ids: Option<&[Atom]>,
        kind: i32,
    ) -> String {
        let kind_part = kind_part(kind);
        let mut out = String::with_capacity(region_part.len() + name.len() + kind_part.len());
        out.push_str(region_part);
        let mut region_len = region_part.len();
        if !region_part.is_empty() {
            out.push('/');
            region_len += 1;
        }
        if let Some(ids) = namespace_ids {
            for (n, &id) in ids.iter().enumerate().rev() {
                let id = self.atoms.str(id);
                if !id.is_empty() && n != ids.len() - 1 {
                    out.push('|');
                }
                out.push_str(id);
            }
        }
        if out.len() > region_len {
            out.push(':');
        }
        out.push_str(name);
        out.push_str(kind_part);
        out
    }

    /// The QName `(region_part + qualifier.name, qualifier.kind)` ::
    /// `name + /get|/set`.
    // java: Context.java:1648 computeQualifiedName(String, String, ObjectValue, int)
    pub fn compute_qualified_name(
        &mut self,
        region_part: &str,
        name: Atom,
        qualifier: ObjId,
        kind: i32,
    ) -> QName {
        let kind_part = kind_part(kind);
        let namespace_part = self.sema.objects[qualifier].name;
        let ns_kind = crate::object::get_namespace_kind(self.sema, qualifier);
        let ns_name = if region_part.is_empty() {
            namespace_part
        } else {
            let mut s = crate::jvm::Wtf8Buf::new();
            s.push_str(region_part);
            s.push_wtf8(self.atoms.wtf8(namespace_part));
            self.atoms.intern_wtf8(&s)
        };
        let ns = self.get_namespace(ns_name, ns_kind);
        let local = if kind_part.is_empty() {
            name
        } else {
            let mut s = self.atoms.wtf8(name).to_owned();
            s.push_str(kind_part);
            self.atoms.intern_wtf8(&s)
        };
        QName::new(Some(ns), local)
    }

    /// `config namespace NS;` (once per namespace) + `NS const name=value;`
    /// source for the `-define`s, or `None` without config vars.
    // java: Context.java:1677 getConfigVarCode()
    pub fn get_config_var_code(&self) -> Option<String> {
        let config_vars = &self.fs().config_vars;
        if config_vars.is_empty() {
            return None;
        }
        let mut namespaces: Vec<&str> = Vec::new(); // `HashSet<String>`, lookup only
        let mut code = String::with_capacity(config_vars.len() * 10);
        for cv in config_vars {
            if !namespaces.contains(&cv.ns.as_str()) {
                // A namespace seen first: make it a configuration namespace.
                namespaces.push(&cv.ns);
                code.push_str(&format!("config namespace {};\n", cv.ns));
            }
            code.push_str(&cv.ns);
            code.push_str(" const ");
            code.push_str(&format!("{}={};\n", cv.name, cv.value));
        }
        Some(code)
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
    crate::api_versions::uri_version(atoms.wtf8(uri)).unwrap_or(-1)
}

/// `uri` without its API version mark, interned.
// java: Context.java:1402 stripVersion(String)
pub fn strip_version(atoms: &mut Interner, uri: Atom) -> Atom {
    crate::api_versions::strip_version(atoms, uri)
}

/// `kind == GET_TOKEN ? "/get" : kind == SET_TOKEN ? "/set" : ""`.
// java: Context.java:1612 debugName(String, String, ObjectList<String>, int) (kind_part)
fn kind_part(kind: i32) -> &'static str {
    if kind == TokenKind::Get as i32 {
        "/get"
    } else if kind == TokenKind::Set as i32 {
        "/set"
    } else {
        ""
    }
}

/// `node.cframe` of a `ClassDefinitionNode` (Java NPE when not set).
// java: n/a — field read `node.cframe`
fn class_cframe(cx: &Cx, node: NodeId) -> TypeId {
    let cframe = cx
        .ast
        .get::<asc_syntax::ast::ClassDefinition>(node)
        .cframe
        .expect("asc: NPE: ClassDefinitionNode.cframe");
    cx.sema.as_type(cframe)
}

// ---- unresolved namespace map (TreeMap<UnresolvedNamespace, scopes>) ----

/// The sorted map of [`FileState::unresolved_namespaces`].
type UnresolvedMap = Vec<(NsId, Vec<ObjId>)>;

/// `TreeMap` lookup by `ObjectValueCompare`: `Ok(index)` of the entry that
/// compares equal (same name and kind), else `Err(insertion index)`.
// java: n/a — TreeMap.get/containsKey with ObjectValueCompare
fn unresolved_find(
    sema: &Sema,
    atoms: &Interner,
    map: &UnresolvedMap,
    ns: NsId,
) -> Result<usize, usize> {
    map.binary_search_by(|&(k, _)| crate::names::qual_cmp(sema, atoms, k, ns))
}

/// `TreeMap.put`: replaces the value of an equal key, else inserts in order.
// java: n/a — TreeMap.put with ObjectValueCompare
fn unresolved_put(
    sema: &Sema,
    atoms: &Interner,
    map: &mut UnresolvedMap,
    ns: NsId,
    scopes: Vec<ObjId>,
) {
    match unresolved_find(sema, atoms, map, ns) {
        Ok(i) => map[i].1 = scopes,
        Err(i) => map.insert(i, (ns, scopes)),
    }
}

// ---- include switching ----

/// What [`Cx::leave_file`] restores (Java's `IncludeDirectiveNode.prev_cx`).
#[derive(Debug)]
#[must_use = "pass it to Cx::leave_file"]
pub struct FileSwitch {
    /// The file that was current before [`Cx::enter_file`].
    prev: FileId,
    /// The entered file's own unresolved namespaces, put back on leave.
    included: Option<UnresolvedMap>,
}

// ---- Parser/NodeFactory callbacks (DESIGN.md §9, decided at C0) ----

/// The `Context` side of NodeFactory and the parser, for use while the AST
/// and interner are lent to an [`Nf`] ([`Cx::nf`]).
pub struct CxHost<'a> {
    pub sema: &'a mut Sema,
    pub diags: &'a mut Diagnostics,
    /// Mutable so that a driver-side host can add the contexts of
    /// `include`d files (`new Context(ctx.statics)`).
    pub files: &'a mut IndexVec<FileId, FileState>,
    pub file: FileId,
}

impl FactoryHost for CxHost<'_> {
    // java: Context.java:251 error(int,int)
    fn error(&mut self, pos: i32, code: ErrorCode) {
        host_error(self.diags, self.file, pos, code);
    }

    // java: Parser.java:262 error(int)
    fn parser_error(&mut self, code: ErrorCode) {
        host_parser_error(self.diags, self.files, self.file, code);
    }

    /// `ctx.AS3Namespace()` is `getNamespace("")` (QUIRK, see
    /// [`crate::builtins::as3_namespace`]); `""` has no version mark, so
    /// this view can create it without the interner the parser holds.
    // java: Parser.java:6210 generateAs3UseDirective(Context) (ReferenceValue construction)
    fn as3_reference(&mut self, name: Atom) -> RefId {
        let as3 = match self.sema.b.as3_namespace {
            Some(ns) => ns,
            None => {
                let ns = crate::builtins::get_namespace_unversioned(
                    self.sema,
                    Atom::EMPTY,
                    NsKind::Public,
                );
                self.sema.b.as3_namespace = Some(ns);
                ns
            }
        };
        host_as3_reference(self.sema, name, as3)
    }

    // java: Context.java:492 localizedError(String,int,int,String,String,int)
    fn report_diagnostic(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    // java: Context.java:798 errorCount()
    fn error_count(&self) -> u32 {
        self.diags.error_count()
    }
}

impl FactoryHost for Cx<'_> {
    // java: Context.java:251 error(int,int)
    fn error(&mut self, pos: i32, code: ErrorCode) {
        host_error(self.diags, self.file, pos, code);
    }

    /// Reported at the mark of the current input (Java: the parser's
    /// scanner input, which the parser installs as the context's input).
    // java: Parser.java:262 error(int)
    fn parser_error(&mut self, code: ErrorCode) {
        host_parser_error(self.diags, self.files, self.file, code);
    }

    /// Creates the AS3 namespace on first use (`ctx.AS3Namespace()`), as
    /// Java does while parsing.
    // java: Parser.java:6210 generateAs3UseDirective(Context) (ReferenceValue construction)
    fn as3_reference(&mut self, name: Atom) -> RefId {
        let as3 = self.as3_namespace();
        host_as3_reference(self.sema, name, as3)
    }

    // java: Context.java:492 localizedError(String,int,int,String,String,int)
    fn report_diagnostic(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    // java: Context.java:798 errorCount()
    fn error_count(&self) -> u32 {
        self.diags.error_count()
    }
}

/// `cx.error(pos, code)` with Java's `int` position (`-1` = none).
// java: Context.java:251 error(int,int)
fn host_error(diags: &mut Diagnostics, file: FileId, pos: i32, code: ErrorCode) {
    let pos = u32::try_from(pos).ok();
    let d = Diagnostic::error(Some(file), pos, code, &[], diags.style);
    diags.push(d);
}

/// `Parser.error(errCode)`: `ParseError.syntax`, no arguments, at the
/// scanner's mark, with the source line.
// java: Parser.java:266 error(ParseError,int,String,String,int)
fn host_parser_error(
    diags: &mut Diagnostics,
    files: &IndexVec<FileId, FileState>,
    file: FileId,
    code: ErrorCode,
) {
    let input = files[file]
        .input
        .as_ref()
        .expect("asc: Parser.error without a scanner input");
    let message = if diags.style.sanity {
        format!("code={}; arg1=; arg2=", code.code())
    } else {
        crate::diag::fill_template(
            &crate::diag::shell_error_string(code, diags.style),
            &["", ""],
        )
    };
    let pos = input.position_of_mark();
    let loc = SourceLoc {
        origin: input.origin.clone(),
        line: input.get_ln_num(pos),
        col: input.get_col_pos(pos),
        source: input.get_line_text(pos),
    };
    let d = Diagnostic::coded(
        Some(file),
        u32::try_from(pos).ok(),
        code,
        &["", ""],
        message,
    )
    .with_loc(loc);
    diags.push(d);
}

/// `new ReferenceValue(ctx, null, name, as3)` +
/// `setIsAttributeIdentifier(false)`.
// java: Parser.java:6210 generateAs3UseDirective(Context) (ReferenceValue construction)
fn host_as3_reference(sema: &mut Sema, name: Atom, as3: NsId) -> RefId {
    let r = crate::reference::new_single_ns_in(sema, None, name, as3, TokenKind::Get as i32);
    sema.refs[r]
        .flags
        .remove(crate::reference::RefFlags::IS_ATTRID);
    r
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::diag::DiagCode;
    use crate::session::{ConfigVar, Session};

    fn session() -> (Session, FileId) {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        (sess, f)
    }

    #[test]
    fn unique_and_file_internal_namespace_names() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let sep = std::path::MAIN_SEPARATOR;
        cx.set_origin(&format!("dir{sep}sub{sep}Test.as"));
        let a = cx.get_file_internal_namespace_name();
        assert_eq!(cx.atoms.str(a), "Test.as$0");
        let b = cx.get_unique_namespace_name("x");
        assert_eq!(cx.atoms.str(b), "x$1");
        cx.set_origin("Plain.as");
        let c = cx.get_file_internal_namespace_name();
        assert_eq!(cx.atoms.str(c), "Plain.as$2");
    }

    #[test]
    fn debug_names() {
        let (mut sess, f) = session();
        let cx = sess.cx(f);
        let ids = [cx.atoms.get("").unwrap_or(Atom::EMPTY)];
        let get = TokenKind::Get as i32;
        assert_eq!(cx.debug_name("", "foo", None, 0), "foo");
        assert_eq!(cx.debug_name("", "foo", Some(&ids), get), "foo/get");
        assert_eq!(
            cx.debug_name("C", "foo", None, TokenKind::Set as i32),
            "C/foo/set"
        );
        let mut sess2 = Session::new(Options::default());
        let f2 = sess2.add_file(PathBuf::from("b.as"));
        let cx2 = sess2.cx(f2);
        let (p, q) = (
            cx2.atoms.intern("flash.display"),
            cx2.atoms.intern("private"),
        );
        // Visited last to first; no '|' before the last-index element.
        assert_eq!(
            cx2.debug_name("R", "x", Some(&[p, q]), 0),
            "R/private|flash.display:x"
        );
        assert_eq!(
            cx2.debug_name("", "x", Some(&[Atom::EMPTY, q]), 0),
            "private:x"
        );
    }

    #[test]
    fn versions_and_marks() {
        let (mut sess, f) = session();
        let cx = sess.cx(f);
        let marked = cx.atoms.intern("flash.display\u{E00A}");
        let plain = cx.atoms.intern("flash.display");
        assert_eq!(get_version(cx.atoms, marked), 10);
        assert_eq!(get_version(cx.atoms, plain), -1);
        assert_eq!(get_version(cx.atoms, Atom::EMPTY), -1);
        assert_eq!(strip_version(cx.atoms, marked), plain);
    }

    #[test]
    fn config_var_code() {
        let (mut sess, f) = session();
        let cx = sess.cx(f);
        assert_eq!(cx.get_config_var_code(), None);
        let cv = |ns: &str, name: &str, value: &str| ConfigVar {
            ns: ns.into(),
            name: name.into(),
            value: value.into(),
        };
        cx.files[f].config_vars = vec![
            cv("CONFIG", "debug", "true"),
            cv("CONFIG", "release", "false"),
            cv("X", "n", "1"),
        ];
        assert_eq!(
            cx.get_config_var_code().as_deref(),
            Some(
                "config namespace CONFIG;\nCONFIG const debug=true;\nCONFIG const release=false;\n\
                 config namespace X;\nX const n=1;\n"
            )
        );
    }

    #[test]
    fn localized_errors_carry_their_location() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        cx.set_origin("a.as");
        cx.localized_error(NO_POS, "boom", -1);
        cx.localized_warning_at("b.as", 3, 4, "careful", "src", -1);
        cx.localized_error_at(
            "c.as",
            1,
            2,
            "msg",
            "",
            ErrorCode::UnknownNamespace.code() as i32,
        );
        assert_eq!(cx.error_count(), 2);
        let d: Vec<_> = sess.diags.iter().collect();
        let loc = d[0].loc.as_ref().expect("loc");
        // No input: Java's -1 line and column.
        assert_eq!((loc.origin.as_str(), loc.line, loc.col), ("a.as", -1, -1));
        assert_eq!(d[0].code, DiagCode::Internal);
        assert_eq!(d[1].severity, Severity::Warning);
        assert_eq!(d[2].code, DiagCode::Error(ErrorCode::UnknownNamespace));
    }

    #[test]
    fn def_types_bookkeeping() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let ti = |n: u32| <TypeInfoId as crate::idx::Idx>::from_index(n as usize);
        let bits = |b: &[u32]| {
            let mut s = BitSet { bits: vec![0; 2] };
            for &i in b {
                s.bits[(i / 64) as usize] |= 1 << (i % 64);
            }
            s
        };
        cx.set_def_type(None, Some(ti(1)));
        assert!(cx.fs().def_types.is_empty());
        cx.set_def_type(Some(&bits(&[70, 3])), Some(ti(5)));
        // Only the first set bit gets the type.
        assert_eq!(cx.fs().def_types.len(), 4);
        assert_eq!(cx.fs().def_types[3], Some(ti(5)));
        cx.set_def_type(Some(&bits(&[3])), Some(ti(6)));
        assert_eq!(cx.fs().def_types[3], Some(ti(6)));
        assert_eq!(bitset::next_set_bit(Some(&bits(&[3, 70])), 4), 70);
        assert_eq!(bitset::next_set_bit(Some(&bits(&[3, 70])), 71), -1);
        assert_eq!(bitset::next_set_bit(None, 0), -1);
        assert!(bitset::is_empty(Some(&BitSet { bits: vec![0, 0] })));
    }

    #[test]
    fn unresolved_namespaces_are_queued_merged_and_processed() {
        let (mut sess, f) = session();
        let inc = sess.add_file(PathBuf::from("inc.as"));
        let mut cx = sess.cx(f);
        let get = TokenKind::Get as i32;
        let global = crate::object::new_plain(cx.sema);
        cx.push_scope(global);
        let public = cx.get_namespace(Atom::EMPTY, NsKind::Public);

        // `ns1` is a const holding a real namespace; `ns2` is unknown.
        let real_name = cx.atoms.intern("http://example.com/ns");
        let real = cx.get_namespace(real_name, NsKind::Explicit);
        let ns1 = cx.atoms.intern("ns1");
        let id = crate::object::add_variable_slot(&mut cx, global, None, 0);
        crate::object::define_name(&mut cx, global, get, ns1, public, id);
        let slot = crate::object::get_slot(&mut cx, global, id).expect("slot");
        cx.sema.slots[slot]
            .flags
            .insert(crate::slot::SlotFlags::CONST);
        cx.sema.slots[slot].set_object_value(Some(real.obj()));

        let node = cx.ast.alloc(
            f,
            7,
            asc_syntax::ast::NodeKind::Identifier(asc_syntax::ast::Identifier {
                name: ns1,
                r#ref: None,
                auth_orig_type_token: None,
            }),
        );
        let r1 = crate::reference::new(&mut cx, None, ns1, &[public], get);
        let ns2 = cx.atoms.intern("ns2");
        let r2 = crate::reference::new(&mut cx, None, ns2, &[public], get);

        let u1 = cx.get_unresolved_namespace(f, node, r1);
        // The same name and namespace names: reused.
        let r1b = crate::reference::new(&mut cx, None, ns1, &[public], get);
        assert_eq!(cx.get_unresolved_namespace(f, node, r1b), u1);
        // Queued while an include is current: lands in the outer map.
        let saved = cx.enter_file(inc);
        let u2 = cx.get_unresolved_namespace(inc, node, r2);
        cx.leave_file(saved);
        assert!(cx.files[inc].unresolved_namespaces.is_none());
        let map = cx.fs().unresolved_namespaces.clone().expect("queued");
        // TreeMap order: descending names ("…ns__1" > "…ns__0").
        assert_eq!(map.iter().map(|e| e.0).collect::<Vec<_>>(), [u2, u1]);
        assert_eq!(cx.atoms.str(cx.sema.ns_name(u1)), "__unresolved__ns__0");

        cx.process_unresolved_namespaces();
        assert!(cx.fs().unresolved_namespaces.is_none());
        assert_eq!(cx.sema.ns_name(u1), real_name);
        assert_eq!(cx.sema.ns_kind(u1), NsKind::Explicit);
        assert!(
            cx.sema
                .ns_data(u1)
                .unresolved
                .as_ref()
                .is_some_and(|u| u.resolved)
        );
        assert!(
            !cx.sema
                .ns_data(u2)
                .unresolved
                .as_ref()
                .is_some_and(|u| u.resolved)
        );
        let d: Vec<_> = sess.diags.iter().collect();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].code, DiagCode::Error(ErrorCode::UnknownNamespace));
        assert_eq!((d[0].file, d[0].pos), (Some(inc), Some(7)));
    }

    #[test]
    fn with_file_switches_def_types_and_back() {
        let (mut sess, f) = session();
        let g = sess.add_file(PathBuf::from("g.as"));
        let mut cx = sess.cx(f);
        cx.fs_mut().def_types.push(None);
        let n = cx.with_file(g, |cx| {
            assert_eq!(cx.file, g);
            cx.fs().def_types.len()
        });
        assert_eq!((n, cx.file, cx.fs().def_types.len()), (0, f, 1));
    }

    #[test]
    fn factory_host_reports_and_builds_the_as3_reference() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        FactoryHost::error(&mut cx, -1, ErrorCode::UnknownNamespace);
        FactoryHost::error(&mut cx, 12, ErrorCode::UnknownNamespace);
        let as3 = cx.atoms.intern("AS3");
        let r = FactoryHost::as3_reference(&mut cx, as3);
        let ns = cx.sema.b.as3_namespace.expect("created on first use");
        let rv = &cx.sema.refs[r];
        assert_eq!(rv.name, as3);
        assert_eq!(cx.sema.ns_sets.get(rv.namespaces), [ns]);
        assert!(rv.flags.contains(crate::reference::RefFlags::HAS_QUALIFIER));
        assert!(!rv.flags.contains(crate::reference::RefFlags::IS_ATTRID));
        assert_eq!(rv.get_kind(), TokenKind::Get as i32);
        let d: Vec<_> = sess.diags.iter().collect();
        assert_eq!((d[0].pos, d[1].pos), (None, Some(12)));
    }
}
