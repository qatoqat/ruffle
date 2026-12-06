// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConfigurationEvaluator.java
//!
//! Owner: WP E. State, the evaluate dispatch, and one stub per
//! `evaluate(Context, XxxNode)` overload (NAMING.md R2), in Java order.

use asc_syntax::ast::{EvalOverload, NodeTag};

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;

use crate::idx::{Atom, LookupSet};
use crate::value::Value;

/// `ConfigurationEvaluator.UNDEFINED`
pub const UNDEFINED: &str = "undefined";
/// `ConfigurationEvaluator.TRUE`
pub const TRUE: &str = "true";
/// `ConfigurationEvaluator.FALSE`
pub const FALSE: &str = "false";

/// Java `ConfigurationEvaluator`: every instance field.
#[derive(Debug, Default)]
pub struct ConfigurationEvaluator {
    /// `fold_expressions`
    pub fold_expressions: bool,
    /// `top_level`
    pub top_level: bool,
    /// `config_namespaces` (lookup only, PORTING.md §1 #10)
    pub config_namespaces: LookupSet<Atom>,
}

impl ConfigurationEvaluator {
    // java: ConfigurationEvaluator.java:41 ConfigurationEvaluator() (field initialisers)
    pub fn new() -> Self {
        Self::default()
    }
}

impl ConfigurationEvaluator {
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

    // java: ConfigurationEvaluator.java:60 checkFeature(Context, Node)
    pub fn check_feature(&mut self, cx: &mut Cx, id: NodeId) -> bool {
        let _ = (cx, id);
        true
    }
}

// ---- evaluate(Context, XxxNode) arms (NAMING.md R2), in Java declaration order ----

impl ConfigurationEvaluator {
    // java: ConfigurationEvaluator.java:64 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:64 evaluate(Context, Node)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:68 evaluate(Context, IncrementNode)
    pub fn increment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:68 evaluate(Context, IncrementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:73 evaluate(Context, DeleteExpressionNode)
    pub fn delete_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:73 evaluate(Context, DeleteExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:78 evaluate(Context, IdentifierNode)
    pub fn identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:78 evaluate(Context, IdentifierNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:82 evaluate(Context, InvokeNode)
    pub fn invoke(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:82 evaluate(Context, InvokeNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:88 evaluate(Context, ThisExpressionNode)
    pub fn this_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:88 evaluate(Context, ThisExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:92 evaluate(Context, QualifiedIdentifierNode)
    pub fn qualified_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:92 evaluate(Context, QualifiedIdentifierNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:128 evaluate(Context, QualifiedExpressionNode)
    pub fn qualified_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:128 evaluate(Context, QualifiedExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:132 evaluate(Context, LiteralBooleanNode)
    pub fn literal_boolean(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:132 evaluate(Context, LiteralBooleanNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:136 evaluate(Context, LiteralNumberNode)
    pub fn literal_number(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:136 evaluate(Context, LiteralNumberNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:143 evaluate(Context, LiteralStringNode)
    pub fn literal_string(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:143 evaluate(Context, LiteralStringNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:147 evaluate(Context, LiteralNullNode)
    pub fn literal_null(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:147 evaluate(Context, LiteralNullNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:151 evaluate(Context, LiteralRegExpNode)
    pub fn literal_reg_exp(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:151 evaluate(Context, LiteralRegExpNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:155 evaluate(Context, LiteralXMLNode)
    pub fn literal_xml(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:155 evaluate(Context, LiteralXMLNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:159 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:159 evaluate(Context, FunctionCommonNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:173 evaluate(Context, ParenExpressionNode)
    pub fn paren_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:173 evaluate(Context, ParenExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:178 evaluate(Context, ParenListExpressionNode)
    pub fn paren_list_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:178 evaluate(Context, ParenListExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:220 evaluate(Context, LiteralObjectNode)
    pub fn literal_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:220 evaluate(Context, LiteralObjectNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:229 evaluate(Context, LiteralFieldNode)
    pub fn literal_field(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:229 evaluate(Context, LiteralFieldNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:235 evaluate(Context, LiteralArrayNode)
    pub fn literal_array(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:235 evaluate(Context, LiteralArrayNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:244 evaluate(Context, LiteralVectorNode)
    pub fn literal_vector(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:244 evaluate(Context, LiteralVectorNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:254 evaluate(Context, SuperExpressionNode)
    pub fn super_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:254 evaluate(Context, SuperExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:259 evaluate(Context, SuperStatementNode)
    pub fn super_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:259 evaluate(Context, SuperStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:264 evaluate(Context, MemberExpressionNode)
    pub fn member_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:264 evaluate(Context, MemberExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:273 evaluate(Context, CallExpressionNode)
    pub fn call_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:273 evaluate(Context, CallExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:278 evaluate(Context, GetExpressionNode)
    pub fn get_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:278 evaluate(Context, GetExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:283 evaluate(Context, ApplyTypeExprNode)
    pub fn apply_type_expr(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:283 evaluate(Context, ApplyTypeExprNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:288 evaluate(Context, SetExpressionNode)
    pub fn set_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:288 evaluate(Context, SetExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:405 evaluate(Context, UnaryExpressionNode)
    pub fn unary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:405 evaluate(Context, UnaryExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:439 evaluate(Context, BinaryExpressionNode)
    pub fn binary_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:439 evaluate(Context, BinaryExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:761 evaluate(Context, ConditionalExpressionNode)
    pub fn conditional_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:761 evaluate(Context, ConditionalExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:768 evaluate(Context, ArgumentListNode)
    pub fn argument_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:768 evaluate(Context, ArgumentListNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:783 evaluate(Context, ListNode)
    pub fn list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:783 evaluate(Context, ListNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:799 evaluate(Context, StatementListNode)
    pub fn statement_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:799 evaluate(Context, StatementListNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1056 evaluate(Context, EmptyElementNode)
    pub fn empty_element(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1056 evaluate(Context, EmptyElementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1060 evaluate(Context, EmptyStatementNode)
    pub fn empty_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1060 evaluate(Context, EmptyStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1064 evaluate(Context, ExpressionStatementNode)
    pub fn expression_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1064 evaluate(Context, ExpressionStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1076 evaluate(Context, LabeledStatementNode)
    pub fn labeled_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1076 evaluate(Context, LabeledStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1082 evaluate(Context, IfStatementNode)
    pub fn if_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1082 evaluate(Context, IfStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1089 evaluate(Context, SwitchStatementNode)
    pub fn switch_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1089 evaluate(Context, SwitchStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1096 evaluate(Context, CaseLabelNode)
    pub fn case_label(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1096 evaluate(Context, CaseLabelNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1101 evaluate(Context, DoStatementNode)
    pub fn do_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1101 evaluate(Context, DoStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1107 evaluate(Context, WhileStatementNode)
    pub fn while_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1107 evaluate(Context, WhileStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1113 evaluate(Context, ForStatementNode)
    pub fn for_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1113 evaluate(Context, ForStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1121 evaluate(Context, WithStatementNode)
    pub fn with_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1121 evaluate(Context, WithStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1127 evaluate(Context, ContinueStatementNode)
    pub fn continue_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1127 evaluate(Context, ContinueStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1131 evaluate(Context, BreakStatementNode)
    pub fn break_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1131 evaluate(Context, BreakStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1135 evaluate(Context, ReturnStatementNode)
    pub fn return_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1135 evaluate(Context, ReturnStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1140 evaluate(Context, ThrowStatementNode)
    pub fn throw_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1140 evaluate(Context, ThrowStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1145 evaluate(Context, TryStatementNode)
    pub fn try_statement(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1145 evaluate(Context, TryStatementNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1155 evaluate(Context, CatchClauseNode)
    pub fn catch_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1155 evaluate(Context, CatchClauseNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1163 evaluate(Context, FinallyClauseNode)
    pub fn finally_clause(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1163 evaluate(Context, FinallyClauseNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1171 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1171 evaluate(Context, UseDirectiveNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1176 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1176 evaluate(Context, IncludeDirectiveNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1180 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1180 evaluate(Context, ImportNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1184 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1184 evaluate(Context, MetaDataNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1189 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1189 evaluate(Context, DocCommentNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1193 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1193 evaluate(Context, ImportDirectiveNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1197 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1197 evaluate(Context, AttributeListNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1218 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1218 evaluate(Context, VariableDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1235 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1235 evaluate(Context, VariableBindingNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1293 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1293 evaluate(Context, UntypedVariableBindingNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1298 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1298 evaluate(Context, TypedIdentifierNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1302 evaluate(Context, TypeExpressionNode)
    pub fn type_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1302 evaluate(Context, TypeExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1306 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1306 evaluate(Context, FunctionDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1311 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1311 evaluate(Context, BinaryFunctionDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1315 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1315 evaluate(Context, FunctionNameNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1319 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1319 evaluate(Context, FunctionSignatureNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1325 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1325 evaluate(Context, ParameterNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1330 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1330 evaluate(Context, ParameterListNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1340 evaluate(Context, RestExpressionNode)
    pub fn rest_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1340 evaluate(Context, RestExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1344 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1344 evaluate(Context, RestParameterNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1348 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1348 evaluate(Context, InterfaceDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1352 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1352 evaluate(Context, ClassDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1364 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1364 evaluate(Context, BinaryClassDefNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1368 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1368 evaluate(Context, BinaryInterfaceDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1372 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1372 evaluate(Context, ClassNameNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1376 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1376 evaluate(Context, InheritanceNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1385 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1385 evaluate(Context, ConfigNamespaceDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1428 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1428 evaluate(Context, NamespaceDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1434 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1434 evaluate(Context, PackageDefinitionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1438 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1438 evaluate(Context, PackageIdentifiersNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1442 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1442 evaluate(Context, PackageNameNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1446 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1446 evaluate(Context, ProgramNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1463 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1463 evaluate(Context, BinaryProgramNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1467 evaluate(Context, ErrorNode)
    pub fn error(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1467 evaluate(Context, ErrorNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1471 evaluate(Context, ToObjectNode)
    pub fn to_object(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1471 evaluate(Context, ToObjectNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1476 evaluate(Context, LoadRegisterNode)
    pub fn load_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1476 evaluate(Context, LoadRegisterNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1480 evaluate(Context, StoreRegisterNode)
    pub fn store_register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1480 evaluate(Context, StoreRegisterNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1484 evaluate(Context, RegisterNode)
    pub fn register(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1484 evaluate(Context, RegisterNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1488 evaluate(Context, HasNextNode)
    pub fn has_next(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1488 evaluate(Context, HasNextNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1492 evaluate(Context, BoxNode)
    pub fn box_(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1492 evaluate(Context, BoxNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1497 evaluate(Context, CoerceNode)
    pub fn coerce(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1497 evaluate(Context, CoerceNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1502 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1502 evaluate(Context, PragmaNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1507 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1507 evaluate(Context, PragmaExpressionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1511 evaluate(Context, DefaultXMLNamespaceNode)
    pub fn default_xml_namespace(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1511 evaluate(Context, DefaultXMLNamespaceNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1514 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1514 evaluate(Context, UsePrecisionNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1519 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1519 evaluate(Context, UseNumericNode)",
            id,
        )
    }
    // java: ConfigurationEvaluator.java:1524 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConfigurationEvaluator.java:1524 evaluate(Context, UseRoundingNode)",
            id,
        )
    }
}
