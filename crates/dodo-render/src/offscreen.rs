//! 창 없이 텍스처에 렌더하고 픽셀을 읽는다.

use crate::gpu::{Gpu, GpuOptions, RenderError, create_instance};
use crate::renderer::{Frame, Renderer, texture};

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Image {
    pub width: u32,
    pub height: u32,
    /// 빈틈없이 채운 sRGB RGBA8.
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }
}

pub struct Offscreen {
    pub renderer: Renderer,
}

impl Offscreen {
    pub fn new(options: GpuOptions) -> Result<Self, RenderError> {
        let gpu = Gpu::new(&create_instance(), None, options)?;
        Ok(Self { renderer: Renderer::new(gpu, FORMAT)? })
    }

    pub fn render(&mut self, frame: &Frame, width: u32, height: u32) -> Result<Image, RenderError> {
        let failed = |e: String| RenderError::Readback(e);
        let target = texture(
            &self.renderer.gpu,
            "offscreen",
            [width, height],
            1,
            FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let commands = self.renderer.encode(frame, &target.create_view(&Default::default()), [width, height]);
        let gpu = &self.renderer.gpu;
        let row = width * 4;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut copy = gpu.device.create_command_encoder(&Default::default());
        copy.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            target.size(),
        );
        gpu.queue.submit([commands, copy.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        gpu.device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: None })
            .map_err(|e| failed(e.to_string()))?;
        rx.recv().map_err(|e| failed(e.to_string()))?.map_err(|e| failed(e.to_string()))?;
        let data = buffer.get_mapped_range(..).map_err(|e| failed(e.to_string()))?;
        let rgba = data.chunks(padded as usize).flat_map(|r| &r[..row as usize]).copied().collect();
        if gpu.is_broken() {
            return Err(failed("GPU 검증 오류가 발생했습니다".into()));
        }
        Ok(Image { width, height, rgba })
    }
}
