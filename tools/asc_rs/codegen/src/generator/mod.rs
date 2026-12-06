// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (pass state and the evaluate dispatch)
//!
//! Owners: `program.rs` WP H3, `class.rs` WP H3, `function.rs` WP H3, `stmt.rs` WP H3, `control.rs` WP H3, `member_call.rs` WP H2, `expr.rs` WP H1.
//! Every `evaluate(Context, XxxNode)` overload is one method (NAMING.md R2)
//! in the file of its owner; [`CodeGenerator::eval`] is Java's
//! `node.evaluate(cx, this)`. Emitter calls go to `self.em`
//! ([`AbcEmitter`]); the `Emitter` base bookkeeping (`doing_method`, …)
//! is `self.es`.

mod class;
mod control;
mod expr;
mod function;
mod member_call;
mod program;
mod stmt;

use asc_syntax::ast::{EvalOverload, NodeTag};

use asc_sema::Cx;
use asc_sema::idx::NodeId;

use asc_sema::idx::Atom;
use asc_sema::passes::EmitState;
use asc_sema::value::Value;
use asc_syntax::ast::{NsListId, NumberConstant};

use crate::emitter::AbcEmitter;

/// `CodeGenerator.ZeroInt`
pub const ZERO_INT: NumberConstant = NumberConstant::Int(0);
/// `CodeGenerator.ZeroUint`
pub const ZERO_UINT: NumberConstant = NumberConstant::Uint(0);
/// `CodeGenerator.NaNDouble`
pub const NAN_DOUBLE: NumberConstant = NumberConstant::Double(f64::NAN);

/// `CodeGenerator.StackFrame`
#[derive(Clone, Debug)]
pub struct StackFrame {
    /// `catchIndex`
    pub catch_index: i32,
    /// `firstInnerScope` (`-1`)
    pub first_inner_scope: i32,
    /// `registerScopeIndex` (`-1`)
    pub register_scope_index: i32,
    /// `withThis`
    pub with_this: bool,
    /// `activationIsExposed`
    pub activation_is_exposed: bool,
    /// `maxTemps`
    pub max_temps: i32,
    /// `maxParams`
    pub max_params: i32,
    /// `maxLocals`
    pub max_locals: i32,
    /// `functionName` (`null` = `None`)
    pub function_name: Option<Atom>,
    /// `needsArguments`
    pub needs_arguments: i32,
}

impl Default for StackFrame {
    // java: CodeGenerator.java:54 StackFrame() (field initialisers)
    fn default() -> Self {
        StackFrame {
            catch_index: 0,
            first_inner_scope: -1,
            register_scope_index: -1,
            with_this: false,
            activation_is_exposed: false,
            max_temps: 0,
            max_params: 0,
            max_locals: 0,
            function_name: None,
            needs_arguments: 0,
        }
    }
}

/// `CodeGenerator.ExceptionState`
#[derive(Copy, Clone, Debug, Default)]
pub struct ExceptionState {
    /// `finallyPresent`: this try block has a finally clause
    pub finally_present: bool,
    /// `anyFinallyPresent`: an enclosing try block has a finally clause
    pub any_finally_present: bool,
    /// `insideFinally`
    pub inside_finally: bool,
    /// `ignoreThrows`
    pub ignore_throws: bool,
}

/// `CodeGenerator.LazyTemp`: a temp register allocated on first use.
#[derive(Copy, Clone, Debug)]
pub struct LazyTemp {
    /// `index` (`-1` = not allocated)
    pub index: i32,
}

impl Default for LazyTemp {
    // java: CodeGenerator.java:1955 LazyTemp.index = -1
    fn default() -> Self {
        LazyTemp { index: -1 }
    }
}

/// Java `CodeGenerator`: every instance field (DESIGN.md §2.9). It extends
/// `Emitter` with `impl` = the file's `ActionBlockEmitter`; here it borrows the
/// [`AbcEmitter`] (`em`) and keeps the `Emitter` base fields in `es`. Java's
/// `static final boolean debug` (`false`) and `NaNDecimal` are dropped.
#[derive(Debug)]
pub struct CodeGenerator<'e> {
    /// `impl`: the emitter this generator drives.
    pub em: &'e mut AbcEmitter,
    /// The `Emitter` base fields (`doing_method`, …).
    pub es: EmitState,
    /// `traverse_argslist_right_to_left`
    pub traverse_argslist_right_to_left: bool,
    /// `traverse_binop_right_to_left`
    pub traverse_binop_right_to_left: bool,
    /// `c_call_sequence`
    pub c_call_sequence: bool,
    /// `case_exprs` (`null` entries are `default:` labels)
    pub case_exprs: Vec<Vec<Option<NodeId>>>,
    /// `frame` (`null` before the first `pushStackFrame`)
    pub frame: Option<StackFrame>,
    /// `frames`
    pub frames: Vec<StackFrame>,
    /// `exceptionState` (`null` = `None`)
    pub exception_state: Option<ExceptionState>,
    /// `currentClass`
    pub current_class: Option<NodeId>,
    /// `used_namespaces_sets` (the nodes' `Namespaces`, shared)
    pub used_namespaces_sets: Vec<NsListId>,
    /// `temp_cv_reg` (`-1`)
    pub temp_cv_reg: i32,
    /// `in_with`
    pub in_with: bool,
    /// `in_anonymous_function`
    pub in_anonymous_function: bool,
    /// `is_ctor`
    pub is_ctor: bool,
    /// `in_typeof`: use non-strict `findProperty` in `MemberExpressionNode`
    pub in_typeof: bool,
    /// `emitScriptNames`
    pub emit_script_names: bool,
    /// `IncludeDirectiveNode.prev_cx` of the includes being generated,
    /// innermost last (the node field is dropped, see
    /// [`asc_syntax::ast::IncludeDirective`]).
    pub include_switches: Vec<asc_sema::cx::FileSwitch>,
}

impl<'e> CodeGenerator<'e> {
    // java: CodeGenerator.java:123 CodeGenerator(Emitter)
    pub fn new(em: &'e mut AbcEmitter) -> Self {
        CodeGenerator {
            em,
            es: EmitState::default(),
            traverse_argslist_right_to_left: false,
            traverse_binop_right_to_left: false,
            c_call_sequence: false,
            case_exprs: Vec::new(),
            frame: None,
            frames: Vec::new(),
            exception_state: None,
            current_class: None,
            used_namespaces_sets: Vec::new(),
            temp_cv_reg: -1,
            in_with: false,
            in_anonymous_function: false,
            is_ctor: false,
            in_typeof: false,
            emit_script_names: false,
            include_switches: Vec::new(),
        }
    }
}

impl CodeGenerator<'_> {
    /// Java `node.evaluate(cx, this)`: `Node.evaluate` (and every
    /// `*Node.evaluate` override) calls `checkFeature` and then the
    /// `evaluate(Context, XxxNode)` overload chosen by the node's class
    /// (`NodeTag::eval_overload`). Port every `x.evaluate(cx, this)` as
    /// `self.eval(cx, x)`; a direct Java call of an overload
    /// (`evaluate(cx, (ListNode) n)`) is a direct call of that arm.
    // java: Node.java:120 evaluate(Context, Evaluator) + every *Node.evaluate override
    pub fn eval(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        let tag = cx.ast.tag(id);
        if tag.eval_overload() == EvalOverload::Skip {
            return None;
        }
        if !self.check_feature(cx, id) {
            return None;
        }
        self.dispatch(cx, tag, id)
    }

    /// The overload resolution of `evaluator.evaluate(cx, this)`.
    // java: n/a — static overload choice of the Evaluator interface (NodeTag::eval_overload)
    fn dispatch(&mut self, cx: &mut Cx, tag: NodeTag, id: NodeId) -> Option<Value> {
        use NodeTag as T;
        match tag {
            T::ApplyTypeExpr => self.apply_type_expr(cx, id),
            T::ArgumentList => self.argument_list(cx, id),
            T::AttributeList => self.attribute_list(cx, id),
            T::BinaryClassDef => self.binary_class_def(cx, id),
            T::BinaryExpression => self.binary_expression(cx, id),
            T::BinaryFunctionDefinition => self.binary_function_definition(cx, id),
            T::BinaryInterfaceDefinition => self.binary_interface_definition(cx, id),
            T::BinaryProgram => self.binary_program(cx, id),
            T::Block => self.node(cx, id),
            T::Box => self.box_(cx, id),
            T::BreakStatement => self.break_statement(cx, id),
            T::CallExpression => self.call_expression(cx, id),
            T::CaseLabel => self.case_label(cx, id),
            T::CatchClause => self.catch_clause(cx, id),
            T::ClassDefinition => self.class_definition(cx, id),
            T::ClassName => self.class_name(cx, id),
            T::Coerce => self.coerce(cx, id),
            T::Comment => None,
            T::ConditionalExpression => self.conditional_expression(cx, id),
            T::ConfigNamespaceDefinition => self.config_namespace_definition(cx, id),
            T::ContinueStatement => self.continue_statement(cx, id),
            T::DefaultXmlNamespace => self.default_xml_namespace(cx, id),
            T::DeleteExpression => self.delete_expression(cx, id),
            T::DoStatement => self.do_statement(cx, id),
            T::DocComment => self.doc_comment(cx, id),
            T::EmptyElement => self.empty_element(cx, id),
            T::EmptyStatement => None,
            T::Error => self.error(cx, id),
            T::ExpressionStatement => self.expression_statement(cx, id),
            T::FinallyClause => self.finally_clause(cx, id),
            T::ForStatement => self.for_statement(cx, id),
            T::FunctionCommon => self.function_common(cx, id),
            T::FunctionDefinition => self.function_definition(cx, id),
            T::FunctionName => self.function_name(cx, id),
            T::FunctionSignature => self.function_signature(cx, id),
            T::GetExpression => self.get_expression(cx, id),
            T::HasNext => self.has_next(cx, id),
            T::Identifier => self.identifier(cx, id),
            T::IdentifierError => self.identifier(cx, id),
            T::IfStatement => self.if_statement(cx, id),
            T::Import => self.import(cx, id),
            T::ImportDirective => self.import_directive(cx, id),
            T::IncludeDirective => self.include_directive(cx, id),
            T::Increment => self.increment(cx, id),
            T::Inheritance => self.inheritance(cx, id),
            T::InterfaceDefinition => self.interface_definition(cx, id),
            T::Invoke => self.invoke(cx, id),
            T::LabeledStatement => self.labeled_statement(cx, id),
            T::List => self.list(cx, id),
            T::ListError => self.list(cx, id),
            T::LiteralArray => self.literal_array(cx, id),
            T::LiteralBoolean => self.literal_boolean(cx, id),
            T::LiteralField => self.literal_field(cx, id),
            T::LiteralNull => self.literal_null(cx, id),
            T::LiteralNumber => self.literal_number(cx, id),
            T::LiteralObject => self.literal_object(cx, id),
            T::LiteralRegExp => self.literal_reg_exp(cx, id),
            T::LiteralString => self.literal_string(cx, id),
            T::LiteralVector => self.literal_vector(cx, id),
            T::LiteralXml => self.literal_xml(cx, id),
            T::LoadRegister => self.load_register(cx, id),
            T::MemberExpression => self.member_expression(cx, id),
            T::MetaData => self.meta_data(cx, id),
            T::NamespaceDefinition => self.namespace_definition(cx, id),
            T::PackageDefinition => self.package_definition(cx, id),
            T::PackageIdentifiers => self.package_identifiers(cx, id),
            T::PackageName => self.package_name(cx, id),
            T::Parameter => self.parameter(cx, id),
            T::ParameterList => self.parameter_list(cx, id),
            T::ParenExpression => self.paren_expression(cx, id),
            T::ParenListExpression => self.paren_list_expression(cx, id),
            T::Pragma => self.pragma(cx, id),
            T::PragmaExpression => self.pragma_expression(cx, id),
            T::Program => self.program(cx, id),
            T::QualifiedExpression => self.qualified_expression(cx, id),
            T::QualifiedIdentifier => self.qualified_identifier(cx, id),
            T::Register => self.register(cx, id),
            T::RestExpression => self.rest_expression(cx, id),
            T::RestParameter => self.rest_parameter(cx, id),
            T::ReturnStatement => self.return_statement(cx, id),
            T::SetExpression => self.set_expression(cx, id),
            T::StatementList => self.statement_list(cx, id),
            T::StoreRegister => self.store_register(cx, id),
            T::SuperExpression => self.super_expression(cx, id),
            T::SuperStatement => self.super_statement(cx, id),
            T::SwitchStatement => self.switch_statement(cx, id),
            T::ThisExpression => self.this_expression(cx, id),
            T::ThrowStatement => self.throw_statement(cx, id),
            T::ToObject => self.to_object(cx, id),
            T::TryStatement => self.try_statement(cx, id),
            T::TypeExpression => self.type_expression(cx, id),
            T::TypeIdentifier => self.identifier(cx, id),
            T::TypedIdentifier => self.typed_identifier(cx, id),
            T::UnaryExpression => self.unary_expression(cx, id),
            T::UntypedVariableBinding => self.untyped_variable_binding(cx, id),
            T::UseDirective => self.use_directive(cx, id),
            T::UseNumeric => self.use_numeric(cx, id),
            T::UsePragma => self.node(cx, id),
            T::UsePrecision => self.use_precision(cx, id),
            T::UseRounding => self.use_rounding(cx, id),
            T::VariableBinding => self.variable_binding(cx, id),
            T::VariableDefinition => self.variable_definition(cx, id),
            T::WhileStatement => self.while_statement(cx, id),
            T::WithStatement => self.with_statement(cx, id),
        }
    }

    /// Sets the emitter's source position from the node (`setPosition`).
    // java: CodeGenerator.java:4964 checkFeature(Context, Node)
    pub fn check_feature(&mut self, cx: &mut Cx, id: NodeId) -> bool {
        if let Some(input) = &cx.fs().input {
            let pos = asc_syntax::ast::query::pos(cx.ast, id) as i32;
            let line = input.get_ln_num(pos);
            let col = input.get_col_pos(pos);
            self.em.set_position(line, col, pos);
        }

        true //Evaluator::checkFeature(cx,node);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_sema::idx::Atom;
    use asc_sema::session::{Options, Session};
    use asc_syntax::ast::{Identifier, NodeKind};

    use super::CodeGenerator;
    use crate::emitter::AbcEmitter;

    #[test]
    fn code_generator_dispatches_to_the_arms() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let id = sess.ast.alloc(
            f,
            5,
            NodeKind::Identifier(Identifier {
                name: Atom::EMPTY,
                r#ref: None,
                auth_orig_type_token: None,
            }),
        );
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        assert_eq!(cx.sema.units.len(), 1);
        assert_eq!((em.ab.major_version, em.ab.minor_version), (46, 16));
        let mut cg = CodeGenerator::new(&mut em);
        assert!(cg.eval(&mut cx, id).is_none());
        // No input: checkFeature sets no position; the IdentifierNode arm
        // emits nothing.
        assert_eq!(cg.em.ab.code.len(), 0);
        assert_eq!(sess.diags.len(), 0);
    }
}
