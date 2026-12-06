// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (defs)
//!
//! Owner: WP G1. The `evaluate` arms for `Node`, `VariableDefinitionNode`, `VariableBindingNode`, `BinaryFunctionDefinitionNode`, `FunctionDefinitionNode`, `FunctionCommonNode`, `FunctionNameNode`, `FunctionSignatureNode`, `ParameterNode`, `ParameterListNode`, `ProgramNode`, `PackageDefinitionNode`, `ClassDefinitionNode`, `BinaryInterfaceDefinitionNode`, `InterfaceDefinitionNode`, `ClassNameNode`, `InheritanceNode`, `AttributeListNode`, `IncludeDirectiveNode`, `ImportDirectiveNode`, `RestParameterNode`, `ConfigNamespaceDefinitionNode`, `NamespaceDefinitionNode`, `PragmaNode`, `UsePrecisionNode`, `UseNumericNode`, `UseRoundingNode`, `PragmaExpressionNode`, `TypedIdentifierNode`, `UntypedVariableBindingNode`, `UseDirectiveNode`, `PackageNameNode`, `PackageIdentifiersNode`, `MetaDataNode`, `DocCommentNode`, `ImportNode`, `BinaryProgramNode`, `BinaryClassDefNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use crate::Cx;
use crate::idx::NodeId;
use crate::passes::unported_arm;
use crate::value::Value;

use super::ConstantEvaluator;

impl ConstantEvaluator {
    // java: ConstantEvaluator.java:431 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(cx, "ConstantEvaluator.java:431 evaluate(Context, Node)", id)
    }
    // java: ConstantEvaluator.java:2580 evaluate(Context, VariableDefinitionNode)
    pub fn variable_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2580 evaluate(Context, VariableDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2589 evaluate(Context, VariableBindingNode)
    pub fn variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2589 evaluate(Context, VariableBindingNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2657 evaluate(Context, BinaryFunctionDefinitionNode)
    pub fn binary_function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2657 evaluate(Context, BinaryFunctionDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2663 evaluate(Context, FunctionDefinitionNode)
    pub fn function_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2663 evaluate(Context, FunctionDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2774 evaluate(Context, FunctionCommonNode)
    pub fn function_common(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2774 evaluate(Context, FunctionCommonNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2953 evaluate(Context, FunctionNameNode)
    pub fn function_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2953 evaluate(Context, FunctionNameNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:2959 evaluate(Context, FunctionSignatureNode)
    pub fn function_signature(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:2959 evaluate(Context, FunctionSignatureNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3182 evaluate(Context, ParameterNode)
    pub fn parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3182 evaluate(Context, ParameterNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3279 evaluate(Context, ParameterListNode)
    pub fn parameter_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3279 evaluate(Context, ParameterListNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3341 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3341 evaluate(Context, ProgramNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3408 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3408 evaluate(Context, PackageDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3522 evaluate(Context, ClassDefinitionNode)
    pub fn class_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3522 evaluate(Context, ClassDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3671 evaluate(Context, BinaryInterfaceDefinitionNode)
    pub fn binary_interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3671 evaluate(Context, BinaryInterfaceDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3676 evaluate(Context, InterfaceDefinitionNode)
    pub fn interface_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3676 evaluate(Context, InterfaceDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3850 evaluate(Context, ClassNameNode)
    pub fn class_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3850 evaluate(Context, ClassNameNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3863 evaluate(Context, InheritanceNode)
    pub fn inheritance(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3863 evaluate(Context, InheritanceNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3876 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3876 evaluate(Context, AttributeListNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3889 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3889 evaluate(Context, IncludeDirectiveNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:3911 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:3911 evaluate(Context, ImportDirectiveNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4040 evaluate(Context, RestParameterNode)
    pub fn rest_parameter(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4040 evaluate(Context, RestParameterNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4049 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4049 evaluate(Context, ConfigNamespaceDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4053 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4053 evaluate(Context, NamespaceDefinitionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4064 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4064 evaluate(Context, PragmaNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4073 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4073 evaluate(Context, UsePrecisionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4080 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4080 evaluate(Context, UseNumericNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4087 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4087 evaluate(Context, UseRoundingNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4094 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4094 evaluate(Context, PragmaExpressionNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4100 evaluate(Context, TypedIdentifierNode)
    pub fn typed_identifier(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4100 evaluate(Context, TypedIdentifierNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4106 evaluate(Context, UntypedVariableBindingNode)
    pub fn untyped_variable_binding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4106 evaluate(Context, UntypedVariableBindingNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4112 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4112 evaluate(Context, UseDirectiveNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4126 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4126 evaluate(Context, PackageNameNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4132 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4132 evaluate(Context, PackageIdentifiersNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4138 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4138 evaluate(Context, MetaDataNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4143 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4143 evaluate(Context, DocCommentNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4148 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4148 evaluate(Context, ImportNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4153 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4153 evaluate(Context, BinaryProgramNode)",
            id,
        )
    }
    // java: ConstantEvaluator.java:4162 evaluate(Context, BinaryClassDefNode)
    pub fn binary_class_def(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "ConstantEvaluator.java:4162 evaluate(Context, BinaryClassDefNode)",
            id,
        )
    }
}
