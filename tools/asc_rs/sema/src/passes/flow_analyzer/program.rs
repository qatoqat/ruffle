// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of FlowAnalyzer.java (program)
//!
//! Owner: WP F5. The `evaluate` arms for `BinaryProgramNode`, `ProgramNode`, `Node`, `MetaDataNode`, `DocCommentNode`.
//!
//! `evaluate(ProgramNode)` is the two-state driver: `Compiler.compile` (and
//! ScriptCompiler, per file) runs FlowAnalyzer twice on the same program.
//! The first run (`ProgramNode.Inheritance`) analyses the imports, the
//! package and toplevel statements and resolves every class's base class
//! (`resolveInheritance`); the second (`Else`) sorts the classes by
//! inheritance and analyses their bodies.

use asc_syntax::ast::{
    BinaryProgram, ClassDefinition, Import, NodeListId, Program, ProgramState, StatementList, query,
};

use crate::Cx;
use crate::builder;
use crate::idx::{Atom, FileId, NodeId, ObjId};
use crate::names::Multinames;
use crate::namespace::NsKind;
use crate::numeric::NumberUsage;
use crate::object;
use crate::passes::{super_ctx, this_ctx};
use crate::reference;
use crate::runtime::TYPE_NONE;
use crate::tsort::{DependencyGraph, topological_sort};
use crate::value::Value;

use super::FlowAnalyzer;
use super::inherit::inherit_slots;
use super::namespaces::error_atom;

/// Java `Context cx = node.cx`: the arm runs in the node's own context.
/// Returns the context to switch back to when the arm is done.
// java: n/a — `Context cx = node.cx;` (a local in Java; here the current file of `cx`)
pub(super) fn switch_to_node_cx(cx: &mut Cx, node: NodeId) -> FileId {
    let f = cx.ast[node].file;
    std::mem::replace(&mut cx.file, f)
}

impl FlowAnalyzer {
    // java: FlowAnalyzer.java:2516 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let node_file = cx.ast[id].file;
        let (frame, clsdefs, ce_unresolved) = {
            let p = &cx.ast.get::<BinaryProgram>(id).program;
            (p.frame, p.clsdefs, p.ce_unresolved)
        };
        if let Some(frame) = frame {
            // We are an import from an .abc file. Need to fill in any missing
            // type info. Need to do this so that the slots from this import
            // get put into the real import frame.
            let saved = std::mem::replace(&mut cx.file, node_file);
            let scope = cx.scope();
            let scope_bui = cx.sema.objects[scope]
                .builder
                .expect("asc: NPE: scope without a builder");
            let frame_bui = cx.sema.objects[frame]
                .builder
                .expect("asc: NPE: import frame without a builder");
            let names = builder::get_names(cx.sema, frame_bui).cloned();
            builder::add_names(cx.sema, scope_bui, names.as_ref());

            inherit_slots(cx, frame, scope, scope_bui, false);

            builder::clear_names(cx.sema, frame_bui);
            cx.file = saved;

            // Add the classdefs from the abc file to the clsdefs list. These
            // will be sorted, and then evaluated in the correct order later.
            if let Some(clsdefs) = clsdefs {
                let top = *self.clsdefs_sets.last().expect("asc: NPE: no clsdefs set");
                let items = cx.ast.node_lists[clsdefs].clone();
                cx.ast.node_lists[top].extend(items);
            }
        }

        // TODO (Java): better dependency analysis for ABC files. This is
        // filled in during AbcParse, and then added here - we could be doing
        // this dependency analysis earlier.
        let top = *self
            .ce_unresolved_sets
            .last()
            .expect("asc: NPE: no ce_unresolved set");
        let refs: Vec<_> = cx.ast.ref_sets[ce_unresolved].iter().copied().collect();
        cx.ast.ref_sets[top].extend(refs);
        None
    }

    /// Evaluates the `-import` programs of `node` (merged into one program)
    /// in their own global object, `node.importFrame`, then copies their
    /// definitions into the current scope (the `ImportNode` arm).
    // java: FlowAnalyzer.java:2547 processImports(Context, ProgramNode, ObjectList<ImportNode>)
    fn process_imports(&mut self, cx: &mut Cx, node: NodeId, imports: NodeListId) {
        let frame = cx.scope();

        let global_builder = cx.sema.new_builder(builder::global::new());
        let import_frame = object::new_built(cx, global_builder, None);
        cx.ast.get_mut::<Program>(node).import_frame = Some(import_frame);

        let file = cx.file;
        cx.ast.nf.set_context(file);
        let mut imported_program_nodes: Option<NodeId> = None;
        let imports = cx.ast.node_lists[imports].clone();
        for it in imports {
            let it_program = cx.ast.get::<Import>(it).program;
            match imported_program_nodes {
                None => {
                    imported_program_nodes = Some(cx.nf(|nf| {
                        let first = nf.literal_string(Atom::EMPTY, 0);
                        nf.import(file, Some(first), it_program, -1)
                    }));
                }
                Some(imp) => {
                    let target = cx
                        .ast
                        .get::<Import>(imp)
                        .program
                        .expect("asc: NPE: ImportNode.program");
                    let source = it_program.expect("asc: NPE: ImportNode.program");
                    let (src_stmts, src_pkgdefs) = {
                        let p = cx.ast.get::<Program>(source);
                        (p.statements, p.pkgdefs)
                    };
                    let (dst_stmts, dst_pkgdefs) = {
                        let p = cx.ast.get::<Program>(target);
                        (p.statements, p.pkgdefs)
                    };
                    let items = cx
                        .ast
                        .get::<StatementList>(src_stmts.expect("asc: NPE: ProgramNode.statements"))
                        .items
                        .clone();
                    cx.ast
                        .get_mut::<StatementList>(
                            dst_stmts.expect("asc: NPE: ProgramNode.statements"),
                        )
                        .items
                        .extend(items);
                    let pkgdefs = cx.ast.node_lists[src_pkgdefs].clone();
                    cx.ast.node_lists[dst_pkgdefs].extend(pkgdefs);
                }
            }
        }

        if let Some(imp) = imported_program_nodes {
            let program = cx
                .ast
                .get::<Import>(imp)
                .program
                .expect("asc: NPE: ImportNode.program");
            cx.pop_scope();
            cx.push_scope(import_frame);
            // 1. ProgramNode.state == Inheritance
            self.import_context.push(true);
            self.eval(cx, program);
            // 2. ProgramNode.state == else
            self.eval(cx, program);
            self.import_context.pop();
            cx.pop_scope();
            cx.push_scope(frame);
            self.eval(cx, imp);
        }
    }

    // java: FlowAnalyzer.java:2585 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let saved = switch_to_node_cx(cx, id);
        if cx.ast.get::<Program>(id).state == ProgramState::Inheritance {
            self.program_inheritance(cx, id);
        } else {
            self.program_else(cx, id);
        }
        cx.file = saved;
        None
    }

    /// The `ProgramNode.Inheritance` half of `evaluate(ProgramNode)`.
    // java: FlowAnalyzer.java:2592 evaluate(Context, ProgramNode) (state == Inheritance)
    fn program_inheritance(&mut self, cx: &mut Cx, id: NodeId) {
        if cx.ast.get::<Program>(id).frame.is_some() {
            // already done
            return;
        }

        self.program_node_temp = self.fg.allocate_temp();

        self.strict_context.push(false);

        let scope = cx.scope();
        cx.ast.get_mut::<Program>(id).frame = Some(scope);

        let imports = cx.ast.get::<Program>(id).imports;
        self.process_imports(cx, id, imports);

        // reset endpoint_dominator/define_cv flags which were set during import processing.
        self.define_cv = false;
        self.endpoint_dominator_is_set = false;

        self.fg.start_program(Atom::EMPTY);

        self.this_contexts.push(this_ctx::GLOBAL_THIS);
        self.super_context.push(super_ctx::SUPER_ERROR);

        // place to hang numeric usage info
        let nu = cx.sema.number_usages.push(NumberUsage::new());
        self.number_usage_stack.push(nu);

        // Function expressions that occur in the current block will be
        // compiled as though they had occured at the end of the block. The
        // variable that references them is initialized at the beginning of
        // the block.

        let fexprs = cx.ast.new_node_list();
        self.fexprs_sets.push(fexprs);
        let clsdefs = cx.ast.new_node_list();
        self.clsdefs_sets.push(clsdefs);
        let staticfexprs = cx.ast.new_node_list();
        self.staticfexprs_sets.push(staticfexprs);
        let instanceinits = cx.ast.new_node_list();
        self.instanceinits_sets.push(instanceinits);

        let p = cx.ast.get::<Program>(id);
        self.package_unresolved_sets.push(p.package_unresolved);
        self.import_def_unresolved_sets
            .push(p.import_def_unresolved);
        self.ns_unresolved_sets.push(p.ns_unresolved);
        self.fa_unresolved_sets.push(p.fa_unresolved);
        self.ce_unresolved_sets.push(p.ce_unresolved);
        self.body_unresolved_sets.push(p.body_unresolved);
        self.rt_unresolved_sets.push(p.rt_unresolved);

        // Copy the set of nested functions into the node for use by later
        // phases.

        let p = cx.ast.get_mut::<Program>(id);
        p.fexprs = Some(fexprs);
        p.clsdefs = Some(clsdefs);

        let init = cx.atoms.intern("$init");
        self.fun_name_stack.push(init);
        self.max_params_stack.push(0);
        let p = cx.ast.get::<Program>(id);
        self.max_locals_stack.push(p.var_count); // Should always be zero.
        self.max_temps_stack.push(p.temp_count);

        cx.ast.get_mut::<Program>(id).var_count = 0; // no explicit locals in global scope

        let public = cx.public_namespace();
        let internal_name = cx.get_file_internal_namespace_name();
        let default = cx.get_namespace(internal_name, NsKind::Private);
        let p = cx.ast.get_mut::<Program>(id);
        p.public_namespace = Some(public.obj());
        p.default_namespace = Some(default.obj());
        self.local_file_namespace = Some(default);

        self.public_namespaces.push(public);
        self.default_namespaces.push(default);

        let used_def_namespaces = cx.ast.get::<Program>(id).used_def_namespaces;
        self.usednamespaces_sets.push(used_def_namespaces);
        let new_used_def = cx.ast.new_ns_list();
        self.used_def_namespaces_sets.push(new_used_def);
        let imported = cx.sema.multinames.push(Multinames::new());
        self.importednames_sets.push(imported);
        cx.ast.ns_lists[used_def_namespaces].push(public.obj());
        cx.ast.ns_lists[used_def_namespaces].push(default.obj());
        cx.ast.ns_lists[new_used_def].push(public.obj());
        cx.ast.ns_lists[new_used_def].push(default.obj());
        self.region_name_stack.push(Atom::EMPTY);

        if let Some(statements) = cx.ast.get::<Program>(id).statements {
            let pkgdefs = cx.ast.get::<Program>(id).pkgdefs;
            let mut i = 0;
            while i < cx.ast.node_lists[pkgdefs].len() {
                let it = cx.ast.node_lists[pkgdefs][i];
                self.eval(cx, it);
                i += 1;
            }

            self.eval(cx, statements);
            self.define_cv = false; // this turns off further processing of cv
        }

        cx.ast.get_mut::<Program>(id).temp_count = self.fg.get_temp_count(); // Remember the temp count

        self.fg.return_(cx, TYPE_NONE);
        self.finish_method(
            cx,
            init,
            None,
            &[],
            None,
            0,
            1,
            Atom::EMPTY,
            false,
            false,
            &[],
        );

        // By now, the in and out sets have been computed. Get the use
        // definitions for the end of the program, and mark them as value
        // needed.

        let block = self.fg.get_block();
        let out_bits = cx.sema.blocks[block].out_bits.clone();
        let defs = self.fg.get_defs(out_bits.as_ref());
        let no_type = cx.no_type().obj();
        for n in defs {
            let n = n.expect("asc: NPE: GetDefs returned a null node");
            query::expected_type(cx.ast, n, Some(no_type));
        }

        // Now evaluate each function expression

        let mut i = 0;
        while i < cx.ast.node_lists[fexprs].len() {
            let n = cx.ast.node_lists[fexprs][i];
            self.eval(cx, n);
            i += 1;
        }

        // Remove the top set of nested functions from the stack of sets

        self.fexprs_sets.pop();

        // Now evaluate each class expression

        // set resolveInheritance to true so that when processing
        // ClassDefinitionNode, FA only tries to resolve node.baseclass...
        self.resolve_inheritance = true;

        let clsdefs = cx
            .ast
            .get::<Program>(id)
            .clsdefs
            .expect("asc: ProgramNode.clsdefs was just set");
        let mut i = 0;
        while i < cx.ast.node_lists[clsdefs].len() {
            let n = cx.ast.node_lists[clsdefs][i];
            self.eval(cx, n);
            i += 1;
        }

        self.resolve_inheritance = false;

        super::namespaces::flush_unresolved(self, cx, super::namespaces::Sets::Rt);

        cx.ast.get_mut::<Program>(id).state = ProgramState::Else;
    }

    /// The second half of `evaluate(ProgramNode)` (state `Else`).
    // java: FlowAnalyzer.java:2730 evaluate(Context, ProgramNode) (state != Inheritance)
    fn program_else(&mut self, cx: &mut Cx, id: NodeId) {
        // node.clsdefs have the baseclass.cframe resolved, i.e. we've got
        // fully-qualified class names. Sort the class names based on
        // "extends" and "implements"...
        if !self.found_circular_or_duplicate_class_definition {
            let clsdefs = cx.ast.get::<Program>(id).clsdefs;
            let sorted = self.sort_class_definitions(cx, clsdefs);
            cx.ast.get_mut::<Program>(id).clsdefs = sorted;
        }
        // now that node.clsdefs are in topological order, check for overrides
        // and other steps that require resolved supertypes should be more
        // accurate...
        if !self.found_circular_or_duplicate_class_definition
            && let Some(clsdefs) = cx.ast.get::<Program>(id).clsdefs
        {
            let mut i = 0;
            while i < cx.ast.node_lists[clsdefs].len() {
                let n = cx.ast.node_lists[clsdefs][i];
                self.eval(cx, n);
                i += 1;
            }
        }

        // Remove the top set of nested classes from the stack of sets

        super::namespaces::flush_unresolved(self, cx, super::namespaces::Sets::Rt);

        self.package_unresolved_sets.pop();
        self.import_def_unresolved_sets.pop();
        self.ns_unresolved_sets.pop();
        self.fa_unresolved_sets.pop();
        self.ce_unresolved_sets.pop();
        self.body_unresolved_sets.pop();
        self.rt_unresolved_sets.pop();

        self.clsdefs_sets.pop();
        self.instanceinits_sets.pop();
        self.staticfexprs_sets.pop();
        self.region_name_stack.pop();

        self.super_context.pop();
        self.this_contexts.pop();
        self.strict_context.pop();

        self.importednames_sets.pop();
        self.usednamespaces_sets.pop();
        self.used_def_namespaces_sets.pop();
        self.default_namespaces.pop();
        self.public_namespaces.pop();

        self.fg.finish_program(Atom::EMPTY, 0);
        self.fg.free_temp(self.program_node_temp);

        cx.ast.get_mut::<Program>(id).state = ProgramState::Done;
    }

    /// Orders class definitions so that every base class and interface
    /// comes before the classes that extend or implement it: a
    /// `DependencyGraph` keyed by the class names, sorted topologically.
    /// Classes on a cycle are reported (`kError_CircularReference`) and the
    /// list is returned unsorted.
    ///
    /// ORDERING: mirrors FlowAnalyzer.sortClassDefinitions (vertex creation
    /// order); do not reorder.
    // java: FlowAnalyzer.java:2799 sortClassDefinitions(Context, ObjectList<ClassDefinitionNode>)
    pub(super) fn sort_class_definitions(
        &mut self,
        cx: &mut Cx,
        clsdefs: Option<NodeListId>,
    ) -> Option<NodeListId> {
        // skip sorting if there are less than 2 classes...actually, don't
        // skip the case of one class definition in case it is self referential
        let list = clsdefs?;
        if cx.ast.node_lists[list].is_empty() {
            return clsdefs;
        }

        // create a dependency graph, the weight is ClassDefinitionNode...
        let mut g: DependencyGraph<NodeId> = DependencyGraph::new();

        let defs = cx.ast.node_lists[list].clone();
        for &clsdef in &defs {
            // The dependency graph doubles as a hashtable
            let cframe = class_cframe(cx, clsdef);
            let class_name = classname_string(cx, cframe);
            g.put(&class_name, clsdef);

            // if the class is not already in the graph as a node, add it.
            if !g.contains_vertex(&class_name) {
                g.add_vertex(&class_name);
            }

            // add dependency... add two vertices and an edge.
            if let Some(base) = cx.sema.type_data(cx.sema.as_type(cframe)).baseclass {
                let base_name = cx.sema.type_data(base).qname.clone();
                let base_name = base_name.to_java_string(cx.sema, cx.atoms);
                let base_name = cx.atoms.str(base_name).to_owned();
                if base_name != "Class" {
                    g.add_dependency(&class_name, &base_name);
                }
            }

            // do the same things to interfaces...
            let interfaces = cx.ast.get::<ClassDefinition>(clsdef).interfaces;
            let values = interfaces
                .map(|i| cx.ast.get::<asc_syntax::ast::List>(i).values.clone())
                .unwrap_or_default();
            for val in values {
                if let Some(Value::Ref(r)) = val {
                    let v2 = reference::get_value(cx, r);
                    if let Some(t) = v2.and_then(Value::as_obj).and_then(|o| cx.sema.try_type(o)) {
                        let name = classname_string(cx, t.obj());
                        g.add_dependency(&class_name, &name);
                    }
                }
            }
        }

        let mut tsort: Vec<NodeId> = Vec::new();

        // sort the classes
        topological_sort(g.graph(), |v| {
            let name = &v.weight;
            // make sure that the name corresponds to a local ClassDefinitionNode...
            if let Some(&n) = g.get(name) {
                tsort.push(n);
            }
        });

        // if the sort returns fewer classes, that means some nodes form cycle(s)...
        if defs.len() > tsort.len() {
            for &clsdef in &defs {
                // output errors against the nodes in dependency cycles...
                if !tsort.contains(&clsdef) {
                    let cframe = class_cframe(cx, clsdef);
                    let bui = cx.sema.objects[cframe]
                        .builder
                        .expect("asc: NPE: class without a builder");
                    let name = cx.sema.builders[bui]
                        .c
                        .classname
                        .as_ref()
                        .expect("asc: NPE: ClassBuilder.classname")
                        .name;
                    let pos = query::pos(cx.ast, clsdef);
                    error_atom(cx, pos, crate::diag::ErrorCode::CircularReference, name);
                    self.found_circular_or_duplicate_class_definition = true;
                }
            }
            clsdefs
        } else {
            let sorted = cx.ast.new_node_list();
            cx.ast.node_lists[sorted] = tsort;
            Some(sorted)
        }
    }

    // java: FlowAnalyzer.java:2989 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let pos = query::pos(cx.ast, id);
        let class = cx.ast.tag(id).java_class();
        cx.internal_error(pos, &format!("Feature not supported: {class}"));
        None
    }

    // java: FlowAnalyzer.java:6198 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let _ = (cx, id);
        None
    }

    // java: FlowAnalyzer.java:6217 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        // do nothing
        let _ = (cx, id);
        None
    }
}

/// `node.cframe` of a class definition (Java NPE when not set).
// java: n/a — field read `clsdef.cframe`
pub(super) fn class_cframe(cx: &Cx, clsdef: NodeId) -> ObjId {
    cx.ast
        .get::<ClassDefinition>(clsdef)
        .cframe
        .expect("asc: NPE: ClassDefinitionNode.cframe")
}

/// `t.builder.classname.toString()`.
// java: n/a — `TypeValue.builder.classname.toString()`
fn classname_string(cx: &mut Cx, t: ObjId) -> String {
    let bui = cx.sema.objects[t]
        .builder
        .expect("asc: NPE: type without a builder");
    let q = cx.sema.builders[bui].c.classname.clone();
    let a = builder::qname_to_string(cx, q.as_ref());
    cx.atoms.str(a).to_owned()
}

#[cfg(test)]
mod tests;
