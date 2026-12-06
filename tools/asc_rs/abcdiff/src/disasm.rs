// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The AVM2 disassembler (DESIGN.md §6.1, step 2).
//!
//! It decodes a method body's code into [`Insn`]s that keep the opcode byte
//! (so `getlocal0` and `getlocal 0` stay different, unlike the `swf` crate's
//! `Op`) and the raw operand indices. Branch targets become absolute code
//! offsets; [`Code::labels`] numbers every target (jumps, `lookupswitch`
//! cases and exception ranges) in offset order, so two bodies whose operands
//! are encoded with different widths still compare equal.

use std::collections::BTreeMap;

use asc_abc::consts::op;

/// How an opcode's operands are encoded.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Fmt {
    None,
    /// u30 multiname index.
    Mn,
    /// u30 multiname index, u30 argument count.
    MnArgc,
    /// u30 string index.
    Str,
    /// u30 int / uint / double / namespace / decimal pool index.
    Int,
    Uint,
    Double,
    Ns,
    Decimal,
    /// u30 method index.
    Method,
    /// u30 method index, u30 argument count (`callstatic`).
    MethodArgc,
    /// u30 class index.
    Class,
    /// u30 exception index (`newcatch`).
    Exception,
    /// One plain u30 (register, slot, argument count, line, ...).
    U30,
    /// Two plain u30s (`callmethod`, `hasnext2`, `inclocal_p`, ...).
    U30x2,
    /// One signed byte (`pushbyte`).
    SByte,
    /// One unsigned byte (`getscopeobject`).
    Byte,
    /// u30 read as a sign-extended 16-bit value (`pushshort`).
    Short,
    /// s24 branch offset, relative to the next instruction.
    Jump,
    /// `lookupswitch`: s24 default, u30 count, count + 1 s24 cases,
    /// relative to the instruction's start.
    Switch,
    /// `debug`: u8 kind, u30 string, u8 register, u30 extra.
    Debug,
}

/// The mnemonic and operand format of an opcode, if it is one.
fn info(opcode: u8) -> Option<(&'static str, Fmt)> {
    use Fmt::{
        Byte, Class, Debug, Decimal, Double, Exception, Int, Jump, Method, MethodArgc, Mn, MnArgc,
        None, Ns, SByte, Short, Str, Switch, U30, U30x2, Uint,
    };
    Some(match opcode {
        op::BKPT => ("bkpt", None),
        op::NOP => ("nop", None),
        op::THROW => ("throw", None),
        op::GETSUPER => ("getsuper", Mn),
        op::SETSUPER => ("setsuper", Mn),
        op::DXNS => ("dxns", Str),
        op::DXNSLATE => ("dxnslate", None),
        op::KILL => ("kill", U30),
        op::LABEL => ("label", None),
        op::IFNLT => ("ifnlt", Jump),
        op::IFNLE => ("ifnle", Jump),
        op::IFNGT => ("ifngt", Jump),
        op::IFNGE => ("ifnge", Jump),
        op::JUMP => ("jump", Jump),
        op::IFTRUE => ("iftrue", Jump),
        op::IFFALSE => ("iffalse", Jump),
        op::IFEQ => ("ifeq", Jump),
        op::IFNE => ("ifne", Jump),
        op::IFLT => ("iflt", Jump),
        op::IFLE => ("ifle", Jump),
        op::IFGT => ("ifgt", Jump),
        op::IFGE => ("ifge", Jump),
        op::IFSTRICTEQ => ("ifstricteq", Jump),
        op::IFSTRICTNE => ("ifstrictne", Jump),
        op::LOOKUPSWITCH => ("lookupswitch", Switch),
        op::PUSHWITH => ("pushwith", None),
        op::POPSCOPE => ("popscope", None),
        op::NEXTNAME => ("nextname", None),
        op::HASNEXT => ("hasnext", None),
        op::PUSHNULL => ("pushnull", None),
        op::PUSHUNDEFINED => ("pushundefined", None),
        op::PUSHUNINITIALIZED => ("pushuninitialized", Ns),
        op::NEXTVALUE => ("nextvalue", None),
        op::PUSHBYTE => ("pushbyte", SByte),
        op::PUSHSHORT => ("pushshort", Short),
        op::PUSHTRUE => ("pushtrue", None),
        op::PUSHFALSE => ("pushfalse", None),
        op::PUSHNAN => ("pushnan", None),
        op::POP => ("pop", None),
        op::DUP => ("dup", None),
        op::SWAP => ("swap", None),
        op::PUSHSTRING => ("pushstring", Str),
        op::PUSHINT => ("pushint", Int),
        op::PUSHUINT => ("pushuint", Uint),
        op::PUSHDOUBLE => ("pushdouble", Double),
        op::PUSHSCOPE => ("pushscope", None),
        op::PUSHNAMESPACE => ("pushnamespace", Ns),
        op::HASNEXT2 => ("hasnext2", U30x2),
        op::PUSHDECIMAL => ("pushdecimal", Decimal),
        op::PUSHDNAN => ("pushdnan", None),
        op::LI8 => ("li8", None),
        op::LI16 => ("li16", None),
        op::LI32 => ("li32", None),
        op::LF32 => ("lf32", None),
        op::LF64 => ("lf64", None),
        op::SI8 => ("si8", None),
        op::SI16 => ("si16", None),
        op::SI32 => ("si32", None),
        op::SF32 => ("sf32", None),
        op::SF64 => ("sf64", None),
        op::NEWFUNCTION => ("newfunction", Method),
        op::CALL => ("call", U30),
        op::CONSTRUCT => ("construct", U30),
        op::CALLMETHOD => ("callmethod", U30x2),
        op::CALLSTATIC => ("callstatic", MethodArgc),
        op::CALLSUPER => ("callsuper", MnArgc),
        op::CALLPROPERTY => ("callproperty", MnArgc),
        op::RETURNVOID => ("returnvoid", None),
        op::RETURNVALUE => ("returnvalue", None),
        op::CONSTRUCTSUPER => ("constructsuper", U30),
        op::CONSTRUCTPROP => ("constructprop", MnArgc),
        op::CALLPROPLEX => ("callproplex", MnArgc),
        op::CALLSUPERVOID => ("callsupervoid", MnArgc),
        op::CALLPROPVOID => ("callpropvoid", MnArgc),
        op::SXI1 => ("sxi1", None),
        op::SXI8 => ("sxi8", None),
        op::SXI16 => ("sxi16", None),
        op::APPLYTYPE => ("applytype", U30),
        op::NEWOBJECT => ("newobject", U30),
        op::NEWARRAY => ("newarray", U30),
        op::NEWACTIVATION => ("newactivation", None),
        op::NEWCLASS => ("newclass", Class),
        op::GETDESCENDANTS => ("getdescendants", Mn),
        op::NEWCATCH => ("newcatch", Exception),
        op::DELDESCENDANTS => ("deldescendants", Mn),
        op::FINDPROPSTRICT => ("findpropstrict", Mn),
        op::FINDPROPERTY => ("findproperty", Mn),
        op::FINDDEF => ("finddef", Mn),
        op::GETLEX => ("getlex", Mn),
        op::SETPROPERTY => ("setproperty", Mn),
        op::GETLOCAL => ("getlocal", U30),
        op::SETLOCAL => ("setlocal", U30),
        op::GETGLOBALSCOPE => ("getglobalscope", None),
        op::GETSCOPEOBJECT => ("getscopeobject", Byte),
        op::GETPROPERTY => ("getproperty", Mn),
        0x67 => ("getouterscope", U30),
        op::INITPROPERTY => ("initproperty", Mn),
        op::DELETEPROPERTY => ("deleteproperty", Mn),
        op::GETSLOT => ("getslot", U30),
        op::SETSLOT => ("setslot", U30),
        op::GETGLOBALSLOT => ("getglobalslot", U30),
        op::SETGLOBALSLOT => ("setglobalslot", U30),
        op::CONVERT_S => ("convert_s", None),
        op::ESC_XELEM => ("esc_xelem", None),
        op::ESC_XATTR => ("esc_xattr", None),
        op::CONVERT_I => ("convert_i", None),
        op::CONVERT_U => ("convert_u", None),
        op::CONVERT_D => ("convert_d", None),
        op::CONVERT_B => ("convert_b", None),
        op::CONVERT_O => ("convert_o", None),
        op::CHECKFILTER => ("checkfilter", None),
        op::CONVERT_M => ("convert_m", None),
        op::CONVERT_M_P => ("convert_m_p", U30),
        op::COERCE => ("coerce", Mn),
        op::COERCE_B => ("coerce_b", None),
        op::COERCE_A => ("coerce_a", None),
        op::COERCE_I => ("coerce_i", None),
        op::COERCE_D => ("coerce_d", None),
        op::COERCE_S => ("coerce_s", None),
        op::ASTYPE => ("astype", Mn),
        op::ASTYPELATE => ("astypelate", None),
        op::COERCE_U => ("coerce_u", None),
        op::COERCE_O => ("coerce_o", None),
        op::NEGATE_P => ("negate_p", U30),
        op::NEGATE => ("negate", None),
        op::INCREMENT => ("increment", None),
        op::INCLOCAL => ("inclocal", U30),
        op::DECREMENT => ("decrement", None),
        op::DECLOCAL => ("declocal", U30),
        op::TYPEOF => ("typeof", None),
        op::NOT => ("not", None),
        op::BITNOT => ("bitnot", None),
        op::INCREMENT_P => ("increment_p", U30),
        op::INCLOCAL_P => ("inclocal_p", U30x2),
        op::DECREMENT_P => ("decrement_p", U30),
        op::DECLOCAL_P => ("declocal_p", U30x2),
        op::ADD => ("add", None),
        op::SUBTRACT => ("subtract", None),
        op::MULTIPLY => ("multiply", None),
        op::DIVIDE => ("divide", None),
        op::MODULO => ("modulo", None),
        op::LSHIFT => ("lshift", None),
        op::RSHIFT => ("rshift", None),
        op::URSHIFT => ("urshift", None),
        op::BITAND => ("bitand", None),
        op::BITOR => ("bitor", None),
        op::BITXOR => ("bitxor", None),
        op::EQUALS => ("equals", None),
        op::STRICTEQUALS => ("strictequals", None),
        op::LESSTHAN => ("lessthan", None),
        op::LESSEQUALS => ("lessequals", None),
        op::GREATERTHAN => ("greaterthan", None),
        op::GREATEREQUALS => ("greaterequals", None),
        op::INSTANCEOF => ("instanceof", None),
        op::ISTYPE => ("istype", Mn),
        op::ISTYPELATE => ("istypelate", None),
        op::IN => ("in", None),
        op::ADD_P => ("add_p", U30),
        op::SUBTRACT_P => ("subtract_p", U30),
        op::MULTIPLY_P => ("multiply_p", U30),
        op::DIVIDE_P => ("divide_p", U30),
        op::MODULO_P => ("modulo_p", U30),
        op::INCREMENT_I => ("increment_i", None),
        op::DECREMENT_I => ("decrement_i", None),
        op::INCLOCAL_I => ("inclocal_i", U30),
        op::DECLOCAL_I => ("declocal_i", U30),
        op::NEGATE_I => ("negate_i", None),
        op::ADD_I => ("add_i", None),
        op::SUBTRACT_I => ("subtract_i", None),
        op::MULTIPLY_I => ("multiply_i", None),
        op::GETLOCAL0 => ("getlocal0", None),
        op::GETLOCAL1 => ("getlocal1", None),
        op::GETLOCAL2 => ("getlocal2", None),
        op::GETLOCAL3 => ("getlocal3", None),
        op::SETLOCAL0 => ("setlocal0", None),
        op::SETLOCAL1 => ("setlocal1", None),
        op::SETLOCAL2 => ("setlocal2", None),
        op::SETLOCAL3 => ("setlocal3", None),
        op::DEBUG => ("debug", Debug),
        op::DEBUGLINE => ("debugline", U30),
        op::DEBUGFILE => ("debugfile", Str),
        op::BKPTLINE => ("bkptline", U30),
        op::TIMESTAMP => ("timestamp", None),
        _ => return Option::None,
    })
}

/// The mnemonic of an opcode (`op_0xNN` for an unknown byte).
pub fn mnemonic(opcode: u8) -> String {
    info(opcode).map_or_else(|| format!("op_{opcode:#04x}"), |(m, _)| m.to_owned())
}

/// Whether an opcode converts or coerces a value: a divergence at one of
/// these is routed to the `coerce` category (DESIGN.md §6.5).
pub fn is_coercion(opcode: u8) -> bool {
    matches!(
        opcode,
        op::COERCE
            | op::COERCE_A
            | op::COERCE_B
            | op::COERCE_D
            | op::COERCE_I
            | op::COERCE_O
            | op::COERCE_S
            | op::COERCE_U
            | op::CONVERT_B
            | op::CONVERT_D
            | op::CONVERT_I
            | op::CONVERT_O
            | op::CONVERT_S
            | op::CONVERT_U
            | op::CONVERT_M
            | op::CONVERT_M_P
    )
}

/// One operand, with pool and table indices left unresolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    /// A plain number (register, slot, count, line, byte, short).
    Num(i64),
    Multiname(u32),
    String(u32),
    Int(u32),
    Uint(u32),
    Double(u32),
    Namespace(u32),
    Decimal(u32),
    Method(u32),
    Class(u32),
    Exception(u32),
    /// An absolute code offset (a branch target).
    Target(i64),
}

/// One decoded instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insn {
    /// Offset of the opcode in the body's code.
    pub offset: u32,
    pub opcode: u8,
    pub args: Vec<Arg>,
}

impl Insn {
    pub fn mnemonic(&self) -> String {
        mnemonic(self.opcode)
    }
}

/// A disassembled body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code {
    pub insns: Vec<Insn>,
    /// Branch and exception targets (code offsets) → label number, in
    /// offset order.
    pub labels: BTreeMap<i64, usize>,
}

impl Code {
    /// The label of a target offset, if it is one.
    pub fn label(&self, target: i64) -> Option<usize> {
        self.labels.get(&target).copied()
    }

    /// Whether every label is the start of an instruction or the end of
    /// the code.
    pub fn bad_targets(&self, code_len: usize) -> Vec<i64> {
        self.labels
            .keys()
            .copied()
            .filter(|&t| {
                t != code_len as i64
                    && self
                        .insns
                        .binary_search_by_key(&t, |i| i64::from(i.offset))
                        .is_err()
            })
            .collect()
    }
}

/// Why the code could not be decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisasmError {
    pub offset: usize,
    pub message: String,
}

impl std::fmt::Display for DisasmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "code+{:#x}: {}", self.offset, self.message)
    }
}

struct Cursor<'a> {
    code: &'a [u8],
    pos: usize,
}

impl Cursor<'_> {
    fn err(&self, message: impl Into<String>) -> DisasmError {
        DisasmError {
            offset: self.pos,
            message: message.into(),
        }
    }

    fn u8(&mut self) -> Result<u8, DisasmError> {
        let b = *self
            .code
            .get(self.pos)
            .ok_or_else(|| self.err("truncated instruction"))?;
        self.pos += 1;
        Ok(b)
    }

    /// A variable-length u30/u32 (at most five bytes), as AVM2 reads it.
    fn u30(&mut self) -> Result<u32, DisasmError> {
        let mut value: u32 = 0;
        for shift in (0..35).step_by(7) {
            let b = u32::from(self.u8()?);
            value |= (b & 0x7f) << shift;
            if b & 0x80 == 0 {
                break;
            }
        }
        Ok(value)
    }

    fn s24(&mut self) -> Result<i32, DisasmError> {
        let b0 = i32::from(self.u8()?);
        let b1 = i32::from(self.u8()?);
        let b2 = i32::from(self.u8()? as i8);
        Ok(b0 | (b1 << 8) | (b2 << 16))
    }
}

/// Decodes a body's code. Exception ranges (`from`, `to`, `target`) are
/// added to the labels.
pub fn disassemble(code: &[u8], exception_offsets: &[u32]) -> Result<Code, DisasmError> {
    let mut c = Cursor { code, pos: 0 };
    let mut insns = Vec::new();
    let mut targets: Vec<i64> = exception_offsets.iter().map(|&o| i64::from(o)).collect();
    while c.pos < code.len() {
        let start = c.pos;
        let opcode = c.u8()?;
        let Some((_, fmt)) = info(opcode) else {
            return Err(DisasmError {
                offset: start,
                message: format!("unknown opcode {opcode:#04x}"),
            });
        };
        let mut args = Vec::new();
        match fmt {
            Fmt::None => {}
            Fmt::Mn => args.push(Arg::Multiname(c.u30()?)),
            Fmt::MnArgc => {
                args.push(Arg::Multiname(c.u30()?));
                args.push(Arg::Num(c.u30()?.into()));
            }
            Fmt::Str => args.push(Arg::String(c.u30()?)),
            Fmt::Int => args.push(Arg::Int(c.u30()?)),
            Fmt::Uint => args.push(Arg::Uint(c.u30()?)),
            Fmt::Double => args.push(Arg::Double(c.u30()?)),
            Fmt::Ns => args.push(Arg::Namespace(c.u30()?)),
            Fmt::Decimal => args.push(Arg::Decimal(c.u30()?)),
            Fmt::Method => args.push(Arg::Method(c.u30()?)),
            Fmt::MethodArgc => {
                args.push(Arg::Method(c.u30()?));
                args.push(Arg::Num(c.u30()?.into()));
            }
            Fmt::Class => args.push(Arg::Class(c.u30()?)),
            Fmt::Exception => args.push(Arg::Exception(c.u30()?)),
            Fmt::U30 => args.push(Arg::Num(c.u30()?.into())),
            Fmt::U30x2 => {
                args.push(Arg::Num(c.u30()?.into()));
                args.push(Arg::Num(c.u30()?.into()));
            }
            Fmt::SByte => args.push(Arg::Num((c.u8()? as i8).into())),
            Fmt::Byte => args.push(Arg::Num(c.u8()?.into())),
            Fmt::Short => args.push(Arg::Num((c.u30()? as u16 as i16).into())),
            Fmt::Jump => {
                let rel = c.s24()?;
                let target = c.pos as i64 + i64::from(rel);
                targets.push(target);
                args.push(Arg::Target(target));
            }
            Fmt::Switch => {
                let base = start as i64;
                let default = base + i64::from(c.s24()?);
                targets.push(default);
                args.push(Arg::Target(default));
                let count = c.u30()?;
                if count as usize > code.len() {
                    return Err(c.err(format!("lookupswitch with {count} cases")));
                }
                for _ in 0..=count {
                    let t = base + i64::from(c.s24()?);
                    targets.push(t);
                    args.push(Arg::Target(t));
                }
            }
            Fmt::Debug => {
                args.push(Arg::Num(c.u8()?.into()));
                args.push(Arg::String(c.u30()?));
                args.push(Arg::Num(c.u8()?.into()));
                args.push(Arg::Num(c.u30()?.into()));
            }
        }
        insns.push(Insn {
            offset: start as u32,
            opcode,
            args,
        });
    }
    targets.sort_unstable();
    targets.dedup();
    let labels = targets
        .into_iter()
        .enumerate()
        .map(|(i, t)| (t, i))
        .collect();
    Ok(Code { insns, labels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_operands_and_labels() {
        // 0 getlocal0; 1 pushscope; 2 pushbyte -1; 4 iftrue +0 (→ 8);
        // 8 jump -12 (→ 0); 12 returnvoid.
        let code = [
            0xd0, 0x30, 0x24, 0xff, 0x11, 0x00, 0x00, 0x00, 0x10, 0xf4, 0xff, 0xff, 0x47,
        ];
        let c = disassemble(&code, &[]).unwrap();
        let ops: Vec<String> = c.insns.iter().map(Insn::mnemonic).collect();
        assert_eq!(
            ops,
            [
                "getlocal0",
                "pushscope",
                "pushbyte",
                "iftrue",
                "jump",
                "returnvoid"
            ]
        );
        assert_eq!(c.insns[2].args, [Arg::Num(-1)]);
        assert_eq!(c.insns[3].args, [Arg::Target(8)]);
        assert_eq!(c.insns[4].args, [Arg::Target(0)]);
        assert_eq!(c.labels.len(), 2);
        assert_eq!(c.label(0), Some(0));
        assert_eq!(c.label(8), Some(1));
        assert!(c.bad_targets(code.len()).is_empty());
    }

    #[test]
    fn lookupswitch_is_relative_to_its_start() {
        // 0 lookupswitch: default +11, count 1, cases +11 +11 (11 bytes);
        // 11 returnvoid.
        let code = [
            0x1b, 0x0b, 0x00, 0x00, 0x01, 0x0b, 0x00, 0x00, 0x0b, 0x00, 0x00, 0x47,
        ];
        let c = disassemble(&code, &[]).unwrap();
        assert_eq!(c.insns[0].args, vec![Arg::Target(11); 3]);
        assert_eq!(c.insns[1].offset, 11);
        assert!(c.bad_targets(code.len()).is_empty());
    }

    #[test]
    fn reports_unknown_and_truncated_code() {
        assert_eq!(disassemble(&[0x00], &[]).unwrap_err().offset, 0);
        assert!(disassemble(&[0x2c], &[]).is_err());
        // A jump to the end of the code is fine.
        let c = disassemble(&[0x10, 0x01, 0x00, 0x00, 0x47], &[]).unwrap();
        assert!(c.bad_targets(5).is_empty());
        let c = disassemble(&[0x10, 0x00, 0x00, 0x00, 0x02, 0x02], &[]).unwrap();
        assert!(c.bad_targets(6).is_empty());
        // A jump into the middle of `pushbyte 1` is not.
        let c = disassemble(&[0x10, 0x01, 0x00, 0x00, 0x24, 0x01], &[]).unwrap();
        assert_eq!(c.bad_targets(6), vec![5]);
    }
}
