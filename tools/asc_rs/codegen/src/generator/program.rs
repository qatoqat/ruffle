// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of CodeGenerator.java (program)
//!
//! Owner: WP H3. The `evaluate` arms for `ProgramNode`, `PackageDefinitionNode`, `Node`, `AttributeListNode`, `IncludeDirectiveNode`, `ImportDirectiveNode`, `NamespaceDefinitionNode`, `ConfigNamespaceDefinitionNode`, `UseDirectiveNode`, `PragmaNode`, `UsePrecisionNode`, `UseNumericNode`, `UseRoundingNode`, `PragmaExpressionNode`, `PackageNameNode`, `PackageIdentifiersNode`, `MetaDataNode`, `DocCommentNode`, `ImportNode`, `BinaryProgramNode`.
//! Each arm is a stub until ported; helper methods called only from
//! these arms are added here by the owner, in Java order.

use asc_sema::Cx;
use asc_sema::idx::NodeId;
use asc_sema::passes::unported_arm;
use asc_sema::value::Value;

use super::CodeGenerator;

impl CodeGenerator<'_> {
    // java: CodeGenerator.java:3977 evaluate(Context, ProgramNode)
    pub fn program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:3977 evaluate(Context, ProgramNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4083 evaluate(Context, PackageDefinitionNode)
    pub fn package_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4083 evaluate(Context, PackageDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4099 evaluate(Context, Node)
    pub fn node(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(cx, "CodeGenerator.java:4099 evaluate(Context, Node)", id)
    }
    // java: CodeGenerator.java:4676 evaluate(Context, AttributeListNode)
    pub fn attribute_list(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4676 evaluate(Context, AttributeListNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4686 evaluate(Context, IncludeDirectiveNode)
    pub fn include_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4686 evaluate(Context, IncludeDirectiveNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4710 evaluate(Context, ImportDirectiveNode)
    pub fn import_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4710 evaluate(Context, ImportDirectiveNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4750 evaluate(Context, NamespaceDefinitionNode)
    pub fn namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4750 evaluate(Context, NamespaceDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4756 evaluate(Context, ConfigNamespaceDefinitionNode)
    pub fn config_namespace_definition(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4756 evaluate(Context, ConfigNamespaceDefinitionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4761 evaluate(Context, UseDirectiveNode)
    pub fn use_directive(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4761 evaluate(Context, UseDirectiveNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4766 evaluate(Context, PragmaNode)
    pub fn pragma(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4766 evaluate(Context, PragmaNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4776 evaluate(Context, UsePrecisionNode)
    pub fn use_precision(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4776 evaluate(Context, UsePrecisionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4782 evaluate(Context, UseNumericNode)
    pub fn use_numeric(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4782 evaluate(Context, UseNumericNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4788 evaluate(Context, UseRoundingNode)
    pub fn use_rounding(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4788 evaluate(Context, UseRoundingNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4794 evaluate(Context, PragmaExpressionNode)
    pub fn pragma_expression(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4794 evaluate(Context, PragmaExpressionNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4848 evaluate(Context, PackageNameNode)
    pub fn package_name(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4848 evaluate(Context, PackageNameNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4854 evaluate(Context, PackageIdentifiersNode)
    pub fn package_identifiers(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4854 evaluate(Context, PackageIdentifiersNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4889 evaluate(Context, MetaDataNode)
    pub fn meta_data(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4889 evaluate(Context, MetaDataNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4894 evaluate(Context, DocCommentNode)
    pub fn doc_comment(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4894 evaluate(Context, DocCommentNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4899 evaluate(Context, ImportNode)
    pub fn import(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4899 evaluate(Context, ImportNode)",
            id,
        )
    }
    // java: CodeGenerator.java:4904 evaluate(Context, BinaryProgramNode)
    pub fn binary_program(&mut self, cx: &mut Cx, id: NodeId) -> Option<Value> {
        unported_arm(
            cx,
            "CodeGenerator.java:4904 evaluate(Context, BinaryProgramNode)",
            id,
        )
    }
}
