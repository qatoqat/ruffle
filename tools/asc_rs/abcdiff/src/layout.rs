// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Where each part of an ABC file sits, for naming a byte offset
//! (`cpool.string[17]`, `body[42 m17].code+0x1c`; DESIGN.md §6.1, step 1).
//!
//! A light walk over the ABC grammar that records spans; it does not build
//! a model (that is [`crate::model`], on the `swf` reader).

/// A named byte range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub name: String,
    /// Offsets inside this span are shown as `name+0x..` (method code).
    pub relative: bool,
}

/// The spans of an ABC file. A file that stops parsing early keeps the
/// spans read so far and the error.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub spans: Vec<Span>,
    pub error: Option<String>,
    /// How far the walk got: the file length for a well-formed file.
    pub read: usize,
}

impl Layout {
    /// The innermost span holding `offset`, rendered.
    pub fn locate(&self, offset: usize) -> String {
        let best = self
            .spans
            .iter()
            .filter(|s| s.start <= offset && offset < s.end)
            .min_by_key(|s| s.end - s.start);
        match best {
            Some(s) if s.relative => format!("{}+{:#x}", s.name, offset - s.start),
            Some(s) => s.name.clone(),
            None => format!("offset {offset:#x}"),
        }
    }

    /// Where the walk stopped: the file length for a well-formed file.
    pub fn end(&self) -> usize {
        self.read
    }
}

struct Walk<'a> {
    abc: &'a [u8],
    pos: usize,
    spans: Vec<Span>,
}

type R<T> = Result<T, String>;

impl Walk<'_> {
    fn u8(&mut self) -> R<u8> {
        let b = *self
            .abc
            .get(self.pos)
            .ok_or_else(|| format!("truncated at {:#x}", self.pos))?;
        self.pos += 1;
        Ok(b)
    }

    fn u30(&mut self) -> R<u32> {
        let mut v: u32 = 0;
        for shift in (0..35).step_by(7) {
            let b = u32::from(self.u8()?);
            v |= (b & 0x7f) << shift;
            if b & 0x80 == 0 {
                break;
            }
        }
        Ok(v)
    }

    fn skip(&mut self, n: usize) -> R<()> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.abc.len())
            .ok_or_else(|| format!("truncated at {:#x}", self.pos))?;
        self.pos = end;
        Ok(())
    }

    fn span(&mut self, start: usize, name: String, relative: bool) {
        self.spans.push(Span {
            start,
            end: self.pos,
            name,
            relative,
        });
    }

    /// A pool: count (0 means empty), entries 1..count.
    fn pool(&mut self, name: &str, mut entry: impl FnMut(&mut Self) -> R<()>) -> R<()> {
        let n = self.u30()?;
        for i in 1..n {
            let start = self.pos;
            entry(self)?;
            self.span(start, format!("cpool.{name}[{i}]"), false);
        }
        Ok(())
    }

    fn traits(&mut self, owner: &str) -> R<()> {
        let n = self.u30()?;
        for i in 0..n {
            let start = self.pos;
            self.u30()?;
            let kind = self.u8()?;
            match kind & 0x0f {
                0 | 6 => {
                    self.u30()?;
                    self.u30()?;
                    if self.u30()? != 0 {
                        self.u8()?;
                    }
                }
                1..=5 => {
                    self.u30()?;
                    self.u30()?;
                }
                k => return Err(format!("{owner}.trait[{i}]: bad trait kind {k}")),
            }
            if kind & 0x40 != 0 {
                let m = self.u30()?;
                for _ in 0..m {
                    self.u30()?;
                }
            }
            self.span(start, format!("{owner}.trait[{i}]"), false);
        }
        Ok(())
    }

    fn file(&mut self) -> R<()> {
        self.skip(4)?;
        self.span(0, "version".into(), false);
        let start = self.pos;
        self.pool("int", |w| w.u30().map(drop))?;
        self.pool("uint", |w| w.u30().map(drop))?;
        self.pool("double", |w| w.skip(8))?;
        self.pool("string", |w| {
            let n = w.u30()?;
            w.skip(n as usize)
        })?;
        self.pool("namespace", |w| {
            w.u8()?;
            w.u30().map(drop)
        })?;
        self.pool("ns_set", |w| {
            let n = w.u30()?;
            (0..n).try_for_each(|_| w.u30().map(drop))
        })?;
        self.pool("multiname", |w| {
            let kind = w.u8()?;
            let n = match kind {
                0x07 | 0x0d | 0x09 | 0x0e => 2,
                0x0f | 0x10 | 0x1b | 0x1c => 1,
                0x11 | 0x12 => 0,
                0x1d => {
                    w.u30()?;
                    w.u30()?
                }
                k => return Err(format!("bad multiname kind {k:#x}")),
            };
            (0..n).try_for_each(|_| w.u30().map(drop))
        })?;
        self.span(start, "cpool".into(), false);

        let n = self.u30()?;
        for i in 0..n {
            let start = self.pos;
            let params = self.u30()?;
            self.u30()?;
            for _ in 0..params {
                self.u30()?;
            }
            self.u30()?;
            let flags = self.u8()?;
            if flags & 0x08 != 0 {
                let opts = self.u30()?;
                for _ in 0..opts {
                    self.u30()?;
                    self.u8()?;
                }
            }
            if flags & 0x80 != 0 {
                for _ in 0..params {
                    self.u30()?;
                }
            }
            self.span(start, format!("method[{i}]"), false);
        }

        let n = self.u30()?;
        for i in 0..n {
            let start = self.pos;
            self.u30()?;
            let items = self.u30()?;
            for _ in 0..2 * u64::from(items) {
                self.u30()?;
            }
            self.span(start, format!("metadata[{i}]"), false);
        }

        let classes = self.u30()?;
        for i in 0..classes {
            let start = self.pos;
            self.u30()?;
            self.u30()?;
            let flags = self.u8()?;
            if flags & 0x08 != 0 {
                self.u30()?;
            }
            let n = self.u30()?;
            for _ in 0..n {
                self.u30()?;
            }
            self.u30()?;
            self.traits(&format!("instance[{i}]"))?;
            self.span(start, format!("instance[{i}]"), false);
        }
        for i in 0..classes {
            let start = self.pos;
            self.u30()?;
            self.traits(&format!("class[{i}]"))?;
            self.span(start, format!("class[{i}]"), false);
        }

        let n = self.u30()?;
        for i in 0..n {
            let start = self.pos;
            self.u30()?;
            self.traits(&format!("script[{i}]"))?;
            self.span(start, format!("script[{i}]"), false);
        }

        let n = self.u30()?;
        for i in 0..n {
            let start = self.pos;
            let method = self.u30()?;
            let name = format!("body[{i} m{method}]");
            for _ in 0..4 {
                self.u30()?;
            }
            let len = self.u30()?;
            let code_start = self.pos;
            self.skip(len as usize)?;
            self.span(code_start, format!("{name}.code"), true);
            let exceptions = self.u30()?;
            for e in 0..exceptions {
                let s = self.pos;
                for _ in 0..5 {
                    self.u30()?;
                }
                self.span(s, format!("{name}.exception[{e}]"), false);
            }
            self.traits(&name)?;
            self.span(start, name, false);
        }
        if self.pos != self.abc.len() {
            let start = self.pos;
            self.pos = self.abc.len();
            self.span(start, "trailing bytes".into(), true);
        }
        Ok(())
    }
}

/// Walks `abc` and names its parts.
pub fn layout(abc: &[u8]) -> Layout {
    let mut w = Walk {
        abc,
        pos: 0,
        spans: Vec::new(),
    };
    let error = w.file().err();
    Layout {
        spans: w.spans,
        error,
        read: w.pos,
    }
}

/// The first offset where `a` and `b` differ (`None`: identical), named in
/// `b`'s layout (the reference, for the corpus) and `a`'s.
pub fn first_difference(a: &[u8], b: &[u8]) -> Option<(usize, String, String)> {
    let offset = a
        .iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .or_else(|| (a.len() != b.len()).then(|| a.len().min(b.len())))?;
    Some((offset, layout(a).locate(offset), layout(b).locate(offset)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_offsets() {
        // 46.16, empty pools except one string "ab", no methods..., then
        // nothing else: truncated after the pools.
        let abc = [
            0x10, 0x00, 0x2e, 0x00, // version
            0, 0, 0, // int, uint, double
            2, 2, b'a', b'b', // strings: "ab"
            0, 0, 0, // namespace, ns_set, multiname
            0, 0, 0, 0, 0, // methods, metadata, classes, scripts, bodies
        ];
        let l = layout(&abc);
        assert_eq!(l.error, None);
        assert_eq!(l.end(), abc.len());
        assert_eq!(l.locate(1), "version");
        assert_eq!(l.locate(9), "cpool.string[1]");
        assert_eq!(l.locate(5), "cpool");
        let mut b = abc;
        b[10] = b'c';
        assert_eq!(
            first_difference(&abc, &b),
            Some((10, "cpool.string[1]".into(), "cpool.string[1]".into()))
        );
        assert_eq!(first_difference(&abc, &abc), None);
        assert!(layout(&abc[..9]).error.is_some());
    }
}
