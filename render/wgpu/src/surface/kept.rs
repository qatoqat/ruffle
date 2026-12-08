//! Layers drawn the same again (a lantern's glow in every redraw around it) are kept for a while
//! instead: each takes a render pass of its own, of which a room with 31 glows had 31.

use crate::Descriptors;
use crate::damage::list_hash;
use crate::mesh::{DrawType, as_mesh};
use crate::surface::area::{Area, movable};
use crate::surface::target::PoolOrArcTexture;
use fnv::FnvHashMap;
use ruffle_render::commands::{Command, CommandList};

/// A layer's contents, size and samples per pixel.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Key(u64, u32, u32, u32);

impl Key {
    /// `None` if the contents may change without their hash (the pixels of a shape's bitmap
    /// fill) or depend on where they are.
    pub fn new(layer: &CommandList, area: Area, samples: u32) -> Option<Self> {
        (movable(layer) && !has_bitmap_fill(layer))
            .then(|| Self(list_hash(layer), area.width, area.height, samples))
    }

    fn pixels(&self) -> u64 {
        u64::from(self.1) * u64::from(self.2)
    }
}

fn has_bitmap_fill(list: &CommandList) -> bool {
    list.commands.iter().any(|command| match command {
        Command::RenderShape { shape, .. } => as_mesh(shape)
            .draws
            .iter()
            .any(|draw| matches!(draw.draw_type, DrawType::Bitmap { .. })),
        Command::RenderAlphaMask {
            maskee_commands,
            mask_commands,
        } => has_bitmap_fill(maskee_commands) || has_bitmap_fill(mask_commands),
        Command::Blend(list, _) => has_bitmap_fill(list),
        _ => false,
    })
}

/// A drawn layer, and what binds it to draw it as a bitmap.
#[derive(Debug)]
pub struct Layer {
    pub texture: PoolOrArcTexture,
    pub binds: wgpu::BindGroup,
}

impl Layer {
    pub fn new(descriptors: &Descriptors, texture: PoolOrArcTexture) -> Self {
        let binds = descriptors
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                layout: &descriptors.bind_layouts.bitmap,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(texture.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(
                            descriptors.bitmap_samplers.get_sampler(false, false),
                        ),
                    },
                ],
                label: None,
            });
        Self { texture, binds }
    }

    /// The same layer, which must not outlive this one.
    fn share(&self) -> Self {
        let (texture, view) = (self.texture.texture().clone(), self.texture.view().clone());
        Self {
            texture: PoolOrArcTexture::Manual((texture, view)),
            binds: self.binds.clone(),
        }
    }
}

#[derive(Debug)]
struct Entry {
    /// `None` after being drawn once.
    layer: Option<Layer>,
    /// The frame it was last used in.
    used: u64,
}

#[derive(Debug, Default)]
pub struct KeptLayers {
    layers: FnvHashMap<Key, Entry>,
    /// Counts frames drawn.
    frame: u64,
}

impl KeptLayers {
    /// For how many frames a layer is kept unused, and one drawn once remembered.
    const IDLE: u64 = 240;
    const SEEN: u64 = 60;
    /// The most pixels kept (16 MB).
    const MAX_PIXELS: u64 = 4 << 20;

    pub fn get(&mut self, key: Key) -> Option<Layer> {
        let entry = self.layers.get_mut(&key)?;
        entry.used = self.frame;
        entry.layer.as_ref().map(Layer::share)
    }

    /// Keeps a layer just drawn if it was drawn lately too, and returns it to draw with.
    pub fn put(&mut self, key: Key, layer: Layer) -> Layer {
        let kept: u64 = self
            .layers
            .iter()
            .filter(|(_, entry)| entry.layer.is_some())
            .map(|(key, _)| key.pixels())
            .sum();
        match self.layers.get_mut(&key) {
            Some(entry) if kept + key.pixels() <= Self::MAX_PIXELS => {
                entry.layer.insert(layer).share()
            }
            Some(_) => layer,
            None => {
                let used = self.frame;
                self.layers.insert(key, Entry { layer: None, used });
                layer
            }
        }
    }

    /// Starts a frame: forgets what wasn't used lately.
    pub fn next_frame(&mut self) {
        self.frame += 1;
        self.layers.retain(|_, entry| {
            let limit = if entry.layer.is_some() { Self::IDLE } else { Self::SEEN };
            self.frame - entry.used < limit
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruffle_render::commands::{CommandHandler, RenderBlendMode};
    use ruffle_render::matrix::Matrix;
    use swf::{BlendMode, Color};

    #[test]
    fn a_key_is_the_contents_and_size() {
        let list = |color| {
            let mut list = CommandList::new();
            list.draw_rect(color, Matrix::scale(5.0, 5.0));
            list
        };
        let key = |color, width| Key::new(&list(color), Area::whole(width, 128), 1);
        assert!(key(Color::RED, 128).is_some());
        assert_eq!(key(Color::RED, 128), key(Color::RED, 128));
        assert_ne!(key(Color::RED, 128), key(Color::BLUE, 128));
        assert_ne!(key(Color::RED, 128), key(Color::RED, 256));
        // What a blend inside draws may depend on what is outside.
        let mut outer = CommandList::new();
        outer.blend(list(Color::RED), RenderBlendMode::Builtin(BlendMode::Erase));
        assert_eq!(Key::new(&outer, Area::whole(128, 128), 1), None);
    }
}
