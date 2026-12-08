//! The parts of a shape that surely hide what is behind them: the largest rectangles that fills
//! without transparency cover, on a grid over the shape.

use crate::tessellator::Vertex;
use swf::{FillStyle, Rectangle, Twips};

/// Cells across and down.
const CELLS: usize = 48;
/// Shapes smaller than this (pixels) both ways hide too little to look at.
const LEAST: f32 = 150.0;
/// At most this many rectangles, each adding this many cells.
const RECTS: usize = 6;
const LEAST_CELLS: usize = CELLS * CELLS / 50;

/// x min, y min, x max, y max, in the shape's pixels.
pub type Rect = [f32; 4];

pub struct Solid {
    /// The grid's corner, and a cell's size.
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    covered: Vec<bool>,
    any: bool,
}

impl Solid {
    /// `None` for shapes too small to bother.
    pub fn new(bounds: &Rectangle<Twips>) -> Option<Self> {
        let [x, y, x_max, y_max] = [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max].map(|v| v.to_pixels() as f32);
        let (width, height) = (x_max - x, y_max - y);
        (width >= LEAST && height >= LEAST).then(|| Self {
            x,
            y,
            width: width / CELLS as f32,
            height: height / CELLS as f32,
            covered: vec![false; CELLS * CELLS],
            any: false,
        })
    }

    /// Adds a fill, as its triangles, which don't overlap: a cell they cover is one whose area
    /// is the sum of their parts in it.
    pub fn add(&mut self, style: &FillStyle, vertices: &[Vertex], indices: &[u32]) {
        if !is_opaque(style) {
            return;
        }
        let mut areas = vec![0.0f32; CELLS * CELLS];
        // In cells from the grid's corner.
        let point = |i: u32| {
            let v = &vertices[i as usize];
            [(v.x - self.x) / self.width, (v.y - self.y) / self.height]
        };
        for triangle in indices.chunks_exact(3) {
            let triangle = [point(triangle[0]), point(triangle[1]), point(triangle[2])];
            let (top, bottom) = span(&triangle, 1);
            for row in top..bottom {
                let band = clip(&clip(&triangle, 1, row as f32, true), 1, (row + 1) as f32, false);
                let (left, right) = span(&band, 0);
                for column in left..right {
                    let part = clip(&clip(&band, 0, column as f32, true), 0, (column + 1) as f32, false);
                    areas[row * CELLS + column] += area(&part);
                }
            }
        }
        for (covered, area) in self.covered.iter_mut().zip(areas) {
            if area >= 0.999 {
                *covered = true;
                self.any = true;
            }
        }
    }

    /// Rectangles of covered cells, each the one adding most to those before. They may overlap,
    /// which leaves no seams between them.
    pub fn rects(&self) -> Vec<Rect> {
        let mut rects = Vec::new();
        let mut new = self.covered.clone();
        while self.any && rects.len() < RECTS {
            let (added, [left, top, right, bottom]) = self.best(&new);
            if added < LEAST_CELLS {
                break;
            }
            for row in top..bottom {
                new[row * CELLS + left..row * CELLS + right].fill(false);
            }
            rects.push([
                self.x + left as f32 * self.width,
                self.y + top as f32 * self.height,
                self.x + right as f32 * self.width,
                self.y + bottom as f32 * self.height,
            ]);
        }
        rects
    }

    /// The rectangle of covered cells with the most `new` ones, and how many.
    fn best(&self, new: &[bool]) -> (usize, [usize; 4]) {
        let mut best = (0, [0; 4]);
        // New cells above a row and left of a column.
        let mut sums = vec![[0usize; CELLS + 1]; CELLS + 1];
        // How many covered cells end at this row, per column.
        let mut heights = [0; CELLS];
        for row in 0..CELLS {
            for column in 0..CELLS {
                let cell = row * CELLS + column;
                heights[column] = if self.covered[cell] { heights[column] + 1 } else { 0 };
                sums[row + 1][column + 1] =
                    sums[row][column + 1] + sums[row + 1][column] + usize::from(new[cell]) - sums[row][column];
            }
            for left in 0..CELLS {
                let mut height = usize::MAX;
                for right in left + 1..=CELLS {
                    height = height.min(heights[right - 1]);
                    if height == 0 {
                        break;
                    }
                    let (top, bottom) = (row + 1 - height, row + 1);
                    let added = sums[bottom][right] + sums[top][left] - sums[top][right] - sums[bottom][left];
                    if added > best.0 {
                        best = (added, [left, top, right, bottom]);
                    }
                }
            }
        }
        best
    }
}

fn is_opaque(style: &FillStyle) -> bool {
    let gradient = |g: &swf::Gradient| g.records.iter().all(|record| record.color.a == 255);
    match style {
        FillStyle::Color(color) => color.a == 255,
        FillStyle::LinearGradient(g) | FillStyle::RadialGradient(g) => gradient(g),
        FillStyle::FocalGradient { gradient: g, .. } => gradient(g),
        // Its pixels may be transparent.
        FillStyle::Bitmap { .. } => false,
    }
}

/// The cells along an axis that the polygon reaches.
fn span(polygon: &[[f32; 2]], axis: usize) -> (usize, usize) {
    let least = polygon.iter().fold(f32::INFINITY, |least, p| least.min(p[axis]));
    let most = polygon.iter().fold(f32::NEG_INFINITY, |most, p| most.max(p[axis]));
    if least >= most {
        return (0, 0);
    }
    (least.max(0.0) as usize, (most.ceil().max(0.0) as usize).min(CELLS))
}

/// The part of a convex polygon above or below `at` on an axis.
fn clip(polygon: &[[f32; 2]], axis: usize, at: f32, above: bool) -> Vec<[f32; 2]> {
    let inside = |p: [f32; 2]| if above { p[axis] >= at } else { p[axis] <= at };
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, &to) in polygon.iter().enumerate() {
        let from = polygon[(i + polygon.len() - 1) % polygon.len()];
        if inside(from) != inside(to) {
            let t = (at - from[axis]) / (to[axis] - from[axis]);
            out.push([from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t]);
        }
        if inside(to) {
            out.push(to);
        }
    }
    out
}

fn area(polygon: &[[f32; 2]]) -> f32 {
    let twice: f32 = (0..polygon.len())
        .map(|i| {
            let ([x0, y0], [x1, y1]) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            x0 * y1 - x1 * y0
        })
        .sum();
    twice.abs() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use swf::Color;

    /// A 480 x 480 shape with these fills, each a list of triangles' corners.
    fn solid(fills: &[(Color, &[[f32; 2]])]) -> Vec<Rect> {
        let side = Twips::from_pixels(480.0);
        let bounds = Rectangle { x_min: Twips::ZERO, x_max: side, y_min: Twips::ZERO, y_max: side };
        let mut solid = Solid::new(&bounds).unwrap();
        for &(color, corners) in fills {
            let vertices: Vec<_> = corners.iter().map(|&[x, y]| Vertex { x, y, color }).collect();
            let indices: Vec<u32> = (0..corners.len() as u32).collect();
            solid.add(&FillStyle::Color(color), &vertices, &indices);
        }
        solid.rects()
    }

    const ALL: &[[f32; 2]] = &[[0.0, 0.0], [480.0, 0.0], [480.0, 480.0], [0.0, 0.0], [480.0, 480.0], [0.0, 480.0]];

    #[test]
    fn a_square_is_solid() {
        assert_eq!(solid(&[(Color::RED, ALL)]), [[0.0, 0.0, 480.0, 480.0]]);
        assert_eq!(solid(&[(Color::from_rgb(0, 254), ALL)]), Vec::<Rect>::new());
    }

    #[test]
    fn a_triangle_is_solid_inside_only() {
        let rects = solid(&[(Color::RED, &ALL[..3])]);
        // Their corner nearest to the long side is inside.
        assert!(rects.iter().all(|&[x0, y0, x1, y1]| x0 >= y1 && x1 <= 480.0 && y0 >= 0.0), "{rects:?}");
        assert!(rects.len() > 1 && (rects[0][2] - rects[0][0]) * (rects[0][3] - rects[0][1]) > 50000.0);
    }

    #[test]
    fn two_halves_over_each_other_hide_nothing_between() {
        let half: &[[f32; 2]] = &[[0.0, 0.0], [5.0, 0.0], [5.0, 480.0], [0.0, 0.0], [5.0, 480.0], [0.0, 480.0]];
        assert_eq!(solid(&[(Color::RED, half), (Color::BLUE, half)]), Vec::<Rect>::new());
    }
}
