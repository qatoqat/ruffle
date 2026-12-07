//! The fast path of the interpreter loop: simple actions, run straight from the bytecode.

use super::Activation;
use crate::avm1::{MovieClipReference, Object, Value};
use crate::display_object::DisplayObject;
use gc_arena::Mutation;
use std::cell::Cell;
use swf::avm1::opcode::OpCode;

/// `opcodes!(PUSH = Push, ..)`: opcodes as bytes to match on.
macro_rules! opcodes {
    ($($name:ident = $op:ident),* $(,)?) => { $(const $name: u8 = OpCode::$op as u8;)* };
}

opcodes!(
    ADD_2 = Add2,
    DECREMENT = Decrement,
    DIVIDE = Divide,
    EQUALS_2 = Equals2,
    GREATER = Greater,
    IF = If,
    INCREMENT = Increment,
    JUMP = Jump,
    LESS_2 = Less2,
    MODULO = Modulo,
    MULTIPLY = Multiply,
    NOT = Not,
    POP = Pop,
    PUSH = Push,
    PUSH_DUPLICATE = PushDuplicate,
    STORE_REGISTER = StoreRegister,
    STRICT_EQUALS = StrictEquals,
    SUBTRACT = Subtract,
);

impl<'gc> Activation<'_, 'gc> {
    /// Run the simple actions at `pos` in `code` (the movie's data up to the end of the code),
    /// as many as follow each other, and return the position of the first one left to
    /// `do_action`.
    ///
    /// An action runs here completely or not at all. Not here: every other action, operands
    /// that need a conversion, a missing operand, constant or local register, a length that is
    /// not the expected one, an action or a jump that crosses the end of the code, and the
    /// action on which the time limit is checked. So no script runs and nothing fails here,
    /// and what those cases do is defined in one place, `do_action`.
    // Not inlined: a small function of its own keeps the stack, registers and position in CPU
    // registers, which the big loop doesn't.
    #[inline(never)]
    pub(super) fn run_simple_actions(&mut self, code: &[u8], mut pos: usize) -> usize {
        let gc = self.gc();
        let swf_version = self.swf_version;
        let constants = &**self.constant_pool;
        let registers = self.local_registers;
        let context = &mut *self.context;
        let stack = context.avm1.stack_mut();
        let mut actions = *context.actions_since_timeout_check;

        while let Some((&opcode, rest)) = code.get(pos..).and_then(<[u8]>::split_first) {
            // `do_action` counts this one and looks at the clock.
            if actions >= super::ACTIONS_PER_TIMEOUT_CHECK - 1 {
                break;
            }
            let mut next = pos + 1;
            let done = match opcode {
                PUSH => {
                    let Some((&length, rest)) = rest.split_first_chunk() else {
                        break;
                    };
                    let length = usize::from(u16::from_le_bytes(length));
                    let Some(values) = rest.get(..length) else {
                        break;
                    };
                    next += 2 + length;
                    let height = stack.len();
                    let done = push_values(gc, values, constants, registers, stack);
                    if !done {
                        stack.truncate(height);
                    }
                    done
                }
                POP => stack.pop().is_some(),
                PUSH_DUPLICATE => match stack.last() {
                    Some(&value) => {
                        stack.push(value);
                        true
                    }
                    None => false,
                },
                STORE_REGISTER => match (rest, stack.last()) {
                    (&[1, 0, id, ..], Some(&value)) => {
                        next += 3;
                        registers
                            .get(usize::from(id))
                            .map(|r| r.set(value))
                            .is_some()
                    }
                    _ => false,
                },
                JUMP | IF => {
                    let &[2, 0, low, high, ..] = rest else {
                        break;
                    };
                    next += 4;
                    let target = next.wrapping_add_signed(i16::from_le_bytes([low, high]).into());
                    if target > code.len() {
                        false
                    } else if opcode == JUMP {
                        next = target;
                        true
                    } else if let Some(condition) = stack.pop() {
                        if condition.as_bool(swf_version) {
                            next = target;
                        }
                        true
                    } else {
                        false
                    }
                }
                NOT => match stack.last_mut() {
                    Some(value) => {
                        *value = (!value.as_bool(swf_version)).into();
                        true
                    }
                    None => false,
                },
                INCREMENT => on_number(stack, |a| a + 1.0),
                DECREMENT => on_number(stack, |a| a - 1.0),
                ADD_2 => on_numbers(stack, |b, a| (b + a).into()),
                SUBTRACT => on_numbers(stack, |b, a| (b - a).into()),
                MULTIPLY => on_numbers(stack, |b, a| (b * a).into()),
                // Division by zero is different in SWF 4.
                DIVIDE if swf_version >= 5 => on_numbers(stack, |b, a| (b / a).into()),
                MODULO => on_numbers(stack, |b, a| (b % a).into()),
                LESS_2 => on_numbers(stack, less),
                GREATER => on_numbers(stack, |b, a| less(a, b)),
                EQUALS_2 => on_two(stack, |b, a| match (b, a) {
                    // Two primitives of one type are equal when they are strictly equal.
                    (Value::Number(_), Value::Number(_))
                    | (Value::String(_), Value::String(_))
                    | (Value::Bool(_), Value::Bool(_)) => Some((b == a).into()),
                    (Value::Undefined | Value::Null, Value::Undefined | Value::Null) => {
                        Some(true.into())
                    }
                    _ => None,
                }),
                STRICT_EQUALS => on_two(stack, |b, a| Some((a == b).into())),
                _ => false,
            };
            if !done {
                break;
            }
            pos = next;
            actions += 1;
        }

        *context.actions_since_timeout_check = actions;
        pos
    }
}

/// `b < a`: undefined if either is NaN.
fn less<'gc>(b: f64, a: f64) -> Value<'gc> {
    if b.is_nan() || a.is_nan() {
        Value::Undefined
    } else {
        (b < a).into()
    }
}

/// Replace the top of the stack with `f` of it, if it is a number.
#[inline(always)]
fn on_number(stack: &mut [Value<'_>], f: impl FnOnce(f64) -> f64) -> bool {
    if let Some(Value::Number(n)) = stack.last_mut() {
        *n = f(*n);
        true
    } else {
        false
    }
}

/// Replace the two values on top of the stack with `f(b, a)`, where `a` is the topmost, unless
/// it is `None`.
#[inline(always)]
fn on_two<'gc>(
    stack: &mut Vec<Value<'gc>>,
    f: impl FnOnce(Value<'gc>, Value<'gc>) -> Option<Value<'gc>>,
) -> bool {
    if let [.., b, a] = &mut stack[..]
        && let Some(result) = f(*b, *a)
    {
        *b = result;
        stack.pop();
        true
    } else {
        false
    }
}

/// `on_two` for two numbers.
#[inline(always)]
fn on_numbers<'gc>(stack: &mut Vec<Value<'gc>>, f: impl FnOnce(f64, f64) -> Value<'gc>) -> bool {
    if let [.., b, a] = &mut stack[..]
        && let (&mut Value::Number(x), &mut Value::Number(y)) = (&mut *b, a)
    {
        *b = f(x, y);
        stack.pop();
        true
    } else {
        false
    }
}

/// Push the values of a `Push` action. Returns false if one of them (a string, say) is left to
/// `do_action`, with some values pushed already.
#[inline(always)]
fn push_values<'gc>(
    gc: &Mutation<'gc>,
    mut values: &[u8],
    constants: &[crate::string::AvmAtom<'gc>],
    registers: &[Cell<Value<'gc>>],
    stack: &mut Vec<Value<'gc>>,
) -> bool {
    // Each kind has its own `stack.push`: a shared one puts the value together in pieces.
    loop {
        values = match *values {
            [] => return true,
            [4, id, ref rest @ ..] => {
                match registers.get(usize::from(id)).map(Cell::get) {
                    Some(Value::Object(object)) => match push_object(gc, object) {
                        Some(value) => stack.push(value),
                        None => return false,
                    },
                    Some(value) => stack.push(value),
                    None => return false,
                }
                rest
            }
            [8, index, ref rest @ ..] => {
                let Some(&atom) = constants.get(usize::from(index)) else {
                    return false;
                };
                stack.push(atom.into());
                rest
            }
            [9, low, high, ref rest @ ..] => {
                let index = u16::from_le_bytes([low, high]);
                let Some(&atom) = constants.get(usize::from(index)) else {
                    return false;
                };
                stack.push(atom.into());
                rest
            }
            [7, a, b, c, d, ref rest @ ..] => {
                stack.push(i32::from_le_bytes([a, b, c, d]).into());
                rest
            }
            [6, a, b, c, d, e, f, g, h, ref rest @ ..] => {
                // The high half comes first.
                stack.push(f64::from_le_bytes([e, f, g, h, a, b, c, d]).into());
                rest
            }
            [1, a, b, c, d, ref rest @ ..] => {
                stack.push(f32::from_le_bytes([a, b, c, d]).into());
                rest
            }
            [5, value, ref rest @ ..] => {
                stack.push((value != 0).into());
                rest
            }
            [3, ref rest @ ..] => {
                stack.push(Value::Undefined);
                rest
            }
            [2, ref rest @ ..] => {
                stack.push(Value::Null);
                rest
            }
            _ => return false,
        };
    }
}

/// `Activation::stack_push` of an object: a clip is pushed as a reference. `None` for other
/// display objects, where that depends on the SWF version.
#[inline(always)]
fn push_object<'gc>(gc: &Mutation<'gc>, object: Object<'gc>) -> Option<Value<'gc>> {
    match object.as_display_object_no_super() {
        None => Some(object.into()),
        Some(DisplayObject::MovieClip(clip)) => Some(
            MovieClipReference::from_movie_clip(gc, clip).map_or(object.into(), Value::MovieClip),
        ),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::avm1::activation::{FrameControl, ReturnType};
    use crate::avm1::test_utils::with_avm;
    use crate::display_object::TDisplayObject;
    use crate::string::{AvmString, WStr};
    use crate::tag_utils::{SwfBytes, SwfSlice};
    use gc_arena::Gc;
    use std::fmt::Write;
    use std::ops::Range;
    use std::time::Duration;
    use swf::avm1::read::Reader;

    /// A run of `data[code]`, and what it starts with.
    #[derive(Clone, Debug, Default)]
    struct Run {
        data: Vec<u8>,
        code: Range<usize>,
        /// Indices into `values`.
        stack: Vec<usize>,
        /// Likewise; without any, the global registers are used.
        registers: Vec<usize>,
        /// Actions counted since the clock was last read; the next reading ends the script.
        actions: u32,
    }

    impl Run {
        /// Run all of `code` with an empty stack and 2 local registers, both 0.
        fn of(code: &[u8]) -> Self {
            Self {
                data: code.to_vec(),
                code: 0..code.len(),
                registers: vec![2, 2],
                ..Self::default()
            }
        }

        /// The result, stack, registers and action count, from the real loop or, without
        /// `simple`, from `do_action` alone.
        fn outcome(&self, activation: &mut Activation<'_, '_>, simple: bool) -> String {
            let values = values(activation);
            let pool =
                [b"a", b"1"].map(|s| activation.strings().intern_static(WStr::from_units(s)));
            let registers: Vec<_> = self
                .registers
                .iter()
                .map(|&i| Cell::new(values[i]))
                .collect();
            let mut spec = activation.spec();
            spec.constant_pool = Gc::new(activation.gc(), Box::new(pool));
            let id = activation.id.child("[Run]");
            let mut frame = Activation::new(activation.context, id, spec, &registers);
            frame.context.max_execution_duration = Duration::ZERO;
            *frame.context.actions_since_timeout_check = self.actions;
            frame.context.avm1.clear();
            for &i in &self.stack {
                frame.context.avm1.push(values[i]);
            }

            let mut code = SwfSlice::new(SwfBytes::from(self.data.clone()), frame.swf_version);
            (code.start, code.end) = (self.code.start, self.code.end);
            let result = if simple {
                frame.run_actions(code)
            } else {
                let mut reader = Reader::new(&code.entire_data()[code.start..]);
                let end = code.as_ref().as_ptr_range().end as usize;
                loop {
                    match frame.do_action(&code, &mut reader, end) {
                        Ok(FrameControl::Continue) => {}
                        Ok(FrameControl::Return(value)) => break Ok(value),
                        Err(e) => break Err(e),
                    }
                }
            };

            let mut out = match result {
                Ok(ReturnType::Implicit) => "end".to_string(),
                Ok(ReturnType::Explicit(value)) => format!("return {}", describe(value)),
                Err(e) => format!("error {e}"),
            };
            out += " |";
            for &value in frame.context.avm1.stack_mut().iter() {
                write!(out, " {}", describe(value)).unwrap();
            }
            out += " |";
            for i in 0..4 {
                write!(out, " {}", describe(frame.current_register(i))).unwrap();
            }
            write!(out, " | {}", frame.context.actions_since_timeout_check).unwrap();
            out
        }

        /// Check that the fast path changes nothing, and return the outcome.
        fn check(&self, activation: &mut Activation<'_, '_>) -> String {
            let expected = self.outcome(activation, false);
            let version = activation.swf_version;
            assert_eq!(
                self.outcome(activation, true),
                expected,
                "SWF {version}, {self:x?}"
            );
            expected
        }
    }

    /// Values of every type to start with.
    fn values<'gc>(activation: &mut Activation<'_, 'gc>) -> Vec<Value<'gc>> {
        let clip = activation.base_clip().object1().unwrap();
        let reference = MovieClipReference::try_from_stage_object(activation, clip);
        let strings =
            ["", "0", "x"].map(|s| Value::String(AvmString::new_utf8(activation.gc(), s)));
        let mut values = vec![Value::Undefined, Value::Null];
        values.extend([0.0, -0.0, 1.0, -2.5, f64::NAN, f64::INFINITY].map(Value::Number));
        values.extend([
            true.into(),
            false.into(),
            clip.into(),
            Value::MovieClip(reference.unwrap()),
        ]);
        values.extend(strings);
        // The same object in both runs.
        values.push(activation.global_object().into());
        values
    }

    fn describe(value: Value<'_>) -> String {
        match value {
            Value::Number(n) => format!("{n:?}"),
            Value::String(s) => format!("{:?}", s.to_string()),
            Value::Object(o) => format!("{:p}", o.as_ptr()),
            Value::MovieClip(m) => format!("clip {}", m.path()),
            Value::Undefined => "undefined".into(),
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
        }
    }

    /// `Push` of integers.
    fn ints(values: &[i32]) -> Vec<u8> {
        let mut code = vec![PUSH, values.len() as u8 * 5, 0];
        for value in values {
            code.push(7);
            code.extend(value.to_le_bytes());
        }
        code
    }

    #[test]
    fn edge_cases() {
        with_avm(8, |activation, _| {
            let mut check = |run: Run, expected: &str| {
                assert_eq!(run.check(activation), expected, "{run:x?}");
            };
            let is = |code: &[&[u8]]| Run::of(&code.concat());

            // Jumps: past the end, before the movie's data, to the end, and back.
            check(
                is(&[&[JUMP, 2, 0, 100, 0], &ints(&[1])]),
                "end | | 0.0 0.0 undefined undefined | 2",
            );
            check(
                is(&[&[JUMP, 2, 0, 0, 0x80], &ints(&[1])]),
                "end | | 0.0 0.0 undefined undefined | 2",
            );
            check(
                is(&[&[JUMP, 2, 0, 8, 0], &ints(&[1])]),
                "end | | 0.0 0.0 undefined undefined | 2",
            );
            check(
                is(&[&[JUMP, 2, 0, 0xFB, 0xFF]]),
                "error A script in this movie has taken too long to execute and has been \
                 terminated. | | 0.0 0.0 undefined undefined | 0",
            );
            // The 2000th action isn't run, and AVM2 may have counted past that.
            for actions in [1999, 2000, 9999] {
                let run = Run {
                    actions,
                    ..is(&[&ints(&[1])])
                };
                check(
                    run,
                    "error A script in this movie has taken too long to execute and has been \
                     terminated. | | 0.0 0.0 undefined undefined | 0",
                );
            }
            check(
                Run {
                    actions: 1997,
                    ..is(&[&ints(&[1])])
                },
                "end | 1.0 | 0.0 0.0 undefined undefined | 1999",
            );
            // The length decides where the next action is: one byte is skipped.
            check(
                is(&[&ints(&[1]), &[STORE_REGISTER, 2, 0, 1, POP, POP]]),
                "end | | 0.0 1.0 undefined undefined | 4",
            );
            check(
                is(&[&ints(&[1]), &[JUMP, 3, 0, 1, 0, POP, POP, PUSH_DUPLICATE]]),
                "end | 1.0 1.0 | 0.0 0.0 undefined undefined | 4",
            );
            // A value that spills over the end of its `Push`, and a value of unknown type.
            check(
                is(&[&[PUSH, 3, 0, 2, 7, 0, 0, 0, 0]]),
                "end | null 0.0 | 0.0 0.0 undefined undefined | 2",
            );
            check(
                is(&[&[PUSH, 3, 0, 2, 99, 3]]),
                "end | null undefined | 0.0 0.0 undefined undefined | 2",
            );
            // The movie's data ends in the middle of an action.
            check(
                is(&[&[PUSH, 3, 0, 2]]),
                "error Couldn't parse AVM1 bytecode | | 0.0 0.0 undefined undefined | 1",
            );
            check(
                is(&[&[STORE_REGISTER, 1]]),
                "error Couldn't parse AVM1 bytecode | | 0.0 0.0 undefined undefined | 1",
            );
            // The code ends in the middle of an action, which still runs.
            check(
                Run {
                    code: 0..5,
                    ..is(&[&ints(&[6, 7])])
                },
                "end | 6.0 7.0 | 0.0 0.0 undefined undefined | 2",
            );
            // Registers and constants that don't exist.
            check(
                is(&[
                    &ints(&[5]),
                    &[STORE_REGISTER, 1, 0, 2, PUSH, 2, 0, 4, 2, PUSH, 2, 0, 4, 9],
                ]),
                "end | 5.0 5.0 undefined | 0.0 0.0 5.0 undefined | 5",
            );
            check(
                is(&[&[PUSH, 7, 0, 8, 1, 8, 2, 9, 2, 0]]),
                "end | \"1\" undefined undefined | 0.0 0.0 undefined undefined | 2",
            );
            // A `ConstantPool` action replaces the pool for the pushes after it.
            check(
                is(&[&[
                    PUSH, 2, 0, 8, 0, 0x88, 4, 0, 1, 0, b'b', 0, PUSH, 4, 0, 8, 0, 8, 1,
                ]]),
                "end | \"a\" \"b\" undefined | 0.0 0.0 undefined undefined | 4",
            );
            // Comparisons with NaN, -0 and a short stack.
            let on = |code, stack: &[usize]| Run {
                stack: stack.to_vec(),
                ..Run::of(code)
            };
            check(
                on(&[LESS_2], &[6, 4]),
                "end | undefined | 0.0 0.0 undefined undefined | 2",
            );
            check(
                on(&[EQUALS_2], &[6, 6]),
                "end | true | 0.0 0.0 undefined undefined | 2",
            );
            check(
                on(&[EQUALS_2], &[2, 3]),
                "end | true | 0.0 0.0 undefined undefined | 2",
            );
            check(
                on(&[MULTIPLY], &[3, 4]),
                "end | -0.0 | 0.0 0.0 undefined undefined | 2",
            );
            check(
                on(&[MODULO], &[3, 4]),
                "end | -0.0 | 0.0 0.0 undefined undefined | 2",
            );
            check(
                on(&[SUBTRACT], &[4]),
                "end | NaN | 0.0 0.0 undefined undefined | 2",
            );
            check(
                on(&[POP, POP], &[4]),
                "end | | 0.0 0.0 undefined undefined | 3",
            );
            Ok(())
        });
    }

    #[test]
    fn same_as_do_action_on_every_pair_of_values() {
        for version in 4..=8 {
            with_avm(version, |activation, _| {
                let count = values(activation).len();
                for op in [
                    PUSH_DUPLICATE,
                    POP,
                    NOT,
                    INCREMENT,
                    DECREMENT,
                    ADD_2,
                    SUBTRACT,
                    MULTIPLY,
                    DIVIDE,
                    MODULO,
                    LESS_2,
                    GREATER,
                    EQUALS_2,
                    STRICT_EQUALS,
                ] {
                    for (b, a) in (0..count * count).map(|i| (i / count, i % count)) {
                        Run {
                            stack: vec![b, a],
                            ..Run::of(&[op])
                        }
                        .check(activation);
                    }
                }
                let jump = [IF, 2, 0, 1, 0, PUSH_DUPLICATE, PUSH, 2, 0, 4, 0];
                for a in 0..count {
                    for registers in [vec![], vec![a]] {
                        Run {
                            stack: vec![a, a],
                            registers,
                            ..Run::of(&jump)
                        }
                        .check(activation);
                    }
                }
                Ok(())
            });
        }
    }

    #[test]
    fn same_as_do_action_on_random_code() {
        // xorshift: the same code every time.
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = move |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % n
        };
        let mut actions = move |below: &mut dyn FnMut(usize) -> usize| {
            let mut code = vec![];
            for _ in 0..below(16) {
                match below(8) {
                    0..=2 => {
                        let mut values = vec![];
                        for _ in 0..below(3) {
                            let (kind, rest): (u8, &[u8]) = [
                                (1, &[0, 0, 0x80, 0x3F][..]),
                                (2, &[]),
                                (3, &[]),
                                (4, &[0]),
                                (4, &[1]),
                                (4, &[3]),
                                (4, &[5]),
                                (5, &[1]),
                                (6, &[0, 0, 0xF8, 0x7F, 0, 0, 0, 0]),
                                (6, &[0, 0, 0xF8, 0x3F, 0, 0, 0, 0]),
                                (7, &[1, 0, 0, 0]),
                                (7, &[0xFF; 4]),
                                (8, &[0]),
                                (8, &[2]),
                                (9, &[1, 0]),
                                (0, &[0x0A, 0]),
                                (10, &[]),
                            ][below(17)];
                            values.push(kind);
                            values.extend(rest);
                        }
                        // Sometimes a wrong length.
                        let length = (values.len() + [0, 0, 0, 0, 1][below(5)])
                            .saturating_sub([0, 0, 0, 0, 1][below(5)]);
                        code.extend([PUSH, length as u8, 0]);
                        code.extend(values);
                    }
                    3 => {
                        let offset = (below(40) as i16 - 20).to_le_bytes();
                        let length = [2, 2, 2, 2, 2, 1, 3][below(7)];
                        code.extend([[JUMP, IF][below(2)], length, 0, offset[0], offset[1]]);
                    }
                    4 => code.extend([
                        STORE_REGISTER,
                        [1, 1, 1, 1, 0, 2][below(6)],
                        0,
                        below(6) as u8,
                    ]),
                    5 => code.extend([0x88, 4, 0, 1, 0, 0x0A, 0]),
                    _ => code.push(
                        [
                            POP,
                            NOT,
                            INCREMENT,
                            DECREMENT,
                            ADD_2,
                            SUBTRACT,
                            MULTIPLY,
                            DIVIDE,
                            MODULO,
                            LESS_2,
                            GREATER,
                            EQUALS_2,
                            STRICT_EQUALS,
                            PUSH_DUPLICATE,
                            // Not simple: Add, StackSwap, TypeOf, ToNumber, Return, an unknown one.
                            0x0A,
                            0x4D,
                            0x44,
                            0x4A,
                            0x3E,
                            0x7F,
                        ][below(20)],
                    ),
                }
            }
            code
        };
        for version in 4..=8 {
            with_avm(version, |activation, _| {
                let count = values(activation).len();
                for _ in 0..if cfg!(debug_assertions) {
                    2_000
                } else {
                    50_000
                } {
                    let (before, code) = (actions(&mut below), actions(&mut below));
                    let after = actions(&mut below);
                    let start = before.len();
                    let end = (start + code.len()).saturating_sub(below(3)).max(start);
                    Run {
                        data: [before, code, after].concat(),
                        code: start..end,
                        stack: (0..below(5)).map(|_| below(count)).collect(),
                        registers: (0..[0, 2, 4][below(3)]).map(|_| below(count)).collect(),
                        actions: [0, 0, 1990, 1999, 5000][below(5)],
                    }
                    .check(activation);
                }
                Ok(())
            });
        }
    }
}
