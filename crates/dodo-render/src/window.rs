//! 네이티브 창 표면. 렌더 스레드 하나가 소유하고 모든 호출을 직렬화한다.

use crate::gpu::{Gpu, GpuOptions, RenderError, create_instance, create_instance_with_backends};
use crate::renderer::{Frame, Renderer, is_srgb, texture};
use std::sync::Arc;
use wgpu::rwh::{HasDisplayHandle, HasWindowHandle};

/// 창 핸들의 수명을 보장하는 소유자. 표면이 해제된 뒤에 드롭된다.
pub trait NativeWindow: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static {}
impl<T: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static> NativeWindow for T {}

/// sRGB를 지원하지 않는 표면에 쓰는 중간 텍스처와 변환 패스.
struct Blit {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    target: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

struct Attached {
    // 필드 순서 = 해제 순서. 표면을 먼저 버리고 창 참조를 놓는다.
    surface: wgpu::Surface<'static>,
    window: Arc<dyn NativeWindow>,
    config: Option<wgpu::SurfaceConfiguration>,
    blit: Option<Blit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presented {
    Yes,
    /// 창이 없거나 크기가 0이거나 이번 프레임을 얻지 못했다.
    Skipped,
}

pub struct WindowRenderer {
    instance: wgpu::Instance,
    options: GpuOptions,
    attached: Option<Attached>,
    renderer: Option<Renderer>,
    /// Android에서 Vulkan이 실패해 GLES 단독 인스턴스로 바꿨는지.
    using_gl_fallback: bool,
}

impl Default for WindowRenderer {
    fn default() -> Self {
        Self::new(GpuOptions::default())
    }
}

/// 네이티브 창을 표면 생성에 넘기기 위한 얇은 래퍼.
struct Shared(Arc<dyn NativeWindow>);

impl HasWindowHandle for Shared {
    fn window_handle(&self) -> Result<wgpu::rwh::WindowHandle<'_>, wgpu::rwh::HandleError> {
        self.0.window_handle()
    }
}
impl HasDisplayHandle for Shared {
    fn display_handle(&self) -> Result<wgpu::rwh::DisplayHandle<'_>, wgpu::rwh::HandleError> {
        self.0.display_handle()
    }
}

impl WindowRenderer {
    pub fn new(options: GpuOptions) -> Self {
        Self { instance: create_instance(), options, attached: None, renderer: None, using_gl_fallback: false }
    }

    /// 새 창을 연결한다. 기존 창은 먼저 완전히 해제한다.
    pub fn attach(&mut self, window: Arc<dyn NativeWindow>) -> Result<(), RenderError> {
        self.detach();
        let surface =
            self.instance.create_surface(Shared(window.clone())).map_err(|e| RenderError::Surface(e.to_string()))?;
        self.attached = Some(Attached { surface, window, config: None, blit: None });
        Ok(())
    }

    /// 진행 중인 GPU 작업을 마친 뒤 표면과 창 참조를 놓는다. 장치와 파이프라인은 재사용한다.
    pub fn detach(&mut self) {
        if let (Some(_), Some(r)) = (&self.attached, &self.renderer) {
            let _ = r.gpu.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(1)),
            });
        }
        self.attached = None;
    }

    /// Vulkan 단독으로 시작하는 Android에서만, 한 번만 GLES로 내려간다.
    fn can_fall_back(&self) -> bool {
        cfg!(target_os = "android") && !self.using_gl_fallback
    }

    fn fallback_to_gl(&mut self, window: Arc<dyn NativeWindow>, width: u32, height: u32) -> Result<(), RenderError> {
        self.attached = None;
        self.renderer = None;
        self.instance = create_instance_with_backends(wgpu::Backends::GL);
        self.using_gl_fallback = true;
        self.attach(window)?;
        self.resize(width, height)
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        let Some(a) = &mut self.attached else { return Ok(()) };
        if width == 0 || height == 0 {
            a.config = None;
            return Ok(());
        }
        // 장치가 이 표면과 호환되지 않거나 손상됐으면 새로 만든다.
        let usable = self
            .renderer
            .as_ref()
            .is_some_and(|r| !r.gpu.is_broken() && !a.surface.get_capabilities(&r.gpu.adapter).formats.is_empty());
        if !usable {
            self.renderer = None;
            a.blit = None;
        }
        let existing_format = self.renderer.as_ref().map(|r| r.format());
        let window = a.window.clone();
        let mut owned_gpu = if self.renderer.is_none() {
            match Gpu::new(&self.instance, Some(&a.surface), self.options) {
                Ok(gpu) => Some(gpu),
                Err(e) if self.can_fall_back() => {
                    log::warn!("Vulkan 장치 생성 실패({e}), GLES 단독 인스턴스로 폴백합니다");
                    return self.fallback_to_gl(window, width, height);
                }
                Err(e) => return Err(e),
            }
        } else {
            None
        };
        let Some(a) = &self.attached else { return Ok(()) };
        let gpu = self.renderer.as_ref().map(|r| &r.gpu).or(owned_gpu.as_ref()).expect("gpu");
        let caps = a.surface.get_capabilities(&gpu.adapter);
        let preferred = [
            wgpu::TextureFormat::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Bgra8Unorm,
        ];
        let format = preferred
            .into_iter()
            .find(|f| caps.formats.contains(f))
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| RenderError::Surface("지원하는 표면 형식이 없습니다".into()))?;
        let limit = gpu.max_texture_size();
        let Some(default_config) = a.surface.get_default_config(&gpu.adapter, width.min(limit), height.min(limit))
        else {
            if self.can_fall_back() {
                log::warn!("Vulkan 표면 구성 실패, GLES 단독 인스턴스로 폴백합니다");
                drop(owned_gpu);
                return self.fallback_to_gl(window, width, height);
            }
            return Err(RenderError::Surface("표면을 구성할 수 없습니다".into()));
        };
        let config = wgpu::SurfaceConfiguration { present_mode: wgpu::PresentMode::Fifo, format, ..default_config };
        let scene_format = if is_srgb(format) { format } else { wgpu::TextureFormat::Rgba8UnormSrgb };
        log::info!("표면 구성: {}x{}, 표면={format:?}, 씬={scene_format:?}", config.width, config.height);
        if existing_format != Some(scene_format) {
            let gpu = owned_gpu.take().or_else(|| self.renderer.take().map(|r| r.gpu)).expect("gpu");
            self.renderer = Some(Renderer::new(gpu, scene_format)?);
        }
        let (Some(r), Some(a)) = (&self.renderer, &mut self.attached) else { return Ok(()) };
        a.surface.configure(&r.gpu.device, &config);
        a.blit = (!is_srgb(format)).then(|| Blit::new(&r.gpu, format, [config.width, config.height]));
        a.config = Some(config);
        Ok(())
    }

    pub fn render(&mut self, frame: &Frame) -> Result<Presented, RenderError> {
        use wgpu::CurrentSurfaceTexture as Current;
        for attempt in 0..2 {
            let (Some(a), Some(r)) = (&self.attached, &mut self.renderer) else { return Ok(Presented::Skipped) };
            let Some(config) = &a.config else { return Ok(Presented::Skipped) };
            let size = [config.width, config.height];
            let lost = r.gpu.is_broken();
            let current = if lost { Current::Lost } else { a.surface.get_current_texture() };
            let (output, stale) = match current {
                Current::Success(t) => (t, false),
                Current::Suboptimal(t) => (t, true),
                Current::Timeout | Current::Occluded => return Ok(Presented::Skipped),
                Current::Outdated | Current::Lost | Current::Validation if attempt == 0 => {
                    let window = a.window.clone();
                    if !matches!(current, Current::Outdated) {
                        self.attach(window)?;
                    }
                    self.resize(size[0], size[1])?;
                    continue;
                }
                _ => return Err(RenderError::Surface("표면을 복구할 수 없습니다".into())),
            };
            let view = output.texture.create_view(&Default::default());
            match a.blit.as_ref().and_then(|b| Some((b, b.target.as_ref()?))) {
                Some((blit, (scene, group))) => {
                    let commands = r.encode(frame, scene, size);
                    let convert = blit.encode(&r.gpu, &view, group);
                    r.gpu.queue.submit([commands, convert]);
                }
                None => {
                    let commands = r.encode(frame, &view, size);
                    r.gpu.queue.submit([commands]);
                }
            }
            r.gpu.queue.present(output);
            if stale {
                self.resize(size[0], size[1])?;
            }
            return Ok(Presented::Yes);
        }
        Ok(Presented::Skipped)
    }
}

impl Blit {
    fn new(gpu: &Gpu, format: wgpu::TextureFormat, size: [u32; 2]) -> Self {
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blit"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/blit.wgsl").into()),
        });
        let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let mut blit = Self { pipeline, layout, target: None };
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let view =
            texture(gpu, "scene", size, 1, wgpu::TextureFormat::Rgba8UnormSrgb, usage).create_view(&Default::default());
        let group = blit.group(gpu, &view);
        blit.target = Some((view, group));
        blit
    }

    fn group(&self, gpu: &Gpu, view: &wgpu::TextureView) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blit"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }],
        })
    }

    fn encode(&self, gpu: &Gpu, target: &wgpu::TextureView, group: &wgpu::BindGroup) -> wgpu::CommandBuffer {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 비 sRGB 표면 합성이 sRGB 타깃과 같은 바이트를 만드는지 한 색으로 확인한다.
    #[test]
    fn blit_encodes_srgb() {
        let gpu = Gpu::new(&create_instance(), None, GpuOptions { msaa: false }).unwrap();
        let blit = Blit::new(&gpu, wgpu::TextureFormat::Rgba8Unorm, [64, 1]);
        let (scene, group) = blit.target.as_ref().unwrap();
        let output = texture(
            &gpu,
            "out",
            [64, 1],
            1,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let mut r = Renderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb).unwrap();
        let commands = r.encode(&Frame::Empty, scene, [64, 1]);
        let convert = blit.encode(&r.gpu, &output.create_view(&Default::default()), group);
        let buffer = r.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut copy = r.gpu.device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256), rows_per_image: None };
        copy.copy_texture_to_buffer(
            output.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
            output.size(),
        );
        r.gpu.queue.submit([commands, convert, copy.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
        r.gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let data = buffer.get_mapped_range(..).unwrap();
        for (a, b) in data[..3].iter().zip([0x0F, 0x14, 0x1B]) {
            assert!(a.abs_diff(b) <= 1, "{:?}", &data[..4]);
        }
        assert!(!r.gpu.is_broken());
    }

    /// 창이 없을 때의 크기 변경·렌더·중복 해제는 모두 무해하다.
    #[test]
    fn detached_window_is_inert() {
        let mut w = WindowRenderer::default();
        w.detach();
        w.resize(0, 0).unwrap();
        w.resize(100, 100).unwrap();
        assert_eq!(w.render(&Frame::Empty).unwrap(), Presented::Skipped);
        w.detach();
    }
}
