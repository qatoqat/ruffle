//! Partial redraw: which part of the stage changed since the last frame.
//!
//! Each frame's top-level commands become a signature: per entry a hash of everything that decides
//! its pixels (meshes and textures by their stamps, which change on every write, and the masks it's
//! drawn in) and its bounds on the target. Entries both frames have in the same order are
//! unchanged; a pixel no other entry (of either frame) reaches gets the same draws, so is unchanged. A blend's commands form one
//! entry, as do an alpha mask's; masks are always drawn, as what they mask needs their stencil.

use crate::as_texture;
use crate::mesh::as_mesh;
use crate::utils::{BufferDimensions, capture_image};
use foldhash::fast::{FixedState, FoldHasher};
use ruffle_render::commands::{Command, CommandList, RenderBlendMode};
use ruffle_render::matrix::Matrix;
use ruffle_render::transform::Transform;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, Hasher};
use std::ops::Range;
use swf::{Color, Twips};

/// The signature's hasher: foldhash mixes 16 bytes per multiply (FNV, used before, one byte),
/// and the hashing below packs its words so a transform is three of them. Fixed seed, so keys
/// are the same from frame to frame.
fn hasher() -> FoldHasher<'static> {
    FixedState::with_seed(0x6461_6d61_6765).build_hasher()
}

/// Two 64-bit words as one 128-bit write (one multiply).
#[inline(always)]
fn pair(lo: u64, hi: u64) -> u128 {
    u128::from(lo) | (u128::from(hi) << 64)
}

/// Two 32-bit words as one 64-bit word.
#[inline(always)]
fn word(lo: u32, hi: u32) -> u64 {
    u64::from(lo) | (u64::from(hi) << 32)
}

/// Pixels added around every entry's bounds: rasterization reaches at most a pixel past the
/// geometry (lines are a pixel wide, snapped bitmaps move by at most one).
const PAD: f32 = 2.0;
/// Damage is rounded out to this many pixels.
const SNAP: u32 = 8;

/// A rectangle on the target in pixels: x min, y min, x max, y max.
pub type Rect = [f32; 4];

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    key: u64,
    /// None where unknown: it changing redraws everything.
    pub bounds: Option<Rect>,
    /// Drawn even outside the damage: masks (whose stencil the commands they mask need).
    pub keep: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Damage {
    /// Nothing changed.
    None,
    /// Only these disjoint parts (x, y, width, height), in target pixels.
    Rects(Vec<[u32; 4]>),
    /// Only these parts, which may overlap: many small ones far apart (rain), see `scatter`.
    Scattered(Vec<[u32; 4]>),
    Full,
}

/// Drops what is drawn fully transparent, outside masks (which count it): an animation on an
/// invisible button had its place redrawn all the time.
pub fn drop_transparent(list: &mut CommandList) {
    let transparent = |t: &Transform| {
        let c = &t.color_transform;
        c.a_multiply.get() <= 0 && c.a_add <= 0
    };
    // Per open mask, whether it is being drawn.
    let mut masks: Vec<bool> = Vec::new();
    list.commands.retain_mut(|command| {
        match command {
            Command::PushMask => masks.push(true),
            Command::ActivateMask | Command::DeactivateMask => {
                if let Some(drawing) = masks.last_mut() {
                    *drawing = matches!(command, Command::DeactivateMask);
                }
            }
            Command::PopMask => _ = masks.pop(),
            _ if masks.contains(&true) => {}
            Command::RenderShape { transform, .. } | Command::RenderBitmap { transform, .. } => {
                return !transparent(transform);
            }
            Command::Blend(list, _) => drop_transparent(list),
            _ => {}
        }
        true
    });
}

/// Whether `Settled` does anything.
pub static SKIP_TINY_MOVES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Moves of less than this (target pixels) since something was last drawn anew can't be seen.
const TINY: f32 = 0.125;

/// Where a frame's shapes and bitmaps were drawn, by their place in it.
#[derive(Default)]
pub struct Settled(Vec<Option<(u64, Matrix)>>);

impl Settled {
    /// Draws what moved too little to see where it was: it then needs no redraw. Never further
    /// from its true place than `TINY`.
    pub fn settle(&mut self, list: &mut CommandList) {
        if !SKIP_TINY_MOVES.load(Relaxed) {
            return self.0.clear();
        }
        self.0.resize(list.commands.len(), None);
        // A mask's shapes are drawn twice, which must match: they stay exact.
        let mut drawing: Vec<bool> = Vec::new();
        for (command, last) in list.commands.iter_mut().zip(&mut self.0) {
            match command {
                Command::PushMask => drawing.push(true),
                Command::ActivateMask | Command::DeactivateMask => {
                    if let Some(drawing) = drawing.last_mut() {
                        *drawing = matches!(command, Command::DeactivateMask);
                    }
                }
                Command::PopMask => _ = drawing.pop(),
                _ => {}
            }
            let thing = match command {
                _ if drawing.contains(&true) => None,
                Command::RenderShape { shape, transform } => {
                    let mesh = as_mesh(shape);
                    mesh.bounds.map(|bounds| (mesh.stamp, bounds, transform, None))
                }
                Command::RenderBitmap { bitmap, transform, pixel_snapping, region, .. } => {
                    let size = [0.0, 0.0, region.width() as f32, region.height() as f32];
                    Some((as_texture(bitmap).stamp.get(), size, transform, Some(*pixel_snapping)))
                }
                _ => None,
            };
            // Perspective could make more of a move.
            let thing = thing.filter(|(_, _, t, _)| t.tz == 0.0 && t.perspective_projection.is_none());
            let Some((stamp, bounds, transform, snapping)) = thing else {
                *last = None;
                continue;
            };
            if let Some((_, matrix)) = last.filter(|last| last.0 == stamp)
                && is_tiny(&matrix, &transform.matrix, bounds)
                && snapping.is_none_or(|snapping| {
                    // Whole pixels it is moved to must stay the same.
                    let [mut a, mut b] = [matrix, transform.matrix];
                    snapping.apply(&mut a);
                    snapping.apply(&mut b);
                    (a, b) == (matrix, transform.matrix) || a == b
                })
            {
                transform.matrix = matrix;
            }
            *last = Some((stamp, transform.matrix));
        }
    }
}

/// Whether all corners of `bounds` are less than `TINY` apart under two matrices.
fn is_tiny(a: &Matrix, b: &Matrix, [x0, y0, x1, y1]: Rect) -> bool {
    let (tx, ty) = ((b.tx - a.tx).to_pixels() as f32, (b.ty - a.ty).to_pixels() as f32);
    [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].iter().all(|[x, y]| {
        let across = (b.a - a.a) * x + (b.c - a.c) * y + tx;
        let down = (b.b - a.b) * x + (b.d - a.d) * y + ty;
        across.abs() < TINY && down.abs() < TINY
    })
}

/// Whether `drop_hidden` does anything.
pub static SKIP_HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// How many commands `drop_hidden` left out of the last frame.
static HIDDEN: AtomicU64 = AtomicU64::new(0);

pub fn hidden() -> u64 {
    HIDDEN.load(Relaxed)
}

/// The target's tiles, this many across and down, that something hides entirely.
const TILES: usize = 64;

#[derive(Clone, Copy, PartialEq)]
struct Tiles([u64; TILES]);

impl Tiles {
    const NONE: Self = Self([0; TILES]);

    /// Columns `from..to` as bits.
    fn columns(from: usize, to: usize) -> u64 {
        if from >= to { 0 } else { (u64::MAX >> (TILES - (to - from))) << from }
    }

    /// Adds the tiles entirely in `r` (in tiles).
    fn add(&mut self, r: Rect) {
        let [left, top] = [r[0], r[1]].map(|v| v.ceil().clamp(0.0, TILES as f32) as usize);
        let [right, bottom] = [r[2], r[3]].map(|v| v.floor().clamp(0.0, TILES as f32) as usize);
        let columns = Self::columns(left, right);
        self.0.iter_mut().take(bottom).skip(top).for_each(|row| *row |= columns);
    }

    /// Whether all tiles that `r` (in tiles) touches are in here.
    fn hide(&self, r: Rect) -> bool {
        let [left, top] = [r[0], r[1]].map(|v| v.floor().clamp(0.0, TILES as f32) as usize);
        let [right, bottom] = [r[2], r[3]].map(|v| v.ceil().clamp(0.0, TILES as f32) as usize);
        let columns = Self::columns(left, right);
        self.0.iter().take(bottom).skip(top).all(|row| row & columns == columns)
    }

    /// Adds the tiles in both `a` and `b`.
    fn add_both(&mut self, a: &Self, b: &Self) {
        for (row, (a, b)) in self.0.iter_mut().zip(a.0.iter().zip(&b.0)) {
            *row |= a & b;
        }
    }
}

/// The parts of the target where a command's shape hides everything behind it: not turned or
/// transparent.
fn hides(command: &Command) -> impl Iterator<Item = Rect> {
    let solid = match command {
        Command::RenderShape { shape, transform } => {
            let (m, c) = (&transform.matrix, &transform.color_transform);
            let straight = m.b == 0.0 && m.c == 0.0 && transform.tz == 0.0 && transform.perspective_projection.is_none();
            let opaque = c.a_multiply.get() >= 256 && c.a_add >= 0;
            (straight && opaque).then(|| (m, &as_mesh(shape).solid))
        }
        _ => None,
    };
    solid.into_iter().flat_map(|(m, solid)| {
        solid.iter().map(move |&part| {
            // `transformed` makes bounds larger than what is drawn; this has to be smaller.
            let [x0, y0, x1, y1] = transformed(m, part);
            let inset = PAD + 1.0;
            [x0 + inset, y0 + inset, x1 - inset, y1 - inset]
        })
    })
}

struct NoHash;

impl Hasher for NoHash {
    fn finish(&self) -> u64 {
        0
    }
    fn write(&mut self, _: &[u8]) {}
}

fn both(a: Rect, b: Rect) -> Rect {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Where a mask's commands are.
struct MaskPlace {
    push: usize,
    activate: usize,
    deactivate: usize,
}

/// Each mask's place by where it ends (`PopMask`); `None` if they aren't well nested.
fn masks(list: &CommandList) -> Option<HashMap<usize, MaskPlace>> {
    let mut masks = HashMap::new();
    let mut open: Vec<(usize, Option<usize>, Option<usize>)> = Vec::new();
    for (i, command) in list.commands.iter().enumerate() {
        match command {
            Command::PushMask => open.push((i, None, None)),
            Command::ActivateMask => open.last_mut()?.1 = Some(i),
            Command::DeactivateMask => open.last_mut()?.2 = Some(i),
            Command::PopMask => {
                let (push, activate, deactivate) = open.pop()?;
                let (activate, deactivate) = (activate?, deactivate?);
                masks.insert(i, MaskPlace { push, activate, deactivate });
            }
            _ => {}
        }
    }
    open.is_empty().then_some(masks)
}

/// Finds what is hidden (see `drop_hidden`).
struct Hidden<'a> {
    commands: &'a [Command],
    masks: HashMap<usize, MaskPlace>,
    /// Tiles per pixel.
    scale: [f32; 2],
    hidden: Vec<bool>,
    /// What is hidden and where, for `flash_hidden`; only while that shows.
    places: Option<Vec<(u64, Rect)>>,
}

impl Hidden<'_> {
    fn in_tiles(&self, r: Rect) -> Rect {
        let [x, y] = self.scale;
        [r[0] * x, r[1] * y, r[2] * x, r[3] * y]
    }

    /// `range`, which would show in `at`, is hidden.
    fn hide(&mut self, range: Range<usize>, at: Rect) {
        if let Some(places) = &mut self.places {
            let mut h = hasher();
            self.commands[range.clone()].iter().for_each(|command| {
                hash_command(command, &mut h);
            });
            places.push((h.finish(), at));
        }
        self.hidden[range].fill(true);
    }

    fn add(&self, command: &Command, tiles: &mut Tiles) {
        hides(command).for_each(|r| tiles.add(self.in_tiles(r)));
    }

    /// Goes from the front to the back through `range`, which shows only within `clip`. `hiding`
    /// is what hides things there. Returns what the range itself hides.
    fn look(&mut self, range: Range<usize>, clip: Rect, mut hiding: Tiles) -> Tiles {
        let commands = self.commands;
        let mut own = Tiles::NONE;
        let mut end = range.end;
        while end > range.start {
            let i = end - 1;
            let Some(&MaskPlace { push, activate, deactivate }) = self.masks.get(&i) else {
                let shown = hash_command(&commands[i], &mut NoHash).map(|b| both(b, clip));
                match shown.filter(|&b| hiding.hide(self.in_tiles(b))) {
                    Some(at) => self.hide(i..i + 1, at),
                    None => {
                        self.add(&commands[i], &mut hiding);
                        self.add(&commands[i], &mut own);
                    }
                }
                end = i;
                continue;
            };
            end = push;
            let mask = &commands[push + 1..activate];
            // A mask in the mask: anything could show.
            let simple = !mask.iter().any(|command| matches!(command, Command::PushMask));
            let bounds = mask.iter().fold(Some(EMPTY), |bounds, command| {
                union_opt(bounds, hash_command(command, &mut NoHash))
            });
            let inner = bounds.filter(|_| simple).map_or(clip, |b| both(b, clip));
            if simple && hiding.hide(self.in_tiles(inner)) {
                self.hide(push..i + 1, inner);
                continue;
            }
            let inside = self.look(activate + 1..deactivate, inner, hiding);
            if simple && inside != Tiles::NONE {
                // Behind the mask, only what its solid parts let through hides anything.
                let mut open = Tiles::NONE;
                mask.iter().for_each(|command| self.add(command, &mut open));
                hiding.add_both(&inside, &open);
                own.add_both(&inside, &open);
            }
        }
        own
    }
}

/// Drops what is drawn entirely behind solid parts (a room behind the map), which then needs no
/// redraw when it changes either.
pub fn drop_hidden(list: &mut CommandList, width: f32, height: f32) {
    HIDDEN.store(0, Relaxed);
    if !SKIP_HIDDEN.load(Relaxed) || width < 1.0 || height < 1.0 {
        return;
    }
    let Some(masks) = masks(list) else { return };
    let mut look = Hidden {
        commands: &list.commands,
        masks,
        scale: [TILES as f32 / width, TILES as f32 / height],
        hidden: vec![false; list.commands.len()],
        places: FLASHING.load(Relaxed).then(Vec::new),
    };
    look.look(0..list.commands.len(), [0.0, 0.0, width, height], Tiles::NONE);
    if let Some(places) = look.places {
        flash_hidden(places);
    }
    let mut hidden = look.hidden.into_iter();
    let mut count = 0;
    list.commands.retain(|_| {
        let hidden = hidden.next().unwrap_or(false);
        count += u64::from(hidden);
        !hidden
    });
    HIDDEN.store(count, Relaxed);
}

#[cfg(test)]
mod hidden_tests {
    use super::*;

    #[test]
    fn only_tiny_moves_are_tiny() {
        let at = |x: f64, scale: f32| Matrix { tx: Twips::from_pixels(x), ..Matrix::scale(scale, 1.0) };
        let bounds = [0.0, 0.0, 100.0, 100.0];
        assert!(is_tiny(&at(5.0, 1.0), &at(5.1, 1.0), bounds));
        assert!(!is_tiny(&at(5.0, 1.0), &at(5.15, 1.0), bounds));
        // Growing by 0.1% is a tenth of a pixel over 100 pixels, but two over 2000.
        assert!(is_tiny(&at(5.0, 1.0), &at(5.0, 1.001), bounds));
        assert!(!is_tiny(&at(5.0, 1.0), &at(5.0, 1.001), [0.0, 0.0, 2000.0, 100.0]));
    }

    #[test]
    fn tiles_hide_only_what_they_cover() {
        let mut tiles = Tiles::NONE;
        assert!(!tiles.hide([1.0, 1.0, 2.0, 2.0]));
        tiles.add([0.5, 0.0, 10.5, 64.0]);
        assert!(tiles.hide([1.0, 0.0, 10.0, 64.0]));
        assert!(!tiles.hide([0.9, 5.0, 3.0, 6.0]) && !tiles.hide([5.0, 5.0, 10.1, 6.0]));
        // Pieces add up.
        tiles.add([10.0, 0.0, 64.0, 64.0]);
        assert!(tiles.hide([5.0, 5.0, 64.0, 60.0]) && !tiles.hide([0.0, 0.0, 64.0, 64.0]));
        tiles.add([0.0, 0.0, 64.0, 64.0]);
        assert!(tiles.hide([0.0, 0.0, 64.0, 64.0]));
    }
}

pub fn signature(commands: &CommandList) -> Vec<Entry> {
    let mut out = Vec::new();
    signature_into(commands, &mut out);
    out
}

/// `signature`, into `out` (emptied first; its storage is kept between frames).
fn signature_into(commands: &CommandList, out: &mut Vec<Entry>) {
    out.clear();
    // Open masks: the context outside, whether being drawn (else what it masks is), and their
    // draws so far. A command's key includes its context (every open mask's draws), so one
    // whose mask changed is changed too.
    struct Mask {
        outer: u64,
        drawing: bool,
        draws: FoldHasher<'static>,
        value: u64,
        /// What the masks outside let through, and this one's draws: no more than both shows.
        clip: Rect,
        bounds: Option<Rect>,
    }
    const ALL: Rect = [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY];
    let mut clip = ALL;
    let mut masks: Vec<Mask> = Vec::new();
    let mut context = 0u64;
    let mix = |a: u64, b: u64, c: u64| {
        let mut h = hasher();
        h.write_u128(pair(a, b));
        h.write_u64(c);
        h.finish()
    };
    let entries = commands.commands.iter().map(|command| {
            let mut h = hasher();
            let bounds = hash_command(command, &mut h);
            let own = h.finish();
            let shown = bounds.map(|b| both(b, clip)).map(|b| if b[0] < b[2] && b[1] < b[3] { b } else { EMPTY });
            let key = {
                let mut k = hasher();
                k.write_u128(pair(own, context));
                k.finish()
            };
            match command {
                Command::PushMask => {
                    masks.push(Mask {
                        outer: context,
                        drawing: true,
                        draws: hasher(),
                        value: 0,
                        clip,
                        bounds: Some(EMPTY),
                    });
                    // What draws a mask isn't clipped here: it is kept anyway.
                    clip = ALL;
                    context = mix(context, 1, masks.len() as u64);
                }
                Command::ActivateMask | Command::DeactivateMask => {
                    if let Some(m) = masks.last_mut() {
                        m.drawing = matches!(command, Command::DeactivateMask);
                        if !m.drawing {
                            m.value = m.draws.finish();
                        }
                        clip = match m.bounds {
                            Some(bounds) if !m.drawing => both(bounds, m.clip),
                            _ => m.clip,
                        };
                        context = mix(m.outer, 2 + m.drawing as u64, m.value);
                    }
                }
                Command::PopMask => {
                    if let Some(m) = masks.pop() {
                        (context, clip) = (m.outer, m.clip);
                        // A mask in a mask: anything could show.
                        if let Some(outside) = masks.last_mut().filter(|outside| outside.drawing) {
                            outside.bounds = None;
                        }
                    }
                }
                _ => {
                    if let Some(m) = masks.last_mut().filter(|m| m.drawing) {
                        m.draws.write_u64(own);
                        m.bounds = union_opt(m.bounds, bounds);
                    }
                }
            }
            let keep = matches!(
                command,
                Command::PushMask
                    | Command::ActivateMask
                    | Command::DeactivateMask
                    | Command::PopMask
            ) || masks.last().is_some_and(|m| m.drawing);
            Entry { key, bounds: if keep { bounds } else { shown }, keep }
        });
    out.extend(entries);
}

/// What `diff` works in, kept between frames so each frame doesn't allocate it again.
#[derive(Default)]
pub struct Scratch {
    /// Per key, the first entry of `prev` with it that no entry of `cur` took.
    seen: std::collections::HashMap<u64, usize, FixedState>,
    /// Per entry of `prev`, the next one with the same key.
    next: Vec<usize>,
    pairs: Vec<(usize, usize)>,
    tails: Vec<usize>,
    back: Vec<usize>,
    in_prev: Vec<bool>,
    in_cur: Vec<bool>,
    rects: Vec<[u32; 4]>,
    parts: Vec<[u32; 4]>,
}

/// Marks in `s.in_prev` and `s.in_cur` the entries of `prev` and `cur` that are the same command
/// in the same order: the first entry with a key goes with the first in the other frame, the
/// second with the second and so on (a mask's shape is drawn again for each group it masks), as
/// many as keep their order (the longest increasing run, as in patience diff).
fn matched(prev: &[Entry], cur: &[Entry], s: &mut Scratch) {
    let (seen, next) = (&mut s.seen, &mut s.next);
    seen.clear();
    seen.reserve(prev.len());
    next.clear();
    next.resize(prev.len(), usize::MAX);
    for (i, e) in prev.iter().enumerate().rev() {
        if let Some(later) = seen.insert(e.key, i) {
            next[i] = later;
        }
    }
    let pairs = &mut s.pairs;
    pairs.clear();
    pairs.extend(cur.iter().enumerate().filter_map(|(i, e)| {
        let first = seen.get_mut(&e.key).filter(|first| **first != usize::MAX)?;
        let p = std::mem::replace(first, next[*first]);
        Some((i, p))
    }));
    // Longest increasing subsequence of the prev indices.
    let (tails, back) = (&mut s.tails, &mut s.back);
    tails.clear(); // index into pairs
    back.clear();
    back.resize(pairs.len(), usize::MAX);
    for (k, &(_, p)) in pairs.iter().enumerate() {
        let at = tails.partition_point(|&t| pairs[t].1 < p);
        if at > 0 {
            back[k] = tails[at - 1];
        }
        if at == tails.len() {
            tails.push(k);
        } else {
            tails[at] = k;
        }
    }
    let (in_prev, in_cur) = (&mut s.in_prev, &mut s.in_cur);
    in_prev.clear();
    in_prev.resize(prev.len(), false);
    in_cur.clear();
    in_cur.resize(cur.len(), false);
    let mut k = tails.last().copied().unwrap_or(usize::MAX);
    while k != usize::MAX {
        in_cur[pairs[k].0] = true;
        in_prev[pairs[k].1] = true;
        k = back[k];
    }
}

const EMPTY: Rect = [
    f32::INFINITY,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NEG_INFINITY,
];

fn union(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn union_opt(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    Some(union(a?, b?))
}

/// The bounds (x min, y min, x max, y max) of what the commands draw, with some padding. `None` if
/// unknown.
pub fn list_rect(list: &CommandList) -> Option<Rect> {
    list_bounds(list, &mut hasher())
}

/// A hash of what decides the pixels the commands draw.
pub fn list_hash(list: &CommandList) -> u64 {
    let mut h = hasher();
    list_bounds(list, &mut h);
    h.finish()
}

fn list_bounds(list: &CommandList, h: &mut impl Hasher) -> Option<Rect> {
    h.write_usize(list.commands.len());
    let mut bounds = Some(EMPTY);
    for command in &list.commands {
        bounds = union_opt(bounds, hash_command(command, h));
    }
    bounds
}

/// The matrix as three words: a b, c d, tx ty.
#[inline(always)]
fn matrix_words(m: &Matrix) -> [u64; 3] {
    [
        word(m.a.to_bits(), m.b.to_bits()),
        word(m.c.to_bits(), m.d.to_bits()),
        word(m.tx.get() as u32, m.ty.get() as u32),
    ]
}

fn hash_matrix(m: &Matrix, h: &mut impl Hasher) {
    let [ab, cd, t] = matrix_words(m);
    h.write_u128(pair(ab, cd));
    h.write_u64(t);
}

/// Hashes the transform; None if it has a perspective projection (bounds unknown).
fn hash_transform(t: &Transform, h: &mut impl Hasher) -> bool {
    let [ab, cd, tr] = matrix_words(&t.matrix);
    h.write_u128(pair(ab, cd));
    h.write_u128(pair(tr, t.tz.to_bits()));
    // The color transform's own fields: what it draws is a function of them, one to one.
    let c = &t.color_transform;
    let w = |a: i16, b: i16, c: i16, d: i16| {
        word(
            u32::from(a as u16) | (u32::from(b as u16) << 16),
            u32::from(c as u16) | (u32::from(d as u16) << 16),
        )
    };
    h.write_u128(pair(
        w(
            c.r_multiply.get(),
            c.g_multiply.get(),
            c.b_multiply.get(),
            c.a_multiply.get(),
        ),
        w(c.r_add, c.g_add, c.b_add, c.a_add),
    ));
    t.perspective_projection.is_none()
}

/// `local` (x min, y min, x max, y max) through `m`, padded.
fn transformed(m: &Matrix, local: Rect) -> Rect {
    let (tx, ty) = (m.tx.to_pixels() as f32, m.ty.to_pixels() as f32);
    let mut r = EMPTY;
    for (x, y) in [
        (local[0], local[1]),
        (local[2], local[1]),
        (local[0], local[3]),
        (local[2], local[3]),
    ] {
        let px = m.a * x + m.c * y + tx;
        let py = m.b * x + m.d * y + ty;
        r = union(r, [px, py, px, py]);
    }
    [r[0] - PAD, r[1] - PAD, r[2] + PAD, r[3] + PAD]
}

const UNIT: Rect = [0.0, 0.0, 1.0, 1.0];

/// Hashes what decides the command's pixels into `h`; returns its bounds (None if unknown).
fn hash_command(command: &Command, h: &mut impl Hasher) -> Option<Rect> {
    std::mem::discriminant(command).hash(h);
    match command {
        Command::RenderBitmap {
            bitmap,
            transform,
            smoothing,
            pixel_snapping,
            region,
        } => {
            let texture = as_texture(bitmap);
            h.write_u64(texture.stamp.get());
            let known = hash_transform(transform, h);
            h.write_u8(*smoothing as u8);
            std::mem::discriminant(pixel_snapping).hash(h);
            for v in [region.x_min, region.y_min, region.x_max, region.y_max] {
                h.write_u32(v);
            }
            let mut matrix = transform.matrix;
            pixel_snapping.apply(&mut matrix);
            matrix *= Matrix::scale(region.width() as f32, region.height() as f32);
            known.then(|| transformed(&matrix, UNIT))
        }
        Command::RenderStage3D { bitmap, transform } => {
            // Each Context3D.present() touches the front buffer, so a new Stage3D frame changes
            // the hash. The bounds stay unknown (the back buffer may be any size): a full redraw.
            h.write_u64(as_texture(bitmap).stamp.get());
            hash_transform(transform, h);
            None
        }
        Command::RenderShape { shape, transform } => {
            let mesh = as_mesh(shape);
            h.write_u64(mesh.stamp);
            let known = hash_transform(transform, h);
            known.then(|| {
                mesh.bounds
                    .map_or(EMPTY, |b| transformed(&transform.matrix, b))
            })
        }
        Command::RenderAlphaMask {
            maskee_commands,
            mask_commands,
        } => union_opt(
            list_bounds(maskee_commands, h),
            list_bounds(mask_commands, h),
        ),
        Command::DrawRect { color, matrix }
        | Command::DrawLine { color, matrix }
        | Command::DrawLineRect { color, matrix } => {
            h.write_u32(u32::from_le_bytes([color.r, color.g, color.b, color.a]));
            hash_matrix(matrix, h);
            let mut m = *matrix;
            if !matches!(command, Command::DrawRect { .. }) {
                m.tx += Twips::HALF_PX;
                m.ty += Twips::HALF_PX;
            }
            Some(transformed(&m, UNIT))
        }
        Command::PushMask | Command::ActivateMask | Command::DeactivateMask | Command::PopMask => {
            Some(EMPTY)
        }
        Command::Blend(list, mode) => {
            let bounds = list_bounds(list, h);
            match mode {
                RenderBlendMode::Builtin(mode) => {
                    h.write_u8(*mode as u8);
                    bounds
                }
                RenderBlendMode::Shader(_) => None,
            }
        }
    }
}

fn max_percent() -> u64 {
    static P: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *P.get_or_init(|| {
        std::env::var("GLACIER_DAMAGE_MAX")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(70)
    })
}

/// Most rects a frame is redrawn in: each redraws every command meeting it.
const MAX_RECTS: usize = 6;

/// What a scattered redraw costs besides its parts, in percent of a whole redraw: what is drawn is
/// tested against the mask everywhere (1.5 ms against 6 ms in rainy rooms on an integrated GPU).
const SCATTER_PERCENT: u64 = 25;

/// The area that `parts` (x min, y min, x max, y max) cover together, a little over: many overlap,
/// such as a raindrop's last and new place. Counted in squares this wide.
fn covered(parts: &[[u32; 4]], width: u32, height: u32) -> u64 {
    const SQUARE: u32 = 4;
    let sum: u64 = parts.iter().map(area).sum();
    let words = width.div_ceil(SQUARE * 64) as usize;
    let mut rows = vec![0u64; words * height.div_ceil(SQUARE) as usize];
    for &[left, top, right, bottom] in parts {
        let (left, right) = (left / SQUARE, right.div_ceil(SQUARE).min(words as u32 * 64));
        for row in rows.chunks_exact_mut(words.max(1)).take(bottom.div_ceil(SQUARE) as usize).skip((top / SQUARE) as usize) {
            let mut x = left;
            while x < right {
                let bits = (64 - x % 64).min(right - x);
                row[(x / 64) as usize] |= (u64::MAX >> (64 - bits)) << (x % 64);
                x += bits;
            }
        }
    }
    let squares: u64 = rows.iter().map(|row| u64::from(row.count_ones())).sum();
    (squares * u64::from(SQUARE * SQUARE)).min(sum)
}

fn area(r: &[u32; 4]) -> u64 {
    u64::from(r[2] - r[0]) * u64::from(r[3] - r[1])
}

fn join(a: &[u32; 4], b: &[u32; 4]) -> [u32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn overlap(a: &[u32; 4], b: &[u32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// What changed from `prev` to `cur` on a `width` x `height` target: up to `MAX_RECTS` disjoint
/// rects. Full if they cover over `GLACIER_DAMAGE_MAX` percent (default 50).
pub fn diff(prev: &[Entry], cur: &[Entry], width: u32, height: u32) -> Damage {
    diff_in(&mut Scratch::default(), prev, cur, width, height)
}

/// `diff`, working in `s`.
fn diff_in(s: &mut Scratch, prev: &[Entry], cur: &[Entry], width: u32, height: u32) -> Damage {
    // The same commands as last frame: nothing to draw (cheaper than matching them).
    if prev.len() == cur.len() && prev.iter().zip(cur).all(|(a, b)| a.key == b.key) {
        return Damage::None;
    }
    matched(prev, cur, s);
    let Scratch {
        in_prev,
        in_cur,
        rects,
        parts,
        ..
    } = s;
    let changed = prev
        .iter()
        .zip(in_prev.iter())
        .chain(cur.iter().zip(in_cur.iter()))
        .filter(|(_, m)| !**m)
        .map(|(e, _)| e);
    // Pixel rects (x min, y min, x max, y max), snapped and clamped.
    let clamp = |v: f32, max: u32| (v.max(0.0) as u32).min(max);
    rects.clear();
    parts.clear();
    for e in changed {
        let Some(r) = e.bounds else {
            return Damage::Full;
        };
        let part = [
            clamp(r[0].floor(), width),
            clamp(r[1].floor(), height),
            clamp(r[2].ceil(), width),
            clamp(r[3].ceil(), height),
        ];
        if part[2] <= part[0] || part[3] <= part[1] {
            continue;
        }
        parts.push(part);
        let b = [
            part[0] / SNAP * SNAP,
            part[1] / SNAP * SNAP,
            (part[2].div_ceil(SNAP) * SNAP).min(width),
            (part[3].div_ceil(SNAP) * SNAP).min(height),
        ];
        // Into the rect it grows least, unless a new one is allowed and every one would grow.
        let best = rects
            .iter()
            .enumerate()
            .map(|(i, r)| (area(&join(r, &b)) - area(r), i))
            .min();
        match best {
            Some((0, i)) => rects[i] = join(&rects[i], &b),
            Some((grow, i)) if rects.len() >= MAX_RECTS || grow <= area(&b) => {
                rects[i] = join(&rects[i], &b)
            }
            _ => rects.push(b),
        }
    }
    // Disjoint: a pixel redrawn twice would get blends twice.
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                if overlap(&rects[i], &rects[j]) {
                    let r = rects.swap_remove(j);
                    rects[i] = join(&rects[i], &r);
                    merged = true;
                    break 'outer;
                }
            }
        }
    }
    if rects.is_empty() {
        return Damage::None;
    }
    // Each rect replays every command once: one bbox is cheaper unless it adds much area.
    if rects.len() > 1 {
        let bbox = rects.iter().fold(rects[0], |a, r| join(&a, r));
        let sum: u64 = rects.iter().map(area).sum();
        if area(&bbox) * 2 <= sum * 3 {
            rects.clear();
            rects.push(bbox);
        }
    }
    let total: u64 = rects.iter().map(area).sum();
    let percent = |area: u64| area * 100 / (u64::from(width) * u64::from(height)).max(1);
    let (whole, scattered) = (percent(total), percent(covered(parts, width, height)));
    let cost = if whole > max_percent() { 100 } else { whole };
    // A mask doesn't hold Stage3D and shader blends (bounds unknown).
    if scattered + SCATTER_PERCENT < cost && cur.iter().all(|e| e.bounds.is_some()) {
        return Damage::Scattered(
            parts
                .iter()
                .map(|r| [r[0], r[1], r[2] - r[0], r[3] - r[1]])
                .collect(),
        );
    }
    if total * 100 > u64::from(width) * u64::from(height) * max_percent() {
        return Damage::Full;
    }
    rects.sort_unstable();
    Damage::Rects(
        rects
            .iter()
            .map(|r| [r[0], r[1], r[2] - r[0], r[3] - r[1]])
            .collect(),
    )
}

/// Keeps only the commands of entries whose bounds meet one of `rects` (x, y, width, height),
/// and masks.
pub fn cull(mut commands: CommandList, entries: &[Entry], rects: &[[u32; 4]]) -> CommandList {
    let meets = |b: Rect| {
        rects.iter().any(|r| {
            let r = [
                r[0] as f32,
                r[1] as f32,
                (r[0] + r[2]) as f32,
                (r[1] + r[3]) as f32,
            ];
            b[0] < r[2] && b[2] > r[0] && b[1] < r[3] && b[3] > r[1]
        })
    };
    retain(&mut commands, entries, meets);
    commands
}

/// Keeps only the commands whose bounds `meets` accepts, and masks.
fn retain(commands: &mut CommandList, entries: &[Entry], meets: impl Fn(Rect) -> bool) {
    let mut entries = entries.iter();
    commands.commands.retain(|_| {
        entries
            .next()
            .is_none_or(|e| e.keep || e.bounds.is_none_or(&meets))
    });
}

/// The parts of a scattered redraw on a grid of at most 128 x 128 cells, to find the commands
/// that meet any of them.
struct Cells {
    size: f32,
    rows: Vec<u128>,
}

impl Cells {
    fn new(parts: &[[u32; 4]], width: u32, height: u32) -> Self {
        let size = width.max(height).div_ceil(128).max(1);
        let mut cells = Self {
            size: size as f32,
            rows: vec![0; height.div_ceil(size) as usize],
        };
        for &[x, y, w, h] in parts {
            let r = [x, y, x + w, y + h].map(|v| v as f32);
            if let Some((rows, bits)) = cells.span(r) {
                cells.rows[rows].iter_mut().for_each(|row| *row |= bits);
            }
        }
        cells
    }

    /// The rows and the columns (as bits) that `r` covers, if any.
    fn span(&self, r: Rect) -> Option<(std::ops::Range<usize>, u128)> {
        let [x0, y0, x1, y1] = r.map(|v| v / self.size);
        let (left, right) = (x0.max(0.0) as u32, x1.ceil().clamp(0.0, 128.0) as u32);
        let (top, bottom) = (y0.max(0.0) as usize, (y1.ceil().max(0.0) as usize).min(self.rows.len()));
        (left < right && top < bottom)
            .then(|| (top..bottom, (u128::MAX >> (128 - (right - left))) << left))
    }

    fn meet(&self, r: Rect) -> bool {
        self.span(r)
            .is_some_and(|(rows, bits)| self.rows[rows].iter().any(|row| row & bits != 0))
    }
}

/// `commands` drawn only inside `parts` of a `width` x `height` target, over `clear`: those
/// meeting any part, in a mask of them all.
pub fn scatter(
    mut commands: CommandList,
    entries: &[Entry],
    parts: &[[u32; 4]],
    clear: Color,
    width: u32,
    height: u32,
) -> CommandList {
    let cells = Cells::new(parts, width, height);
    let rect = |color, [x, y, w, h]: [u32; 4]| Command::DrawRect {
        color,
        matrix: Matrix {
            tx: Twips::from_pixels_i32(x as i32),
            ty: Twips::from_pixels_i32(y as i32),
            ..Matrix::scale(w as f32, h as f32)
        },
    };
    retain(&mut commands, entries, |b| cells.meet(b));
    let before = [Command::PushMask]
        .into_iter()
        .chain(parts.iter().map(|&part| rect(clear, part)))
        .chain([Command::ActivateMask, rect(clear, [0, 0, width, height])]);
    commands.commands.splice(0..0, before);
    commands
        .commands
        .extend([Command::DeactivateMask, Command::PopMask]);
    commands
}

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Frames drawn whole, in part, not at all; the parts' total share of their targets in
/// thousandths; frames found differing from a whole redraw (`GLACIER_DAMAGE_VERIFY`).
static STATS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// Counts since the start: frames drawn [whole, in part, not at all], the parts' total share of
/// the frame in thousandths, and frames a check found wrong.
pub fn stats() -> [u64; 5] {
    STATS.each_ref().map(|s| s.load(Relaxed))
}

static SKIPPED: AtomicU64 = AtomicU64::new(0);

/// Unchanged frames left unshown since the start (see `RenderTarget::may_skip_present`).
pub fn skipped() -> u64 {
    SKIPPED.load(Relaxed)
}

pub(crate) fn count_skipped() {
    SKIPPED.fetch_add(1, Relaxed);
}

/// What happened to a part of the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Redraw {
    /// Something changed there, hidden behind something else (see `drop_hidden`).
    Skipped,
    Part,
    Whole,
}

/// A part (x, y, width, height), what happened to it, and for how many more frames to show it.
type Flash = ([u32; 4], Redraw, u32);

static FLASHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FLASHES: std::sync::Mutex<Vec<Flash>> = std::sync::Mutex::new(Vec::new());
const FLASH_FRAMES: u32 = 30;

/// Why the target was last redrawn whole, for a frontend's statistics.
static WHY_WHOLE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Why the target was last redrawn whole; empty if it wasn't since the last call.
pub fn why_whole() -> String {
    std::mem::take(&mut *WHY_WHOLE.lock().expect("why lock"))
}

/// Describes why comparing the last frame with `cur` (drawn by `commands`) made a whole redraw.
fn explain(s: &Scratch, commands: &CommandList, cur: &[Entry], width: u32, height: u32) -> String {
    let what = |i: usize| match &commands.commands[i] {
        Command::RenderBitmap { bitmap, .. } => {
            let texture = &as_texture(bitmap).texture;
            format!("a {} x {} bitmap", texture.width(), texture.height())
        }
        Command::RenderShape { .. } => "a shape".to_owned(),
        Command::Blend(_, mode) => format!("a {mode:?} blend"),
        Command::RenderAlphaMask { .. } => "an alpha mask".to_owned(),
        _ => "something else".to_owned(),
    };
    let changed = || (0..cur.len()).filter(|&i| !s.in_cur.get(i).copied().unwrap_or(true));
    if let Some(i) = changed().find(|&i| cur[i].bounds.is_none()) {
        return format!("{} of unknown size changed", what(i));
    }
    let unknown = (0..cur.len()).find(|&i| cur[i].bounds.is_none());
    let sum: u64 = s.parts.iter().map(area).sum();
    let percent = sum * 100 / (u64::from(width) * u64::from(height)).max(1);
    let size = |i: usize| {
        let b = cur[i].bounds.unwrap_or(EMPTY);
        let [x, y] = [0, 1].map(|k| b[k].max(0.0));
        let (w, h) = ((b[2].min(width as f32) - x).max(0.0), (b[3].min(height as f32) - y).max(0.0));
        (w as u32, h as u32)
    };
    let largest = changed().max_by_key(|&i| u64::from(size(i).0) * u64::from(size(i).1));
    let largest = largest.map_or(String::new(), |i| {
        let (w, h) = size(i);
        format!(", largest {w} x {h} ({})", what(i))
    });
    let unknown = unknown.map_or(String::new(), |i| format!(", with {} of unknown size", what(i)));
    format!("{} changes of {percent}% in all{largest}{unknown}", s.parts.len())
}

/// Switches remembering what was redrawn lately, for a frontend to show.
pub fn set_flashing(on: bool) {
    FLASHING.store(on, Relaxed);
}

pub fn flashing() -> bool {
    FLASHING.load(Relaxed)
}

/// What was redrawn in the last frames: and how. A frontend
/// showing them must present frames until there are none.
pub fn flashes() -> Vec<([u32; 4], Redraw)> {
    let flashes = FLASHES.lock().expect("flashes lock");
    let mut parts: Vec<_> = flashes.iter().map(|&(part, redraw, _)| (part, redraw)).collect();
    // The same part redrawn again is shown once.
    parts.sort_unstable();
    parts.dedup();
    parts
}

/// Shows where something hidden changed: `places` (with what is there) not in the last frame's.
fn flash_hidden(places: Vec<(u64, Rect)>) {
    static LAST: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
    let mut last = LAST.lock().expect("hidden lock");
    let mut keys: Vec<u64> = places.iter().map(|place| place.0).collect();
    keys.sort_unstable();
    let changed = places.into_iter().filter(|(key, r)| last.binary_search(key).is_err() && r[0] < r[2] && r[1] < r[3]);
    let changed = changed.map(|(_, r)| {
        let [x, y] = [r[0] as u32, r[1] as u32];
        ([x, y, r[2].ceil() as u32 - x, r[3].ceil() as u32 - y], Redraw::Skipped, FLASH_FRAMES)
    });
    FLASHES.lock().expect("flashes lock").extend(changed);
    *last = keys;
}

/// `parts`: what changed, also when all is redrawn for it.
fn flash(damage: &Damage, parts: &[[u32; 4]], width: u32, height: u32) {
    let mut flashes = FLASHES.lock().expect("flashes lock");
    flashes.retain_mut(|(_, _, left)| {
        *left -= 1;
        *left > 0
    });
    if !FLASHING.load(Relaxed) {
        return flashes.clear();
    }
    match damage {
        Damage::None => {}
        Damage::Full => {
            flashes.push(([0, 0, width, height], Redraw::Whole, FLASH_FRAMES));
            let parts = parts.iter().map(|r| [r[0], r[1], r[2] - r[0], r[3] - r[1]]);
            flashes.extend(parts.map(|part| (part, Redraw::Part, FLASH_FRAMES)));
        }
        Damage::Rects(parts) | Damage::Scattered(parts) => {
            flashes.extend(parts.iter().map(|&part| (part, Redraw::Part, FLASH_FRAMES)));
        }
    }
}

/// What the backend keeps between frames for partial redraw.
#[derive(Default)]
pub struct State {
    prev: Option<Vec<Entry>>,
    /// The entries of the frame before `prev`'s, kept to be filled with the next frame's.
    spare: Vec<Entry>,
    scratch: Scratch,
    /// The target's identity, clear color and sample count when `prev` was drawn.
    key: Option<((u64, u32, u32), u32, u32)>,
    force: bool,
    frames: u32,
    msaa: Option<wgpu::Texture>,
    flags: Option<(bool, bool)>,
}

/// Frames redrawn in part between whole redraws, in case.
const FULL_EVERY: u32 = 600;

impl State {
    fn flags(&mut self) -> (bool, bool) {
        *self.flags.get_or_insert_with(|| {
            let set = |k| std::env::var_os(k).is_some_and(|v| v != "0" && !v.is_empty());
            (set("GLACIER_NO_DAMAGE"), set("GLACIER_DAMAGE_VERIFY"))
        })
    }

    /// The next frame is drawn whole.
    pub fn invalidate(&mut self) {
        self.force = true;
    }

    /// Lets go of the kept multisampled texture.
    pub fn drop_msaa(&mut self) {
        self.msaa = None;
    }

    pub fn verifying(&mut self) -> bool {
        self.flags().1
    }

    /// The kept multisampled texture for a frame of this kind (a new one redraws whole).
    pub fn msaa(
        &mut self,
        device: &wgpu::Device,
        size: wgpu::Extent3d,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> wgpu::Texture {
        if let Some(t) = &self.msaa
            && t.size() == size
            && t.format() == format
            && t.sample_count() == sample_count
        {
            return t.clone();
        }
        self.force = true;
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Kept multisampled frame"),
            size,
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.msaa = Some(t.clone());
        t
    }

    /// What to redraw of `commands` (its entries are then `entries`). `key` identifies the
    /// target, clear color and sample count; `opaque`: the clear color is.
    pub fn next(
        &mut self,
        commands: &CommandList,
        key: (u64, u32, u32),
        opaque: bool,
        width: u32,
        height: u32,
    ) -> Damage {
        let mut cur = std::mem::take(&mut self.spare);
        signature_into(commands, &mut cur);
        let key = (key, width, height);
        let off = self.flags().0;
        let mut compared = false;
        let damage = match &self.prev {
            Some(prev)
                if !self.force
                    && !off
                    && opaque
                    && self.key == Some(key)
                    && self.frames < FULL_EVERY =>
            {
                compared = true;
                let damage = diff_in(&mut self.scratch, prev, &cur, width, height);
                if damage == Damage::Full {
                    let why = explain(&self.scratch, commands, &cur, width, height);
                    *WHY_WHOLE.lock().expect("why lock") = why;
                }
                damage
            }
            prev => {
                let why = if self.frames >= FULL_EVERY {
                    "safety, now and then"
                } else if prev.is_none() || self.force {
                    "a new size or quality, or a missed frame"
                } else if self.key != Some(key) {
                    "a new canvas or background"
                } else {
                    "a see-through background, or partial redraw being off"
                };
                why.clone_into(&mut WHY_WHOLE.lock().expect("why lock"));
                Damage::Full
            }
        };
        self.force = false;
        self.key = Some(key);
        self.spare = self.prev.replace(cur).unwrap_or_default();
        // Only a comparison leaves its parts.
        let parts = if compared { &self.scratch.parts[..] } else { &[] };
        flash(&damage, parts, width, height);
        self.frames = match damage {
            Damage::Full => 0,
            Damage::None => self.frames,
            Damage::Rects(_) | Damage::Scattered(_) => self.frames + 1,
        };
        match damage {
            Damage::Full => STATS[0].fetch_add(1, Relaxed),
            Damage::Rects(ref rects) | Damage::Scattered(ref rects) => {
                let parts: Vec<_> = rects.iter().map(|r| [r[0], r[1], r[0] + r[2], r[1] + r[3]]).collect();
                let area = covered(&parts, width, height);
                STATS[3].fetch_add(
                    area * 1000 / (u64::from(width) * u64::from(height)),
                    Relaxed,
                );
                STATS[1].fetch_add(1, Relaxed)
            }
            Damage::None => STATS[2].fetch_add(1, Relaxed),
        };
        damage
    }

    /// The entries of the commands last given to `next`.
    pub fn entries(&self) -> &[Entry] {
        self.prev.as_deref().unwrap_or_default()
    }

    /// Compares a partly redrawn frame with the same drawn whole (`read_back` of each); a
    /// difference is logged and redraws the next frame whole.
    pub fn check(
        &mut self,
        device: &wgpu::Device,
        buffers: [(wgpu::Buffer, BufferDimensions); 2],
        index: wgpu::SubmissionIndex,
        rects: &[[u32; 4]],
    ) {
        let [a, b] = buffers.map(|(buffer, dims)| {
            capture_image(
                device,
                &buffer,
                &dims,
                Some(index.clone()),
                |data, padded| {
                    let mut out = Vec::with_capacity(dims.width * dims.height * 4);
                    for row in data.chunks(padded as usize) {
                        out.extend_from_slice(&row[..dims.unpadded_bytes_per_row]);
                    }
                    (out, dims.width)
                },
            )
        });
        let width = a.1;
        let (mut count, mut bbox) = (0u64, [usize::MAX, usize::MAX, 0, 0]);
        for (i, (p, q)) in
            a.0.as_chunks::<4>()
                .0
                .iter()
                .zip(b.0.as_chunks::<4>().0)
                .enumerate()
        {
            if p != q {
                count += 1;
                let (x, y) = (i % width, i / width);
                bbox = [
                    bbox[0].min(x),
                    bbox[1].min(y),
                    bbox[2].max(x),
                    bbox[3].max(y),
                ];
            }
        }
        if count > 0 {
            STATS[4].fetch_add(1, Relaxed);
            tracing::warn!(
                "Partial redraw differs from a whole one: {count} pixels in {bbox:?} (redrawn {rects:?})"
            );
            self.force = true;
        }
    }
}

/// Copies `texture` into a new buffer to read (see `State::check`).
pub fn read_back(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
) -> (wgpu::Buffer, BufferDimensions) {
    let size = texture.size();
    let dims = BufferDimensions::new(size.width as usize, size.height as usize, texture.format());
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Damage check"),
        size: dims.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(dims.padded_bytes_per_row),
                rows_per_image: None,
            },
        },
        size,
    );
    (buffer, dims)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(key: u64, b: Option<Rect>) -> Entry {
        Entry {
            key,
            bounds: b,
            keep: false,
        }
    }

    #[test]
    fn unchanged_is_none() {
        let a = [
            e(1, Some([0.0, 0.0, 10.0, 10.0])),
            e(2, Some([5.0, 5.0, 9.0, 9.0])),
        ];
        assert_eq!(diff(&a, &a, 100, 100), Damage::None);
    }

    #[test]
    fn middle_change_covers_both_frames() {
        let p = [e(1, None), e(2, Some([10.0, 10.0, 12.0, 12.0])), e(3, None)];
        let c = [e(1, None), e(4, Some([14.0, 12.0, 17.0, 21.0])), e(3, None)];
        assert_eq!(diff(&p, &c, 100, 100), Damage::Rects(vec![[8, 8, 16, 16]]));
    }

    #[test]
    fn far_apart_changes_get_own_rects() {
        let p = [
            e(2, Some([10.0, 10.0, 12.0, 12.0])),
            e(5, Some([80.0, 80.0, 82.0, 82.0])),
        ];
        let c = [
            e(3, Some([10.0, 10.0, 12.0, 12.0])),
            e(6, Some([80.0, 80.0, 82.0, 82.0])),
        ];
        assert_eq!(
            diff(&p, &c, 100, 100),
            Damage::Rects(vec![[8, 8, 8, 8], [80, 80, 8, 8]])
        );
    }

    #[test]
    fn near_rects_become_bounding_box() {
        // Two 8x8 rects 8 apart: bbox 24x8 = 192 <= 1.5 * 128.
        let c = [
            e(1, Some([10.0, 10.0, 12.0, 12.0])),
            e(2, Some([26.0, 10.0, 28.0, 12.0])),
        ];
        assert_eq!(diff(&[], &c, 100, 100), Damage::Rects(vec![[8, 8, 24, 8]]));
    }

    #[test]
    fn repeated_entries_match_in_order() {
        // A large mask drawn for two groups, with a small change in one of them.
        let mask = e(1, Some([0.0, 0.0, 90.0, 90.0]));
        let drop = |key, x| e(key, Some([x, 10.0, x + 2.0, 12.0]));
        let p = [mask, drop(2, 10.0), mask, drop(3, 50.0)];
        let c = [mask, drop(2, 10.0), mask, drop(4, 50.0)];
        assert_eq!(diff(&p, &c, 100, 100), Damage::Rects(vec![[48, 8, 8, 8]]));
        // One copy gone: where it was is redrawn.
        let s = e(5, Some([16.0, 16.0, 20.0, 20.0]));
        assert!(matches!(diff(&[s, s, mask], &[s, mask], 100, 100), Damage::Rects(_)));
    }

    #[test]
    fn swap_is_damaged() {
        // Overlapping: one of them is redrawn, which covers where they overlap.
        let a = e(1, Some([0.0, 0.0, 20.0, 20.0]));
        let b = e(2, Some([10.0, 10.0, 30.0, 30.0]));
        let Damage::Rects(r) = diff(&[a, b], &[b, a], 100, 100) else {
            panic!("expected rects")
        };
        assert!(
            r.iter()
                .any(|r| r[0] <= 10 && r[1] <= 10 && r[0] + r[2] >= 20 && r[1] + r[3] >= 20)
        );
        // Apart, order doesn't matter.
        let c = e(3, Some([60.0, 60.0, 64.0, 64.0]));
        assert_eq!(
            diff(&[a, c], &[c, a], 100, 100).clone(),
            diff(&[a, c], &[c, a], 100, 100)
        );
    }

    #[test]
    fn rects_are_disjoint() {
        let c: Vec<Entry> = (0..40)
            .map(|i| {
                let x = (i * 37 % 90) as f32;
                let y = (i * 53 % 90) as f32;
                e(i, Some([x, y, x + 9.0, y + 9.0]))
            })
            .collect();
        if let Damage::Rects(r) = diff(&[], &c, 1000, 1000) {
            assert!(r.len() <= MAX_RECTS);
            for (i, a) in r.iter().enumerate() {
                for b in &r[i + 1..] {
                    let (a, b) = (
                        [a[0], a[1], a[0] + a[2], a[1] + a[3]],
                        [b[0], b[1], b[0] + b[2], b[1] + b[3]],
                    );
                    assert!(!overlap(&a, &b));
                }
            }
        } else {
            panic!("expected rects");
        }
    }

    /// Small changes in every corner of a large target.
    fn drops(keys: u64) -> Vec<Entry> {
        (0..40u64)
            .map(|i| {
                let (x, y) = ((i * 370 % 990) as f32, (i * 530 % 990) as f32);
                e(keys + i, Some([x, y, x + 4.0, y + 4.0]))
            })
            .collect()
    }

    #[test]
    fn covered_counts_overlaps_once() {
        let a = [8, 8, 600, 40];
        assert_eq!(covered(&[a], 1000, 1000), 592 * 32);
        assert_eq!(covered(&[a, a, [8, 8, 300, 12]], 1000, 1000), 592 * 32);
        assert_eq!(covered(&[a, [600, 8, 1000, 40]], 1000, 1000), 992 * 32);
        assert_eq!(covered(&[[1, 1, 2, 2]], 3, 3), 1);
        assert_eq!(covered(&[], 1000, 1000), 0);
    }

    #[test]
    fn many_small_changes_are_scattered() {
        let Damage::Scattered(parts) = diff(&drops(0), &drops(100), 1000, 1000) else {
            panic!("expected scattered parts")
        };
        assert_eq!(parts.len(), 80);
        assert!(parts.contains(&[0, 0, 4, 4]));
    }

    #[test]
    fn scattered_needs_known_bounds() {
        // Unchanged, but a mask might not hold it (Stage3D, shader blends).
        let with = |mut v: Vec<Entry>| {
            v.push(e(999, None));
            v
        };
        let damage = diff(&with(drops(0)), &with(drops(100)), 1000, 1000);
        assert!(!matches!(damage, Damage::Scattered(_)));
    }

    #[test]
    fn scattered_draws_only_what_meets_a_part() {
        let rect = |x: i32, size: f32| Command::DrawRect {
            color: Color::WHITE,
            matrix: Matrix {
                tx: Twips::from_pixels_i32(x),
                ..Matrix::scale(size, size)
            },
        };
        let mut list = CommandList::new();
        list.commands = vec![
            rect(0, 3000.0),
            rect(1000, 20.0),
            rect(2000, 20.0),
            rect(5000, 20.0),
        ];
        let entries = signature(&list);
        let parts = [[1010, 5, 4, 4], [3000, 1500, 4, 4]];
        let out = scatter(list, &entries, &parts, Color::BLACK, 3840, 2024);
        // The mask of two parts, the background, two commands, the mask's end.
        assert_eq!(out.commands.len(), 4 + 1 + 2 + 2);
        assert!(matches!(out.commands[0], Command::PushMask));
        assert!(matches!(out.commands[3], Command::ActivateMask));
        assert!(matches!(
            out.commands[6],
            Command::DrawRect { matrix, .. } if matrix.tx == Twips::from_pixels_i32(1000)
        ));
    }

    #[test]
    fn cells_cover_the_edges() {
        let cells = Cells::new(&[[3836, 2020, 4, 4]], 3840, 2024);
        assert!(cells.meet([3800.0, 2000.0, 9000.0, 9000.0]));
        assert!(cells.meet([-50.0, -50.0, 9000.0, 9000.0]));
        assert!(!cells.meet([0.0, 0.0, 3700.0, 2024.0]));
        assert!(!cells.meet([3840.0, 0.0, 3900.0, 2024.0]));
        assert!(!cells.meet(EMPTY));
        assert!(Cells::new(&[[0, 0, 128, 1]], 128, 1).meet([127.0, 0.0, 128.0, 1.0]));
    }

    #[test]
    fn mask_change_changes_masked() {
        use ruffle_render::commands::Command::*;
        let list = |m: swf::Color| {
            let mut l = CommandList::new();
            l.commands = vec![
                PushMask,
                DrawRect {
                    color: m,
                    matrix: Matrix::scale(5.0, 5.0),
                },
                ActivateMask,
                DrawRect {
                    color: swf::Color::WHITE,
                    matrix: Matrix::scale(50.0, 50.0),
                },
                DeactivateMask,
                DrawRect {
                    color: m,
                    matrix: Matrix::scale(5.0, 5.0),
                },
                PopMask,
            ];
            l
        };
        let (a, b) = (
            signature(&list(swf::Color::RED)),
            signature(&list(swf::Color::BLUE)),
        );
        assert_ne!(a[3].key, b[3].key);
        assert!(a[1].keep && a[5].keep && !a[3].keep);
        assert_eq!(a[3].key, signature(&list(swf::Color::RED))[3].key);
        // What is masked shows only in the mask.
        assert_eq!(a[3].bounds, a[1].bounds);
    }

    #[test]
    fn every_transform_field_changes_the_key() {
        let base = Transform::default();
        let key = |t: &Transform| {
            let mut h = hasher();
            hash_transform(t, &mut h);
            h.finish()
        };
        let mut variants = vec![base.clone()];
        let mut add = |f: &dyn Fn(&mut Transform)| {
            let mut t = base.clone();
            f(&mut t);
            variants.push(t);
        };
        add(&|t| t.matrix.a = 2.0);
        add(&|t| t.matrix.b = 0.5);
        add(&|t| t.matrix.c = 0.5);
        add(&|t| t.matrix.d = 2.0);
        add(&|t| t.matrix.tx = Twips::new(1));
        add(&|t| t.matrix.ty = Twips::new(1));
        add(&|t| t.matrix.ty = Twips::new(-1));
        add(&|t| t.tz = 1.0);
        add(&|t| t.color_transform.r_multiply = swf::Fixed8::from_bits(1));
        add(&|t| t.color_transform.g_multiply = swf::Fixed8::from_bits(1));
        add(&|t| t.color_transform.b_multiply = swf::Fixed8::from_bits(1));
        add(&|t| t.color_transform.a_multiply = swf::Fixed8::from_bits(-1));
        add(&|t| t.color_transform.r_add = 1);
        add(&|t| t.color_transform.g_add = -1);
        add(&|t| t.color_transform.b_add = 1);
        add(&|t| t.color_transform.a_add = 255);
        let keys: Vec<u64> = variants.iter().map(key).collect();
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(keys[0], key(&base));
    }

    #[test]
    fn unknown_is_full_and_large_is_full() {
        assert_eq!(diff(&[], &[e(1, None)], 100, 100), Damage::Full);
        assert_eq!(
            diff(&[], &[e(1, Some([0.0, 0.0, 90.0, 90.0]))], 100, 100),
            Damage::Full
        );
    }

    #[test]
    fn clamped_and_snapped() {
        let c = [e(1, Some([-5.0, 95.0, 3.0, 130.0]))];
        assert_eq!(diff(&[], &c, 100, 100), Damage::Rects(vec![[0, 88, 8, 12]]));
    }
}
