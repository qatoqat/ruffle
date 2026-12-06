// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (program)
//!
//! Owner: WP H3. The `evaluate` arms for `ProgramNode`, `PackageDefinitionNode`, `Node`, `AttributeListNode`, `IncludeDirectiveNode`, `ImportDirectiveNode`, `NamespaceDefinitionNode`, `ConfigNamespaceDefinitionNode`, `UseDirectiveNode`, `PragmaNode`, `UsePrecisionNode`, `UseNumericNode`, `UseRoundingNode`, `PragmaExpressionNode`, `PackageNameNode`, `PackageIdentifiersNode`, `MetaDataNode`, `DocCommentNode`, `ImportNode`, `BinaryProgramNode`,
//! and `getProgramName`.
//!
//! ORDERING: mirrors CodeGenerator.evaluate(ProgramNode): the function
//! expressions (in reverse), the classes, then the script's `$init`
//! (StartMethod allocates its method_info) and `FinishProgram`; do not
//! reorder (method_info, class_info and script order, DESIGN.md §2.12).

use asc_sema::Cx;
use asc_sema::idx::{Atom, NodeId};
use asc_sema::object;
use asc_sema::runtime::{TYPE_NONE, TYPE_VOID};
use asc_sema::value::Value;
use asc_syntax::ast::{AttributeList, IncludeDirective, Pragma, Program, StatementList, query};

use super::CodeGenerator;

impl CodeGenerator<'_> {
    /// The script: function expressions and classes first, then the
    /// script initializer `$init` (the program statements) and the script
    /// info.
    // java: CodeGenerator.java:3977 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let (used_def_namespaces, fexprs, clsdefs, statements, var_count, temp_count, pkgdefs) = {
            let p = cx.ast.get::<Program>(id);
            (
                p.used_def_namespaces,
                p.fexprs,
                p.clsdefs,
                p.statements,
                p.var_count,
                p.temp_count,
                p.pkgdefs,
            )
        };

        self.used_namespaces_sets.push(used_def_namespaces);

        let origin = cx.get_error_origin();
        self.em.set_origin(cx, origin);

        let program_name = self.get_program_name(cx);
        self.em.start_program(cx, program_name);

        if let Some(fexprs) = fexprs {
            let mut i = cx.ast.node_lists[fexprs].len();
            while i > 0 {
                i -= 1;
                let fexpr = cx.ast.node_lists[fexprs][i];
                self.eval(cx, fexpr);
            }
        }

        if let Some(clsdefs) = clsdefs {
            let mut i = 0;
            while i < cx.ast.node_lists[clsdefs].len() {
                let def = cx.ast.node_lists[clsdefs][i];
                self.eval(cx, def);
                let cframe = cx
                    .ast
                    .get::<asc_syntax::ast::ClassDefinition>(def)
                    .cframe
                    .expect("asc: NPE: ClassDefinitionNode.cframe is null");
                let cframe = cx.sema.as_type(cframe);
                let scope = cx.scope();
                object::get_deferred_class_map(cx.sema, scope).insert(cframe, def);
                i += 1;
            }
        }

        // The body of this script is put in a function called run, which
        // takes two parameters: scope, and thisobj.

        self.push_stack_frame();

        let init_name = cx.atoms.intern("$init");
        let scope_count = cx.get_scope_depth() as i32;
        {
            let frame = self.frame();
            frame.function_name = Some(init_name);
            frame.max_params = 0;
            frame.max_locals = var_count; // Should always be zero.
            frame.max_temps = temp_count;

            // Global scope is special
            frame.activation_is_exposed = false;
            frame.with_this = true;
            frame.first_inner_scope = scope_count - 1;
            frame.register_scope_index = -1;
        }

        self.start_method(cx, init_name, 0, var_count, 0, false, 0);
        self.em.clear_position_info();
        let statements_id = statements.expect("asc: NPE: ProgramNode.statements is null");
        if query::defines_cv(cx.ast, statements_id)
            && !cx.ast.get::<StatementList>(statements_id).was_empty
        {
            self.temp_cv_reg = self.em.allocate_temp();
        } else {
            self.temp_cv_reg = -1;
        }

        self.em.load_this(cx);
        self.em.push_scope(cx);

        let mut started_method = false;

        if let Some(statements) = statements {
            let mut i = 0;
            while i < cx.ast.node_lists[pkgdefs].len() {
                let def = cx.ast.node_lists[pkgdefs][i];
                self.eval(cx, def);
                i += 1;
            }

            self.eval(cx, statements);
        } else {
            self.start_method(cx, init_name, 0, var_count, 0, false, 0);
            started_method = true;
        }

        let reg_offset = self.get_register_offset(cx);
        if self.temp_cv_reg != -1 {
            let no_type = cx.no_type();
            let type_id = cx.sema.type_data(no_type).type_id;
            self.em
                .load_register(cx, reg_offset + self.temp_cv_reg, type_id);
            self.em.return_(cx, TYPE_NONE);
            self.em.free_temp(self.temp_cv_reg); // temp_cv_reg
        } else {
            self.em.return_(cx, TYPE_VOID);
        }

        if started_method {
            self.em.clear_position_info();
        }

        self.em.set_position(0, 0, 0);
        let scope_depth = cx.get_scope_depth() as i32;
        let init_info = self.finish_method(
            cx,
            init_name,
            None,
            &[],
            None,
            0,
            scope_depth,
            Atom::EMPTY,
            false,
            false,
            &[],
        );

        let program_name = self.get_program_name(cx);
        self.em.finish_program(cx, program_name, init_info);

        self.used_namespaces_sets.pop();

        self.pop_stack_frame();

        None
    }

    // java: CodeGenerator.java:4083 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4099 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // assert(false): "Should never get here!"
    }

    /// `new File(cx.input.origin).getName()` with `-in`-style script names
    /// (`emitScriptNames`, ScriptCompiler), else `""`.
    // java: CodeGenerator.java:4284 getProgramName(Context)
    fn get_program_name(&self, cx: &mut Cx) -> Atom {
        let name = match &cx.fs().input {
            Some(input) if self.emit_script_names => java_file_name(&input.origin).to_owned(),
            _ => return Atom::EMPTY,
        };
        cx.atoms.intern(&name)
    }

    // java: CodeGenerator.java:4676 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let mut i = 0;
        while i < cx.ast.get::<AttributeList>(id).items.len() {
            let item = cx.ast.get::<AttributeList>(id).items[i];
            self.eval(cx, item);
            i += 1;
        }

        None
    }

    /// Visited twice: the first visit switches to the included file's
    /// context, the second switches back.
    // java: CodeGenerator.java:4686 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let IncludeDirective {
            cx: inc_cx,
            in_this_include,
            ..
        } = *cx.ast.get::<IncludeDirective>(id);
        if !in_this_include {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = true;
            // `prev_cx = new Context(cx.statics); prev_cx.switchToContext(cx)`

            // DANGER (Java): it may not be obvious that we are setting the
            // the context of the outer statementlistnode here
            let saved = cx.enter_file(inc_cx);
            self.include_switches.push(saved);
        } else {
            cx.ast.get_mut::<IncludeDirective>(id).in_this_include = false;
            // restore prevailing context
            let saved = self
                .include_switches
                .pop()
                .expect("asc: NPE: IncludeDirectiveNode.prev_cx is null");
            cx.leave_file(saved);
        }

        let origin = cx.get_qualified_error_origin();
        let origin = cx.atoms.intern(&origin);
        self.em.set_origin(cx, origin);

        None
    }

    // java: CodeGenerator.java:4710 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4750 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        // cn:  no longer needed. NewNamespace(node.value.value); // doesn't
        // actually push ns value right now
        None
    }

    // java: CodeGenerator.java:4756 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4761 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4766 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        if let Some(list) = cx.ast.get::<Pragma>(id).list {
            self.eval(cx, list);
        }

        None
    }

    // java: CodeGenerator.java:4776 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // nothing to do in this pass
    }

    // java: CodeGenerator.java:4782 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // nothing to do in this pass
    }

    // java: CodeGenerator.java:4788 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None // nothing to do in this pass
    }

    // java: CodeGenerator.java:4794 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "PragmaExpressionNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4848 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "PackageNameNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4854 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        cx.internal_error(pos, "PackageIdentifiersNode not yet implemented");
        None
    }

    // java: CodeGenerator.java:4889 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4894 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4899 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: CodeGenerator.java:4904 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }
}

/// `new java.io.File(path).getName()` on Unix: the part after the last
/// `/`, ignoring trailing slashes (which `File` normalizes away).
// java: n/a — `java.io.File.getName()`
fn java_file_name(path: &str) -> &str {
    let path = path.trim_end_matches('/');
    match path.rfind('/') {
        Some(i) => &path[i + 1..],
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::java_file_name;

    #[test]
    fn java_file_name_is_the_last_component() {
        assert_eq!(java_file_name("a/b/Test.as"), "Test.as");
        assert_eq!(java_file_name("Test.as"), "Test.as");
        assert_eq!(java_file_name("/x/y/"), "y");
        assert_eq!(java_file_name(""), "");
    }
}
