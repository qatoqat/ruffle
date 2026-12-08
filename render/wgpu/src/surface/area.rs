//! The part of the target that a layer (a blended or alpha-masked group) covers. Layers are drawn
//! into textures of their own: a room with 31 small lantern glows, each a layer as big as the
//! (supersampled) window, took an integrated GPU 92 ms a frame.

use crate::damage::list_rect;
use ruffle_render::commands::{Command, CommandList, RenderBlendMode};
use ruffle_render::matrix::Matrix;
use ruffle_render::transform::Transform;
use swf::{BlendMode, Twips};

/// Layer sizes are rounded up to this, so that pooled textures get reused.
const STEP: u32 = 128;

/// A rect of the target, in whole pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    pub fn whole(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    /// Makes `layers`, drawn over one another, relative to the part of a `width` x `height` target
    /// that all of them cover, and returns that part. `None` if they cover none.
    pub fn shrink(layers: &mut [&mut CommandList], width: u32, height: u32) -> Option<Self> {
        let mut rect = [0.0, 0.0, width as f32, height as f32];
        for layer in &*layers {
            let Some(r) = movable(layer).then(|| list_rect(layer)).flatten() else {
                return Some(Self::whole(width, height));
            };
            rect = [
                rect[0].max(r[0].floor()),
                rect[1].max(r[1].floor()),
                rect[2].min(r[2].ceil()),
                rect[3].min(r[3].ceil()),
            ];
        }
        if rect[0] >= rect[2] || rect[1] >= rect[3] {
            return None;
        }
        let [x, y, x_max, y_max] = rect.map(|v| v as u32);
        for layer in layers {
            move_by(layer, x, y);
        }
        Some(Self {
            x,
            y,
            width: (x_max - x).next_multiple_of(STEP).min(width - x),
            height: (y_max - y).next_multiple_of(STEP).min(height - y),
        })
    }

    /// The matrix that puts a unit square over this area.
    pub fn matrix(&self) -> Matrix {
        Matrix {
            tx: Twips::from_pixels_i32(self.x as i32),
            ty: Twips::from_pixels_i32(self.y as i32),
            ..Matrix::scale(self.width as f32, self.height as f32)
        }
    }
}

/// Whether the commands draw the same elsewhere: not in perspective, which depends on the middle
/// of the target, and without blends that use the target or a layer further out.
pub fn movable(list: &CommandList) -> bool {
    movable_in(list, false)
}

/// `layer`: whether the commands are all of a Layer that moves with them, which Alpha and Erase
/// cut from.
fn movable_in(list: &CommandList, layer: bool) -> bool {
    let flat = |t: &Transform| t.tz == 0.0 && t.perspective_projection.is_none();
    list.commands.iter().all(|command| match command {
        Command::RenderBitmap { transform, .. } | Command::RenderShape { transform, .. } => {
            flat(transform)
        }
        Command::RenderAlphaMask {
            maskee_commands,
            mask_commands,
        } => movable(maskee_commands) && movable(mask_commands),
        Command::Blend(list, RenderBlendMode::Builtin(mode)) => match mode {
            BlendMode::Layer => movable_in(list, true),
            BlendMode::Alpha | BlendMode::Erase => layer && movable(list),
            _ => movable(list),
        },
        Command::RenderStage3D { .. } | Command::Blend(_, RenderBlendMode::Shader(_)) => false,
        Command::DrawRect { .. }
        | Command::DrawLine { .. }
        | Command::DrawLineRect { .. }
        | Command::PushMask
        | Command::ActivateMask
        | Command::DeactivateMask
        | Command::PopMask => true,
    })
}

/// Moves what the (`movable`) commands draw left and up, by whole pixels.
fn move_by(list: &mut CommandList, x: u32, y: u32) {
    for command in &mut list.commands {
        let matrix = match command {
            Command::RenderBitmap { transform, .. } | Command::RenderShape { transform, .. } => {
                &mut transform.matrix
            }
            Command::DrawRect { matrix, .. }
            | Command::DrawLine { matrix, .. }
            | Command::DrawLineRect { matrix, .. } => matrix,
            Command::RenderAlphaMask {
                maskee_commands,
                mask_commands,
            } => {
                move_by(maskee_commands, x, y);
                move_by(mask_commands, x, y);
                continue;
            }
            Command::Blend(list, _) => {
                move_by(list, x, y);
                continue;
            }
            _ => continue,
        };
        matrix.tx -= Twips::from_pixels_i32(x as i32);
        matrix.ty -= Twips::from_pixels_i32(y as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_render::commands::CommandHandler;
    use swf::Color;

    /// A list that draws a rect.
    fn rect(x: i32, y: i32, width: f32, height: f32) -> CommandList {
        let mut list = CommandList::new();
        let matrix = Matrix {
            tx: Twips::from_pixels_i32(x),
            ty: Twips::from_pixels_i32(y),
            ..Matrix::scale(width, height)
        };
        list.draw_rect(Color::WHITE, matrix);
        list
    }

    fn position(list: &CommandList) -> (f64, f64) {
        let [Command::DrawRect { matrix, .. }] = &list.commands[..] else {
            panic!("not a rect");
        };
        (matrix.tx.to_pixels(), matrix.ty.to_pixels())
    }

    #[test]
    fn a_small_layer_is_moved_to_its_corner() {
        let mut list = rect(1000, 500, 200.0, 100.0);
        let area = Area::shrink(&mut [&mut list], 3840, 2024).unwrap();
        assert!(area.x < 1000 && area.x >= 990 && area.y < 500 && area.y >= 490);
        assert_eq!((area.width, area.height), (256, 128));
        let (x, y) = position(&list);
        assert_eq!((x + f64::from(area.x), y + f64::from(area.y)), (1000.0, 500.0));
    }

    #[test]
    fn layers_stay_inside_the_target() {
        let mut list = rect(900, 590, 5000.0, 60.0);
        let area = Area::shrink(&mut [&mut list], 950, 600).unwrap();
        assert_eq!((area.x + area.width, area.y + area.height), (950, 600));
        let mut list = rect(-50, -50, 5000.0, 60.0);
        let area = Area::shrink(&mut [&mut list], 950, 600).unwrap();
        assert_eq!((area.x, area.y, area.width, area.height), (0, 0, 950, 128));
        assert_eq!(position(&list), (-50.0, -50.0));
        assert_eq!(Area::shrink(&mut [&mut rect(2000, 0, 10.0, 10.0)], 950, 600), None);
        assert_eq!(Area::shrink(&mut [&mut CommandList::new()], 950, 600), None);
    }

    #[test]
    fn a_mask_and_its_content_share_what_both_cover() {
        let (mut content, mut mask) = (rect(0, 0, 900.0, 500.0), rect(300, 200, 50.0, 50.0));
        let area = Area::shrink(&mut [&mut content, &mut mask], 950, 600).unwrap();
        assert_eq!((area.width, area.height), (128, 128));
        assert_eq!(position(&content), (-f64::from(area.x), -f64::from(area.y)));
        let apart = &mut [&mut rect(0, 0, 10.0, 10.0), &mut rect(300, 200, 50.0, 50.0)];
        assert_eq!(Area::shrink(apart, 950, 600), None);
    }

    #[test]
    fn nested_blends_move_along() {
        let blend = |list, mode| {
            let mut outer = CommandList::new();
            outer.blend(list, RenderBlendMode::Builtin(mode));
            outer
        };
        let erased = blend(rect(1000, 500, 200.0, 100.0), BlendMode::Erase);
        for mut list in [
            blend(rect(1000, 500, 200.0, 100.0), BlendMode::Multiply),
            blend(erased, BlendMode::Layer),
        ] {
            let area = Area::shrink(&mut [&mut list], 3840, 2024).unwrap();
            assert_eq!((area.width, area.height), (256, 128));
            while let [Command::Blend(inner, _)] = &list.commands[..] {
                list = inner.clone();
            }
            assert_eq!(position(&list).0 + f64::from(area.x), 1000.0);
        }
    }

    #[test]
    fn what_is_erased_outside_keeps_the_whole_target() {
        let mut list = CommandList::new();
        list.blend(rect(10, 10, 5.0, 5.0), RenderBlendMode::Builtin(BlendMode::Erase));
        let area = Area::shrink(&mut [&mut list], 950, 600).unwrap();
        assert_eq!((area.x, area.y, area.width, area.height), (0, 0, 950, 600));
    }
}
