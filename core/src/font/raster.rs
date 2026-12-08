//! Sharp text: glyph outlines rasterized at the exact size and position they're drawn at, with
//! exact area coverage (the signed-area accumulation of font-rs and fontdue), instead of
//! tessellated and multisampled like other shapes. Small text gets 256 levels of coverage on
//! every edge rather than the 4 to 16 of multisampling, and a contrast curve keeps thin stems
//! from washing out. Each glyph keeps its last few rasterizations as bitmaps.

use ruffle_render::backend::RenderBackend;
use ruffle_render::bitmap::{Bitmap, BitmapFormat, BitmapHandle, PixelRegion};
use std::cell::{Cell, RefCell};
use swf::{ShapeRecord, Twips};

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static ATLAS: RefCell<Atlas> = const { RefCell::new(Atlas::new()) };
}

/// Starts the shared texture over, for another renderer.
pub(super) fn forget_shared() {
    ATLAS.with_borrow_mut(|atlas| {
        let generation = atlas.generation + 1;
        *atlas = Atlas { generation, ..Atlas::new() };
    });
}

/// The side of the texture all rasterized glyphs share: drawing them from one texture spares
/// the renderer a texture and a binding per glyph (a room of name tags is hundreds of them).
const ATLAS_SIDE: u32 = 1024;

/// Glyphs packed in rows into one texture; when it fills up it starts over (a new
/// `generation`), and glyphs placed before are rasterized again when next drawn.
struct Atlas {
    handle: Option<BitmapHandle>,
    x: u32,
    y: u32,
    row: u32,
    generation: u32,
}

impl Atlas {
    const fn new() -> Self {
        Self {
            handle: None,
            x: 0,
            y: 0,
            row: 0,
            generation: 1,
        }
    }

    /// Puts a `width` x `height` coverage mask in the atlas: its texture, region and generation.
    fn place(
        &mut self,
        width: u32,
        height: u32,
        coverage: &[u8],
        renderer: &mut dyn RenderBackend,
    ) -> Option<(BitmapHandle, PixelRegion, u32)> {
        if self.handle.is_none() {
            let zeroed = vec![0; (ATLAS_SIDE * ATLAS_SIDE * 4) as usize];
            let bitmap = Bitmap::new(ATLAS_SIDE, ATLAS_SIDE, BitmapFormat::Rgba, zeroed);
            self.handle = Some(renderer.register_bitmap(bitmap).ok()?);
        }
        // A pixel's gap between glyphs, so none bleeds into another.
        if self.x + width + 1 > ATLAS_SIDE {
            (self.x, self.y, self.row) = (0, self.y + self.row + 1, 0);
        }
        if self.y + height + 1 > ATLAS_SIDE {
            // A new texture rather than clearing this one: draws already queued this frame
            // still hold the old one, and overwriting it under them garbles their text.
            self.handle = None;
            (self.x, self.y, self.row) = (0, 0, 0);
            self.generation += 1;
            return self.place(width, height, coverage, renderer);
        }
        let (x, y) = (self.x, self.y);
        // White, premultiplied: tinted by the text's colour transform when drawn.
        let pixels: Vec<u8> = coverage.iter().flat_map(|&c| [c, c, c, c]).collect();
        let handle = self.handle.clone()?;
        let region = PixelRegion::for_region(x, y, width, height);
        let bitmap = Bitmap::new(width, height, BitmapFormat::Rgba, pixels);
        renderer.update_texture_unread(&handle, bitmap, region).ok()?;
        self.x += width + 1;
        self.row = self.row.max(height);
        Some((handle, region, self.generation))
    }
}

/// Draws glyph outlines as rasterized bitmaps (see the module docs).
/// Also starts the glyph atlas over: it belongs to one renderer, and this is called for each
/// new player.
pub fn set_enabled(on: bool) {
    ENABLED.with(|e| e.set(on));
    ATLAS.with(|a| {
        let mut atlas = a.borrow_mut();
        let generation = atlas.generation + 1;
        *atlas = Atlas::new();
        atlas.generation = generation;
    });
}

pub fn enabled() -> bool {
    ENABLED.with(|e| e.get())
}

/// Subpixel steps a glyph's position is kept to, per pixel.
const STEPS: f32 = 4.0;
/// Rasterizations kept per glyph. Each text size on screen can take one per step: a page of text
/// and a window over it have five sizes or more, and too few kept were made anew every frame.
const KEPT: usize = 64;
/// Coverage is raised to this power, so thin stems keep their weight (as text renderers'
/// gamma or stem darkening does).
const CONTRAST: f32 = 0.8;
/// Larger glyphs are left to the vector path.
const MAX_SIDE: i32 = 256;

/// A glyph rasterized for one scale and subpixel position.
#[derive(Clone, Debug)]
pub struct RasterGlyph {
    key: [i32; 4],
    /// The atlas generation it was placed in (see `Atlas`).
    generation: u32,
    pub handle: BitmapHandle,
    /// Where in the atlas it is.
    pub region: PixelRegion,
    /// The bitmap's top-left corner, in pixels from the pixel the glyph's origin falls in.
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// A glyph's rasterizations, and the keys it can't be rasterized at (empty, or too large),
/// so those aren't parsed and tried again every frame.
#[derive(Clone, Debug, Default)]
pub struct RasterCache(Vec<RasterGlyph>, Vec<[i32; 4]>);

impl RasterCache {
    /// The glyph drawn with scale (`a`, `d`) (device pixels per twip times 20) with its origin
    /// at fractional pixel position (`fx`, `fy`) (each in 0..1); None if it can't be
    /// rasterized (empty, or too large).
    /// `records` gives the glyph's outline, needed only when it isn't rasterized at this size.
    pub fn get<'r>(
        &mut self,
        records: impl FnOnce() -> std::borrow::Cow<'r, [ShapeRecord]>,
        a: f32,
        d: f32,
        fx: f32,
        fy: f32,
        renderer: &mut dyn RenderBackend,
    ) -> Option<&RasterGlyph> {
        let step = |f: f32| ((f * STEPS).round() as i32).clamp(0, STEPS as i32 - 1);
        // Across, a quarter pixel keeps spacing even; down, the baseline goes to a whole pixel
        // so horizontal strokes land on the pixel grid (as text renderers do).
        let key = [
            (a * 4096.0).round() as i32,
            (d * 4096.0).round() as i32,
            step(fx),
            0,
        ];
        let _ = fy;
        let generation = ATLAS.with(|a| a.borrow().generation);
        // Glyphs from an atlas that has since started over are gone.
        self.0.retain(|g| g.generation == generation);
        if let Some(i) = self.0.iter().position(|g| g.key == key) {
            // The least recently used go first.
            self.0[i..].rotate_left(1);
            return self.0.last();
        }
        if self.1.contains(&key) {
            return None;
        }
        let (fx, fy) = (key[2] as f32 / STEPS, key[3] as f32 / STEPS);
        let Some((left, top, width, height, coverage)) = rasterize(&records(), a, d, fx, fy) else {
            if self.1.len() >= KEPT {
                self.1.remove(0);
            }
            self.1.push(key);
            return None;
        };
        let (handle, region, generation) =
            ATLAS.with(|a| a.borrow_mut().place(width, height, &coverage, renderer))?;
        if self.0.len() >= KEPT {
            self.0.remove(0);
        }
        self.0.push(RasterGlyph {
            key,
            generation,
            handle,
            region,
            left,
            top,
            width,
            height,
        });
        self.0.last()
    }
}

type P = (f32, f32);

/// The outline's coverage, as (left, top, width, height, one byte per pixel).
fn rasterize(
    records: &[ShapeRecord],
    a: f32,
    d: f32,
    fx: f32,
    fy: f32,
) -> Option<(i32, i32, u32, u32, Vec<u8>)> {
    let to_px = |x: Twips, y: Twips| {
        (
            x.get() as f32 * a / 20.0 + fx,
            y.get() as f32 * d / 20.0 + fy,
        )
    };
    // The outline as closed contours of lines and quadratic curves, in pixels.
    let mut segments: Vec<(P, Option<P>, P)> = Vec::new();
    let (mut x, mut y) = (Twips::ZERO, Twips::ZERO);
    let mut start: Option<P> = None;
    let mut pen: P = (0.0, 0.0);
    let close = |segments: &mut Vec<(P, Option<P>, P)>, start: Option<P>, pen: P| {
        if let Some(s) = start
            && s != pen
        {
            segments.push((pen, None, s));
        }
    };
    for record in records {
        match record {
            ShapeRecord::StyleChange(change) => {
                if let Some(to) = change.move_to {
                    close(&mut segments, start, pen);
                    (x, y) = (to.x, to.y);
                    pen = to_px(x, y);
                    start = Some(pen);
                }
            }
            ShapeRecord::StraightEdge { delta } => {
                (x, y) = (x + delta.dx, y + delta.dy);
                let next = to_px(x, y);
                segments.push((pen, None, next));
                start.get_or_insert(pen);
                pen = next;
            }
            ShapeRecord::CurvedEdge {
                control_delta,
                anchor_delta,
            } => {
                let control = to_px(x + control_delta.dx, y + control_delta.dy);
                (x, y) = (
                    x + control_delta.dx + anchor_delta.dx,
                    y + control_delta.dy + anchor_delta.dy,
                );
                let next = to_px(x, y);
                segments.push((pen, Some(control), next));
                start.get_or_insert(pen);
                pen = next;
            }
        }
    }
    close(&mut segments, start, pen);
    if segments.is_empty() {
        return None;
    }

    let (mut min, mut max) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    for (p0, c, p1) in &segments {
        for p in [Some(*p0), *c, Some(*p1)].into_iter().flatten() {
            min = (min.0.min(p.0), min.1.min(p.1));
            max = (max.0.max(p.0), max.1.max(p.1));
        }
    }
    let (left, top) = (min.0.floor() as i32, min.1.floor() as i32);
    let width = max.0.ceil() as i32 - left + 2;
    let height = max.1.ceil() as i32 - top + 1;
    if width <= 0 || height <= 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let mut raster = Raster::new(width as usize, height as usize);
    let shift = |p: P| (p.0 - left as f32, p.1 - top as f32);
    for (p0, c, p1) in segments {
        match c {
            None => raster.line(shift(p0), shift(p1)),
            Some(c) => raster.quad(shift(p0), shift(c), shift(p1)),
        }
    }
    Some((left, top, width as u32, height as u32, raster.coverage()))
}

/// Signed-area accumulation (font-rs): each edge adds, per pixel row it crosses, the area it
/// leaves to its right; a running sum along the rows is then each pixel's coverage.
struct Raster {
    width: usize,
    height: usize,
    area: Vec<f32>,
}

impl Raster {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            area: vec![0.0; width * height + 4],
        }
    }

    fn line(&mut self, p0: P, p1: P) {
        if (p0.1 - p1.1).abs() <= f32::EPSILON {
            return;
        }
        let (dir, p0, p1) = if p0.1 < p1.1 {
            (1.0, p0, p1)
        } else {
            (-1.0, p1, p0)
        };
        let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
        let mut x = p0.0;
        if p0.1 < 0.0 {
            x -= p0.1 * dxdy;
        }
        let first = p0.1.max(0.0) as usize;
        let last = (p1.1.ceil() as usize).min(self.height);
        let max_x = (self.width - 1) as f32;
        for y in first..last {
            let row = y * self.width;
            let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
            let next = x + dxdy * dy;
            let d = dy * dir;
            let (x0, x1) = if x < next { (x, next) } else { (next, x) };
            let (x0, x1) = (x0.clamp(0.0, max_x), x1.clamp(0.0, max_x));
            let x0floor = x0.floor();
            let x0i = x0floor as usize;
            let x1ceil = x1.ceil();
            let x1i = x1ceil as usize;
            if x1i <= x0i + 1 {
                let xmf = 0.5 * (x0 + x1) - x0floor;
                self.area[row + x0i] += d - d * xmf;
                self.area[row + x0i + 1] += d * xmf;
            } else {
                let s = (x1 - x0).recip();
                let x0f = x0 - x0floor;
                let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
                let x1f = x1 - x1ceil + 1.0;
                let am = 0.5 * s * x1f * x1f;
                self.area[row + x0i] += d * a0;
                if x1i == x0i + 2 {
                    self.area[row + x0i + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - x0f);
                    self.area[row + x0i + 1] += d * (a1 - a0);
                    for xi in x0i + 2..x1i - 1 {
                        self.area[row + xi] += d * s;
                    }
                    let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                    self.area[row + x1i - 1] += d * (1.0 - a2 - am);
                }
                self.area[row + x1i] += d * am;
            }
            x = next;
        }
    }

    fn quad(&mut self, p0: P, c: P, p1: P) {
        // Split into lines fine enough to stay within a fraction of a pixel of the curve.
        let dev = (p0.0 - 2.0 * c.0 + p1.0, p0.1 - 2.0 * c.1 + p1.1);
        let devsq = dev.0 * dev.0 + dev.1 * dev.1;
        if devsq < 0.333 {
            self.line(p0, p1);
            return;
        }
        let n = 1 + (3.0 * devsq).sqrt().sqrt().floor() as usize;
        let mut prev = p0;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let p = (
                u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0,
                u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1,
            );
            self.line(prev, p);
            prev = p;
        }
    }

    fn coverage(&self) -> Vec<u8> {
        let mut sum = 0.0;
        let mut out = Vec::with_capacity(self.width * self.height);
        for &area in &self.area[..self.width * self.height] {
            sum += area;
            let c = sum.abs().min(1.0).powf(CONTRAST);
            out.push((c * 255.0 + 0.5) as u8);
        }
        out
    }
}
