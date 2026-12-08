//! The parts of a shape that surely hide what is behind them: the largest rectangles that fills
//! without transparency cover, on a grid over the shape.

use crate::tessellator::Vertex;
use swf::{FillStyle, Rectangle, Twips};

/// Cells across and down.
const CELLS: usize = 48;
/// Shapes smaller than this (pixels) both ways hide too little to look at.
const LEAST: f32 = 40.0;
/// A cell is covered if less than this of it isn't (square pixels): rounding, not a hole.
const HOLE: f64 = 0.01;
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
        // Each triangle's edges add where it begins and ends along each row of cells.
        let mut areas = vec![0.0f64; (CELLS + 1) * CELLS];
        // In cells from the grid's corner.
        let point = |i: u32| {
            let v = &vertices[i as usize];
            [(v.x - self.x, self.width), (v.y - self.y, self.height)]
                .map(|(at, cell)| (f64::from(at) / f64::from(cell)).clamp(0.0, CELLS as f64))
        };
        for triangle in indices.chunks_exact(3) {
            let [a, b, c] = [point(triangle[0]), point(triangle[1]), point(triangle[2])];
            let turn = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let [b, c] = if turn < 0.0 { [c, b] } else { [b, c] };
            for (from, to) in [(a, b), (b, c), (c, a)] {
                add_edge(&mut areas, from, to);
            }
        }
        for row in areas.chunks_exact_mut(CELLS + 1) {
            let mut sum = 0.0;
            for area in row {
                sum += *area;
                *area = sum;
            }
        }
        let areas = areas.chunks_exact(CELLS + 1).flat_map(|row| &row[..CELLS]);
        let cell = f64::from(self.width) * f64::from(self.height);
        for (covered, area) in self.covered.iter_mut().zip(areas) {
            if (1.0 - area) * cell < HOLE {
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
            // One more row down, all of these would be there and larger.
            let goes_on = |column: usize| row + 1 < CELLS && self.covered[(row + 1) * CELLS + column];
            for left in 0..CELLS {
                let mut height = usize::MAX;
                let mut ends = false;
                // The same from one column further left is larger.
                let beside = if left > 0 { heights[left - 1] } else { 0 };
                for right in left + 1..=CELLS {
                    height = height.min(heights[right - 1]);
                    if height <= beside {
                        break;
                    }
                    ends |= !goes_on(right - 1);
                    if !ends {
                        continue;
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

/// Adds to each cell how much of it, less that of the one before, lies right of an edge (less for
/// edges going down, so that a triangle's edges leave its own area).
fn add_edge(areas: &mut [f64], from: [f64; 2], to: [f64; 2]) {
    if from[1] == to[1] {
        return;
    }
    let (sign, from, to) = if from[1] < to[1] { (-1.0, from, to) } else { (1.0, to, from) };
    let slope = (to[0] - from[0]) / (to[1] - from[1]);
    let x_at = |y: f64| (from[0] + (y - from[1]) * slope).clamp(0.0, CELLS as f64);
    for row in from[1] as usize..(to[1].ceil() as usize).min(CELLS) {
        let (top, bottom) = (from[1].max(row as f64), to[1].min((row + 1) as f64));
        let (x0, x1) = (x_at(top), x_at(bottom));
        let (left, right) = (x0.min(x1), x0.max(x1));
        let height = (bottom - top) * sign;
        let cells = &mut areas[row * (CELLS + 1)..][..CELLS + 1];
        // How much lies right of the edge, up to each cell's right side.
        let mut before = 0.0;
        let mut cell = left as usize;
        while cell < CELLS {
            let end = (cell + 1) as f64;
            let covered = if right <= end {
                end - (left + right) / 2.0
            } else {
                (end - left) * (end - left) / (2.0 * (right - left))
            };
            let here = covered - before;
            // `cells` holds differences: this cell's part, less what the last one had.
            cells[cell] += height * here;
            cells[cell + 1] -= height * here;
            before = covered;
            cell += 1;
            if right <= end {
                // All cells further right are right of the edge.
                cells[cell] += height;
                break;
            }
        }
    }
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
    fn a_tiny_hole_is_no_cover() {
        // All but a triangle of 0.5 square pixels at the middle of the top edge, in a cell of 100.
        let ring: &[[f32; 2]] = &[
            [0.0, 0.0], [235.0, 0.0], [0.0, 480.0],
            [235.0, 0.0], [235.5, 1.0], [0.0, 480.0],
            [235.5, 1.0], [480.0, 480.0], [0.0, 480.0],
            [235.5, 1.0], [236.0, 0.0], [480.0, 480.0],
            [236.0, 0.0], [480.0, 0.0], [480.0, 480.0],
        ];
        let rects = solid(&[(Color::RED, ring)]);
        assert!(!rects.is_empty());
        assert!(rects.iter().all(|r| r[1] >= 10.0 || r[2] <= 230.0 || r[0] >= 240.0), "{rects:?}");
    }

    #[test]
    fn two_halves_over_each_other_hide_nothing_between() {
        let half: &[[f32; 2]] = &[[0.0, 0.0], [5.0, 0.0], [5.0, 480.0], [0.0, 0.0], [5.0, 480.0], [0.0, 480.0]];
        assert_eq!(solid(&[(Color::RED, half), (Color::BLUE, half)]), Vec::<Rect>::new());
    }
}
