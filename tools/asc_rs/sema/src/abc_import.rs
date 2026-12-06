// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of AbcParser.java
//!
//! `-import x.abc`: turns an ABC (playerglobal) into a `ProgramNode` holding
//! a `BinaryProgramNode`, and builds the objects and slots FlowAnalyzer
//! would have built for its source (DESIGN.md §0.2, HELLO_PATH.md §3.3):
//!
//! - the program's `frame` is a `GlobalBuilder` object (`is_in_package`);
//! - every script trait gets a slot in it. Variables, constants, namespaces
//!   and functions also get AST nodes (`build_ast` is `true` at top level);
//! - every class becomes a `BinaryClassDefNode` (or
//!   `BinaryInterfaceDefinitionNode`) in `program.clsdefs`, with its
//!   `ClassBuilder`/`InstanceBuilder` objects and the slots of its traits
//!   (no AST below the class: `parseAbc()` passes `buildASTForClasses =
//!   false`).
//!
//! ORDERING: mirrors AbcParser.java; every slot id, var index, disp id,
//! namespace, type placeholder and node is allocated in Java's order. Do not
//! reorder.
//!
//! # Errors
//!
//! `parseAbc` catches every exception, pops the scopes it pushed and returns
//! `null` (the driver then reports `kError_InvalidAbcFile`). Here the Java
//! exceptions are [`DecodeError`]s; [`AbcParser::parse_abc`] turns one into
//! `None` the same way. The constructor does not catch: a malformed ABC
//! makes [`AbcParser::new`] fail, where Java's `readAbc` would throw out of
//! the compiler. Port failures (`unported_panic!`, decimal constants) and
//! sema invariants are panics, as everywhere else.
//!
//! # Differences in form
//!
//! - `AbcParser(Context, String)` reads the file itself; the driver's
//!   `SourceLoader` reads it here and calls [`AbcParser::new`] with the bytes
//!   (Java's `AbcParser(Context, byte[])`).
//! - Java keeps the `Context` in a field; every method here takes `cx`.
//! - `dummyFunc` is a Java `static`; here it is per parser. Creating it
//!   allocates no slot or disp id (`FunctionBuilder.build` only records the
//!   object), and `functionType()` exists before any import (the global
//!   object's `GlobalBuilder.build` creates it), so the two are the same.
//! - `main`, `getBytesFromFile` and the commented-out `dump*` helpers are
//!   not ported; `debug` is the constant `false`.

pub mod data;

#[cfg(test)]
mod tests;

use asc_abc::consts::*;
use asc_abc::optimize::DecodeError;
use asc_syntax::ast::factory::Nf;
use asc_syntax::ast::{
    self, AttributeList, BinaryProgram, ClassDefinition, FunctionCommon, FunctionSignature,
    Identifier, List, MemberExpression, Parameter, Program, RefSetId, StatementList,
    VariableBinding,
};
use asc_syntax::token::TokenKind;

use self::data::{AbcData, BinaryMn, Method, R, Trait, TraitData};
use crate::builder::{self, BuilderKind};
use crate::cx::Cx;
use crate::idx::{Atom, BuilderId, LookupMap, NodeId, ObjId, SlotId, TypeInfoId};
use crate::namespace::{NsId, NsKind};
use crate::passes::metadata::{GO_TO_CTOR_DEFINITION_HELP, GO_TO_DEFINITION_HELP};
use crate::runtime::TYPE_OBJECT;
use crate::slot::call_seq::CALL_METHOD;
use crate::slot::param::{PARAM_OPTIONAL, PARAM_REQUIRED, PARAM_REST, PARAM_VOID};
use crate::slot::{SlotFlags, SlotKind};
use crate::types::{self, TypeId};
use crate::value::{QName, Value};
use crate::{object, reference};

/// `AbcParser.DefAndSlot`: what a trait produced.
#[derive(Copy, Clone, Debug, Default)]
struct DefAndSlot {
    /// `def` (a `DefinitionNode`; `null` without `build_ast`)
    def: Option<NodeId>,
    /// `slot`
    slot: Option<SlotId>,
}

/// Java `AbcParser`.
#[derive(Debug)]
pub struct AbcParser {
    /// `abcData`
    abc_data: AbcData,
    /// `fun_names` (lookup only): the next `$N` suffix per method name.
    fun_names: LookupMap<Atom, i32>,
    /// `clsdefs_sets`
    clsdefs_sets: Vec<Vec<NodeId>>,
    /// `region_name_stack`
    region_name_stack: Vec<Atom>,
    /// `ce_unresolved_sets` (each is a `ProgramNode.ce_unresolved`)
    ce_unresolved_sets: Vec<RefSetId>,
    /// `dummyFunc` (a Java `static`, see the module docs)
    dummy_func: Option<ObjId>,
}

/// A Java `NullPointerException` (or a failed cast) inside `parseAbc`.
// java: n/a — the NullPointerException that parseAbc's catch handles
fn npe(what: &str) -> DecodeError {
    DecodeError::new(format!("NullPointerException: {what}"))
}

/// `ctx.getNodeFactory()` (which also calls `setContext(ctx)`) and a call on it.
// java: Context.java:929 getNodeFactory()
fn nf<T>(cx: &mut Cx<'_>, k: impl FnOnce(&mut Nf<'_>) -> T) -> T {
    let file = cx.file;
    cx.ast.nf.set_context(file);
    cx.nf(k)
}

/// `ob.builder` (a `null` builder is the Java NPE of the call on it).
// java: n/a — ObjectValue.builder read
fn builder_of(cx: &Cx<'_>, ob: ObjId) -> R<BuilderId> {
    cx.sema.objects[ob]
        .builder
        .ok_or_else(|| npe("ObjectValue.builder"))
}

/// `ob.getSlot(ctx, index)`, dereferenced.
// java: ObjectValue.java getSlot(Context,int) (+ the dereference of the result)
fn slot_of(cx: &mut Cx<'_>, ob: ObjId, index: i32) -> R<SlotId> {
    object::get_slot(cx, ob, index).ok_or_else(|| npe("ObjectValue.getSlot"))
}

/// `slot.setConst(b)`.
// java: Slot.java:406 setConst(boolean)
fn set_const(cx: &mut Cx<'_>, slot: SlotId, is_const: bool) {
    cx.sema.slots[slot].flags.set(SlotFlags::CONST, is_const);
}

/// `slot.setImported(b)`.
// java: Slot.java:416 setImported(boolean)
fn set_imported(cx: &mut Cx<'_>, slot: SlotId, is_imported: bool) {
    cx.sema.slots[slot]
        .flags
        .set(SlotFlags::IMPORTED, is_imported);
}

/// `slot.setDeclStyles(styles)`: a `VariableSlot` throws
/// `IllegalArgumentException`.
// java: MethodSlot.java:56 setDeclStyles(ByteList) + VariableSlot.java:90
fn set_decl_styles(cx: &mut Cx<'_>, slot: SlotId, styles: Option<Vec<u8>>) -> R<()> {
    let s = &mut cx.sema.slots[slot];
    if matches!(s.kind, SlotKind::Variable { .. }) {
        return Err(DecodeError::new(
            "IllegalArgumentException: setDeclStyles on a VariableSlot",
        ));
    }
    s.set_decl_styles(styles);
    Ok(())
}

/// `type.getDefaultTypeInfo()`.
// java: TypeValue.java getDefaultTypeInfo()
fn default_ti(cx: &mut Cx<'_>, t: TypeId) -> TypeInfoId {
    types::get_default_type_info(cx.sema, t)
}

/// `TypeValue.prototype`.
// java: n/a — TypeValue.prototype read
fn prototype_of(cx: &Cx<'_>, t: TypeId) -> Option<ObjId> {
    cx.sema.type_data(t).prototype
}

/// The `ObjectValue.name` of a namespace.
// java: n/a — ObjectValue.name read
fn ns_name(cx: &Cx<'_>, ns: NsId) -> Atom {
    cx.sema.objects[ns.obj()].name
}

impl AbcParser {
    /// `new AbcParser(cx, bytes)`: decodes the ABC tables.
    ///
    /// Java's `readAbc` lets its exceptions escape the constructor; the
    /// caller reports the error.
    // java: AbcParser.java:51 AbcParser(Context,byte[]) + :45 AbcParser(Context,String)
    pub fn new(cx: &mut Cx<'_>, bytes: &[u8]) -> Result<Self, DecodeError> {
        Ok(AbcParser {
            abc_data: AbcData::read(bytes, cx.atoms)?,
            fun_names: LookupMap::new(),
            clsdefs_sets: Vec::new(),
            region_name_stack: Vec::new(),
            ce_unresolved_sets: Vec::new(),
            dummy_func: None,
        })
    }

    /// The decoded tables.
    // java: n/a — accessor for `abcData`
    pub fn data(&self) -> &AbcData {
        &self.abc_data
    }

    /// `parseAbc()`: the `ProgramNode`, or `None` (Java `null`) when the ABC
    /// does not make sense.
    // java: AbcParser.java:69 parseAbc()
    pub fn parse_abc(&mut self, cx: &mut Cx<'_>) -> Option<NodeId> {
        self.parse_abc_with(cx, false, false)
    }

    /// `parseAbc(collectTopLevel, buildASTForClasses)`. `collect_top_level`
    /// fills `BinaryProgramNode.toplevelDefinitions`;
    /// `build_ast_for_classes` builds AST nodes for class members too (asc
    /// passes `false` for both).
    // java: AbcParser.java:86 parseAbc(boolean,boolean)
    pub fn parse_abc_with(
        &mut self,
        cx: &mut Cx<'_>,
        collect_top_level: bool,
        build_ast_for_classes: bool,
    ) -> Option<NodeId> {
        match self.try_parse_abc(cx, collect_top_level, build_ast_for_classes) {
            Ok(prog) => Some(prog),
            Err(_) => {
                // Clean up any scope we may have pushed and didn't pop when
                // the exception was thrown (`scope()` is the global object
                // once the chain is empty).
                let global = cx.global_scope();
                while cx.sema.statics.scopes.last().copied().or(global) != global {
                    cx.pop_scope();
                }
                None
            }
        }
    }

    /// The `try` block of `parseAbc(boolean, boolean)`.
    // java: AbcParser.java:88 parseAbc(boolean,boolean) (try block)
    fn try_parse_abc(
        &mut self,
        cx: &mut Cx<'_>,
        collect_top_level: bool,
        build_ast_for_classes: bool,
    ) -> R<NodeId> {
        // Create a program node that will represent the data in the abc
        // file. It won't actually be a parse tree, but it will contain the
        // correct builder objects which are usually built up by the
        // FlowAnalyzer.
        let file = cx.file;
        let program = nf(cx, |nf| {
            let stmts = nf.statement_list_concat(None, None);
            nf.binary_program(file, Some(stmts), -1)
        });
        let mut b = builder::global::new();
        if let BuilderKind::Global(g) = &mut b.kind {
            g.is_in_package = true; // cn: necessary for proper slot creation for top level functions
        }
        let b = cx.sema.new_builder(b);
        let no_type = cx.no_type();
        let frame = object::new_built(cx, b, Some(no_type));
        cx.ast.get_mut::<Program>(program).frame = Some(frame);
        cx.push_scope(frame);
        self.clsdefs_sets.push(Vec::new());
        let ce_unresolved = cx.ast.get::<Program>(program).ce_unresolved;
        self.ce_unresolved_sets.push(ce_unresolved);
        self.region_name_stack.push(Atom::EMPTY);

        for i in 0..self.abc_data.get_script_info_size() {
            self.parse_script(cx, i, program, collect_top_level, build_ast_for_classes)?;
        }

        let clsdefs = self.clsdefs_sets.pop().expect("asc: clsdefs_sets");
        let list = cx.ast.new_node_list();
        cx.ast.node_lists[list] = clsdefs;
        cx.ast.get_mut::<Program>(program).clsdefs = Some(list);
        self.ce_unresolved_sets.pop();
        self.region_name_stack.pop();
        cx.pop_scope(); // global

        // Top level functions and vars are evaluated by CE in the scope of
        // the BinaryProgramNode's frame; class definitions stay in clsdefs
        // so they are processed outside it. This builds
        // <ProgramNode <StatementList <BinaryProgramNode ...>>>.
        let prog = nf(cx, |nf| {
            let stmts = nf.statement_list(None, Some(program), -1);
            nf.program(file, Some(stmts), -1)
        });
        Ok(prog)
    }

    /// The `TypeValue` for the multiname `type_id`, or a placeholder for a
    /// type not seen yet (filled in when its class is imported), which is
    /// also queued in `ce_unresolved`.
    // java: AbcParser.java:154 getTypeFromQName(int)
    fn get_type_from_qname(&self, cx: &mut Cx<'_>, type_id: i32) -> R<TypeId> {
        if type_id == 0 {
            return Ok(cx.no_type());
        }

        let mn = self.get_binary_mn_from_cpool(cx, type_id)?;
        let typename = self.get_full_name(cx, &mn)?;
        let fullname = typename.to_java_string(cx.sema, cx.atoms);

        if cx.is_builtin(fullname) {
            return Ok(cx
                .builtin(fullname)
                .expect("asc: isBuiltin implies builtin"));
        }

        let ty = types::get_type_value(cx, &typename);
        if !cx.sema.type_data(ty).resolved {
            let ns = typename.ns.ok_or_else(|| npe("QName.ns"))?;
            let get = TokenKind::Get as i32;
            let r = reference::new_single_ns(cx, None, typename.name, ns, get);
            let set = *self
                .ce_unresolved_sets
                .last()
                .expect("asc: ce_unresolved_sets");
            cx.ast.ref_sets[set].insert(r);
        }

        // Java looks the type up a second time (`getTypeValue` again), which
        // finds the one just returned.
        Ok(ty)
    }

    // java: AbcParser.java:172 slotTrait(String,ObjectValue,int,int,int,int,boolean,boolean)
    fn slot_trait(
        &self,
        cx: &mut Cx<'_>,
        name: Atom,
        ns: NsId,
        type_id: i32,
        value_id: i32,
        value_kind: i32,
        is_const: bool,
        build_ast: bool,
    ) -> R<DefAndSlot> {
        let obj = cx.scope();
        let mut ret = DefAndSlot::default();
        let nss = [ns];

        let ty = self.get_type_from_qname(cx, type_id)?;

        let bui = builder_of(cx, obj)?;
        let var_id = builder::variable(cx, bui, obj);
        let bui = builder_of(cx, obj)?;
        let slot_id = builder::explicit_var(cx, bui, obj, name, &nss, Some(ty), None, None, var_id);

        let slot = slot_of(cx, obj, slot_id)?;
        set_const(cx, slot, is_const);
        set_imported(cx, slot, true);

        ret.slot = Some(slot);

        let mut id = None;
        let mut attr = None;

        if build_ast {
            id = Some(self.identifier_node(cx, name, ns));
            let bui = builder_of(cx, obj)?;
            attr = Some(self.attribute_list(cx, false, false, false, Some(ns), bui));
        }
        if value_kind == i32::from(CONSTANT_NAMESPACE) {
            let ns_value = self.get_namespace(cx, value_id)?;
            cx.sema.slots[slot].set_object_value(Some(ns_value.obj()));
            set_const(cx, slot, true);

            if build_ast {
                let value_name = ns_name(cx, ns_value);
                let id = id.expect("asc: build_ast made the identifier");
                ret.def = Some(nf(cx, |nf| {
                    let value = nf.literal_string(value_name, 0);
                    nf.namespace_definition(attr, id, Some(value), -1)
                }));
            }

            return Ok(ret);
        }
        if value_id != 0 {
            let value = self.get_init_value(cx, value_id, value_kind)?;
            cx.sema.slots[slot].set_object_value(value);
        }

        if build_ast {
            let id = id.expect("asc: build_ast made the identifier");
            let mut type_expr = None;
            if type_id != 0 {
                let t = self.get_binary_mn_from_cpool(cx, type_id)?;
                type_expr = Some(self.member_expr_from_mn(cx, &t)?);
            }

            let init = self.get_init_value_node(cx, value_id, value_kind)?; // (0,0) means undefined
            let tok = if is_const {
                TokenKind::Const
            } else {
                TokenKind::Var
            };
            let bind = nf(cx, |nf| {
                let ty = nf.typed_identifier(id, type_expr, -1);
                nf.variable_binding(attr, tok, ty, Some(init), -1)
            });

            let id_ref = cx.ast.get::<Identifier>(id).r#ref;
            cx.ast.get_mut::<VariableBinding>(bind).r#ref = id_ref;
            if let Some(type_expr) = type_expr {
                let type_ref = cx.ast.get::<MemberExpression>(type_expr).r#ref;
                cx.ast.get_mut::<VariableBinding>(bind).typeref = type_ref;
            }

            ret.def = Some(nf(cx, |nf| {
                let list = nf.list(None, Some(bind), -1);
                nf.variable_definition(attr, tok, list, -1)
            }));
        }
        Ok(ret)
    }

    /// A `MemberExpressionNode` naming the type `mn` (with its reference),
    /// `Vector.<T>` as an `ApplyTypeExprNode`.
    // java: AbcParser.java:237 memberExprFromMN(AbcData.BinaryMN)
    fn member_expr_from_mn(&self, cx: &mut Cx<'_>, mn: &BinaryMn) -> R<NodeId> {
        let type_name = self.get_full_name(cx, mn)?;

        let type_expr = if type_name.is_parameterized() {
            let pn_ns = type_name.ns.ok_or_else(|| npe("ParameterizedName.ns"))?;
            let base_id_node = self.identifier_node(cx, type_name.name, pn_ns);
            let param_index = *data::at(&mn.params, 0, "type name parameter")?;
            let param_mn = self.get_binary_mn_from_cpool(cx, param_index)?;
            let param_node = self.member_expr_from_mn(cx, &param_mn)?;
            let type_expr = nf(cx, |nf| {
                let list = nf.list(None, Some(param_node), -1);
                let apply = nf.apply_type_expr(base_id_node, Some(list), -1);
                nf.member_expression(None, apply, -1)
            });
            let base_ref = cx.ast.get::<Identifier>(base_id_node).r#ref;
            cx.ast.get_mut::<MemberExpression>(type_expr).r#ref = base_ref;
            let base_ref = base_ref.expect("asc: identifierNode sets the ref");
            let param_ref = cx
                .ast
                .get::<MemberExpression>(param_node)
                .r#ref
                .expect("asc: memberExprFromMN sets the ref");
            cx.sema.refs[base_ref].add_type_param(param_ref);
            type_expr
        } else {
            let ns = type_name.ns.ok_or_else(|| npe("QName.ns"))?;
            let type_id_node = self.identifier_node(cx, type_name.name, ns);
            let type_expr = nf(cx, |nf| {
                let get_node = nf.get_expression_from_ident(type_id_node, -1);
                nf.member_expression(None, get_node, -1)
            });
            let type_ref = cx.ast.get::<Identifier>(type_id_node).r#ref;
            cx.ast.get_mut::<MemberExpression>(type_expr).r#ref = type_ref;
            type_expr
        };
        Ok(type_expr)
    }

    /// Creates an identifier node, and fills in the ref with the correct
    /// reference value.
    // java: AbcParser.java:270 identifierNode(String,ObjectValue)
    fn identifier_node(&self, cx: &mut Cx<'_>, simple_name: Atom, ns: NsId) -> NodeId {
        let id = nf(cx, |nf| nf.identifier(simple_name, -1));
        let name = cx.ast.get::<Identifier>(id).name;
        let r = reference::new_single_ns(cx, None, name, ns, TokenKind::Get as i32);
        cx.ast.get_mut::<Identifier>(id).r#ref = Some(r);
        id
    }

    // java: AbcParser.java:278 methodTrait(String,ObjectValue,int,int,int,int,boolean)
    fn method_trait(
        &mut self,
        cx: &mut Cx<'_>,
        method_name: Atom,
        ns: NsId,
        meth_info: i32,
        attrs: i32,
        kind: i32,
        build_ast: bool,
    ) -> R<DefAndSlot> {
        let obj = cx.scope();
        let mut ret = DefAndSlot::default();
        let is_final = (attrs & TRAIT_FLAG_FINAL) != 0;
        let is_override = (attrs & TRAIT_FLAG_OVERRIDE) != 0;
        let names = [ns];
        let bui = builder_of(cx, obj)?;
        let method_id = builder::method(cx, bui, obj, method_name, &names, false);

        // Create the right type of method based on what kind it is. Either a
        // setter, getter, or regular method.
        let no_type = cx.no_type();
        let bui = builder_of(cx, obj)?;
        let method_slot = match kind {
            TRAIT_SETTER => builder::explicit_set(
                cx,
                bui,
                obj,
                method_name,
                &names,
                Some(no_type),
                is_final,
                is_override,
                None,
                method_id,
                None,
            ),
            TRAIT_GETTER => builder::explicit_get(
                cx,
                bui,
                obj,
                method_name,
                &names,
                Some(no_type),
                is_final,
                is_override,
                None,
                method_id,
                None,
            ),
            _ => builder::explicit_call(
                cx,
                bui,
                obj,
                method_name,
                &names,
                Some(no_type),
                is_final,
                is_override,
                None,
                method_id,
                None,
            ),
        };

        let func_obj = self.get_function_object(cx);
        let slot = slot_of(cx, obj, method_slot)?;
        cx.sema.slots[slot].value = Some(Value::Obj(func_obj));
        set_imported(cx, slot, true);

        // The internal name matters: with get/set properties several methods
        // share a name, but they must each have different internal names.
        let num = *self.fun_names.get_or_insert_with(method_name, || 0);
        let mut internal_name = cx.atoms.wtf8(method_name).to_owned();
        internal_name.push_str(&format!("${num}"));
        self.fun_names.insert(method_name, num + 1);

        let slot_id = object::get_implicit_index(cx, obj, method_slot, TokenKind::Empty as i32);
        let implied_slot = slot_of(cx, obj, slot_id)?;
        set_imported(cx, implied_slot, true);

        let n = cx.atoms.intern_wtf8(&internal_name);
        cx.sema.slots[implied_slot].set_method_name(n); //node->fexpr->internal_name;
        ret.slot = Some(implied_slot);

        let function_kind = match kind {
            TRAIT_GETTER => TokenKind::Get,
            TRAIT_SETTER => TokenKind::Set,
            _ => TokenKind::Empty,
        };

        // Come up with the function signature
        let m_info: Method = self.abc_data.get_method(meth_info)?.clone();

        let return_type_id = m_info.return_type;
        let param_type_ids = &m_info.param_types;
        let param_count = param_type_ids.len();
        let mut optional_nodes = None;
        let mut optional_count = 0;
        if m_info.get_has_optional() {
            if build_ast {
                optional_nodes = Some(self.parse_optional_params(cx, &m_info)?);
            }
            optional_count = m_info.optional_param_types.len();
        }
        let param_names = self.abc_data.get_param_names(&m_info)?;

        // Set return type
        let ret_type = self.get_type_from_qname(cx, return_type_id)?;
        let ret_ti = default_ti(cx, ret_type);
        cx.sema.slots[implied_slot].set_type(Some(ret_ti));

        let mut param_list = None;

        let mut param_types: Vec<TypeInfoId> = Vec::with_capacity(param_count);
        let mut decl_styles: Vec<u8> = Vec::with_capacity(1);

        let mut cur_optional = 0;
        for (i, &param_type_id) in param_type_ids.iter().enumerate() {
            let mut param = None;
            if build_ast {
                let mut type_mn = None;
                if param_type_id != 0 {
                    type_mn = Some(self.get_binary_mn_from_cpool(cx, param_type_id)?);
                }

                let simple_param_name = match param_names.get(i) {
                    Some(&n) => n,
                    None => cx.atoms.intern(&format!("param{}", i + 1)),
                };
                let p = self.parameter_node_mn(cx, simple_param_name, type_mn.as_ref())?;
                param = Some(p);

                param_list = Some(nf(cx, |nf| nf.parameter_list(param_list, p, -1)));
            }

            let ty = self.get_type_from_qname(cx, param_type_id)?;
            param_types.push(default_ti(cx, ty));

            // `i >= paramCount - optional_count`, in Java `int`s
            if i as i64 >= param_count as i64 - optional_count as i64 {
                if build_ast {
                    let init = *optional_nodes
                        .as_deref()
                        .and_then(|o: &[NodeId]| o.get(cur_optional))
                        .ok_or_else(|| {
                            DecodeError::new("IndexOutOfBoundsException: optional parameter")
                        })?;
                    cur_optional += 1;
                    let p = param.expect("asc: build_ast made the parameter");
                    cx.ast.get_mut::<Parameter>(p).init = Some(init);
                }
                decl_styles.push(PARAM_OPTIONAL);
            } else {
                decl_styles.push(PARAM_REQUIRED);
            }
        }

        if m_info.get_needs_rest() {
            if build_ast {
                let array_name = {
                    let array = cx.array_type();
                    cx.sema.type_data(array).qname.clone()
                };
                let rest = cx.atoms.intern("rest");
                let param = self.parameter_node_qname(cx, rest, Some(&array_name))?;
                let rest_node = nf(cx, |nf| nf.rest_parameter(param, -1));
                let Parameter { r#ref, typeref, .. } = *cx.ast.get::<Parameter>(param);
                let rp = cx.ast.get_mut::<Parameter>(rest_node);
                rp.r#ref = r#ref;
                rp.typeref = typeref;
                param_list = Some(nf(cx, |nf| nf.parameter_list(param_list, rest_node, -1)));

                // has_rest needs to be reset here: otherwise it stays true
                // for every function processed after this one.
                cx.ast.nf.has_rest = false;
            }

            let array = cx.array_type();
            param_types.push(default_ti(cx, array));
            decl_styles.push(PARAM_REST);
        }

        if !param_types.is_empty() {
            cx.sema.slots[implied_slot].types = param_types;
            set_decl_styles(cx, implied_slot, Some(decl_styles))?;
        } else {
            let void = cx.void_type();
            param_types.push(default_ti(cx, void));
            cx.sema.slots[implied_slot].types = param_types;
            cx.sema.slots[implied_slot].add_decl_style(PARAM_VOID);
        }

        if build_ast {
            let mut ret_type_node = None;
            if return_type_id != 0 {
                let ret_mn = self.get_binary_mn_from_cpool(cx, return_type_id)?;
                ret_type_node = Some(self.member_expr_from_mn(cx, &ret_mn)?);
            }
            let fsn = nf(cx, |nf| {
                nf.function_signature(param_list, ret_type_node, -1)
            });
            if let Some(ret_type_node) = ret_type_node {
                let r = cx.ast.get::<MemberExpression>(ret_type_node).r#ref;
                cx.ast.get_mut::<FunctionSignature>(fsn).typeref = r;
            }

            let id = self.identifier_node(cx, method_name, ns);
            let file = cx.file;
            let input_mark = cx.fs().input.as_ref().map(|i| i.position_of_mark());
            let fcn = nf(cx, |nf| {
                nf.function_common(file, Some(id), Some(fsn), None, -1, input_mark)
            });
            let id_ref = cx.ast.get::<Identifier>(id).r#ref;
            let fc = cx.ast.get_mut::<FunctionCommon>(fcn);
            fc.kind = function_kind;
            fc.sem.r#ref = id_ref;

            let fname = nf(cx, |nf| nf.function_name(function_kind, Some(id), -1));
            let bui = builder_of(cx, obj)?;
            let attr = self.attribute_list(cx, is_final, is_override, false, Some(ns), bui);
            let fdn = nf(cx, |nf| {
                nf.binary_function_definition(file, Some(attr), fname, fcn, -1)
            });

            ret.def = Some(fdn);
        }
        Ok(ret)
    }

    /// One function object stands for every imported method: it is only
    /// the value of method slots, and only its existence is ever checked.
    // java: AbcParser.java:474 getFunctionObject()
    fn get_function_object(&mut self, cx: &mut Cx<'_>) -> ObjId {
        if let Some(f) = self.dummy_func {
            return f;
        }
        let b = cx.sema.new_builder(builder::function::new());
        let function_type = cx.function_type();
        let f = object::new_built(cx, b, Some(function_type));
        self.dummy_func = Some(f);
        f
    }

    /// The AST of a default value.
    ///
    /// QUIRK: numbers go through `String.valueOf(double)`, so an `int`
    /// default `5` becomes the literal `"5.0"` (PORTING.md §3).
    // java: AbcParser.java:483 getInitValueNode(int,int)
    fn get_init_value_node(&self, cx: &mut Cx<'_>, value_id: i32, kind: i32) -> R<NodeId> {
        let t = match u8::try_from(kind).unwrap_or(u8::MAX) {
            CONSTANT_VOID => {
                let zero = cx.atoms.intern("0");
                nf(cx, |nf| {
                    let zero = nf.literal_number(zero, -1);
                    nf.unary_expression(TokenKind::Void, zero, -1)
                })
            }

            CONSTANT_INTEGER | CONSTANT_UINTEGER | CONSTANT_DOUBLE => {
                let val = self.get_number_from_cpool(value_id, kind)?;
                let s = cx.atoms.intern(&asc_abc::jvm::double_to_string(val));
                nf(cx, |nf| nf.literal_number(s, -1))
            }

            CONSTANT_DECIMAL => {
                self.abc_data.get_decimal(value_id)?;
                asc_abc::unported_panic!("AbcParser.getInitValueNode: decimal default value");
            }

            CONSTANT_TRUE => nf(cx, |nf| nf.literal_boolean(true, -1)),

            CONSTANT_FALSE => nf(cx, |nf| nf.literal_boolean(false, -1)),

            CONSTANT_UTF8 => {
                let s = self.get_string_from_cpool(value_id)?;
                nf(cx, |nf| nf.literal_string(s, 0))
            }

            CONSTANT_NULL => nf(cx, |nf| nf.literal_null(-1)),

            CONSTANT_NAMESPACE => {
                let ns = self.get_namespace(cx, value_id)?;
                let name = ns_name(cx, ns);
                nf(cx, |nf| nf.literal_string(name, 0))
            }

            _ => nf(cx, |nf| nf.literal_string(Atom::EMPTY, 0)),
        };
        Ok(t)
    }

    /// The value object of a default value (`None` for an unknown kind).
    ///
    /// QUIRK: numbers go through `String.valueOf(double)`: an imported
    /// `const X:int = 5` has the value `"5.0"` with type `int` (PORTING.md §3).
    // java: AbcParser.java:537 getInitValue(int,int)
    fn get_init_value(&self, cx: &mut Cx<'_>, value_id: i32, kind: i32) -> R<Option<ObjId>> {
        let ov = match u8::try_from(kind).unwrap_or(u8::MAX) {
            CONSTANT_VOID => {
                let void = cx.void_type();
                prototype_of(cx, void)
            }

            CONSTANT_INTEGER => {
                let intval = self.get_number_from_cpool(value_id, kind)?;
                let s = cx.atoms.intern(&asc_abc::jvm::double_to_string(intval));
                let int = cx.int_type();
                Some(object::new_value(cx.sema, s, Some(int)))
            }
            CONSTANT_UINTEGER => {
                let uintval = self.get_number_from_cpool(value_id, kind)?;
                let s = cx.atoms.intern(&asc_abc::jvm::double_to_string(uintval));
                let uint = cx.uint_type();
                Some(object::new_value(cx.sema, s, Some(uint)))
            }
            CONSTANT_DOUBLE => {
                let val = self.get_number_from_cpool(value_id, kind)?;
                let s = cx.atoms.intern(&asc_abc::jvm::double_to_string(val));
                let double = cx.double_type();
                Some(object::new_value(cx.sema, s, Some(double)))
            }

            CONSTANT_DECIMAL => {
                self.abc_data.get_decimal(value_id)?;
                asc_abc::unported_panic!("AbcParser.getInitValue: decimal constant");
            }

            CONSTANT_TRUE => Some(cx.boolean_true()),

            CONSTANT_FALSE => Some(cx.boolean_false()),

            CONSTANT_UTF8 => {
                let s = self.get_string_from_cpool(value_id)?;
                let string = cx.string_type();
                Some(object::new_value(cx.sema, s, Some(string)))
            }

            CONSTANT_NULL => {
                let null = cx.null_type();
                prototype_of(cx, null)
            }

            CONSTANT_NAMESPACE => Some(self.get_namespace(cx, value_id)?.obj()),

            _ => None,
        };
        Ok(ov)
    }

    // java: AbcParser.java:594 parseOptionalParams(AbcData.Method)
    fn parse_optional_params(&self, cx: &mut Cx<'_>, method_info: &Method) -> R<Vec<NodeId>> {
        let optional_values = &method_info.optional_param_types;
        let optional_kinds = &method_info.optional_param_kinds;

        let mut optionals = Vec::with_capacity(optional_values.len());
        for (i, &value_index) in optional_values.iter().enumerate() {
            let value_kind = *data::at(optional_kinds, i as i32, "optional parameter kind")?;
            let current_node = self.get_init_value_node(cx, value_index, value_kind)?;
            optionals.push(current_node);
        }
        Ok(optionals)
    }

    /// `parameterNode(String, QName)` (the `...rest` parameter).
    // java: AbcParser.java:611 parameterNode(String,QName)
    fn parameter_node_qname(
        &self,
        cx: &mut Cx<'_>,
        simple_param_name: Atom,
        type_name: Option<&QName>,
    ) -> R<NodeId> {
        let public = cx.public_namespace();
        let id = self.identifier_node(cx, simple_param_name, public);
        let mut ty = None;
        let mut param_type = None;

        if let Some(type_name) = type_name {
            let ns = type_name.ns.ok_or_else(|| npe("QName.ns"))?;
            let t = self.identifier_node(cx, type_name.name, ns);
            ty = Some(t);
            param_type = Some(nf(cx, |nf| {
                let get_node = nf.get_expression_from_ident(t, -1);
                nf.member_expression(None, get_node, -1)
            }));
        }
        let param = nf(cx, |nf| {
            nf.parameter(TokenKind::Var, Some(id), param_type, None, -1)
        });
        if let Some(ty) = ty {
            let r = cx.ast.get::<Identifier>(ty).r#ref;
            cx.ast.get_mut::<Parameter>(param).typeref = r;
        }
        let r = cx.ast.get::<Identifier>(id).r#ref;
        cx.ast.get_mut::<Parameter>(param).r#ref = r;

        Ok(param)
    }

    /// `parameterNode(String, AbcData.BinaryMN)`.
    // java: AbcParser.java:633 parameterNode(String,AbcData.BinaryMN)
    fn parameter_node_mn(
        &self,
        cx: &mut Cx<'_>,
        simple_param_name: Atom,
        type_mn: Option<&BinaryMn>,
    ) -> R<NodeId> {
        let public = cx.public_namespace();
        let id = self.identifier_node(cx, simple_param_name, public);

        let mut param_type = None;
        if let Some(type_mn) = type_mn {
            param_type = Some(self.member_expr_from_mn(cx, type_mn)?);
        }
        let param = nf(cx, |nf| {
            nf.parameter(TokenKind::Var, Some(id), param_type, None, -1)
        });
        if let Some(param_type) = param_type {
            let r = cx.ast.get::<MemberExpression>(param_type).r#ref;
            cx.ast.get_mut::<Parameter>(param).typeref = r;
        }
        let r = cx.ast.get::<Identifier>(id).r#ref;
        cx.ast.get_mut::<Parameter>(param).r#ref = r;

        Ok(param)
    }

    /// The attributes a definition in `ns` would have had in source.
    // java: AbcParser.java:652 attributeList(boolean,boolean,boolean,ObjectValue,Builder)
    fn attribute_list(
        &self,
        cx: &mut Cx<'_>,
        is_final: bool,
        is_override: bool,
        is_dynamic: bool,
        ns: Option<NsId>,
        builder: BuilderId,
    ) -> NodeId {
        let attr = nf(cx, |nf| {
            let item = nf.literal_string(Atom::EMPTY, 0);
            nf.attribute_list(item, None, -1)
        });

        let is_class_builder = cx.sema.builders[builder].as_class().is_some();
        {
            let a = cx.ast.get_mut::<AttributeList>(attr);
            a.has_final = is_final;
            a.has_override = is_override;
            a.has_dynamic = is_dynamic;

            // Statics are built by classbuilder, non statics by instancebuilder
            if is_class_builder {
                a.has_static = true;
            }
        }
        let Some(ns) = ns else {
            return attr;
        };

        let public = cx.public_namespace();
        let o = ns.obj();
        let (has_public, has_internal, has_protected, has_private, user_ns) = if ns == public
            || (object::get_namespace_kind(cx.sema, o) == NsKind::Public
                && object::is_package(cx.sema, o))
        {
            // Only package public namespaces will have been qualified with
            // the 'public' access specifier. User defined namespaces may
            // also be public namespaces in the cpool, but they will not be
            // package namespaces.
            (true, false, false, false, false)
        } else if object::is_internal(cx.sema, o) {
            (false, true, false, false, false)
        } else if object::is_protected(cx.sema, o) {
            (false, false, true, false, false)
        } else if object::is_private(cx.sema, o) {
            (false, false, false, true, false)
        } else {
            let classname_ns = cx.sema.builders[builder].c.classname.as_ref().map(|c| c.ns);
            if classname_ns.is_some_and(|c| c == Some(ns)) {
                (true, false, false, false, false)
            } else {
                (false, false, false, false, true)
            }
        };
        let a = cx.ast.get_mut::<AttributeList>(attr);
        a.has_public |= has_public;
        a.has_internal |= has_internal;
        a.has_protected |= has_protected;
        a.has_private |= has_private;
        if user_ns {
            a.namespaces.push(o);
        }
        attr
    }

    /// The `QName` (or `ParameterizedName`) of a multiname.
    ///
    /// QUIRK: Java asserts (disabled) that the name has one namespace; for a
    /// `Multiname` the namespace-*set* id is read as a namespace id.
    // java: AbcParser.java:690 getFullName(AbcData.BinaryMN)
    fn get_full_name(&self, cx: &mut Cx<'_>, mn: &BinaryMn) -> R<QName> {
        if mn.kind == CONSTANT_TYPENAME {
            let base = self.get_binary_mn_from_cpool(cx, mn.base_mn)?;
            let base_qn = self.get_full_name(cx, &base)?;
            let mut params = Vec::with_capacity(mn.params.len());

            for &p in mn.params.iter() {
                let p_mn = self.get_binary_mn_from_cpool(cx, p)?;
                params.push(self.get_full_name(cx, &p_mn)?);
            }
            Ok(QName::new_parameterized(params, base_qn.ns, base_qn.name))
        } else {
            let full_name = self.get_string_from_cpool(mn.name_id)?;
            let ns = self.get_namespace(cx, mn.ns_id)?;
            Ok(cx.compute_qualified_name("", full_name, ns.obj(), TokenKind::Empty as i32))
        }
    }

    /// A class trait: the class and instance objects, the class slot, and
    /// the traits of both. `None` (Java `null`) for a bad class index.
    // java: AbcParser.java:714 classTrait(String,ObjectValue,int,int,boolean)
    fn class_trait(
        &mut self,
        cx: &mut Cx<'_>,
        class_name: Atom,
        ns: NsId,
        class_id: i32,
        build_ast: bool,
    ) -> R<Option<DefAndSlot>> {
        if class_id >= self.abc_data.get_class_info_size() || class_id < 0 {
            return Ok(None);
        }

        let mut ret = DefAndSlot::default();
        let current_scope = cx.scope();

        let mut ns = ns;
        let region_name = *self
            .region_name_stack
            .last()
            .expect("asc: region_name_stack");
        if region_name != Atom::EMPTY {
            let mut s = cx.atoms.wtf8(region_name).to_owned();
            s.push_str("/");
            s.push_wtf8(cx.atoms.wtf8(ns_name(cx, ns)));
            let name = cx.atoms.intern_wtf8(&s);
            ns = cx.get_namespace(name, NsKind::Public);
        }

        // Instance info
        let iinfo = self.abc_data.get_instance_info(class_id)?.clone();

        let instance_mn = self.get_binary_mn_from_cpool(cx, iinfo.name_index)?;
        let full_name = self.get_full_name(cx, &instance_mn)?;
        let full_name_string = full_name.to_java_string(cx.sema, cx.atoms);

        let super_id = iinfo.super_index;
        let has_super = super_id != 0;
        let mut super_name = None;
        let mut simple_super_name = Atom::EMPTY;
        let mut super_namespace = None;
        if has_super {
            let super_mn = self.get_binary_mn_from_cpool(cx, super_id)?;

            super_namespace = Some(self.get_namespace(cx, super_mn.ns_id)?);
            super_name = Some(self.get_full_name(cx, &super_mn)?);
            simple_super_name = self.get_string_from_cpool(super_mn.name_id)?;
        }

        let flags = iinfo.flags;

        let mut interface_nodes = None;
        for &int_index in iinfo.interfaces.iter() {
            let int_mn = self.get_binary_mn_from_cpool(cx, int_index)?;
            let simple_int_name = self.get_string_from_cpool(int_mn.name_id)?;
            let int_namespaces = if int_mn.ns_is_set {
                self.get_namespaces(cx, int_mn.ns_id)?
            } else {
                vec![self.get_namespace(cx, int_mn.ns_id)?]
            };

            let ident = nf(cx, |nf| nf.identifier(simple_int_name, -1));

            let r = reference::new(
                cx,
                None,
                simple_int_name,
                &int_namespaces,
                TokenKind::Get as i32,
            );
            cx.ast.get_mut::<Identifier>(ident).r#ref = Some(r);
            let interface_node = nf(cx, |nf| {
                let get_node = nf.get_expression_from_ident(ident, -1);
                nf.member_expression(None, get_node, -1)
            });
            cx.ast.get_mut::<MemberExpression>(interface_node).r#ref = Some(r);
            let list = nf(cx, |nf| nf.list(interface_nodes, Some(interface_node), -1));
            cx.ast
                .get_mut::<List>(list)
                .values
                .push(Some(ast::Value::Ref(r)));
            interface_nodes = Some(list);
        }

        let is_final = (flags & CLASS_FLAG_FINAL) != 0;
        let is_dynamic = (flags & CLASS_FLAG_SEALED) == 0;
        let is_interface = (flags & CLASS_FLAG_INTERFACE) != 0;

        let id_node = nf(cx, |nf| nf.identifier(class_name, -1));
        let id_name = cx.ast.get::<Identifier>(id_node).name;
        let id_ref = reference::new_single_ns(cx, None, id_name, ns, TokenKind::Get as i32);
        cx.ast.get_mut::<Identifier>(id_node).r#ref = Some(id_ref);

        let current_bui = builder_of(cx, current_scope)?;
        let attr = self.attribute_list(cx, is_final, false, is_dynamic, Some(ns), current_bui);
        let stmt_list = nf(cx, |nf| nf.statement_list_concat(None, None));

        let file = cx.file;
        let cdn = nf(cx, |nf| {
            if is_interface {
                nf.binary_interface_definition(file, Some(attr), id_node, None, Some(stmt_list), -1)
            } else {
                nf.binary_class_definition(file, Some(attr), id_node, None, Some(stmt_list), -1)
            }
        });
        let public = cx.public_namespace();
        let protected = cx.get_namespace(full_name_string, NsKind::Protected);
        let static_protected = cx.get_namespace(full_name_string, NsKind::StaticProtected);
        let private = cx.get_namespace(full_name_string, NsKind::Private);
        let full_ns = full_name.ns.ok_or_else(|| npe("QName.ns"))?;
        let full_ns_name = ns_name(cx, full_ns);
        let default = cx.get_namespace(full_ns_name, NsKind::Internal);
        {
            let c = cx.ast.get_mut::<ClassDefinition>(cdn);
            c.r#ref = Some(id_ref);
            c.interfaces = interface_nodes;
            c.public_namespace = Some(public.obj());
            c.protected_namespace = Some(protected.obj());
            c.static_protected_namespace = Some(static_protected.obj());
            c.private_namespace = Some(private.obj());
            c.default_namespace = Some(default.obj());
        }

        let is_builtin = cx.is_builtin(full_name_string);
        let cframe;
        let iframe;
        if is_builtin {
            cframe = cx
                .builtin(full_name_string)
                .expect("asc: isBuiltin implies builtin");
            iframe = prototype_of(cx, cframe).ok_or_else(|| npe("builtin prototype"))?;
        } else {
            let cb =
                builder::class::new(full_name.clone(), Some(protected), Some(static_protected));
            let cb = cx.sema.new_builder(cb);
            cframe = types::define_type_value(cx, cb, full_name.clone(), TYPE_OBJECT);

            let mut ib = builder::instance::new(full_name);
            if let Some(i) = ib.as_instance_mut() {
                i.can_early_bind = false;
            }
            let ib = cx.sema.new_builder(ib);
            iframe = object::new_built(cx, ib, Some(cframe));
            cx.sema.type_data_mut(cframe).prototype = Some(iframe);

            let c = cx.ast.get_mut::<ClassDefinition>(cdn);
            c.debug_name = Some(full_name_string);
            // Make sure the ClassBuilder and InstanceBuilders get cleaned up
            c.owns_cframe = true;
        }
        {
            let c = cx.ast.get_mut::<ClassDefinition>(cdn);
            c.cframe = Some(cframe.obj());
            c.iframe = Some(iframe);
        }

        let cbui = builder_of(cx, cframe.obj())?;
        if is_interface {
            set_is_interface(cx, cbui)?;
        }
        let ibui = builder_of(cx, iframe)?;
        cx.sema.builders[ibui].c.is_dynamic = is_dynamic;
        cx.sema.builders[cbui].c.is_dynamic = is_dynamic;
        cx.sema.builders[ibui].c.is_final = is_final;
        cx.sema.builders[cbui].c.is_final = is_final;

        self.clsdefs_sets
            .last_mut()
            .expect("asc: clsdefs_sets")
            .push(cdn);

        if has_super {
            let super_name = super_name.expect("asc: has_super");
            let super_string = super_name.to_java_string(cx.sema, cx.atoms);
            let baseclass = nf(cx, |nf| nf.literal_string(super_string, -1));
            cx.ast.get_mut::<ClassDefinition>(cdn).baseclass = Some(baseclass);
            if cx.is_builtin(super_string) {
                // Set the super type, this important for int/uint which
                // derive from Number
                let super_type = cx
                    .builtin(super_string)
                    .expect("asc: isBuiltin implies builtin");
                cx.sema.type_data_mut(cframe).baseclass = Some(super_type);
                let public = cx.public_namespace();
                let baseref =
                    reference::new_single_ns(cx, None, super_string, public, TokenKind::Get as i32);
                cx.ast.get_mut::<ClassDefinition>(cdn).baseref = Some(baseref);
            } else {
                let super_namespace = super_namespace.expect("asc: has_super");
                let baseref = reference::new_single_ns(
                    cx,
                    None,
                    simple_super_name,
                    super_namespace,
                    TokenKind::Get as i32,
                );
                cx.ast.get_mut::<ClassDefinition>(cdn).baseref = Some(baseref);
                reference::get_slot(cx, baseref, TokenKind::Get as i32);

                let super_type = self.get_type_from_qname(cx, super_id)?;
                cx.sema.type_data_mut(cframe).baseclass = Some(super_type);
            }
        } else if cframe != cx.object_type() {
            let object_name = cx.atoms.intern("Object");
            let baseclass = nf(cx, |nf| {
                let id = nf.identifier(object_name, -1);
                let get = nf.get_expression_from_ident(id, -1);
                nf.member_expression(None, get, -1)
            });
            cx.ast.get_mut::<ClassDefinition>(cdn).baseclass = Some(baseclass);
            let object_type = cx.object_type();
            cx.sema.type_data_mut(cframe).baseclass = Some(object_type);
        } else {
            cx.ast.get_mut::<ClassDefinition>(cdn).baseclass = None;
            cx.sema.type_data_mut(cframe).baseclass = None;
        }

        let current_bui = builder_of(cx, current_scope)?;
        let var_id = builder::variable(cx, current_bui, current_scope);
        let type_type = cx.type_type();
        let current_bui = builder_of(cx, current_scope)?;
        let slot_id = builder::explicit_var_single_ns(
            cx,
            current_bui,
            current_scope,
            class_name,
            ns,
            Some(type_type),
            None,
            None,
            var_id,
        );
        let slot = slot_of(cx, current_scope, slot_id)?;
        cx.sema.slots[slot].set_object_value(Some(cframe.obj()));
        set_imported(cx, slot, true);
        set_const(cx, slot, true); // all class definitions are const.

        ret.slot = Some(slot);

        let current_bui = builder_of(cx, current_scope)?;
        builder::implicit_call(
            cx,
            current_bui,
            current_scope,
            slot_id,
            Some(cframe),
            CALL_METHOD,
            None,
            None,
        );
        let current_bui = builder_of(cx, current_scope)?;
        builder::implicit_construct(
            cx,
            current_bui,
            current_scope,
            slot_id,
            Some(cframe),
            CALL_METHOD,
            None,
            None,
        );

        if is_interface {
            set_is_interface(cx, cbui)?;
            cx.sema.slots[slot].aux_mut().impl_node = Some(cdn);
        }

        self.clsdefs_sets.push(Vec::new());

        self.region_name_stack.push(full_name_string);

        cx.push_static_class_scopes(cdn); // class
        {
            cx.push_scope(iframe); // instance
            {
                let instance_stmts = nf(cx, |nf| nf.statement_list_concat(None, None));
                // Traits for the instance
                self.parse_traits(
                    cx,
                    &iinfo.itraits,
                    instance_stmts,
                    build_ast,
                    None,
                    build_ast,
                )?;
                let items: Vec<NodeId> = cx
                    .ast
                    .get::<StatementList>(instance_stmts)
                    .items
                    .iter()
                    .flatten()
                    .copied()
                    .collect();
                let instanceinits = cx.ast.new_node_list();
                cx.ast.node_lists[instanceinits] = items;
                cx.ast.get_mut::<ClassDefinition>(cdn).instanceinits = Some(instanceinits);
                // Add nodes for the constructor, which doesn't have a traits
                // entry.
                let construct = cx.atoms.intern("$construct");
                let public = cx.public_namespace();
                let d =
                    self.method_trait(cx, construct, public, iinfo.init_index, 0, 0, build_ast)?;
                if build_ast {
                    let iinit_node = d.def.expect("asc: build_ast made the definition");
                    cx.ast.node_lists[instanceinits].push(iinit_node);
                }

                let implied_idx =
                    object::get_implicit_index(cx, current_scope, slot_id, TokenKind::New as i32);
                if let Some(class_slot) = object::get_slot(cx, current_scope, implied_idx) {
                    let d_slot = d.slot.expect("asc: methodTrait returns its slot");
                    let types = cx.sema.slots[d_slot].types.clone();
                    let styles = cx.sema.slots[d_slot].get_decl_styles().map(<[u8]>::to_vec);
                    cx.sema.slots[class_slot].types = types;
                    set_decl_styles(cx, class_slot, styles)?;
                }
            }
            cx.pop_scope(); // instance

            let cinfo = self.abc_data.get_class_info(class_id)?.clone();
            let statements = cx.ast.get::<ClassDefinition>(cdn).statements;
            let statements = statements.ok_or_else(|| npe("ClassDefinitionNode.statements"))?;
            // Traits for the class (statics)
            self.parse_traits(cx, &cinfo.ctraits, statements, build_ast, None, build_ast)?;
        }
        cx.pop_static_class_scopes(cdn); //class

        self.clsdefs_sets.pop();
        self.region_name_stack.pop();

        ret.def = Some(cdn);
        Ok(Some(ret))
    }

    /// Turns `traits` into slots (and nodes in `statements` with
    /// `build_ast`). With `prog`, also fills its `toplevelDefinitions`.
    // java: AbcParser.java:937 parseTraits(AbcData.Trait[],StatementListNode,boolean,BinaryProgramNode,boolean)
    fn parse_traits(
        &mut self,
        cx: &mut Cx<'_>,
        traits: &[Trait],
        statements: NodeId,
        build_ast: bool,
        prog: Option<NodeId>,
        build_ast_for_classes: bool,
    ) -> R<()> {
        for t in traits {
            let mn = self.get_binary_mn_from_cpool(cx, t.name_index)?;
            let name = self.get_string_from_cpool(mn.name_id)?;
            let ns = self.get_namespace_from_multiname(cx, &mn)?;

            let mut d = None;
            match (t.get_tag(), t.data) {
                (
                    TRAIT_VAR | TRAIT_CONST,
                    TraitData::Slot {
                        type_name,
                        value_index,
                        value_kind,
                        ..
                    },
                ) => {
                    let ds = self.slot_trait(
                        cx,
                        name,
                        ns,
                        type_name,
                        value_index,
                        value_kind,
                        t.is_const_trait(),
                        build_ast,
                    )?;
                    if build_ast {
                        push_item(cx, statements, ds.def);
                    }
                    if let Some(prog) = prog {
                        add_toplevel_definition(cx, prog, ns, name);
                    }
                    d = Some(ds);
                }

                (TRAIT_METHOD | TRAIT_GETTER | TRAIT_SETTER, TraitData::Method { method, .. }) => {
                    let attrs = t.get_attrs();
                    let ds =
                        self.method_trait(cx, name, ns, method, attrs, t.get_tag(), build_ast)?;
                    if build_ast {
                        push_item(cx, statements, ds.def);
                    }
                    if let Some(prog) = prog {
                        add_toplevel_definition(cx, prog, ns, name);
                    }
                    d = Some(ds);
                }

                (TRAIT_CLASS, TraitData::Class { class_id, .. }) => {
                    d = self.class_trait(cx, name, ns, class_id, build_ast_for_classes)?;
                    if let Some(prog) = prog {
                        add_toplevel_definition(cx, prog, ns, name);
                    }
                }

                // TRAIT_Function: currently unused
                _ => {}
            }

            if let (true, Some(d)) = (t.has_metadata(), d) {
                let metadata = t.metadata.as_deref().unwrap_or_default();
                for &meta_index in metadata {
                    let meta_node = self.parse_metadata_info(cx, meta_index)?;

                    if let Some(def) = d.def {
                        cx.ast.get_mut::<ast::MetaData>(meta_node).def = Some(def);
                        ast::query::add_meta_data_node(cx.ast, def, meta_node);
                        if build_ast {
                            // Also in the def's own list, but needed here
                            // too.
                            push_item(cx, statements, Some(meta_node));
                        }
                    }

                    if let Some(slot) = d.slot {
                        let md = cx.ast.get::<ast::MetaData>(meta_node).md;
                        let md_id = md.and_then(|m| cx.sema.metadata[m].id);
                        // Java compares interned strings by identity.
                        let is_help = |s: &str| md_id.is_some() && md_id == cx.atoms.get(s);
                        // Don't add the go_to_def metadata: it is never
                        // needed by the compiler (just a hint for tools)
                        // and takes up a ton of memory.
                        if !is_help(GO_TO_CTOR_DEFINITION_HELP) && !is_help(GO_TO_DEFINITION_HELP) {
                            cx.sema.slots[slot].add_metadata_node(md);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The namespace of a multiname; for a set (all one URI modulo version
    /// marks) the shortest name, which is the unmarked URI.
    // java: AbcParser.java:1025 getNamespaceFromMultiname(AbcData.BinaryMN)
    fn get_namespace_from_multiname(&self, cx: &mut Cx<'_>, mn: &BinaryMn) -> R<NsId> {
        let ns = if mn.ns_is_set {
            let ns_set = self.get_namespaces(cx, mn.ns_id)?;
            if ns_set.len() > 1 {
                // they should all have the same URI modulo version maker
                let mut ns: Option<NsId> = None;
                for &t in &ns_set {
                    let shorter = match ns {
                        None => true,
                        Some(n) => {
                            let tl = asc_abc::jvm::utf16_len(cx.atoms.wtf8(ns_name(cx, t)));
                            let nl = asc_abc::jvm::utf16_len(cx.atoms.wtf8(ns_name(cx, n)));
                            tl < nl
                        }
                    };
                    if shorter {
                        ns = Some(t); // the unmarked uri is always the shortest, so return it
                    }
                }
                ns.expect("asc: a set of two or more has a shortest element")
            } else {
                *ns_set.first().ok_or_else(|| {
                    DecodeError::new("IndexOutOfBoundsException: empty namespace set")
                })?
            }
        } else {
            self.get_namespace(cx, mn.ns_id)?
        };
        Ok(ns)
    }

    /// At top level always want `build_ast`.
    // java: AbcParser.java:1049 parseScript(int,BinaryProgramNode,boolean,boolean)
    fn parse_script(
        &mut self,
        cx: &mut Cx<'_>,
        script_index: i32,
        program: NodeId,
        collect_top_level: bool,
        build_ast_for_classes: bool,
    ) -> R<()> {
        if script_index < 0 || script_index >= self.abc_data.get_script_info_size() {
            return Ok(());
        }

        let s = self.abc_data.get_script_info(script_index)?.clone();
        let statements = cx
            .ast
            .get::<Program>(program)
            .statements
            .ok_or_else(|| npe("ProgramNode.statements"))?;
        self.parse_traits(
            cx,
            &s.traits,
            statements,
            true,
            collect_top_level.then_some(program),
            build_ast_for_classes,
        )
    }

    // java: AbcParser.java:1063 parseMetadataInfo(int)
    fn parse_metadata_info(&mut self, cx: &mut Cx<'_>, index: i32) -> R<NodeId> {
        let meta_node = nf(cx, |nf| nf.meta_data(None, -1));
        let md = self.abc_data.get_metadata(index, cx.sema)?;
        cx.ast.get_mut::<ast::MetaData>(meta_node).md = Some(md);
        Ok(meta_node)
    }

    // java: AbcParser.java:1072 getStringFromCPool(int)
    fn get_string_from_cpool(&self, id: i32) -> R<Atom> {
        self.abc_data.get_string(id)
    }

    /// The number as a double (`0.0` for any other kind, silently).
    // java: AbcParser.java:1082 getNumberFromCPool(int,int)
    fn get_number_from_cpool(&self, id: i32, kind: i32) -> R<f64> {
        let ret = match u8::try_from(kind).unwrap_or(u8::MAX) {
            CONSTANT_INTEGER => f64::from(self.abc_data.get_int(id)?),
            CONSTANT_UINTEGER => (self.abc_data.get_uint(id)? & 0xFFFF_FFFF) as f64,
            CONSTANT_DOUBLE => self.abc_data.get_double(id)?,
            _ => 0.0,
        };
        Ok(ret)
    }

    // java: AbcParser.java:1104 getBinaryMNFromCPool(int)
    fn get_binary_mn_from_cpool(&self, cx: &Cx<'_>, index: i32) -> R<BinaryMn> {
        self.abc_data.get_name(index, cx.atoms)
    }

    // java: AbcParser.java:1109 getNamespaces(int)
    fn get_namespaces(&self, cx: &mut Cx<'_>, namespace_set_id: i32) -> R<Vec<NsId>> {
        let ns_ids = self.abc_data.get_namespace_set(namespace_set_id)?.to_vec();
        let mut val = Vec::with_capacity(ns_ids.len());
        for id in ns_ids {
            val.push(self.get_namespace(cx, id)?);
        }
        Ok(val)
    }

    /// The namespace object for pool entry `namespace_id` (`*` for 0).
    // java: AbcParser.java:1120 getNamespace(int)
    fn get_namespace(&self, cx: &mut Cx<'_>, namespace_id: i32) -> R<NsId> {
        if namespace_id == 0 {
            return Ok(cx.any_namespace());
        }
        let n = self.abc_data.get_namespace(namespace_id)?;
        let kind = n.ns_kind;
        let uri = self.abc_data.namespace_name(n)?;

        let ns = match kind {
            CONSTANT_NAMESPACE => cx.get_namespace(uri, NsKind::Public),
            CONSTANT_PACKAGENAMESPACE => {
                let ns = cx.get_namespace(uri, NsKind::Public);
                object::set_package(cx.sema, ns.obj(), true);
                ns
            }
            CONSTANT_PROTECTEDNAMESPACE => cx.get_namespace(uri, NsKind::Protected),
            CONSTANT_PACKAGEINTERNALNS => cx.get_namespace(uri, NsKind::Internal),
            CONSTANT_PRIVATENAMESPACE => cx.get_namespace(uri, NsKind::Private),
            CONSTANT_EXPLICITNAMESPACE => cx.get_namespace(uri, NsKind::Explicit),
            CONSTANT_STATICPROTECTEDNS => cx.get_namespace(uri, NsKind::StaticProtected),
            _ => {
                return Err(DecodeError::new(format!(
                    "IllegalStateException: Invalid kind:{}",
                    kind as i8
                )));
            }
        };
        Ok(ns)
    }
}

/// `((ClassBuilder) cframe.builder).is_interface = true` (a failed cast is
/// Java's `ClassCastException`).
// java: AbcParser.java:833 classTrait (the ClassBuilder cast)
fn set_is_interface(cx: &mut Cx<'_>, cbui: BuilderId) -> R<()> {
    cx.sema.builders[cbui]
        .as_class_mut()
        .ok_or_else(|| DecodeError::new("ClassCastException: not a ClassBuilder"))?
        .is_interface = true;
    Ok(())
}

/// `statements.items.add(node)`.
// java: n/a — StatementListNode.items.add
fn push_item(cx: &mut Cx<'_>, statements: NodeId, node: Option<NodeId>) {
    cx.ast.get_mut::<StatementList>(statements).items.push(node);
}

/// `prog.toplevelDefinitions.add(new QName(ns, name))`.
// java: AbcParser.java:953 parseTraits (toplevelDefinitions.add)
fn add_toplevel_definition(cx: &mut Cx<'_>, prog: NodeId, ns: NsId, name: Atom) {
    cx.ast
        .get_mut::<BinaryProgram>(prog)
        .toplevel_definitions
        .push((ns.obj(), name));
}

/// `new AbcParser(cx, bytes).parseAbc()`: the program of an imported ABC,
/// `Ok(None)` when `parseAbc` gives up (Java `null`, reported by the driver
/// as `kError_InvalidAbcFile`), `Err` when the ABC cannot even be decoded
/// (Java's constructor throws).
// java: Compiler.java:101 compile(…) (new AbcParser(cx2, filespec).parseAbc())
pub fn parse_abc(cx: &mut Cx<'_>, bytes: &[u8]) -> Result<Option<NodeId>, DecodeError> {
    let mut parser = AbcParser::new(cx, bytes)?;
    Ok(parser.parse_abc(cx))
}
