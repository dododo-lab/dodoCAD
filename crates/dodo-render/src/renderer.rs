use crate::color::{self, linear};
use crate::draw_list::{DrawCmd, DrawList, SegmentInstance, TriVertex};
use crate::font::{ATLAS_SIZE, FontAtlas};
use crate::gpu::{Gpu, RenderError};
use crate::scene2d::{self, Loupe, Scene2D};
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use dodo_core::{Camera2D, Camera3D, Mesh, Vec2};
use glam::{DMat4, DVec3, Mat4};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy)]
pub struct Scene3D<'a> {
    pub mesh: &'a Mesh,
    /// 메시가 바뀔 때마다 달라지는 값. 같으면 GPU 버퍼를 다시 만들지 않는다.
    pub mesh_revision: u64,
    pub camera: Camera3D,
    /// 바닥 격자의 간격. 2D 격자·스냅과 같은 문서 값을 넘긴다.
    pub grid_step_mm: f64,
    pub show_grid: bool,
    pub density: f64,
}

pub enum Frame<'a> {
    Plan(Scene2D<'a>),
    Solid(Scene3D<'a>),
    /// 돌출할 단면이 없을 때의 빈 배경.
    Empty,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GridUniform {
    size_px: [f32; 2],
    center_cells: [f32; 2],
    axis_px: [f32; 2],
    px_per_cell: f32,
    blend: f32,
    axis_half_px: f32,
    show_lines: f32,
    pad: [f32; 2],
    colors: [[f32; 4]; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    clip_from_local: [[f32; 4]; 4],
    size_px: [f32; 2],
    extra_px: f32,
    pad: f32,
    highlight: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SceneUniform {
    mvp: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    normal_matrix: [[f32; 4]; 4],
    eye: [f32; 4],
    light: [f32; 4],
    albedo: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Overlay3D {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    grid_origin: [f32; 4],
    params: [f32; 4],
    screen: [f32; 4],
    colors: [[f32; 4]; 5],
}

/// 유니폼 버퍼와 그 바인드 그룹.
struct Uniform {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Uniform {
    fn new<T: Pod>(gpu: &Gpu, layout: &wgpu::BindGroupLayout, label: &str) -> Self {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size_of::<T>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        Self { buffer, group }
    }
}

/// 필요할 때만 커지는 정점 버퍼.
struct GrowBuffer {
    buffer: Option<wgpu::Buffer>,
    label: &'static str,
}

impl GrowBuffer {
    fn write(&mut self, gpu: &Gpu, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let needed = data.len() as u64;
        if self.buffer.as_ref().is_none_or(|b| b.size() < needed) {
            self.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: needed.next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(b) = &self.buffer {
            gpu.queue.write_buffer(b, 0, data);
        }
    }
}

/// 2D 패스 하나(본 화면 또는 루페)의 GPU 자원.
struct PlanResources {
    grid: Uniform,
    camera: Uniform,
    segments: GrowBuffer,
    triangles: GrowBuffer,
    commands: Vec<DrawCmd>,
}

struct MeshBuffers {
    revision: u64,
    center: DVec3,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    edges: wgpu::Buffer,
    edge_count: u32,
}

/// 크기에 종속된 첨부. 크기가 바뀌면 다시 만든다.
struct Attachments {
    size: [u32; 2],
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

struct LoupeTarget {
    size: u32,
    view: wgpu::TextureView,
    msaa: Option<wgpu::TextureView>,
    group: wgpu::BindGroup,
}

pub struct Renderer {
    pub gpu: Gpu,
    format: wgpu::TextureFormat,
    samples: u32,
    depth_format: wgpu::TextureFormat,
    grid_pipeline: wgpu::RenderPipeline,
    segment_pipeline: wgpu::RenderPipeline,
    triangle_pipeline: wgpu::RenderPipeline,
    loupe_pipeline: wgpu::RenderPipeline,
    mesh_pipeline: wgpu::RenderPipeline,
    floor_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::RenderPipeline,
    image_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas: FontAtlas,
    atlas_texture: wgpu::Texture,
    atlas_group: wgpu::BindGroup,
    main: PlanResources,
    loupe: PlanResources,
    loupe_target: Option<LoupeTarget>,
    loupe_quad: GrowBuffer,
    scene_uniform: Uniform,
    overlay_uniform: Uniform,
    mesh: Option<MeshBuffers>,
    /// 이번 프레임의 역투영이 유효해 바닥을 그릴 수 있는지.
    floor_ready: bool,
    attachments: Option<Attachments>,
}

const SEGMENT_ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32, 4 => Uint32, 5 => Float32x2, 6 => Float32x2
];
const TRIANGLE_ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
const VEC3_PAIR: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];

struct PipelineSpec<'a> {
    label: &'a str,
    module: &'a wgpu::ShaderModule,
    entries: [&'a str; 2],
    layouts: &'a [Option<&'a wgpu::BindGroupLayout>],
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    topology: wgpu::PrimitiveTopology,
    cull: bool,
    blend: bool,
    /// 비교 함수와 깊이 쓰기 여부. 2D는 깊이를 쓰지 않는다.
    depth: Option<(wgpu::CompareFunction, bool)>,
}

struct Formats {
    color: wgpu::TextureFormat,
    depth: wgpu::TextureFormat,
    samples: u32,
}

fn pipeline(gpu: &Gpu, f: &Formats, s: PipelineSpec) -> wgpu::RenderPipeline {
    let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(s.label),
        bind_group_layouts: s.layouts,
        ..Default::default()
    });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(s.label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: s.module,
            entry_point: Some(s.entries[0]),
            compilation_options: Default::default(),
            buffers: s.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: s.topology,
            cull_mode: s.cull.then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: s.depth.map(|(compare, write)| wgpu::DepthStencilState {
            format: f.depth,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState { count: f.samples, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: s.module,
            entry_point: Some(s.entries[1]),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: f.color,
                blend: s.blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn texture(
    gpu: &Gpu,
    label: &str,
    size: [u32; 2],
    samples: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        texture_binding_view_dimension: None,
        view_formats: &[],
    })
}

pub(crate) fn is_srgb(format: wgpu::TextureFormat) -> bool {
    format.has_srgb_suffix()
}

fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&Default::default())
}

impl Renderer {
    /// `format`은 sRGB 색상 타깃이어야 한다. 비 sRGB 표면은 [`crate::window`]가 최종 합성으로 변환한다.
    pub fn new(gpu: Gpu, format: wgpu::TextureFormat) -> Result<Self, RenderError> {
        debug_assert!(is_srgb(format));
        use wgpu::TextureFormat::{Depth24Plus, Depth32Float};
        let depth_format = if gpu.supports(Depth24Plus, 1) { Depth24Plus } else { Depth32Float };
        let samples = if gpu.options.msaa && gpu.supports(format, 4) && gpu.supports(depth_format, 4) { 4 } else { 1 };
        let f = Formats { color: format, depth: depth_format, samples };
        let device = &gpu.device;

        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("uniform"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("image"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let [grid, cad, triangles, extrude, scene, _] = crate::SHADERS.map(|(label, source)| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        });
        use wgpu::PrimitiveTopology::{TriangleList, TriangleStrip};
        let one = [Some(&uniform_layout)];
        let two = [Some(&uniform_layout), Some(&image_layout)];
        let buffer = |stride: usize, step_mode, attributes| {
            [Some(wgpu::VertexBufferLayout { array_stride: stride as u64, step_mode, attributes })]
        };
        let segment_buffers =
            buffer(size_of::<SegmentInstance>(), wgpu::VertexStepMode::Instance, &SEGMENT_ATTRIBUTES[..]);
        let triangle_buffers = buffer(size_of::<TriVertex>(), wgpu::VertexStepMode::Vertex, &TRIANGLE_ATTRIBUTES[..]);
        let mesh_buffers = buffer(24, wgpu::VertexStepMode::Vertex, &VEC3_PAIR[..]);
        let edge_buffers = buffer(24, wgpu::VertexStepMode::Instance, &VEC3_PAIR[..]);

        let plan = PipelineSpec {
            label: "grid",
            module: &grid,
            entries: ["vs_main", "fs_main"],
            layouts: &one,
            buffers: &[],
            topology: TriangleList,
            cull: false,
            blend: false,
            depth: None,
        };
        let segment_pipeline = pipeline(
            &gpu,
            &f,
            PipelineSpec {
                label: "cad_2d",
                module: &cad,
                buffers: &segment_buffers,
                topology: TriangleStrip,
                blend: true,
                ..plan
            },
        );
        let triangle_spec = PipelineSpec {
            label: "triangles",
            module: &triangles,
            layouts: &two,
            buffers: &triangle_buffers,
            blend: true,
            ..plan
        };
        let loupe_pipeline =
            pipeline(&gpu, &f, PipelineSpec { label: "loupe", entries: ["vs_main", "fs_loupe"], ..triangle_spec });
        let triangle_pipeline = pipeline(&gpu, &f, triangle_spec);
        let mesh_pipeline = pipeline(
            &gpu,
            &f,
            PipelineSpec {
                label: "extrude_3d",
                module: &extrude,
                buffers: &mesh_buffers,
                cull: true,
                depth: Some((wgpu::CompareFunction::Less, true)),
                ..plan
            },
        );
        let floor_pipeline = pipeline(
            &gpu,
            &f,
            PipelineSpec {
                label: "floor",
                module: &scene,
                entries: ["vs_floor", "fs_floor"],
                blend: true,
                depth: Some((wgpu::CompareFunction::Less, false)),
                ..plan
            },
        );
        let edge_pipeline = pipeline(
            &gpu,
            &f,
            PipelineSpec {
                label: "edges",
                module: &scene,
                entries: ["vs_edge", "fs_edge"],
                buffers: &edge_buffers,
                topology: TriangleStrip,
                blend: true,
                depth: Some((wgpu::CompareFunction::LessEqual, false)),
                ..plan
            },
        );
        let grid_pipeline = pipeline(&gpu, &f, plan);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let atlas_texture = texture(
            &gpu,
            "font atlas",
            [ATLAS_SIZE; 2],
            1,
            wgpu::TextureFormat::R8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let atlas_group = image_group(&gpu, &image_layout, &view(&atlas_texture), &sampler);
        let plan_resources = || PlanResources {
            grid: Uniform::new::<GridUniform>(&gpu, &uniform_layout, "grid"),
            camera: Uniform::new::<CameraUniform>(&gpu, &uniform_layout, "camera"),
            segments: GrowBuffer { buffer: None, label: "segments" },
            triangles: GrowBuffer { buffer: None, label: "triangles" },
            commands: vec![],
        };
        Ok(Self {
            main: plan_resources(),
            loupe: plan_resources(),
            loupe_target: None,
            loupe_quad: GrowBuffer { buffer: None, label: "loupe quad" },
            scene_uniform: Uniform::new::<SceneUniform>(&gpu, &uniform_layout, "scene"),
            overlay_uniform: Uniform::new::<Overlay3D>(&gpu, &uniform_layout, "overlay 3d"),
            format,
            samples,
            depth_format,
            grid_pipeline,
            segment_pipeline,
            triangle_pipeline,
            loupe_pipeline,
            mesh_pipeline,
            floor_pipeline,
            edge_pipeline,
            image_layout,
            sampler,
            atlas: FontAtlas::new(),
            atlas_texture,
            atlas_group,
            mesh: None,
            floor_ready: false,
            attachments: None,
            gpu,
        })
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }
    pub fn samples(&self) -> u32 {
        self.samples
    }
    pub fn depth_format(&self) -> wgpu::TextureFormat {
        self.depth_format
    }

    /// 한 프레임을 `target`(단일 샘플, [`Self::format`])에 기록하는 명령을 인코딩한다.
    pub fn encode(&mut self, frame: &Frame, target: &wgpu::TextureView, size: [u32; 2]) -> wgpu::CommandBuffer {
        let viewport = Vec2::new(f64::from(size[0]), f64::from(size[1]));
        self.resize(size);
        let mut encoder =
            self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        match frame {
            Frame::Plan(scene) => {
                self.prepare_plan(scene, viewport);
                if let Some(l) = scene.overlay.loupe {
                    self.draw_loupe_content(&mut encoder);
                    self.prepare_loupe_quad(&l);
                }
                let mut pass = self.pass(&mut encoder, target, false);
                self.draw_plan(&mut pass, &self.main);
                if scene.overlay.loupe.is_some() {
                    self.draw_loupe_quad(&mut pass);
                }
            }
            Frame::Solid(scene) => {
                self.prepare_solid(scene, viewport);
                let mut pass = self.pass(&mut encoder, target, true);
                self.draw_solid(&mut pass, scene.show_grid);
            }
            Frame::Empty => drop(self.pass(&mut encoder, target, false)),
        }
        encoder.finish()
    }

    fn resize(&mut self, size: [u32; 2]) {
        if self.attachments.as_ref().is_some_and(|a| a.size == size) {
            return;
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        self.attachments = Some(Attachments {
            size,
            msaa: (self.samples > 1).then(|| view(&texture(&self.gpu, "msaa", size, self.samples, self.format, usage))),
            depth: view(&texture(&self.gpu, "depth", size, self.samples, self.depth_format, usage)),
        });
    }

    fn pass<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: bool,
    ) -> wgpu::RenderPass<'e> {
        let a = self.attachments.as_ref().expect("encode가 먼저 첨부를 만든다");
        begin_pass(encoder, target, a.msaa.as_ref(), depth.then_some(&a.depth))
    }

    fn prepare_plan(&mut self, scene: &Scene2D, viewport: Vec2) {
        let loupe = scene.overlay.loupe.map(|l| {
            let size = l.diameter_px.round().max(1.0);
            let camera = Camera2D {
                center: scene.camera.screen_to_world(l.focus_px, viewport),
                px_per_mm: (scene.camera.px_per_mm * l.zoom).min(Camera2D::MAX_SCALE),
            };
            (Scene2D { camera, ..*scene }, Vec2::splat(size))
        });
        let build = |atlas: &mut FontAtlas| {
            let main = scene2d::build(scene, viewport, atlas, true);
            let magnified = loupe.as_ref().map(|(s, v)| scene2d::build(s, *v, atlas, false));
            (main, magnified)
        };
        let mut lists = build(&mut self.atlas);
        if self.atlas.overflowed {
            // 이전 프레임들의 글자가 쌓여 가득 찼으면 비우고 이번 프레임 글자만 다시 담는다.
            self.atlas.clear();
            lists = build(&mut self.atlas);
        }
        if self.atlas.dirty {
            upload_atlas(&self.gpu, &self.atlas_texture, &self.atlas.pixels);
            self.atlas.dirty = false;
        }
        write_plan(&self.gpu, &mut self.main, scene, viewport, lists.0);
        if let (Some((s, v)), Some(list)) = (&loupe, lists.1) {
            write_plan(&self.gpu, &mut self.loupe, s, *v, list);
            self.resize_loupe(v.x as u32);
        }
    }

    fn resize_loupe(&mut self, size: u32) {
        if self.loupe_target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let color = view(&texture(
            &self.gpu,
            "loupe",
            [size; 2],
            1,
            self.format,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        self.loupe_target = Some(LoupeTarget {
            size,
            msaa: (self.samples > 1)
                .then(|| view(&texture(&self.gpu, "loupe msaa", [size; 2], self.samples, self.format, attachment))),
            group: image_group(&self.gpu, &self.image_layout, &color, &self.sampler),
            view: color,
        });
    }

    fn draw_loupe_content(&self, encoder: &mut wgpu::CommandEncoder) {
        if let Some(t) = &self.loupe_target {
            let mut pass = begin_pass(encoder, &t.view, t.msaa.as_ref(), None);
            self.draw_plan(&mut pass, &self.loupe);
        }
    }

    fn prepare_loupe_quad(&mut self, l: &Loupe) {
        let r = l.diameter_px * 0.5;
        let corner = |x: f64, y: f64| TriVertex {
            pos: (l.center_px + Vec2::new(x, y) * (r + 1.0)).as_vec2().to_array(),
            uv: [x, y].map(|v| (0.5 + v * 0.5 * (r + 1.0) / r) as f32),
            color: [r as f32, 0.0, 0.0, 1.0],
        };
        let [a, b, c, d] = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
        self.loupe_quad.write(&self.gpu, cast_slice(&[a, b, c, a, c, d]));
    }

    fn draw_loupe_quad(&self, pass: &mut wgpu::RenderPass) {
        if let (Some(t), Some(quad)) = (&self.loupe_target, &self.loupe_quad.buffer) {
            pass.set_pipeline(&self.loupe_pipeline);
            pass.set_bind_group(0, &self.main.camera.group, &[]);
            pass.set_bind_group(1, &t.group, &[]);
            pass.set_vertex_buffer(0, quad.slice(..));
            pass.draw(0..6, 0..1);
        }
    }

    fn draw_plan(&self, pass: &mut wgpu::RenderPass, r: &PlanResources) {
        pass.set_pipeline(&self.grid_pipeline);
        pass.set_bind_group(0, &r.grid.group, &[]);
        pass.draw(0..3, 0..1);
        pass.set_bind_group(0, &r.camera.group, &[]);
        for cmd in &r.commands {
            match (cmd, &r.segments.buffer, &r.triangles.buffer) {
                (DrawCmd::Segments(range), Some(buffer), _) => {
                    // first_instance 기능에 기대지 않도록 버퍼 오프셋으로 시작 위치를 정한다.
                    pass.set_pipeline(&self.segment_pipeline);
                    let start = u64::from(range.start) * size_of::<SegmentInstance>() as u64;
                    pass.set_vertex_buffer(0, buffer.slice(start..));
                    pass.draw(0..4, 0..range.end - range.start);
                }
                (DrawCmd::Triangles(range), _, Some(buffer)) => {
                    pass.set_pipeline(&self.triangle_pipeline);
                    pass.set_bind_group(1, &self.atlas_group, &[]);
                    let start = u64::from(range.start) * size_of::<TriVertex>() as u64;
                    pass.set_vertex_buffer(0, buffer.slice(start..));
                    pass.draw(0..range.end - range.start, 0..1);
                }
                _ => {}
            }
        }
    }

    fn prepare_solid(&mut self, scene: &Scene3D, viewport: Vec2) {
        if self.mesh.as_ref().is_none_or(|m| m.revision != scene.mesh_revision) {
            self.mesh = upload_mesh(&self.gpu, scene.mesh, scene.mesh_revision);
        }
        let Some(mesh) = &self.mesh else { return };
        // 메시를 중심 기준 좌표로 올렸으므로 카메라도 같은 원점으로 옮긴다.
        let mut camera = scene.camera;
        camera.target -= mesh.center;
        let view_proj = camera.projection(viewport.x / viewport.y) * camera.view();
        let vp = view_proj.as_mat4().to_cols_array_2d();
        let inverse = floor_inverse(view_proj);
        self.floor_ready = inverse.is_some();
        let eye = camera.eye().as_vec3().extend(1.0).to_array();
        let identity = Mat4::IDENTITY.to_cols_array_2d();
        self.gpu.queue.write_buffer(
            &self.scene_uniform.buffer,
            0,
            bytes_of(&SceneUniform {
                mvp: vp,
                model: identity,
                normal_matrix: identity,
                eye,
                light: [0.4, -0.5, 1.0, 0.0],
                albedo: linear(0x8FBFE3, 1.0),
            }),
        );
        let mm_px = viewport.y / (2.0 * camera.distance * (Camera3D::FOV_Y * 0.5).tan());
        let step = floor_step(scene.grid_step_mm, mm_px, scene.density);
        let phase = |c: f64| -c.rem_euclid(step * 10.0);
        self.gpu.queue.write_buffer(
            &self.overlay_uniform.buffer,
            0,
            bytes_of(&Overlay3D {
                view_proj: vp,
                inv_view_proj: inverse.unwrap_or(Mat4::IDENTITY).to_cols_array_2d(),
                eye,
                grid_origin: [phase(mesh.center.x), phase(mesh.center.y), -mesh.center.x, -mesh.center.y]
                    .map(|v| v as f32),
                params: [step, camera.scene_radius * 6.0, -mesh.center.z, 0.0015].map(|v| v as f32),
                screen: [viewport.x, viewport.y, 1.4 * scene.density, 0.8 * scene.density].map(|v| v as f32),
                colors: [
                    linear(color::GRID_MINOR, 1.0),
                    linear(color::GRID_MAJOR, 1.0),
                    linear(color::X_AXIS, 0.6),
                    linear(color::Y_AXIS, 0.6),
                    linear(0xDCEAFA, 1.0),
                ],
            }),
        );
    }

    fn draw_solid(&self, pass: &mut wgpu::RenderPass, show_grid: bool) {
        let Some(m) = &self.mesh else { return };
        pass.set_pipeline(&self.mesh_pipeline);
        pass.set_bind_group(0, &self.scene_uniform.group, &[]);
        pass.set_vertex_buffer(0, m.vertices.slice(..));
        pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..m.index_count, 0, 0..1);
        pass.set_bind_group(0, &self.overlay_uniform.group, &[]);
        if show_grid && self.floor_ready {
            pass.set_pipeline(&self.floor_pipeline);
            pass.draw(0..3, 0..1);
        }
        pass.set_pipeline(&self.edge_pipeline);
        pass.set_vertex_buffer(0, m.edges.slice(..));
        pass.draw(0..4, 0..m.edge_count);
    }
}

fn begin_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    msaa: Option<&wgpu::TextureView>,
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'e> {
    let [r, g, b, a] = linear(color::BACKGROUND, 1.0).map(f64::from);
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("scene"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: msaa.unwrap_or(target),
            depth_slice: None,
            resolve_target: msaa.map(|_| target),
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                // resolve한 뒤의 멀티샘플 내용은 버려 타일 GPU의 대역폭을 아낀다.
                store: if msaa.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
            },
        })],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

fn image_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("image"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

fn upload_atlas(gpu: &Gpu, texture: &wgpu::Texture, pixels: &[u8]) {
    gpu.queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ATLAS_SIZE), rows_per_image: Some(ATLAS_SIZE) },
        texture.size(),
    );
}

fn write_plan(gpu: &Gpu, r: &mut PlanResources, scene: &Scene2D, viewport: Vec2, list: DrawList) {
    gpu.queue.write_buffer(&r.grid.buffer, 0, bytes_of(&grid_uniform(scene, viewport)));
    let (w, h) = (viewport.x as f32, viewport.y as f32);
    gpu.queue.write_buffer(
        &r.camera.buffer,
        0,
        bytes_of(&CameraUniform {
            clip_from_local: [
                [2.0 / w, 0.0, 0.0, 0.0],
                [0.0, -2.0 / h, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [-1.0, 1.0, 0.0, 1.0],
            ],
            size_px: [w, h],
            extra_px: 2.0 * scene.density as f32,
            pad: 0.0,
            highlight: linear(color::HIGHLIGHT, 1.0),
        }),
    );
    r.segments.write(gpu, cast_slice(&list.segments));
    r.triangles.write(gpu, cast_slice(&list.triangles));
    r.commands = list.commands;
}

/// 바닥 셰이더에 올릴 역투영. 유한하지 않으면 바닥만 생략한다. 수평선 위쪽 픽셀은 셰이더가 버린다.
fn floor_inverse(view_proj: DMat4) -> Option<Mat4> {
    Some(view_proj.inverse().as_mat4()).filter(Mat4::is_finite)
}

/// 3D 바닥 격자의 간격. 카메라가 바라보는 곳에서 한 칸이 4dp보다 좁아지면 입력 간격의 10배수로 건너뛴다.
fn floor_step(grid_step_mm: f64, px_per_mm: f64, density: f64) -> f64 {
    let exponent = (4.0 * density / (grid_step_mm * px_per_mm)).log10().ceil().max(0.0);
    grid_step_mm * 10f64.powf(exponent)
}

fn grid_uniform(scene: &Scene2D, viewport: Vec2) -> GridUniform {
    let c = scene.camera;
    let base = scene.doc.grid_step_mm();
    // 축소하면 입력 간격의 10의 거듭제곱 배수만 남기고, 확대해도 입력 간격보다 잘게 나누지 않는다.
    let exponent = (32.0 * scene.density / (c.px_per_mm * base)).log10().max(0.0);
    let step = base * 10f64.powf(exponent.floor());
    let t = exponent - exponent.floor();
    // 위상은 굵은 선의 주기로 줄이고, 화면 밖 축은 f32가 구분할 수 있는 먼 위치에 고정한다.
    let period = step * if t > 0.0 { 100.0 } else { 10.0 };
    let cells = (c.center - (c.center / period).round() * period) / step;
    let axis = c.world_to_screen(Vec2::ZERO, viewport).clamp(Vec2::splat(-1e5), Vec2::splat(1e5));
    GridUniform {
        size_px: viewport.as_vec2().to_array(),
        center_cells: cells.as_vec2().to_array(),
        axis_px: axis.as_vec2().to_array(),
        px_per_cell: (step * c.px_per_mm) as f32,
        blend: (t * t * (3.0 - 2.0 * t)) as f32,
        axis_half_px: 0.8 * scene.density as f32,
        show_lines: if scene.show_grid { 1.0 } else { 0.0 },
        pad: [0.0; 2],
        colors: [
            linear(color::BACKGROUND, 1.0),
            linear(color::GRID_MINOR, 1.0),
            linear(color::GRID_MAJOR, 1.0),
            linear(color::X_AXIS, 0.38),
            linear(color::Y_AXIS, 0.38),
        ],
    }
}

/// GPU 버퍼에 그대로 올리는 24바이트 묶음. 큰 좌표의 정밀도를 지키도록 중심을 뺀 뒤에 `f32`로 바꾼다.
type Vec3Pair = [[f32; 3]; 2];

fn local(p: DVec3, center: DVec3) -> [f32; 3] {
    (p - center).as_vec3().to_array()
}

/// 정점마다 위치와 법선.
fn mesh_vertices(mesh: &Mesh, center: DVec3) -> Vec<Vec3Pair> {
    mesh.positions.iter().zip(&mesh.normals).map(|(&p, n)| [local(p, center), n.to_array()]).collect()
}

/// 모서리마다 양 끝점.
fn mesh_edges(mesh: &Mesh, center: DVec3) -> Vec<Vec3Pair> {
    mesh.edges.iter().map(|e| e.map(|p| local(p, center))).collect()
}

fn upload_mesh(gpu: &Gpu, mesh: &Mesh, revision: u64) -> Option<MeshBuffers> {
    let (lo, hi) = mesh.bounds()?;
    let center = (lo + hi) * 0.5;
    let (vertices, edges) = (mesh_vertices(mesh, center), mesh_edges(mesh, center));
    let buffer = |label, contents: &[u8], usage| {
        gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage })
    };
    Some(MeshBuffers {
        revision,
        center,
        vertices: buffer("mesh vertices", cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
        indices: buffer("mesh indices", cast_slice(&mesh.indices), wgpu::BufferUsages::INDEX),
        index_count: mesh.indices.len() as u32,
        edges: buffer("mesh edges", cast_slice(&edges), wgpu::BufferUsages::VERTEX),
        edge_count: edges.len() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene2d::Overlay;
    use dodo_core::Document;
    use glam::Vec3;

    /// 바로 올리는 바이트가 `f32`를 하나씩 평탄화하던 이전 결과와 같다.
    #[test]
    fn mesh_bytes_match_flattened_floats() {
        use dodo_core::{Command, Editor, Similarity, extrude};
        let sample = dodo_core::sample::bracket();
        let far = Similarity::translation(Vec2::new(9e8, -7e8));
        let moved = sample.entities().filter(|e| e.geometry.is_closed()).map(|e| e.geometry.transform(&far)).collect();
        let mut ed = Editor::default();
        ed.execute(Command::Draw { layer: None, geometry: moved }).unwrap();
        for mesh in [
            extrude::extrude_document(&sample, None).unwrap(),
            extrude::extrude_document(ed.doc(), None).unwrap(),
            Mesh::default(),
        ] {
            let (lo, hi) = mesh.bounds().unwrap_or_default();
            let center = (lo + hi) * 0.5;
            let old =
                |pairs: Vec<[Vec3; 2]>| -> Vec<f32> { pairs.iter().flatten().flat_map(|v| v.to_array()).collect() };
            let at = |p: DVec3| (p - center).as_vec3();
            let vertices = old(mesh.positions.iter().zip(&mesh.normals).map(|(&p, &n)| [at(p), n]).collect());
            let edges = old(mesh.edges.iter().map(|e| e.map(at)).collect());
            let (new_vertices, new_edges) = (mesh_vertices(&mesh, center), mesh_edges(&mesh, center));
            assert_eq!(cast_slice::<_, u8>(&new_vertices), cast_slice::<_, u8>(&vertices));
            assert_eq!(cast_slice::<_, u8>(&new_edges), cast_slice::<_, u8>(&edges));
            assert_eq!((new_vertices.len(), new_edges.len()), (mesh.positions.len(), mesh.edges.len()));
        }
        assert_eq!(size_of::<Vec3Pair>(), 24);
    }

    /// 10억 mm 떨어진 곳에서도 격자 위상이 정확하고 원점 축이 반복되지 않는다.
    #[test]
    fn grid_phase_is_exact_far_from_origin() {
        let (doc, overlay) = (Document::default(), Overlay::default());
        let viewport = Vec2::new(1600.0, 1000.0);
        let at = |x: f64| {
            let camera = Camera2D { center: Vec2::new(x, 0.0), px_per_mm: 40.0 };
            grid_uniform(
                &Scene2D {
                    doc: &doc,
                    camera,
                    selection: &[],
                    overlay: &overlay,
                    profile: None,
                    show_grid: true,
                    density: 1.0,
                },
                viewport,
            )
        };
        let (near, far) = (at(3.5), at(100_000_003.5));
        assert_eq!(near.center_cells, far.center_cells);
        assert_eq!(near.axis_px[0], 800.0 - 140.0);
        assert!(far.axis_px[0] < -10_000.0, "가짜 원점 축이 보이면 안 된다");
    }

    #[test]
    fn floor_is_skipped_only_without_a_finite_inverse() {
        let camera = Camera3D::fit(DVec3::splat(-50.0), DVec3::splat(50.0), 1.6);
        for (preset, _) in dodo_core::ViewPreset::ALL {
            let c = camera.facing(preset.angles());
            assert!(floor_inverse(c.projection(1.6) * c.view()).is_some());
        }
        assert!(floor_inverse(DMat4::ZERO).is_none());
        assert!(floor_inverse(DMat4::from_scale(DVec3::splat(f64::NAN))).is_none());
    }

    /// 격자는 문서의 입력 간격과 같거나 그 정수 배수이며 원점을 지난다.
    #[test]
    fn grid_follows_document_step() {
        let (mut doc, overlay) = (Document::default(), Overlay::default());
        let viewport = Vec2::new(1600.0, 1000.0);
        for step in [1.0, 5.0, 10.0, 25.0, 50.0] {
            doc.set_grid_step(step).unwrap();
            for (px_per_mm, center) in [(64.0, -3.0), (9.0, 412.0), (0.3, -77.0), (5000.0, 0.1)] {
                let camera = Camera2D { center: Vec2::new(center, 0.0), px_per_mm };
                let scene = Scene2D {
                    doc: &doc,
                    camera,
                    selection: &[],
                    overlay: &overlay,
                    profile: None,
                    show_grid: true,
                    density: 1.0,
                };
                let g = grid_uniform(&scene, viewport);
                let shown = f64::from(g.px_per_cell) / px_per_mm;
                let multiple = (shown / step).log10();
                assert!(multiple > -1e-6 && (multiple - multiple.round()).abs() < 1e-6, "{step} {px_per_mm} {shown}");
                if step * px_per_mm >= 32.0 {
                    assert!((shown - step).abs() < 1e-3 * step && g.blend == 0.0);
                }
                // 화면 중심에서 원점까지의 칸 수는 격자선 위치와 정수만큼만 다르다.
                let offset = center / shown - f64::from(g.center_cells[0]);
                assert!((offset - offset.round()).abs() < 1e-4, "{offset}");
            }
            assert_eq!(floor_step(step, 9.0, 1.0), step);
        }
        assert_eq!(floor_step(1.0, 1.0, 2.0), 10.0);
        assert_eq!(floor_step(25.0, 0.01, 1.0), 2500.0);
    }
}
