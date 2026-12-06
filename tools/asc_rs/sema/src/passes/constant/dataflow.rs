// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ConstantEvaluator.java (dataflow)
//!
//! Owner: WP G3.
//!
//! Helpers that live here: reaching definitions: `rch_bits`/`block` bookkeeping (`checkFeature`), def-use type lookups (`getDefType`/`setDefType` through `Cx`), `checkLiteralConversion`.
//!
//! # The `rch_bits` alias
//!
//! Java's `checkFeature` makes `rch_bits` **the same object** as
//! `node.block.in_bits`, so every later `rch_bits = reset_set(rch_bits, …)`
//! changes that block's `in_bits` in place, and re-entering the block (after
//! a nested function, say) reads the changed set back. `reset_set` keeps the
//! object when its target is not `null`, and `rch_bits` is only ever
//! reassigned by `checkFeature` and `reset_set`, so the alias holds exactly
//! while `self.block`'s `in_bits` is not `None` (when `in_bits` was `null`,
//! `reset_set` creates a new set that the block never sees).
//!
//! The port keeps `self.rch_bits` as a copy of the reaching set and, in
//! [`ConstantEvaluator::reset_rch_bits`], applies the same `reset_set` to the
//! block's `in_bits` while that state holds. Readers use `self.rch_bits`.

use asc_syntax::ast::{ArgumentList, LiteralNumber, NodeTag};

use crate::Cx;
use crate::diag::ErrorCode;
use crate::flow::bitset::{self, BitSet};
use crate::idx::NodeId;
use crate::numeric::NumberConstantExt;
use crate::types::TypeId;

use super::ConstantEvaluator;

impl ConstantEvaluator {
    /// At a leader (a node whose block differs from the current one), reset
    /// `rch_bits` to the block's `in_bits` (an alias in Java, see the module
    /// docs). Always `true`.
    // java: ConstantEvaluator.java:91 checkFeature(Context, Node)
    pub fn check_feature(&mut self, cx: &mut Cx, id: NodeId) -> bool {
        if let Some(b) = cx.ast[id].block
            && self.block != Some(b)
            && cx.ast.tag(id) != NodeTag::EmptyStatement
        {
            self.rch_bits = cx.sema.blocks[b].in_bits.clone();
            self.block = Some(b);
        }
        true
    }

    /// `rch_bits = reset_set(rch_bits, kill, gen)`, also applied to the
    /// current block's `in_bits` while `rch_bits` aliases it (module docs).
    /// Callers: `ExpressionStatementNode` and `SetExpressionNode` (G3),
    /// `NamespaceDefinitionNode` (G1).
    // java: n/a — `rch_bits = reset_set(rch_bits, node.getKillBits(), node.getGenBits())` with the checkFeature alias
    pub(super) fn reset_rch_bits(
        &mut self,
        cx: &mut Cx,
        kill: Option<&BitSet>,
        gen_bits: Option<&BitSet>,
    ) {
        if let Some(b) = self.block
            && cx.sema.blocks[b].in_bits.is_some()
        {
            bitset::reset_set(&mut cx.sema.blocks[b].in_bits, kill, gen_bits);
        }
        bitset::reset_set(&mut self.rch_bits, kill, gen_bits);
    }

    /// `ref.calcUseDefinitions(cx, rch_bits)`.
    // java: n/a — `node.ref.calcUseDefinitions(cx, rch_bits)` (ReferenceValue.java:606) with the pass's rch_bits
    pub(super) fn calc_use_definitions(&self, cx: &mut Cx, r: crate::idx::RefId) {
        crate::reference::calc_use_definitions(cx, r, self.rch_bits.as_ref());
    }

    /// Reports `kError_LossyConversion` for each number literal of
    /// `element_list` whose value does not survive a conversion to
    /// `dest_type` (only `int` and `uint` can lose data).
    // java: ConstantEvaluator.java:4204 checkLiteralConversion(Context, TypeValue, ArgumentListNode)
    pub(super) fn check_literal_conversion(
        &self,
        cx: &mut Cx,
        dest_type: TypeId,
        element_list: NodeId,
    ) {
        // The only types where this is relevant are int and uint.
        let conversion_to_int = dest_type == cx.int_type();
        let conversion_to_uint = dest_type == cx.uint_type();

        if !conversion_to_int && !conversion_to_uint {
            // No data loss (after type conversion, checked elsewhere).
            return;
        }

        let mut i = 0;
        while i < cx.ast.get::<ArgumentList>(element_list).items.len() {
            let item = cx.ast.get::<ArgumentList>(element_list).items[i]
                .expect("asc: NPE: null item in checkLiteralConversion");
            i += 1;

            if !asc_syntax::ast::query::is_literal_number(cx.ast, item) {
                continue;
            }
            let numeric_value = cx
                .ast
                .get::<LiteralNumber>(item)
                .numeric_value
                .expect("asc: NPE: LiteralNumberNode.numericValue is null");
            let d_value = numeric_value.double_value();

            let lossy = if conversion_to_int {
                d_value != f64::from(numeric_value.int_value())
            } else {
                // Note: can't call uintValue() b/c the parser parsed the
                // numeric constant wrong.
                d_value < 0.0 || d_value != asc_abc::jvm::d2l(d_value) as f64
            };
            if lossy {
                let name = crate::types::get_printable_name(cx.sema, dest_type);
                let name = cx.atoms.str(name).to_owned();
                let pos = cx.ast[item].pos;
                cx.error(pos, ErrorCode::LossyConversion, &[&name]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use asc_syntax::ast::{EmptyStatement, Identifier, NodeKind};

    use super::*;
    use crate::flow::graph::Block;
    use crate::idx::Atom;
    use crate::session::{Options, Session};

    fn bits(words: &[u64]) -> Option<BitSet> {
        Some(BitSet {
            bits: words.to_vec(),
        })
    }

    fn ident(cx: &mut Cx, f: crate::idx::FileId) -> NodeId {
        cx.ast.alloc(
            f,
            0,
            NodeKind::Identifier(Identifier {
                name: Atom::EMPTY,
                r#ref: None,
                auth_orig_type_token: None,
            }),
        )
    }

    fn set_bits(b: &Option<BitSet>) -> Vec<i32> {
        bitset::iter_set_bits(b.as_ref()).collect()
    }

    #[test]
    fn rch_bits_alias_block_in_bits() {
        let mut sess = Session::new(Options::default());
        let f = sess.add_file(PathBuf::from("a.as"));
        let mut cx = sess.cx(f);
        let mut ce = ConstantEvaluator::new(&mut cx);

        let b1 = cx.sema.blocks.push(Block {
            in_bits: bits(&[0b0011]),
            ..Block::new()
        });
        let b2 = cx.sema.blocks.push(Block::new()); // in_bits null
        let n1 = cx.ast.alloc(f, 0, NodeKind::EmptyStatement(EmptyStatement));
        cx.ast[n1].block = Some(b1);
        // An empty statement is never a leader.
        assert!(ce.check_feature(&mut cx, n1));
        assert_eq!(ce.block, None);

        let n1 = ident(&mut cx, f);
        cx.ast[n1].block = Some(b1);
        ce.check_feature(&mut cx, n1);
        assert_eq!(ce.block, Some(b1));
        assert_eq!(set_bits(&ce.rch_bits), vec![0, 1]);

        // In place: the block's in_bits follows.
        let kill = bits(&[0b0001]);
        let gen_ = bits(&[0b0100]);
        ce.reset_rch_bits(&mut cx, kill.as_ref(), gen_.as_ref());
        assert_eq!(set_bits(&ce.rch_bits), vec![1, 2]);
        assert_eq!(set_bits(&cx.sema.blocks[b1].in_bits), vec![1, 2]);

        // A block with null in_bits: rch_bits becomes a new set; in_bits
        // stays null.
        let n2 = ident(&mut cx, f);
        cx.ast[n2].block = Some(b2);
        ce.check_feature(&mut cx, n2);
        assert_eq!(ce.rch_bits, None);
        ce.reset_rch_bits(&mut cx, None, gen_.as_ref());
        assert_eq!(set_bits(&ce.rch_bits), vec![2]);
        assert!(cx.sema.blocks[b2].in_bits.is_none());

        // Re-entering b1 reads the changed in_bits back.
        ce.check_feature(&mut cx, n1);
        assert_eq!(set_bits(&ce.rch_bits), vec![1, 2]);
    }
}
