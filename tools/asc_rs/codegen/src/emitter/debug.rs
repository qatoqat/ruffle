// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! ZONE F: faithful port of ActionBlockEmitter.java (debug), DebugInfo.java
//!
//! Owner: WP I4. Debug info: lines, files, slots, positions (DebugInfo.java).
//!
//! ORDERING: the `debugfile`/`debugline` opcodes (and the file's utf8 pool
//! entry) are written lazily by `flushDebugInfo`, at the next instruction
//! after a position change, as in Java; do not reorder.
//!
//! `showLineNumber` and the rest of the listing output are not ported.

use asc_sema::Cx;
use asc_sema::idx::Atom;

use super::AbcEmitter;

/// Java `DebugInfo`: the pending debug line/file of the emitter.
#[derive(Clone, Debug)]
pub struct DebugInfo {
    /// `debug_linenum` (`-1`)
    pub debug_linenum: i32,
    /// `debug_linenum_dirty`
    pub debug_linenum_dirty: bool,
    /// `debug_file` (`null` = `None`)
    pub debug_file: Option<Atom>,
    /// `suppress_debug_method`
    pub suppress_debug_method: bool,
    /// `debug_file_dirty`
    pub debug_file_dirty: bool,
}

impl Default for DebugInfo {
    // java: DebugInfo.java:25 DebugInfo() (field initialisers)
    fn default() -> Self {
        DebugInfo {
            debug_linenum: -1,
            debug_linenum_dirty: false,
            debug_file: None,
            suppress_debug_method: false,
            debug_file_dirty: false,
        }
    }
}

impl AbcEmitter {
    /// Listing only (`show_linenums`, which is dropped): does nothing.
    // java: ActionBlockEmitter.java:2065 showLineNumber()
    pub fn show_line_number(&mut self) {}

    /// `debug` (local info) for a parameter or local; a negative line is 0.
    // java: ActionBlockEmitter.java:2398 DebugSlot(String, int, int)
    pub fn debug_slot(&mut self, cx: &mut Cx, name: Atom, slot: i32, linenum: i32) {
        let index = self.add_utf8(cx, name);
        self.op_debuglocal(index, slot, if linenum < 0 { 0 } else { linenum });
    }

    // java: ActionBlockEmitter.java:2407 DebugFile(String)
    pub fn debug_file(&mut self, cx: &mut Cx, name: Atom) {
        let index = self.add_utf8(cx, name);
        self.op_debugfile(index);
    }

    // java: ActionBlockEmitter.java:2416 DebugLine(int)
    pub fn debug_line(&mut self, pos: i32) {
        self.op_debugline(pos);
    }

    /// `Emitter.setOrigin` (no `impl`: stores the origin), then, with `-d`,
    /// marks the debug file dirty.
    // java: ActionBlockEmitter.java:8466 setOrigin(String)
    pub fn set_origin(&mut self, cx: &mut Cx, origin: Atom) {
        let _ = cx;
        self.es.origin = origin;
        if self.emit_debug_info {
            self.debug_info.debug_file = Some(origin);
            self.debug_info.debug_file_dirty = true;
        }
    }

    /// `Emitter.setPosition` (no `impl`: stores the position), then, with
    /// `-d`, a new line number for a real (`pos > 0`) node marks the line
    /// dirty. Synthetic nodes (`pos <= 0`) keep the current line (SDK-16323).
    // java: ActionBlockEmitter.java:8476 setPosition(int, int, int)
    pub fn set_position(&mut self, ln_num: i32, col_pos: i32, pos: i32) {
        self.es.ln_num = ln_num; // Numbers are 1 based
        self.es.col_pos = col_pos;
        self.es.pos = pos;

        if self.emit_debug_info && pos > 0 && self.debug_info.debug_linenum != ln_num {
            self.debug_info.debug_linenum_dirty = true;
            self.debug_info.debug_linenum = ln_num;
        }
    }

    // java: ActionBlockEmitter.java:8496 clearPositionInfo()
    pub fn clear_position_info(&mut self) {
        if self.emit_debug_info {
            self.debug_info.debug_linenum_dirty = false;
            self.debug_info.debug_linenum = -1;
        }
    }

    /// With `-d`, writes the pending `debugfile` (when dirty) and `debugline`,
    /// except in `$iinit`/`$cinit` methods (`suppress_debug_method`).
    ///
    /// Java also requires `ab.code != null`; the code buffer is only `null`
    /// before the first `StartMethod`, when no instruction is emitted (see
    /// [`get_ip`](Self::get_ip)), so the check is always true here.
    // java: ActionBlockEmitter.java:8505 flushDebugInfo()
    pub fn flush_debug_info(&mut self, cx: &mut Cx) {
        if self.emit_debug_info
            && self.debug_info.debug_linenum_dirty
            && self.debug_info.debug_linenum > -1
            && !self.debug_info.suppress_debug_method
        {
            if self.debug_info.debug_file_dirty {
                // Java's `ConstantUtf8Info(null)` throws.
                let file = self
                    .debug_info
                    .debug_file
                    .expect("asc: NPE: flushDebugInfo with a dirty null debug_file");
                self.debug_file(cx, file);
                self.debug_info.debug_file_dirty = false;
            }

            let line = self.debug_info.debug_linenum;
            self.debug_line(line);
            self.debug_info.debug_linenum_dirty = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use asc_abc::consts::op::*;

    use super::*;
    use crate::emitter::control::tests::session;

    #[test]
    fn debug_info_is_flushed_lazily() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, true, false);
        assert!(em.emit_code_hints);
        let file = cx.atoms.intern("t.as");
        em.set_origin(&mut cx, file);
        em.set_position(3, 1, 10);
        em.pop(&mut cx);
        let file_index = em.add_utf8(&cx, file) as u8;
        assert_eq!(em.ab.code, [DEBUGFILE, file_index, DEBUGLINE, 3, POP]);
        // Same line: nothing new. A synthetic node (pos 0) keeps the line.
        em.set_position(3, 5, 12);
        em.set_position(9, 1, 0);
        em.pop(&mut cx);
        assert_eq!(em.ab.code.len(), 6);
        assert_eq!((em.es.ln_num, em.es.pos), (9, 0));
        // A new line only; the file was already written.
        em.set_position(4, 1, 20);
        em.pop(&mut cx);
        assert_eq!(em.ab.code[6..], [DEBUGLINE, 4, POP]);
        // $iinit/$cinit suppress the debug opcodes.
        em.set_position(5, 1, 30);
        em.debug_info.suppress_debug_method = true;
        em.pop(&mut cx);
        assert_eq!(em.ab.code[9..], [POP]);
        em.clear_position_info();
        assert_eq!(
            (
                em.debug_info.debug_linenum,
                em.debug_info.debug_linenum_dirty
            ),
            (-1, false)
        );
    }

    #[test]
    fn nothing_without_dash_d() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, false, false);
        let file = cx.atoms.intern("t.as");
        em.set_origin(&mut cx, file);
        em.set_position(3, 1, 10);
        em.pop(&mut cx);
        assert_eq!(em.ab.code, [POP]);
        assert_eq!(em.debug_info.debug_file, None);
        assert_eq!((em.es.origin, em.es.ln_num), (file, 3));
    }

    #[test]
    fn debug_slot_clamps_the_line() {
        let (mut sess, f) = session();
        let mut cx = sess.cx(f);
        let mut em = AbcEmitter::new(&mut cx, Atom::EMPTY, true, false);
        let x = cx.atoms.intern("x");
        em.debug_slot(&mut cx, x, 1, -1);
        let xi = em.add_utf8(&cx, x) as u8;
        assert_eq!(em.ab.code, [DEBUG, 1, xi, 1, 0]);
    }
}
