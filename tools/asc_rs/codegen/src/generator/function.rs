// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (function) + Emitter.java (method state)
//!
//! Owner: WP H3. The `evaluate` arms for `BinaryFunctionDefinitionNode`, `FunctionDefinitionNode`, `FunctionCommonNode`, `FunctionNameNode`, `FunctionSignatureNode`, `ParameterNode`, `ParameterListNode`, `RestParameterNode`,
//! and the method helpers shared by the H3 arms: the stack frames
//! (`pushStackFrame`/`popStackFrame`), `doCtorSetup`, `GetActivationObject`,
//! `getRegisterOffset`, `StoreDefaultValue`, and the `Emitter` base methods
//! that keep `doing_method` (`StartMethod`/`FinishMethod`).
//!
//! Java's `if (debug)` trace blocks are dropped (`debug` is `false`,
//! PORTING.md §5). Java's `assert(false)` arms return `null` (asc runs
//! without `-ea`).

use asc_sema::Cx;
use asc_sema::idx::{Atom, FileId, NodeId, ObjId, SlotId, TypeInfoId};
use asc_sema::reference;
use asc_sema::runtime::{
    TYPE_DECIMAL, TYPE_DOUBLE, TYPE_INT, TYPE_NONE, TYPE_OBJECT, TYPE_UINT_EXTERNAL,
};
use asc_sema::slot::SlotKind;
use asc_sema::types::{ti_get_name_cx, ti_get_type_id};
use asc_sema::value::{ObjFlags, Value};
use asc_syntax::ast::{
    FunctionCommon, FunctionDefinition, FunctionSignature, Identifier, NodeTag, NumberConstant,
    PackageDefinition, Parameter, ParameterList, TokenKind, query,
};

use super::{CodeGenerator, NAN_DOUBLE, StackFrame, ZERO_INT, ZERO_UINT};

/// Java `Context cx = node.cx;` (switch to the original context): the arm
/// runs with the node's file as the current file. Returns the file to
/// switch back to. Java uses the other `Context` object as it is, without
/// `switchToContext`, so only the current file changes.
// java: n/a — `Context cx = node.cx;` (a local in Java; here the current file of `cx`)
pub(super) fn switch_to_node_cx(cx: &mut Cx, node: NodeId) -> FileId {
    let f = cx.ast[node].file;
    std::mem::replace(&mut cx.file, f)
}

/// `slot instanceof MethodSlot` (`null` is not).
// java: n/a — `getSlot instanceof MethodSlot`
fn is_method_slot(cx: &Cx, s: Option<SlotId>) -> bool {
    s.is_some_and(|s| matches!(cx.sema.slots[s].kind, SlotKind::Method { .. }))
}

impl CodeGenerator<'_> {
    /// The current `frame` (Java dereferences it without a check).
    // java: n/a — `frame.x` (an NPE when no frame was pushed)
    pub(super) fn frame(&mut self) -> &mut StackFrame {
        self.frame
            .as_mut()
            .expect("asc: NPE: CodeGenerator.frame is null")
    }

    // java: CodeGenerator.java:91 pushStackFrame()
    pub fn push_stack_frame(&mut self) {
        if let Some(frame) = self.frame.take() {
            self.frames.push(frame);
        }
        self.frame = Some(StackFrame::default());
    }

    /// `frame = frames.back(); frames.pop_back();` (`back()` of an empty
    /// list is `null`).
    // java: CodeGenerator.java:97 popStackFrame()
    pub fn pop_stack_frame(&mut self) {
        self.frame = self.frames.pop();
    }

    /// `setPosition(cx.input.getLnNum(pos), cx.input.getColPos(pos), pos)`
    /// when the context has an input (`cx.input != null`).
    // java: n/a — the `if (cx.input != null) setPosition(…)` idiom of CodeGenerator
    pub(super) fn set_position_at(&mut self, cx: &Cx, pos: u32) {
        if let Some(input) = &cx.fs().input {
            let pos = pos as i32;
            let line = input.get_ln_num(pos);
            let col = input.get_col_pos(pos);
            self.em.set_position(line, col, pos);
        }
    }

    /// `doing_method = true`, then the emitter's `StartMethod`.
    // java: Emitter.java:157 StartMethod(String, int, int, int, boolean, int) + :147, :152
    pub(super) fn start_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        param_count: i32,
        local_count: i32,
        temp_count: i32,
        needs_activation: bool,
        needs_arguments: i32,
    ) {
        self.es.doing_method = true;
        self.em.start_method(
            cx,
            name,
            param_count,
            local_count,
            temp_count,
            needs_activation,
            needs_arguments,
        );
    }

    /// `doing_method = false`, then the emitter's `FinishMethod`.
    // java: Emitter.java:166 FinishMethod(Context, String, TypeInfo, ObjectList, ObjectValue, int, int, String, boolean, boolean, String[])
    pub(super) fn finish_method(
        &mut self,
        cx: &mut Cx,
        name: Atom,
        ty: Option<TypeInfoId>,
        types: &[Option<TypeInfoId>],
        activation: Option<ObjId>,
        needs_arguments: i32,
        scope_depth: i32,
        debug_name: Atom,
        is_native: bool,
        is_interface: bool,
        arg_names: &[Atom],
    ) -> i32 {
        self.es.doing_method = false;
        self.em.finish_method(
            cx,
            name,
            ty,
            types,
            activation,
            needs_arguments,
            scope_depth,
            debug_name,
            is_native,
            is_interface,
            arg_names,
        )
    }

    // java: CodeGenerator.java:3562 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // Do nothing
    }

    // java: CodeGenerator.java:3567 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let FunctionDefinition {
            def,
            init,
            needs_init,
            ..
        } = *cx.ast.get::<FunctionDefinition>(id);

        let in_package_scope = def.pkgdef.is_some() && cx.get_scope_depth() == 1;
        if in_package_scope {
            let pkgdef = def.pkgdef.expect("asc: pkgdef checked above");
            let used = cx.ast.get::<PackageDefinition>(pkgdef).used_namespaces;
            self.used_namespaces_sets.push(used);
        }

        let builder = cx.sema.objects[cx.scope()].builder;
        let class_method = builder.is_some_and(|b| {
            let b = &cx.sema.builders[b];
            b.as_class().is_some() || b.as_instance().is_some()
        });

        if !class_method && needs_init {
            let init = init.expect("asc: NPE: FunctionDefinitionNode.init is null");
            self.eval(cx, init);
            cx.ast.get_mut::<FunctionDefinition>(id).needs_init = false;
        }

        if def.pkgdef.is_some() && cx.get_scope_depth() == 1 {
            self.used_namespaces_sets.pop();
        }

        None // Do nothing
    }

    /// Generates the method of a function: nested functions first, then
    /// this method's prologue (activation, default values, argument
    /// copies, the constructor setup), the body and `FinishMethod`. Inside
    /// another method, only creates the function object.
    // java: CodeGenerator.java:3601 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // switch to original context
        let saved_file = switch_to_node_cx(cx, id);
        self.function_common_in(cx, id);
        cx.file = saved_file;
        None
    }

    // java: CodeGenerator.java:3601 evaluate(Context, FunctionCommonNode) (body, in node.cx)
    fn function_common_in(&mut self, cx: &mut Cx, id: NodeId) {
        // getQualifiedErrorOrigin defaults to getErrorOrigin if the
        // qualified_origin isn't set - this is used to prevent naming
        // conflicts in the debug info for authoring (i.e., multiple scripts
        // with the name "frame1"
        let origin = cx.get_qualified_error_origin();
        let origin = cx.atoms.intern(&origin);
        self.em.set_origin(cx, origin);

        let node_pos = query::pos(cx.ast, id);
        self.set_position_at(cx, node_pos);

        let fc = cx.ast.get::<FunctionCommon>(id);
        let (identifier, signature, body, internal_name, fn_flags, void_result, default_dxns) = (
            fc.identifier,
            fc.signature
                .expect("asc: NPE: FunctionCommonNode.signature is null"),
            fc.body,
            fc.internal_name,
            fc.fn_flags,
            fc.void_result,
            fc.default_dxns,
        );

        if self.es.doing_method {
            let anon_with_identifier = fn_flags.contains(asc_syntax::ast::FunFlags::NAMED_INNER);
            if anon_with_identifier {
                self.em.new_object(cx, 0);
                self.em.push_with(cx);
            }
            self.em.new_function_object(cx, internal_name);

            if anon_with_identifier {
                if !void_result {
                    self.em.dup(cx);
                }
                let depth = cx.get_scope_depth() as i32 - self.frame().first_inner_scope;
                self.em.get_base_object(cx, depth);
                self.em.swap(cx);
                let name = cx.ast.get::<Identifier>(identifier).name;
                let namespaces = [cx.public_namespace()];
                self.em
                    .set_property(cx, name, &namespaces, true, false, false, false);
                self.em.pop_scope(cx);
            } else if void_result {
                self.em.pop(cx);
            }

            return; // defer until the current method is done.
        }

        let saved_with_depth = cx.sema.statics.with_depth;
        let sem = &cx.ast.get::<FunctionCommon>(id).sem;
        let (with_depth, scope_chain, r, fun, fexprs, var_count, temp_count, needs_arguments) = (
            sem.with_depth,
            sem.scope_chain.clone(),
            sem.r#ref.expect("asc: NPE: FunctionCommonNode.ref is null"),
            sem.fun.expect("asc: NPE: FunctionCommonNode.fun is null"),
            sem.fexprs,
            sem.var_count,
            sem.temp_count,
            sem.needs_arguments,
        );
        let (debug_name, used_namespaces) = (sem.debug_name, sem.used_namespaces);
        if with_depth != -1 {
            // FCN was hoisted by an earlier pass
            cx.sema.statics.with_depth = with_depth;
        }

        let saved_scopes = scope_chain.map(|chain| cx.swap_scope_chain(chain));

        let get_slot = reference::get_slot(cx, r, TokenKind::Get as i32);
        let set_slot = reference::get_slot(cx, r, TokenKind::Set as i32);
        let with_this = is_method_slot(cx, get_slot) || is_method_slot(cx, set_slot);

        let fun_activation = cx.sema.objects[fun]
            .activation
            .expect("asc: NPE: FunctionCommonNode.fun.activation is null");
        cx.push_scope(fun_activation);

        // Do nested functions
        let mut needs_activation = false;

        if fexprs.is_some_and(|l| !cx.ast.node_lists[l].is_empty()) {
            needs_activation = true;
        }
        if fn_flags.contains(asc_syntax::ast::FunFlags::WITH_USED) {
            needs_activation = true;
        }
        if fn_flags.contains(asc_syntax::ast::FunFlags::EXCEPTIONS_USED) {
            needs_activation = true;
        }

        self.used_namespaces_sets
            .push(used_namespaces.expect("asc: NPE: FunctionCommonNode.used_namespaces is null"));

        let fexprs = fexprs.expect("asc: NPE: FunctionCommonNode.fexprs is null");
        let mut i = 0;
        while i < cx.ast.node_lists[fexprs].len() {
            let def = cx.ast.node_lists[fexprs][i];
            self.eval(cx, def);
            i += 1;
        }

        // reset debug position.  nested Function evaulation above will have
        // updated it, we need to reset to top of this function.
        self.set_position_at(cx, node_pos);

        self.push_stack_frame();

        let max_params = query::size(cx.ast, signature);
        let scope_count = cx.get_scope_depth() as i32;
        {
            let frame = self.frame();
            frame.function_name = Some(internal_name);
            frame.max_params = max_params;
            frame.max_locals = if body.is_some() { var_count } else { 0 };
            frame.max_temps = if body.is_some() { temp_count } else { 0 };
            frame.needs_arguments = needs_arguments;

            frame.with_this = with_this;

            frame.first_inner_scope = scope_count - 1;
            if with_this {
                frame.first_inner_scope -= 1;
            }

            // If there are nested functions, this will be true
            frame.activation_is_exposed = needs_activation;
            frame.register_scope_index = if needs_activation {
                -1
            } else {
                scope_count - 1
            };
        }

        let (max_locals, function_name) = (self.frame().max_locals, internal_name);
        self.start_method(
            cx,
            function_name,
            max_params,
            max_locals,
            0,
            needs_activation,
            needs_arguments,
        );

        // If this is a constructor, then insert a call to the base
        // constructor, and the instance initializer
        let is_construct = cx.atoms.get("$construct") == Some(cx.sema.refs[r].name);

        if is_construct && cx.sema.statics.es4_nullability {
            // Must run property initializers before this, or activation
            // scope is pushed.  Setting properties will be handled with
            // getlocal0, setproperty and arguments will use getlocal since
            // there can be no intervening scopes at this point (even if the
            // method later needs an activation object)
            self.do_ctor_setup(id, cx, needs_activation);
        }
        if with_this {
            self.em.load_this(cx);
            self.em.push_scope(cx);
        }

        // initialize local variables that are in registers.

        let activation = cx.sema.objects[fun].activation;
        let act = activation.expect("asc: NPE: FunctionCommonNode.fun.activation is null");
        let mut firstlocal = query::size(cx.ast, signature);
        if needs_arguments != 0 {
            firstlocal += 1;
        }
        let act_bui = cx.sema.objects[act]
            .builder
            .expect("asc: NPE: activation.builder is null");
        let reg_offset = cx.sema.builders[act_bui].c.reg_offset;
        let var_offset = cx.sema.builders[act_bui].c.var_offset;

        if needs_activation {
            self.em.new_activation(cx);
            let temp_activation_reg = self.em.allocate_temp();
            cx.sema.builders[act_bui].c.temp_reg = Some(temp_activation_reg);
            self.em.dup(cx);
            self.em
                .store_register(cx, reg_offset + temp_activation_reg, TYPE_NONE, Atom::EMPTY);
            self.em.push_scope(cx);

            // create a 'local' name for the activation object for the debugger to use
            let object_type = cx.sema.objects[cx.sema.b.object_prototype].ty;
            self.em.define_slot_variable(
                cx,
                internal_name,
                debug_name,
                node_pos as i32,
                object_type,
                temp_activation_reg,
            );
        }

        {
            let base_offset = if needs_activation {
                var_offset
            } else {
                reg_offset
            };

            let slots = cx.sema.objects[act].slots.clone();
            for s in slots {
                let slot = &cx.sema.slots[s];
                let index = base_offset + slot.get_var_index();
                if slot.flags.contains(asc_sema::slot::SlotFlags::NEEDS_INIT)
                    && slot.get_var_index() >= firstlocal
                {
                    self.store_default_value(cx, index, s, needs_activation);
                }
            }
        }

        if needs_activation {
            // Copy the arguments into the activation object
            let mut n = self.frame().max_params;
            if needs_arguments != 0 {
                n += 1;
            }
            for i in 0..n {
                let depth = cx.get_scope_depth() as i32 - 1;
                self.get_activation_object(cx, depth);
                self.em.load_register(cx, i + 1, TYPE_OBJECT);
                self.em.store_var(cx, i);
            }
        }

        // for debug purposes dump out the list of args
        let FunctionSignature {
            parameter: parms,
            r#type: sig_type,
            ..
        } = *cx.ast.get::<FunctionSignature>(signature);
        let mut arg_names: Vec<Atom> = Vec::new();
        if let Some(parms) = parms {
            let n = cx.ast.get::<ParameterList>(parms).items.len();
            arg_names = vec![Atom::EMPTY; n];
            for (i, arg_name) in arg_names.iter_mut().enumerate() {
                let parm = cx.ast.get::<ParameterList>(parms).items[i];
                let Some(r) = cx.ast.get::<Parameter>(parm).r#ref else {
                    continue; // no good
                };
                let Some(slot) = reference::get_slot(cx, r, TokenKind::Get as i32) else {
                    continue; // no good
                };
                let kind = cx.sema.refs[r].get_kind();
                let expr_type = reference::get_type(cx, r, kind);
                let name = cx.sema.refs[r].name;
                let var_index = cx.sema.slots[slot].get_var_index();
                // QUIRK: `pos` is CodeGenerator's own `Emitter.pos`, which
                // stays 0 (its setPosition forwards to the emitter).
                let pos = self.es.pos;
                self.em
                    .define_slot_variable(cx, name, name, pos, Some(expr_type), var_index);
                *arg_name = name;
            }
        }

        if is_construct && !cx.sema.statics.es4_nullability {
            self.do_ctor_setup(id, cx, needs_activation);
        }

        if let Some(body) = body {
            if let Some(dxns) = default_dxns {
                self.eval(cx, dxns);
            }
            let old_in_anonymous_function = self.in_anonymous_function;
            // set flag if we are processing an anonymous function
            self.in_anonymous_function = !fn_flags.contains(asc_syntax::ast::FunFlags::IS_FUNDEF);
            self.eval(cx, body);
            self.in_anonymous_function = old_in_anonymous_function;
        }

        let sig_pos = query::pos(cx.ast, signature);
        self.set_position_at(cx, sig_pos);

        // If there is a nested function, then pass the activation object so
        // traits can be emitted
        let activation = if needs_activation { activation } else { None };
        // ISSUE (Java): this logic can be more subtle. We also might need the
        // activation if there is an embedded eval or with. And we might not
        // need the activation object for all functions with nested functions

        let scope_depth = if activation.is_some() {
            cx.get_scope_depth() as i32
        } else {
            cx.get_scope_depth() as i32 - 1
        };
        let types: Vec<Option<TypeInfoId>> = parms
            .map(|p| cx.ast.get::<ParameterList>(p).types.clone())
            .unwrap_or_default();
        let is_interface = self.current_class.is_some_and(|c| {
            matches!(
                cx.ast.tag(c),
                NodeTag::InterfaceDefinition | NodeTag::BinaryInterfaceDefinition
            )
        });
        let is_native = fn_flags.contains(asc_syntax::ast::FunFlags::IS_NATIVE);
        let function_name = self.frame().function_name.unwrap_or(Atom::EMPTY);
        let method_info = self.finish_method(
            cx,
            function_name,
            sig_type,
            &types,
            activation,
            needs_arguments,
            scope_depth,
            debug_name,
            is_native,
            is_interface,
            &arg_names,
        );
        cx.sema.objects[fun].method_info = method_info;

        cx.pop_scope();
        self.is_ctor = false;
        // We don't need this or the activation builder anymore
        cx.sema.objects[fun].activation = None;
        // don't need the FunctionBuilder anymore either
        cx.sema.objects[fun].builder = None;

        self.pop_stack_frame();

        if let Some(saved) = saved_scopes {
            cx.swap_scope_chain(saved);
        }
        cx.sema.statics.with_depth = saved_with_depth;

        // Call code is compiled as though register 0 is the scope stack,
        // register 1 is the current object, register 2 is the args array,
        // and registers 2 through 2+n-1 (where n is the count of formal
        // parameters) are the formal parameters.

        self.used_namespaces_sets.pop();
    }

    /// The constructor prologue: the instance initializers (minus constant
    /// ones), the constructor's `inits`, and the implicit `super()` when
    /// the class has a base class and the body does not call it.
    // java: CodeGenerator.java:3894 doCtorSetup(FunctionCommonNode, Context, boolean)
    fn do_ctor_setup(&mut self, node: NodeId, cx: &mut Cx, needs_activation: bool) {
        // Call super constructor
        self.is_ctor = true;
        let scope_depth = cx.get_scope_depth() as i32;
        let iframe = cx.scope_at(scope_depth - 2);
        let ib_bui = cx.sema.objects[iframe]
            .builder
            .filter(|&b| cx.sema.builders[b].as_instance().is_some());

        // (The commented-out `$iinit` call is not ported; iinit is inlined.)

        let es4_nullability = cx.sema.statics.es4_nullability;
        if es4_nullability && needs_activation {
            // have to turn off needs activation for now, so that arguments
            // can be accessed as local registers
            let frame = self.frame();
            frame.activation_is_exposed = false;
            frame.register_scope_index = cx.get_scope_depth() as i32 - 1;
        }

        // Generate code for the class and instance initializers.
        let current_class = self
            .current_class
            .expect("asc: NPE: CodeGenerator.currentClass is null");
        let instanceinits = cx
            .ast
            .get::<asc_syntax::ast::ClassDefinition>(current_class)
            .instanceinits;
        if let Some(list) = instanceinits {
            let mut i = 0;
            while i < cx.ast.node_lists[list].len() {
                let def = cx.ast.node_lists[list][i];
                // don't emit code for initializers that have constant values
                // FIXME (Java): is there a more general way for this that
                // will get static/function/script initializers too?
                self.remove_constant_initializers(cx, def);

                let is_definition = query::is_definition(cx.ast, def);
                if es4_nullability && !is_definition {
                    set_init_only(cx, iframe, true);
                }

                self.eval(cx, def);

                if es4_nullability && !is_definition {
                    set_init_only(cx, iframe, false);
                }

                self.em.clear_position_info();
                i += 1;
            }
        }

        // This should fix the cases when there is stale line number.
        self.em.clear_position_info();

        // reset the position to the beginning of the function, since the
        // position may be left at the last instanceInit, which may not have
        // generated any code (e.g., FunctionDefinitionNode)
        let signature = cx
            .ast
            .get::<FunctionCommon>(node)
            .signature
            .expect("asc: NPE: FunctionCommonNode.signature is null");
        let sig_pos = query::pos(cx.ast, signature);
        self.set_position_at(cx, sig_pos);

        if let Some(inits) = cx.ast.get::<FunctionSignature>(signature).inits {
            set_init_only(cx, iframe, true);
            self.eval(cx, inits);
            set_init_only(cx, iframe, false);
        }

        if es4_nullability && needs_activation {
            // Turn it back on so that the rest of the method codegens correctly
            let frame = self.frame();
            frame.activation_is_exposed = true;
            frame.register_scope_index = -1;
        }

        let ib = ib_bui
            .and_then(|b| cx.sema.builders[b].as_instance())
            .expect("asc: NPE: the constructor's instance builder is null");
        if ib.basebui.is_some() && !ib.calls_super_ctor {
            self.em.load_this(cx);
            self.em.invoke_super(cx, true, 0);
        }
    }

    // java: CodeGenerator.java:4116 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // assert(false): "Should never get here!"
    }

    // java: CodeGenerator.java:4122 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // assert(false): "Should never get here!"
    }

    // java: CodeGenerator.java:4128 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // assert(false): "Should never get here!"
    }

    // java: CodeGenerator.java:4134 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // assert(false): "Should never get here!"
    }

    // java: CodeGenerator.java:4872 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    /// Pushes the activation object of the scope at `base_index`.
    // java: CodeGenerator.java:4943 GetActivationObject(int)
    pub fn get_activation_object(&mut self, cx: &mut Cx, base_index: i32) {
        let first_inner_scope = self.frame().first_inner_scope;
        self.em.get_base_object(cx, base_index - first_inner_scope);
    }

    /// The register offset for the code being currently generated: the
    /// innermost scope's, ignoring catch and with scopes (which do not
    /// specify one); `-1` without any.
    // java: CodeGenerator.java:4948 getRegisterOffset(Context)
    pub fn get_register_offset(&mut self, cx: &mut Cx) -> i32 {
        for i in (0..cx.get_scope_depth()).rev() {
            let builder = cx.sema.objects[cx.get_scopes()[i]]
                .builder
                .expect("asc: NPE: scope without a builder");
            let builder = &cx.sema.builders[builder];
            if builder.has_register_offset() {
                return builder.c.reg_offset;
            }
        }
        -1
    }

    /// Stores the default value of `s`'s type into local `index` (register
    /// or activation slot).
    // java: CodeGenerator.java:4981 StoreDefaultValue(Context, int, Slot, boolean)
    pub fn store_default_value(
        &mut self,
        cx: &mut Cx,
        index: i32,
        s: SlotId,
        needs_activation: bool,
    ) {
        if needs_activation {
            let depth = cx.get_scope_depth() as i32 - 1;
            self.get_activation_object(cx, depth);
        }
        let ty = cx.sema.slots[s]
            .ty
            .expect("asc: NPE: StoreDefaultValue on a slot without a type");
        let tv = cx.sema.type_infos[ty].get_type_value();
        if tv == cx.int_type() {
            self.em.push_number(cx, ZERO_INT, TYPE_INT);
        } else if tv == cx.uint_type() {
            // cn: TYPE_uint == TYPE_int for internal purposes.
            self.em.push_number(cx, ZERO_UINT, TYPE_UINT_EXTERNAL);
            let name = ti_get_name_cx(cx, ty);
            self.em.check_type(cx, &name);
        } else if tv == cx.boolean_type() {
            self.em.push_boolean(cx, false);
        } else if tv == cx.number_type() || tv == cx.double_type() {
            self.em.push_number(cx, NAN_DOUBLE, TYPE_DOUBLE);
        } else if cx.sema.statics.es4_numerics && Some(tv) == cx.decimal_type() {
            self.em
                .push_number(cx, NumberConstant::Decimal, TYPE_DECIMAL);
        } else if tv == cx.no_type() {
            let obj_value = cx.sema.slots[s].get_object_value();
            if cx.is_namespace_obj(obj_value) {
                // Java's PushNamespace takes an ObjectValue: isNamespace also
                // accepts the builtins' plain-object internal namespace (§9.1).
                let ns = asc_sema::namespace::NsId::from_qualifier(
                    obj_value.expect("asc: a namespace value is an object"),
                );
                self.em.push_namespace(cx, ns);
            } else {
                self.em.push_undefined(cx);
                // coerce undefined to Object to avoid verify-iteration
                let name = ti_get_name_cx(cx, ty);
                self.em.check_type(cx, &name);
            }
        } else if tv == cx.void_type() {
            self.em.push_undefined(cx);
        } else {
            if cx.sema.type_infos[ty].is_nullable {
                self.em.push_null(cx);
            } else {
                self.em.push_uninitialized(cx);
            }

            // coerce null to target type to avoid verify-iteration
            let name = ti_get_name_cx(cx, ty);
            self.em.check_type(cx, &name);
        }
        if needs_activation {
            self.em.store_var(cx, index);
        } else {
            let type_id = ti_get_type_id(cx.sema, ty);
            self.em.store_register(cx, index, type_id, Atom::EMPTY);
        }
    }
}

/// `ObjectValue.setInitOnly(boolean)`.
// java: n/a — `ObjectValue.setInitOnly(boolean)` (a field setter; no sema helper)
fn set_init_only(cx: &mut Cx, ob: ObjId, init_only: bool) {
    cx.sema.objects[ob]
        .flags
        .set(ObjFlags::INIT_ONLY_VIEW, init_only);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_sema::session::{Options, Session};

    use super::*;
    use crate::emitter::AbcEmitter;

    #[test]
    fn stack_frames_nest_and_pop_to_null() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        assert!(cg.frame.is_none());
        cg.push_stack_frame();
        cg.frame().max_params = 3;
        cg.push_stack_frame();
        assert_eq!(cg.frame().max_params, 0);
        assert_eq!(cg.frame().first_inner_scope, -1);
        assert_eq!(cg.frames.len(), 1);
        cg.pop_stack_frame();
        assert_eq!(cg.frame().max_params, 3);
        // `frames.back()` of an empty list is `null`.
        cg.pop_stack_frame();
        assert!(cg.frame.is_none());
    }

    #[test]
    fn start_and_finish_method_track_doing_method() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        let name = cx.atoms.intern("f");
        cg.start_method(&mut cx, name, 2, 1, 0, false, 0);
        assert!(cg.es.doing_method);
        assert_eq!(cg.em.max_params, 3);
        assert_eq!(cg.em.max_locals, 4);
    }

    #[test]
    fn get_register_offset_without_scopes_is_minus_one() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let mut cg = CodeGenerator::new(&mut em);
        assert_eq!(cg.get_register_offset(&mut cx), -1);
    }
}
