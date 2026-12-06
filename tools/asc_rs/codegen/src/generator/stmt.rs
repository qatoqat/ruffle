// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (stmt)
//!
//! Owner: WP H3. The `evaluate` arms for `StatementListNode`, `EmptyStatementNode`, `ExpressionStatementNode`, `VariableDefinitionNode`, `VariableBindingNode`, `SuperStatementNode`, `TypedIdentifierNode`, `UntypedVariableBindingNode`, `DefaultXMLNamespaceNode`.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::reference;
use asc_sema::value::Value;
use asc_syntax::ast::{
    CallExpression, DefaultXmlNamespace, ExpressionStatement, List, PackageDefinition,
    StatementList, SuperStatement, TokenKind, VariableBinding, VariableDefinition, query,
};

use super::CodeGenerator;

impl CodeGenerator<'_> {
    /// Evaluates the items; the first item after the definitions starts the
    /// method (`StartMethod` with the current frame). Frees the temps the
    /// items allocated dynamically.
    // java: CodeGenerator.java:2438 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let temp_count = self.em.get_temp_count();

        let mut i = 0;
        while i < cx.ast.get::<StatementList>(id).items.len() {
            if !self.es.doing_method {
                // We are done with definitions, which means we are doing
                // program statements.
                let frame = self.frame().clone();
                let name = frame
                    .function_name
                    .expect("asc: NPE: StartMethod without a function name");
                self.start_method(
                    cx,
                    name,
                    frame.max_params,
                    frame.max_locals,
                    frame.max_temps,
                    frame.activation_is_exposed,
                    frame.needs_arguments,
                );
                // Now we are doing a method
            }
            // ISSUE (Java): not sure why item == 0, but it is
            if let Some(item) = cx.ast.get::<StatementList>(id).items[i] {
                self.eval(cx, item);
            }
            i += 1;
        }

        // ISSUE (Java): This is a hack to free temps allocated dynamically in
        // the constituent nodes. Design a cleaner way to free this nodes

        let mut i = self.em.get_temp_count();
        while i > temp_count {
            self.em.free_temp(i - 2);
            i -= 1;
        }

        None
    }

    // java: CodeGenerator.java:2478 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        // Leave the previous completion value on the stack
        None
    }

    /// Evaluates the expression; at the top level its value is the program's
    /// completion value (`_cv`, kept in a temp register).
    // java: CodeGenerator.java:2494 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let ExpressionStatement {
            expr,
            expected_type,
            ..
        } = *cx.ast.get::<ExpressionStatement>(id);

        // Java compares with `cx.voidType()` once before (an empty `if`).
        let _ = cx.void_type();
        self.eval(cx, expr);
        let void = cx.void_type().obj();
        if expected_type != Some(void) {
            if cx.get_scope_depth() == 1 && self.temp_cv_reg != -1 {
                // coerce the continuation value to Object now so all sets are
                // compatible types
                let scope_depth = cx.get_scope_depth() as i32 - 1;
                let scope = cx.scope_at(scope_depth);
                let bui = cx.sema.objects[scope]
                    .builder
                    .expect("asc: NPE: scope without a builder");
                let reg_offset = cx.sema.builders[bui].c.reg_offset;
                let no_type = cx.no_type();
                let name = cx.sema.type_data(no_type).qname.clone();
                self.em.check_type(cx, &name);
                let type_id = cx.sema.type_data(no_type).type_id;
                self.em.store_register(
                    cx,
                    reg_offset + self.temp_cv_reg,
                    type_id,
                    asc_sema::idx::Atom::EMPTY,
                );
            } else {
                // should never get here, but this will fix the problem if we
                // do (cx.internalError("internal error"); and we do)
                self.em.pop(cx);
            }
        }

        None
    }

    /// Declares the debug names of the local variables (`DefineSlotVariable`);
    /// the initializers are separate statements.
    // java: CodeGenerator.java:3491 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let VariableDefinition { def, list, .. } = *cx.ast.get::<VariableDefinition>(id);

        if let Some(pkgdef) = def.pkgdef.filter(|_| cx.get_scope_depth() == 1) {
            let used = cx.ast.get::<PackageDefinition>(pkgdef).used_namespaces;
            self.used_namespaces_sets.push(used);
        }

        let mut i = 0;
        while i < cx.ast.get::<List>(list).items.len() {
            let it = cx.ast.get::<List>(list).items[i];
            i += 1;
            let Some(binding) = it.filter(|&b| cx.ast.is::<VariableBinding>(b)) else {
                continue;
            };
            let VariableBinding {
                r#ref, debug_name, ..
            } = *cx.ast.get::<VariableBinding>(binding);
            let Some(r) = r#ref else {
                continue; // no good
            };
            let Some(slot) = reference::get_slot(cx, r, TokenKind::Get as i32) else {
                continue; // no good
            };
            if cx.sema.slots[slot].get_var_index() < 0 {
                continue; // no good
            }

            let on_activation_object = self.frame().activation_is_exposed;
            let kind = cx.sema.refs[r].get_kind();
            let expr_type = reference::get_type(cx, r, kind);
            let base_index = cx.sema.refs[r].get_scope_index();

            let basebui = (base_index >= 0)
                .then(|| cx.sema.objects[cx.scope_at(base_index)].builder)
                .flatten();
            let is_globalref = base_index == 0;

            let is_inherited_slot =
                cx.sema.slots[slot].declared_by != Some(cx.scope_at(base_index));

            // If we're doing the constructor, don't call DefineSlotVariable
            // for the instance inits because they are slots on the instance,
            // and they could end up overwriting arguments/locals in the
            // constructor body
            let scope_bui = cx.sema.objects[cx.scope()].builder;
            let is_instance_init = basebui
                .is_some_and(|b| cx.sema.builders[b].as_instance().is_some())
                && scope_bui.is_some_and(|b| cx.sema.builders[b].is_activation());

            if !is_globalref
                && !is_inherited_slot
                && !on_activation_object
                && !is_instance_init
                && basebui.is_some()
            {
                let pos = query::pos(cx.ast, binding);
                self.set_position_at(cx, pos);
                let name = cx.sema.refs[r].name;
                let var_index = cx.sema.slots[slot].get_var_index();
                self.em.define_slot_variable(
                    cx,
                    name,
                    debug_name.unwrap_or(asc_sema::idx::Atom::EMPTY),
                    pos as i32,
                    Some(expr_type),
                    var_index,
                );
            }
        }

        if def.pkgdef.is_some() && cx.get_scope_depth() == 1 {
            self.used_namespaces_sets.pop();
        }

        None // Do nothing
    }

    // java: CodeGenerator.java:4110 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // throw "Should never get here!";
    }

    /// `super(args)`: calls the base constructor (`constructsuper`) when the
    /// class has a base class.
    // java: CodeGenerator.java:4728 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let scope_depth = cx.get_scope_depth() as i32;
        let iframe = cx.scope_at(scope_depth - 2);
        let ib = cx.sema.objects[iframe]
            .builder
            .filter(|&b| cx.sema.builders[b].as_instance().is_some());
        // `new Namespaces(); add(cx.publicNamespace())` (unused)
        let _ = cx.public_namespace();

        let ib = ib.expect("asc: NPE: super() outside an instance builder");
        let has_base = cx.sema.builders[ib]
            .as_instance()
            .is_some_and(|i| i.basebui.is_some());
        if has_base {
            self.em.load_this(cx);
            let call = cx
                .ast
                .get::<SuperStatement>(id)
                .call
                .expect("asc: NPE: SuperStatementNode.call is null");
            let args = cx.ast.get::<CallExpression>(call).args;
            let size = match args {
                Some(args) => query::size(cx.ast, args),
                None => 0,
            };
            if size != 0 {
                let args = args.expect("asc: size != 0 implies args");
                self.eval(cx, args);
            }
            self.em.invoke_super(cx, true, size);
        }

        None
    }

    // java: CodeGenerator.java:4800 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "TypedIdentifierNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4806 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "UntypedVariableBindingNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4919 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let DefaultXmlNamespace { expr, r#ref } = *cx.ast.get::<DefaultXmlNamespace>(id);
        let expr = || expr.expect("asc: NPE: DefaultXMLNamespaceNode.expr is null");
        match r#ref {
            None => {
                self.eval(cx, expr());
                self.em.default_xml_namespace_late(cx);
            }
            Some(r) => {
                let val = reference::get_value(cx, r);
                match val.and_then(Value::as_obj) {
                    None => {
                        self.eval(cx, expr());
                        self.em.default_xml_namespace_late(cx);
                    }
                    Some(obj) => {
                        let name = cx.sema.objects[obj].name;
                        self.em.default_xml_namespace(cx, name);
                    }
                }
            }
        }
        None
    }
}
