// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (pass state and the evaluate dispatch)
//!
//! Owners: `defs.rs` WP G1, `preprocess.rs` WP G1, `expr.rs` WP G2, `ops.rs` WP G2, `call_member.rs` WP G3, `stmt.rs` WP G3, `dataflow.rs` WP G3.
//! Every `evaluate(Context, XxxNode)` overload is one method (NAMING.md R2)
//! in the file of its owner; [`ConstantEvaluator::eval`] is Java's
//! `node.evaluate(cx, this)`.

mod call_member;
mod dataflow;
mod defs;
mod expr;
mod ops;
mod preprocess;
mod stmt;

use asc_syntax::ast::{EvalOverload, NodeTag};

use crate::Cx;
use crate::idx::NodeId;

use crate::flow::bitset::BitSet;
use crate::idx::{BlockId, TypeInfoId};
use crate::passes::EmitState;
use crate::value::Value;

/// Java `ConstantEvaluator`: every instance field. It extends `Emitter`
/// without an `impl`, so every inherited emitter call is a no-op; `es` keeps
/// the base fields. `currentDecimalContext` (decimal is unsupported) is
/// dropped.
#[derive(Debug)]
pub struct ConstantEvaluator {
    /// The `Emitter` base fields.
    pub es: EmitState,
    /// `rch_bits`: the reaching definitions at the current node (`null` = `None`).
    pub rch_bits: Option<BitSet>,
    /// `block`: the flow-graph block of the last leader seen by `checkFeature`.
    pub block: Option<BlockId>,
    /// `doing_method` (shadows the `Emitter` field)
    pub doing_method: bool,
    /// `doing_class` (shadows the `Emitter` field)
    pub doing_class: bool,
    /// `in_anonymous_function`
    pub in_anonymous_function: bool,
    /// `return_type`
    pub return_type: Option<TypeInfoId>,
    /// `in_with`
    pub in_with: bool,
    /// `this_contexts`
    pub this_contexts: Vec<i32>,
    /// `super_context`
    pub super_context: Vec<i32>,
    /// `typeInfoPreprocessing_complete`
    pub type_info_preprocessing_complete: bool,
    /// `IncludeDirectiveNode.prev_cx` of the includes being evaluated, innermost
    /// last: what `Cx::leave_file` needs when the directive is visited the
    /// second time (WP G1, `defs.rs`).
    pub include_switches: Vec<crate::cx::FileSwitch>,
}

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:73 ConstantEvaluator(Context)
    pub fn new(cx: &mut Cx) -> Self {
        let no_type = cx.no_type();
        let return_type = Some(crate::types::get_default_type_info(cx.sema, no_type));
        ConstantEvaluator {
            es: EmitState::default(),
            rch_bits: None,
            block: None,
            doing_method: false,
            doing_class: false,
            in_anonymous_function: false,
            return_type,
            in_with: false,
            this_contexts: Vec::new(),
            super_context: Vec::new(),
            type_info_preprocessing_complete: false,
            include_switches: Vec::new(),
        }
    }
}

impl ConstantEvaluator {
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

    // `checkFeature` (ConstantEvaluator.java:91) is in `dataflow.rs`, with
    // the `rch_bits` alias of `block.in_bits` it sets up.
}
