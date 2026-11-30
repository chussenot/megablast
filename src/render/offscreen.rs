//! Offscreen frames for headless tools (the `snapshot` CLI): a color
//! texture to render into via `Renderer::render_to`, and a readback
//! buffer to copy it to the CPU as tightly packed RGBA8 (sRGB-encoded,
//! i.e. ready for a PNG).

use super::{FrameTarget, Renderer};

/// A `width` x `height` render target in the renderer's format, plus the
/// mappable buffer its pixels are copied into.
pub struct OffscreenTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    width: u32,
    height: u32,
    /// `width * 4` rounded up to `COPY_BYTES_PER_ROW_ALIGNMENT` (256):
    /// texture-to-buffer copies require padded rows.
    padded_bytes_per_row: u32,
}

const BYTES_PER_PIXEL: u32 = 4;

/// Row pitch for a texture-to-buffer copy of a `width`-pixel RGBA8 row.
pub fn padded_bytes_per_row(width: u32) -> u32 {
    let unpadded = width * BYTES_PER_PIXEL;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    unpadded.div_ceil(align) * align
}

/// Drops each row's alignment padding: `height` rows of `padded` bytes in,
/// `height` rows of `width * 4` bytes out.
pub fn strip_row_padding(data: &[u8], width: u32, height: u32, padded: u32) -> Vec<u8> {
    let row = (width * BYTES_PER_PIXEL) as usize;
    let mut out = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        let start = y * padded as usize;
        out.extend_from_slice(&data[start..start + row]);
    }
    out
}

impl OffscreenTarget {
    pub fn new(renderer: &Renderer, width: u32, height: u32) -> Self {
        let device = renderer.device();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen frame"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: renderer.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let padded = padded_bytes_per_row(width);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen readback"),
            size: padded as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            texture,
            view,
            readback,
            width,
            height,
            padded_bytes_per_row: padded,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The target to pass to `Renderer::render_to`.
    pub fn frame_target(&self) -> FrameTarget<'_> {
        FrameTarget {
            view: &self.view,
            width: self.width,
            height: self.height,
        }
    }

    /// Copies the last rendered frame back to the CPU (blocking) as
    /// `width * height * 4` bytes of RGBA8, sRGB-encoded, rows top-down.
    pub fn read_rgba(&self, renderer: &Renderer) -> Result<Vec<u8>, String> {
        let device = renderer.device();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("offscreen readback"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        renderer.queue().submit(std::iter::once(encoder.finish()));

        let (tx, rx) = std::sync::mpsc::channel();
        self.readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("waiting for the GPU failed: {e}"))?;
        rx.recv()
            .map_err(|_| "readback callback never ran".to_string())?
            .map_err(|e| format!("mapping the readback buffer failed: {e}"))?;

        let mut pixels = {
            let mapped = self
                .readback
                .get_mapped_range(..)
                .map_err(|e| format!("reading the mapped buffer failed: {e:?}"))?;
            strip_row_padding(&mapped, self.width, self.height, self.padded_bytes_per_row)
        };
        self.readback.unmap();

        // A BGRA renderer (not the headless default) still yields RGBA.
        if matches!(
            renderer.format(),
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        ) {
            for px in pixels.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
        }
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_padded_to_256_bytes() {
        assert_eq!(padded_bytes_per_row(600), 2560);
        assert_eq!(padded_bytes_per_row(1200), 4864);
        assert_eq!(padded_bytes_per_row(64), 256);
    }

    #[test]
    fn strip_row_padding_keeps_only_pixel_bytes() {
        // 2x2 image, rows padded to 12 bytes.
        let data = [
            1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, //
            9, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0,
        ];
        assert_eq!(
            strip_row_padding(&data, 2, 2, 12),
            (1..=16).collect::<Vec<u8>>()
        );
    }
}
