//! Gradient fills share pages: one texture with a color ramp per row, one uniform array, one bind
//! group. An avatar item animated with gradients brings thousands of different ones, and a
//! texture, view and bind group for each cost about 10 KB of heap (wgpu's and the driver's).

use crate::{Descriptors, GradientUniforms};
use fnv::FnvHashMap;
use ruffle_render::tessellator::Gradient;
use std::sync::{Arc, Weak};
use swf::GradientRecord;

/// How big to make gradient ramps. Larger will keep more detail, but be slower and use more memory.
const GRADIENT_SIZE: usize = 256;

/// Gradients in a page (as in `gradient.wgsl`). A power of two, so that the middle of a row is an
/// exact texture coordinate and neighboring rows never blend in.
pub const PAGE_GRADIENTS: u32 = 64;

/// Hands out places in pages of `PAGE_GRADIENTS`, the same one for equal keys. A place is never
/// given to another key (a recorded pass may still draw from it); a page goes when nothing
/// holds it any more.
#[derive(Debug)]
struct Places<K, P> {
    places: FnvHashMap<K, (Weak<P>, u32)>,
    /// The page being filled, and how many of its places are taken.
    current: Option<(Arc<P>, u32)>,
    /// Places of gone pages are dropped when there are this many in all.
    sweep_at: usize,
}

impl<K: Eq + std::hash::Hash, P> Places<K, P> {
    const MIN_SWEEP: usize = 4 * PAGE_GRADIENTS as usize;

    fn new() -> Self {
        Self {
            places: Default::default(),
            current: None,
            sweep_at: Self::MIN_SWEEP,
        }
    }

    /// `key`'s page and place; `fill` writes its contents if it is new.
    fn place(
        &mut self,
        key: K,
        new_page: impl FnOnce() -> P,
        fill: impl FnOnce(&K, &P, u32),
    ) -> (Arc<P>, u32) {
        if let Some((page, place)) = self.places.get(&key)
            && let Some(page) = page.upgrade()
        {
            return (page, *place);
        }
        let (page, place) = match self.current.take() {
            Some((page, taken)) if taken < PAGE_GRADIENTS => (page, taken),
            _ => (Arc::new(new_page()), 0),
        };
        self.current = Some((page.clone(), place + 1));
        fill(&key, &page, place);
        if self.places.len() >= self.sweep_at {
            self.places.retain(|_, (page, _)| page.strong_count() > 0);
            self.places.shrink_to_fit();
            self.sweep_at = (2 * self.places.len()).max(Self::MIN_SWEEP);
        }
        self.places.insert(key, (Arc::downgrade(&page), place));
        (page, place)
    }
}

#[derive(Debug)]
pub struct GradientPage {
    ramps: wgpu::Texture,
    uniforms: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
}

impl GradientPage {
    fn new(descriptors: &Descriptors) -> Self {
        let device = &descriptors.device;
        let ramps = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Gradient ramps"),
            size: wgpu::Extent3d {
                width: GRADIENT_SIZE as u32,
                height: PAGE_GRADIENTS,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Gradient uniforms"),
            size: GradientUniforms::PAGE_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &descriptors.bind_layouts.gradient,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &ramps.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(
                        descriptors.bitmap_samplers.get_sampler(false, true),
                    ),
                },
            ],
            label: Some("Gradient page"),
        });
        Self {
            ramps,
            uniforms,
            bind_group,
        }
    }

    fn write(&self, queue: &wgpu::Queue, place: u32, uniforms: GradientUniforms, ramp: &[u8]) {
        queue.write_buffer(
            &self.uniforms,
            u64::from(place) * size_of::<GradientUniforms>() as u64,
            bytemuck::bytes_of(&uniforms),
        );
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.ramps,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: place,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            ramp,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * GRADIENT_SIZE as u32),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: GRADIENT_SIZE as u32,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// What makes two gradients the same: the uniforms (as bits) and the color stops.
type Key = ([u32; 4], Vec<GradientRecord>);

/// Where a gradient is: its page, and which of the page's gradients it is.
#[derive(Debug, Clone)]
pub struct PlacedGradient {
    pub page: Arc<GradientPage>,
    pub place: u32,
}

#[derive(Debug)]
pub struct Gradients(Places<Key, GradientPage>);

impl Gradients {
    pub fn new() -> Self {
        Self(Places::new())
    }

    pub fn place(&mut self, descriptors: &Descriptors, gradient: Gradient) -> PlacedGradient {
        let linear_rgb = gradient.interpolation == swf::GradientInterpolation::LinearRgb;
        let uniforms = GradientUniforms::from(&gradient);
        let (page, place) = self.0.place(
            (bytemuck::cast(uniforms), gradient.records),
            || GradientPage::new(descriptors),
            |(_, records), page, place| {
                page.write(
                    &descriptors.queue,
                    place,
                    uniforms,
                    &ramp(linear_rgb, records),
                );
            },
        );
        PlacedGradient { page, place }
    }
}

/// Converts an RGBA color from sRGB space to linear color space.
fn srgb_to_linear(color: f32) -> f32 {
    if color <= 0.04045 {
        color / 12.92
    } else {
        f32::powf((color + 0.055) / 1.055, 2.4)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The gradient's colors (RGBA) from ratio 0 to 255.
fn ramp(linear_rgb: bool, records: &[GradientRecord]) -> [u8; GRADIENT_SIZE * 4] {
    if records.is_empty() {
        [0; GRADIENT_SIZE * 4]
    } else {
        let mut colors = [0; GRADIENT_SIZE * 4];
        let mut last = 0;
        let mut next;

        let convert = if linear_rgb {
            |c| srgb_to_linear(c / 255.0) * 255.0
        } else {
            |c| c
        };

        for t in 0..GRADIENT_SIZE {
            if last + 1 < records.len() && t > records[last + 1].ratio as usize {
                last += 1;
            }
            next = (last + 1).min(records.len() - 1);

            assert!(last == next || last + 1 == next);

            let last_record = &records[last];
            let next_record = &records[next];

            let a = if t <= last_record.ratio as usize || last_record.ratio == next_record.ratio {
                // We are before the first gradient record,
                // or this record's ratio is equal to the next one,
                // meaning we need to do a full stop of this color for 1 pixel.
                0.0
            } else if t > next_record.ratio as usize {
                // We are after the last record
                1.0
            } else {
                (t as f32 - last_record.ratio as f32)
                    / (next_record.ratio as f32 - last_record.ratio as f32)
            };

            colors[t * 4] = lerp(
                convert(last_record.color.r as f32),
                convert(next_record.color.r as f32),
                a,
            ) as u8;
            colors[(t * 4) + 1] = lerp(
                convert(last_record.color.g as f32),
                convert(next_record.color.g as f32),
                a,
            ) as u8;
            colors[(t * 4) + 2] = lerp(
                convert(last_record.color.b as f32),
                convert(next_record.color.b as f32),
                a,
            ) as u8;
            colors[(t * 4) + 3] =
                lerp(last_record.color.a as f32, next_record.color.a as f32, a) as u8;
        }

        colors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places `key` (its page is numbered by `made`); returns page, place and whether it was new.
    fn place(places: &mut Places<u32, u32>, made: &mut u32, key: u32) -> (Arc<u32>, u32, bool) {
        let mut new = false;
        let (page, place) = places.place(
            key,
            || {
                *made += 1;
                *made
            },
            |_, _, _| new = true,
        );
        (page, place, new)
    }

    #[test]
    fn thousands_of_gradients_take_few_pages() {
        let (mut places, mut made) = (Places::new(), 0);
        let held: Vec<_> = (0..6400)
            .map(|k| place(&mut places, &mut made, k))
            .collect();
        assert_eq!(made, 6400 / PAGE_GRADIENTS);
        let distinct: std::collections::HashSet<_> = held.iter().map(|h| (*h.0, h.1)).collect();
        assert_eq!(distinct.len(), 6400);
        assert!(held.iter().all(|h| h.1 < PAGE_GRADIENTS && h.2));
        // The same gradient again: the same place, nothing written.
        let again = place(&mut places, &mut made, 70);
        assert_eq!(
            (again.0, again.1, again.2),
            (held[70].0.clone(), held[70].1, false)
        );
        assert_eq!(made, 6400 / PAGE_GRADIENTS);
    }

    #[test]
    fn unused_pages_go_and_places_are_not_reused() {
        let (mut places, mut made) = (Places::new(), 0);
        let first = Arc::downgrade(&place(&mut places, &mut made, 0).0);
        for k in 1..100_000 {
            let (page, at, new) = place(&mut places, &mut made, k);
            assert!(new);
            assert_eq!((*page, at), (k / PAGE_GRADIENTS + 1, k % PAGE_GRADIENTS));
        }
        assert!(first.upgrade().is_none());
        assert!(places.places.len() <= Places::<u32, u32>::MIN_SWEEP);
        // A gradient whose page went is placed (and written) anew.
        assert!(place(&mut places, &mut made, 0).2);
    }
}
