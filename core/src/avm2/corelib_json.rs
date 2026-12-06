//! Native construction of as3corelib's `com.adobe.serialization.json.JSONDecoder`
//! (`inexact::NATIVE_JSON`).
//!
//! Club Penguin's AS3 modules decode big game configs (paper items, furniture, ...) with
//! as3corelib's decoder, which parses in one script call through token objects, substrings and
//! concatenations. Their garbage, freed only after the call, sits between each record's
//! surviving objects and leaves the heap full of small holes the allocator can never return.
//!
//! Here `new JSONDecoder(text, strict)` parses `text` natively, following that decoder's code
//! exactly (its version is recognized by two of its error messages): same values (Object, Array,
//! Number from the same string-to-number conversion, String, Boolean, null), properties set in
//! the same order through the same path, same strings (unescaped text is a substring of the
//! input as `substr` makes it). The instance gets its `strict` and `value` slots; `tokenizer`
//! and `token` stay null (they're private and read only while decoding). Anything the native
//! parser doesn't take on (any input the decoder would reject or treat specially: comments,
//! `NaN`, hex numbers, keys that hit `Object`'s AS3 methods, very deep nesting) makes it return
//! `None`, and the class's own constructor runs as usual, errors included.

use crate::avm2::activation::Activation;
use crate::avm2::array::ArrayStorage;
use crate::avm2::function::FunctionArgs;
use crate::avm2::object::{ArrayObject, ClassObject, Object, ScriptObject, TObject};
use crate::avm2::property::Property;
use crate::avm2::script::TranslationUnit;
use crate::avm2::value::{Value, string_to_f64, string_to_int};
use crate::avm2::QName;
use crate::string::{AvmString, WStr, WString};

/// Nesting depth beyond which the native parser gives up (the script one would recurse on).
const MAX_DEPTH: u32 = 512;

/// Two error messages only the as3corelib version the native parser follows has (its
/// `unescapeString` with the control-character check, and leading commas in loose mode).
const MARKERS: [&[u8]; 2] = [
    b"String contains unescaped control character (0x00-0x1F)",
    b"Leading commas are not supported.  Expecting ']' but found ",
];

/// Whether a class loaded from `unit` with this name is the as3corelib decoder the native parser
/// follows.
pub fn is_corelib_decoder<'gc>(unit: TranslationUnit<'gc>, name: QName<'gc>) -> bool {
    if name.local_name().as_wstr() != WStr::from_units(b"JSONDecoder") {
        return false;
    }
    let Some(uri) = name.namespace().as_uri_opt() else {
        return false;
    };
    if uri.as_wstr() != WStr::from_units(b"com.adobe.serialization.json") {
        return false;
    }
    let count = unit.abc_ref().constant_pool.strings.len();
    MARKERS.iter().all(|marker| {
        (0..count).any(|i| unit.abc_string(i).is_some_and(|s| s == *marker))
    })
}

/// Builds the decoder instance natively for `new JSONDecoder(text, strict)`, or `None` to run the
/// class's own constructor.
pub fn construct<'gc>(
    class: ClassObject<'gc>,
    allocate: impl Fn(&mut Activation<'_, 'gc>) -> Result<Object<'gc>, crate::avm2::Error<'gc>>,
    activation: &mut Activation<'_, 'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Option<Value<'gc>>, crate::avm2::Error<'gc>> {
    if !crate::inexact::on(crate::inexact::NATIVE_JSON) || args.len() != 2 {
        return Ok(None);
    }
    let (Value::String(text), Value::Bool(strict)) = (args.get_at(0), args.get_at(1)) else {
        return Ok(None);
    };

    // The decoder's own private `strict` and `value` slots.
    let mut strict_slot = None;
    let mut value_slot = None;
    for (name, ns, prop) in class.instance_vtable().resolved_traits().iter() {
        if !ns.is_private() {
            continue;
        }
        if let Property::Slot { slot_id } = *prop {
            if name.as_wstr() == WStr::from_units(b"strict") {
                strict_slot = Some(slot_id as usize);
            } else if name.as_wstr() == WStr::from_units(b"value") {
                value_slot = Some(slot_id as usize);
            }
        }
    }
    let (Some(strict_slot), Some(value_slot)) = (strict_slot, value_slot) else {
        return Ok(None);
    };

    let mut parser = Parser {
        text,
        s: text.as_wstr(),
        pos: 0,
        strict,
        swf_version: activation.context.root_swf.version(),
        depth: 0,
    };
    let started = verify().then(std::time::Instant::now);
    let Some(value) = parser.document(activation) else {
        if verify() {
            tracing::warn!("corelib_json: {} units left to the script decoder", text.len());
        }
        return Ok(None);
    };

    let instance = allocate(activation)?;
    let mc = activation.gc();
    instance.set_slot_no_coerce(strict_slot, strict.into(), mc);
    instance.set_slot_no_coerce(value_slot, value, mc);

    if let Some(started) = started {
        // Check against the script decoder (`GLACIER_JSON_VERIFY`, diagnostics only).
        let native_time = started.elapsed();
        let started = std::time::Instant::now();
        let check = allocate(activation)?;
        class.call_init(check.into(), args, activation)?;
        let script_time = started.elapsed();
        let script_value = check.base().get_slot(value_slot);
        let (a, b) = (describe(value, activation)?, describe(script_value, activation)?);
        if a == b {
            tracing::warn!(
                "corelib_json: {} units identical (native {:?}, script {:?})",
                text.len(),
                native_time,
                script_time
            );
        } else {
            let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
            tracing::error!(
                "corelib_json: {} units DIFFER at {at}: native {:?} script {:?}",
                text.len(),
                &a[at.saturating_sub(80)..(at + 80).min(a.len())],
                &b[at.saturating_sub(80)..(at + 80).min(b.len())]
            );
        }
    }
    Ok(Some(instance.into()))
}

/// Whether `GLACIER_JSON_VERIFY` asks to compare each native decode with the script decoder's.
fn verify() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("GLACIER_JSON_VERIFY").is_some())
}

/// A value graph as text: types, number bits, strings, and properties in enumeration order.
fn describe<'gc>(
    value: Value<'gc>,
    activation: &mut Activation<'_, 'gc>,
) -> Result<String, crate::avm2::Error<'gc>> {
    use std::fmt::Write;
    let mut out = String::new();
    let mut stack = vec![value];
    while let Some(value) = stack.pop() {
        match value {
            Value::Undefined => out.push('u'),
            Value::Null => out.push('n'),
            Value::Bool(b) => out.push(if b { 'T' } else { 'F' }),
            Value::Number(n) => {
                let _ = write!(out, "d{:x};", n.to_bits());
            }
            Value::Integer(i) => {
                let _ = write!(out, "i{i};");
            }
            Value::String(s) => {
                let _ = write!(out, "s{}:{};", s.len(), s);
            }
            Value::Object(object) => {
                let mut parts = Vec::new();
                if let Some(array) = object.as_array_storage() {
                    out.push('[');
                    parts.extend(array.iter().map(|v| v.unwrap_or(Value::Undefined)));
                    let _ = write!(out, "{}", array.length());
                } else {
                    out.push('{');
                    let mut index = 0;
                    loop {
                        index = object.get_next_enumerant(index, activation)?;
                        if index == 0 {
                            break;
                        }
                        let name = object.get_enumerant_name(index, activation)?;
                        let value = object.get_enumerant_value(index, activation)?;
                        parts.push(name);
                        parts.push(value);
                    }
                }
                // Popped in order, after the container's marker.
                stack.extend(parts.into_iter().rev());
                stack.push(Value::String(AvmString::new_utf8(activation.gc(), "|")));
            }
        }
    }
    Ok(out)
}

/// A parse that the script decoder would do differently (an error, or a case left to it).
struct Fallback;

type Parsed<T> = Result<T, Fallback>;

struct Parser<'a, 'gc> {
    text: AvmString<'gc>,
    s: &'a WStr,
    pos: usize,
    strict: bool,
    swf_version: u8,
    depth: u32,
}

impl<'gc> Parser<'_, 'gc> {
    fn document(&mut self, activation: &mut Activation<'_, 'gc>) -> Option<Value<'gc>> {
        let value = (|| {
            self.skip_ignored()?;
            let value = self.value(activation)?;
            // Strict: the next token must be the end of the input. Loose: the rest isn't read.
            if self.strict {
                self.skip_ignored()?;
                if self.pos < self.s.len() {
                    return Err(Fallback);
                }
            }
            Ok(value)
        })();
        value.ok()
    }

    #[inline]
    fn peek(&self) -> Option<u16> {
        self.s.get(self.pos)
    }

    /// `skipIgnored`: white space (loose mode also takes U+00A0); comments are left to the script.
    fn skip_ignored(&mut self) -> Parsed<()> {
        while let Some(c) = self.peek() {
            match c {
                0x20 | 0x09 | 0x0a | 0x0d => self.pos += 1,
                0xa0 if !self.strict => self.pos += 1,
                0x2f => return Err(Fallback),
                _ => break,
            }
        }
        Ok(())
    }

    /// `parseValue` on the token starting here (white space already skipped).
    fn value(&mut self, activation: &mut Activation<'_, 'gc>) -> Parsed<Value<'gc>> {
        match self.peek().ok_or(Fallback)? {
            0x7b => self.object(activation),
            0x5b => self.array(activation),
            0x22 => Ok(self.string(activation)?.into()),
            0x2d | 0x30..=0x39 => self.number(),
            0x74 => self.literal(b"true", Value::Bool(true)),
            0x66 => self.literal(b"false", Value::Bool(false)),
            0x6e => self.literal(b"null", Value::Null),
            _ => Err(Fallback),
        }
    }

    fn literal(&mut self, word: &[u8], value: Value<'gc>) -> Parsed<Value<'gc>> {
        let end = self.pos + word.len();
        if end <= self.s.len() && &self.s[self.pos..end] == WStr::from_units(word) {
            self.pos = end;
            Ok(value)
        } else {
            Err(Fallback)
        }
    }

    fn expect_digit(&self) -> Parsed<()> {
        match self.peek() {
            Some(0x30..=0x39) => Ok(()),
            _ => Err(Fallback),
        }
    }

    fn digits(&mut self) {
        while let Some(0x30..=0x39) = self.peek() {
            self.pos += 1;
        }
    }

    /// `readNumber`, then `Number(text)` as the script does it.
    fn number(&mut self) -> Parsed<Value<'gc>> {
        let start = self.pos;
        if self.peek() == Some(0x2d) {
            self.pos += 1;
        }
        self.expect_digit()?;
        if self.peek() == Some(0x30) {
            self.pos += 1;
            match self.peek() {
                // "A digit cannot immediately follow 0".
                Some(0x30..=0x39) => return Err(Fallback),
                // Loose-mode hex numbers are left to the script.
                Some(0x78) if !self.strict => return Err(Fallback),
                _ => {}
            }
        } else {
            self.digits();
        }
        if self.peek() == Some(0x2e) {
            self.pos += 1;
            self.expect_digit()?;
            self.digits();
        }
        if let Some(0x65 | 0x45) = self.peek() {
            self.pos += 1;
            if let Some(0x2b | 0x2d) = self.peek() {
                self.pos += 1;
            }
            self.expect_digit()?;
            self.digits();
        }
        // The script lowercases `E`, which the conversion treats alike.
        let text = &self.s[start..self.pos];
        let n = string_to_f64(text, self.swf_version, true)
            .unwrap_or_else(|| string_to_int(text, 0, true));
        if !n.is_finite() {
            return Err(Fallback);
        }
        Ok(Value::Number(n))
    }

    /// `readString` + `unescapeString`.
    fn string(&mut self, activation: &mut Activation<'_, 'gc>) -> Parsed<AvmString<'gc>> {
        let start = self.pos + 1;
        // The closing quote: the first one after an even number of backslashes.
        let mut end = start;
        loop {
            let quote = self.s[end..].find(b'"').ok_or(Fallback)? + end;
            let mut backslashes = 0;
            while quote - backslashes > start && self.s.at(quote - backslashes - 1) == 0x5c {
                backslashes += 1;
            }
            if backslashes % 2 == 0 {
                end = quote;
                break;
            }
            end = quote + 1;
        }
        self.pos = end + 1;

        let raw = &self.s[start..end];
        if self.strict && raw.iter().any(|c| c < 0x20) {
            return Err(Fallback);
        }
        let Some(first) = raw.find(b'\\') else {
            // `result += input.substr(0)` with an empty `result`: the substring itself.
            return Ok(activation.strings().substring(self.text, start..end));
        };

        let len = raw.len();
        let mut out = WString::with_capacity(len, raw.is_wide());
        let mut next = 0;
        let mut backslash = Some(first);
        loop {
            let Some(b) = backslash else {
                out.push_str(&raw[next..]);
                break;
            };
            out.push_str(&raw[next..b]);
            next = b + 2;
            match raw.get(b + 1) {
                Some(0x22) => out.push(0x22),
                Some(0x5c) => out.push(0x5c),
                Some(0x6e) => out.push(0x0a),
                Some(0x72) => out.push(0x0d),
                Some(0x74) => out.push(0x09),
                Some(0x66) => out.push(0x0c),
                Some(0x2f) => out.push(0x2f),
                Some(0x62) => out.push(0x08),
                Some(0x75) => {
                    if next + 4 > len {
                        return Err(Fallback);
                    }
                    let mut code = 0u16;
                    for i in next..next + 4 {
                        let digit = char::from_u32(u32::from(raw.at(i)))
                            .and_then(|c| c.to_digit(16))
                            .ok_or(Fallback)?;
                        code = code * 16 + digit as u16;
                    }
                    out.push(code);
                    next += 4;
                }
                // Anything else keeps its backslash.
                Some(c) => {
                    out.push(0x5c);
                    out.push(c);
                }
                None => out.push(0x5c),
            }
            if next >= len {
                break;
            }
            backslash = raw[next..].find(b'\\').map(|i| i + next);
        }
        Ok(AvmString::new(activation.gc(), out))
    }

    fn enter(&mut self) -> Parsed<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Fallback);
        }
        Ok(())
    }

    /// `parseArray`: `new Array()`, then `push` of each value.
    fn array(&mut self, activation: &mut Activation<'_, 'gc>) -> Parsed<Value<'gc>> {
        self.enter()?;
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ignored()?;
        let done = match self.peek() {
            Some(0x5d) => true,
            Some(0x2c) if !self.strict => {
                self.pos += 1;
                self.skip_ignored()?;
                if self.peek() != Some(0x5d) {
                    return Err(Fallback);
                }
                true
            }
            _ => false,
        };
        if done {
            self.pos += 1;
        } else {
            loop {
                items.push(Some(self.value(activation)?));
                self.skip_ignored()?;
                match self.peek() {
                    Some(0x5d) => {
                        self.pos += 1;
                        break;
                    }
                    Some(0x2c) => {
                        self.pos += 1;
                        self.skip_ignored()?;
                        if !self.strict && self.peek() == Some(0x5d) {
                            self.pos += 1;
                            break;
                        }
                    }
                    _ => return Err(Fallback),
                }
            }
        }
        self.depth -= 1;
        let array = ArrayObject::from_storage(activation.context, ArrayStorage::from_storage(items));
        Ok(array.into())
    }

    /// `parseObject`: `new Object()`, then `o[key] = value` for each member in order.
    fn object(&mut self, activation: &mut Activation<'_, 'gc>) -> Parsed<Value<'gc>> {
        self.enter()?;
        self.pos += 1;
        let object = ScriptObject::new_object(activation.context);
        self.skip_ignored()?;
        let done = match self.peek() {
            Some(0x7d) => true,
            Some(0x2c) if !self.strict => {
                self.pos += 1;
                self.skip_ignored()?;
                if self.peek() != Some(0x7d) {
                    return Err(Fallback);
                }
                true
            }
            _ => false,
        };
        if done {
            self.pos += 1;
        } else {
            loop {
                if self.peek() != Some(0x22) {
                    return Err(Fallback);
                }
                let key = self.string(activation)?;
                // The script's name lookup also sees `Object`'s AS3-namespace methods (and
                // fails to assign them); left to it.
                if [&b"hasOwnProperty"[..], b"isPrototypeOf", b"propertyIsEnumerable"]
                    .iter()
                    .any(|m| key.as_wstr() == WStr::from_units(*m))
                {
                    return Err(Fallback);
                }
                self.skip_ignored()?;
                if self.peek() != Some(0x3a) {
                    return Err(Fallback);
                }
                self.pos += 1;
                self.skip_ignored()?;
                let value = self.value(activation)?;
                Value::from(object)
                    .set_public_property(key, value, activation)
                    .map_err(|_| Fallback)?;
                self.skip_ignored()?;
                match self.peek() {
                    Some(0x7d) => {
                        self.pos += 1;
                        break;
                    }
                    Some(0x2c) => {
                        self.pos += 1;
                        self.skip_ignored()?;
                        if !self.strict && self.peek() == Some(0x7d) {
                            self.pos += 1;
                            break;
                        }
                    }
                    _ => return Err(Fallback),
                }
            }
        }
        self.depth -= 1;
        Ok(object.into())
    }
}
