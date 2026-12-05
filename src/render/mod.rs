//! The renderer (ART_DIRECTION §7): a scene adapter (`scene`), a pure CPU
//! frame builder (`frame::build_frame`) and this GPU submitter. One
//! premultiplied quad pipeline, one instance buffer sized to the layer
//! budgets, two glyphon text layers sharing one atlas, six draw calls:
//! (1) letterbox bars, (2) L0-L9, (3) field text, (4) L10-L11, (5) HUD
//! text, (6) L12. Every wgpu/winit type in the crate lives under
//! `src/render/`.

pub mod background;
pub mod boss;
pub mod entities;
pub mod frame;
pub mod fx;
pub mod hud;
pub mod layers;
pub mod logo;
pub mod offscreen;
pub mod palette;
pub mod scene;
pub mod scenes;
pub mod screens;
pub mod shapes;
pub mod splash;
pub mod text;
pub mod viewport;

use std::future::Future;
use std::mem::size_of;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::Instant;

use glyphon::{
    Cache as TextCache, FontSystem, Resolution, SwashCache, TextArea, TextAtlas, TextBounds,
    TextRenderer, Viewport,
};
use wgpu::util::DeviceExt;
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::events::GameEvent;
use crate::game::Game;
use frame::{build_frame, FrameData, FrameInput, FrameState, PrevFrame};
use layers::{Layer, TOTAL_BUDGET};
use scene::{EffectsLevel, SceneView};
use shapes::Instance;
use text::{Align, ShapeCache, TextLayer};

/// One corner of the shared unit quad, in `[-1, 1]²`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    corner: [f32; 2],
}

const QUAD_VERTICES: [Vertex; 6] = [
    Vertex {
        corner: [-1.0, -1.0],
    },
    Vertex {
        corner: [1.0, -1.0],
    },
    Vertex { corner: [1.0, 1.0] },
    Vertex {
        corner: [-1.0, -1.0],
    },
    Vertex { corner: [1.0, 1.0] },
    Vertex {
        corner: [-1.0, 1.0],
    },
];

const VERTEX_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x2];

const INSTANCE_ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    1 => Float32x2, // center
    2 => Float32x2, // half
    3 => Float32,   // rot
    4 => Uint32,    // shape
    5 => Float32x4, // p
    6 => Unorm8x4,  // c1
    7 => Unorm8x4,  // c2
];

const SHADER_BODY: &str = include_str!("shader.wgsl");

/// The WGSL source with the palette constants prepended (§7.3).
pub fn shader_source() -> String {
    palette::wgsl_prelude() + SHADER_BODY
}

/// The previous tick's scroll and clock, as `main.rs` captures it before
/// each tick (`RenderState::from(&game)`).
pub type RenderState = PrevFrame;

/// Where one frame is drawn: any texture view in [`Renderer::format`].
#[derive(Debug, Clone, Copy)]
pub struct FrameTarget<'a> {
    pub view: &'a wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

struct SurfaceTarget {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The sRGB view format to draw through (§2.4 item 5).
    view_format: wgpu::TextureFormat,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeadlessOptions {
    /// Ask wgpu for a software ("fallback") adapter only.
    pub force_fallback_adapter: bool,
}

/// Every headless target is 8-bit sRGB RGBA: exactly the bytes a PNG wants.
pub const HEADLESS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Per-frame statistics for tools (§7.10).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameStats {
    pub instances: u32,
    pub coverage: f64,
    pub drops: u32,
    pub build_ms: f64,
}

pub struct Renderer {
    surface: Option<SurfaceTarget>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    quad_vertex_buffer: wgpu::Buffer,
    instance_buffer: wgpu::Buffer,
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    field_text: TextRenderer,
    hud_text: TextRenderer,
    shapes: ShapeCache,
    state: FrameState,
    effects: EffectsLevel,
    last_stats: FrameStats,
    /// When `render` last ran, for the UI clock.
    last_render: Option<Instant>,
    /// The Bash Games splash's texture and pipeline while it plays.
    splash: Option<splash::SplashGpu>,
}

impl Renderer {
    pub fn new(window: Arc<Window>) -> Self {
        Self::try_new(window).unwrap_or_else(|e| panic!("{e}"))
    }

    /// A machine with no usable GPU/driver is an `Err` with a readable
    /// message instead of a panic.
    pub fn try_new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("failed to create wgpu surface: {e}"))?;
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| format!("failed to find a compatible wgpu adapter: {e}"))?;
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("megablast device"),
            ..Default::default()
        }))
        .map_err(|e| format!("failed to request wgpu device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        // shortcut: a non-sRGB surface draws through an sRGB view; the GL
        // shader-encode fallback (§2.4 item 6) is not implemented.
        let view_format = format.add_srgb_suffix();
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::FifoRelaxed) {
            wgpu::PresentMode::FifoRelaxed
        } else {
            wgpu::PresentMode::Fifo
        };
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: if view_format == format {
                vec![]
            } else {
                vec![view_format]
            },
        };
        surface.configure(&device, &config);
        Ok(Self::with_device(
            device,
            queue,
            adapter.get_info(),
            view_format,
            Some(SurfaceTarget {
                surface,
                config,
                view_format,
            }),
        ))
    }

    /// A renderer with no window, drawing into [`HEADLESS_FORMAT`] targets.
    pub fn new_headless(options: HeadlessOptions) -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let request = |force_fallback_adapter: bool| {
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                force_fallback_adapter,
                compatible_surface: None,
                ..Default::default()
            }))
        };
        let adapter = if options.force_fallback_adapter {
            request(true)
        } else {
            request(false).or_else(|_| request(true))
        }
        .map_err(|e| format!("no wgpu adapter available for headless rendering: {e}"))?;
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("megablast headless device"),
            ..Default::default()
        }))
        .map_err(|e| format!("failed to request a wgpu device: {e}"))?;
        Ok(Self::with_device(
            device,
            queue,
            adapter.get_info(),
            HEADLESS_FORMAT,
            None,
        ))
    }

    fn with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_info: wgpu::AdapterInfo,
        format: wgpu::TextureFormat,
        surface: Option<SurfaceTarget>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("quad shader"),
            source: wgpu::ShaderSource::Wgsl(shader_source().into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quad pipeline layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let premultiplied = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quad pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &VERTEX_ATTRS,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Instance>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &INSTANCE_ATTRS,
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: premultiplied,
                        alpha: premultiplied,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let quad_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quad vertices"),
            contents: bytemuck::cast_slice(&QUAD_VERTICES),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("quad instances"),
            size: (size_of::<Instance>() * TOTAL_BUDGET) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let font_system = text::font_system();
        let swash_cache = SwashCache::new();
        let text_cache = TextCache::new(&device);
        let viewport = Viewport::new(&device, &text_cache);
        let mut atlas = TextAtlas::new(&device, &queue, &text_cache, format);
        let field_text =
            TextRenderer::new(&mut atlas, &device, wgpu::MultisampleState::default(), None);
        let hud_text =
            TextRenderer::new(&mut atlas, &device, wgpu::MultisampleState::default(), None);
        Self {
            surface,
            device,
            queue,
            adapter_info,
            format,
            pipeline,
            quad_vertex_buffer,
            instance_buffer,
            font_system,
            swash_cache,
            viewport,
            atlas,
            field_text,
            hud_text,
            shapes: ShapeCache::default(),
            state: FrameState::default(),
            effects: EffectsLevel::from_env(),
            last_stats: FrameStats::default(),
            last_render: None,
            splash: None,
        }
    }

    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// The colour format every [`FrameTarget`] must be in.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// The effects level `MEGABLAST_REDUCE_MOTION` selected at startup.
    pub fn effects(&self) -> EffectsLevel {
        self.effects
    }

    /// Statistics of the last drawn frame.
    pub fn last_stats(&self) -> FrameStats {
        self.last_stats
    }

    /// Reconfigures the surface after a resize; a zero-area size is skipped.
    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width == 0 || new_size.height == 0 {
            return;
        }
        if let Some(target) = &mut self.surface {
            target.config.width = new_size.width;
            target.config.height = new_size.height;
            target.surface.configure(&self.device, &target.config);
        }
    }

    /// Logs a frame's events and advances the UI clock without drawing
    /// (frames a tool simulates but does not capture).
    pub fn advance(&mut self, input: &FrameInput) {
        self.state.advance(input);
    }

    /// One frame of the Bash Games splash (`crate::splash`) instead of the
    /// game: uploads `frame` (RGBA, `size`) when the picture changed, then
    /// draws and presents.
    pub fn render_splash(&mut self, frame: Option<&[u8]>, size: (u32, u32)) {
        let Some(target) = &self.surface else {
            return;
        };
        let gpu = self
            .splash
            .get_or_insert_with(|| splash::SplashGpu::new(&self.device, target.view_format, size));
        if let Some(rgba) = frame {
            gpu.upload(&self.queue, rgba);
        }
        splash::present(
            &target.surface,
            &target.config,
            target.view_format,
            &self.device,
            &self.queue,
            gpu,
        );
    }

    /// The splash is over: its texture is freed.
    pub fn end_splash(&mut self) {
        self.splash = None;
    }

    /// `main.rs`'s call: adapts the sim through `SceneView::from_game`,
    /// then draws and presents. `frame_events` are stamped with
    /// `Game.world_ticks` (§14.2 #1).
    pub fn render(
        &mut self,
        prev: &RenderState,
        current: &Game,
        alpha: f32,
        frame_events: &[(u64, GameEvent)],
    ) {
        let now = Instant::now();
        let dt = self
            .last_render
            .map(|t| now.duration_since(t).as_secs_f32())
            .unwrap_or(0.0);
        self.last_render = Some(now);
        let scene = SceneView::from_game(current);
        let events = SceneView::events_from_game(frame_events);
        let input = FrameInput {
            scene: &scene,
            prev: *prev,
            // Hitstop freezes the world: draw the current tick (CONTRACT.md).
            alpha: if scene.hitstop > 0 { 1.0 } else { alpha },
            ui_dt: dt,
            events: &events,
            effects: SceneView::effects_of(current, self.effects),
        };
        self.render_frame(&input);
    }

    /// Windowed path: acquire -> [`Renderer::render_to_view`] -> present.
    pub fn render_frame(&mut self, input: &FrameInput) {
        let Some(target) = &self.surface else {
            return;
        };
        let surface_texture = match target.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                target.surface.configure(&self.device, &target.config);
                self.advance(input);
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                self.advance(input);
                return;
            }
        };
        let (width, height) = (target.config.width, target.config.height);
        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                format: Some(target.view_format),
                ..Default::default()
            });
        self.render_to_view(
            &FrameTarget {
                view: &view,
                width,
                height,
            },
            input,
        );
        self.queue.present(surface_texture);
    }

    /// The only drawing path (§7.13): logs the input's events, builds the
    /// frame on the CPU and submits it to `target`.
    pub fn render_to_view(&mut self, target: &FrameTarget, input: &FrameInput) {
        self.state.advance(input);
        let t0 = Instant::now();
        let data = build_frame(input, &self.state, [target.width, target.height]);
        self.last_stats = FrameStats {
            instances: data.instances.len() as u32,
            coverage: data.coverage,
            drops: data.drops,
            build_ms: t0.elapsed().as_secs_f64() * 1e3,
        };
        if cfg!(debug_assertions) && data.drops > 0 {
            log_drops(data.drops);
        }
        self.submit(target, &data);
    }

    /// Submits an already built frame (tools rendering hand-built scenes
    /// with debug overlays).
    pub fn render_data(&mut self, target: &FrameTarget, data: &FrameData) {
        self.last_stats = FrameStats {
            instances: data.instances.len() as u32,
            coverage: data.coverage,
            drops: data.drops,
            build_ms: 0.0,
        };
        self.submit(target, data);
    }

    fn submit(&mut self, target: &FrameTarget, data: &FrameData) {
        self.queue.write_buffer(
            &self.instance_buffer,
            0,
            bytemuck::cast_slice(&data.instances),
        );
        let vp = data.viewport;

        // Text: glyphon renders through the pass viewport (§7.7), so its
        // resolution is the letterbox size and positions carry no offset.
        self.shapes.begin_frame();
        for t in &data.texts {
            self.shapes.ensure(&mut self.font_system, &t.text, t.style);
        }
        self.viewport.update(
            &self.queue,
            Resolution {
                width: vp.w,
                height: vp.h,
            },
        );
        let bounds = TextBounds {
            left: 0,
            top: 0,
            right: vp.w as i32,
            bottom: vp.h as i32,
        };
        for (layer, renderer) in [
            (TextLayer::Field, &mut self.field_text),
            (TextLayer::Hud, &mut self.hud_text),
        ] {
            let mut areas = Vec::new();
            for t in data.texts.iter().filter(|t| t.layer == layer) {
                let Some((buffer, w)) = self.shapes.get(&t.text, t.style) else {
                    continue;
                };
                let w = w * t.scale;
                let left = match t.align {
                    Align::Left => t.x,
                    Align::Center => t.x - 0.5 * w,
                    Align::Right => t.x - w,
                };
                let s = vp.text_scale;
                if t.shadow {
                    areas.push(TextArea {
                        buffer,
                        left: (left + 1.0) * s,
                        top: (t.y + 1.0) * s,
                        scale: s * t.scale,
                        bounds,
                        default_color: palette::VOID.fade(0.85 * t.color.alpha()).to_glyphon(),
                        custom_glyphs: &[],
                    });
                }
                areas.push(TextArea {
                    buffer,
                    left: left * s,
                    top: t.y * s,
                    scale: s * t.scale,
                    bounds,
                    default_color: t.color.to_glyphon(),
                    custom_glyphs: &[],
                });
            }
            renderer
                .prepare(
                    &self.device,
                    &self.queue,
                    &mut self.font_system,
                    &mut self.atlas,
                    &self.viewport,
                    areas,
                    &mut self.swash_cache,
                )
                .expect("glyphon text preparation failed");
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(data.clear.to_wgpu_linear()),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let n = QUAD_VERTICES.len() as u32;
            let bind = |pass: &mut wgpu::RenderPass| {
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
                pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            };
            // 1: bars, full-surface viewport.
            bind(&mut pass);
            pass.draw(0..n, data.range(Layer::Bars, Layer::Bars));
            pass.set_viewport(vp.x as f32, vp.y as f32, vp.w as f32, vp.h as f32, 0.0, 1.0);
            pass.set_scissor_rect(vp.x, vp.y, vp.w, vp.h);
            // 2: L0-L9.
            pass.draw(0..n, data.range(Layer::L0, Layer::L9));
            // 3: field text.
            self.field_text
                .render(&self.atlas, &self.viewport, &mut pass)
                .expect("glyphon text render failed");
            // 4: L10-L11.
            bind(&mut pass);
            pass.draw(0..n, data.range(Layer::L10, Layer::L11));
            // 5: HUD text.
            self.hud_text
                .render(&self.atlas, &self.viewport, &mut pass)
                .expect("glyphon text render failed");
            // 6: L12.
            bind(&mut pass);
            pass.draw(0..n, data.range(Layer::L12, Layer::L12));
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        self.atlas.trim();
    }
}

/// Debug builds log instance drops at most once per second (§7.10).
fn log_drops(drops: u32) {
    use std::sync::Mutex;
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let Ok(mut last) = LAST.lock() else {
        return;
    };
    if last.is_none_or(|t| t.elapsed().as_secs_f32() >= 1.0) {
        *last = Some(Instant::now());
        eprintln!("render: {drops} instances dropped this frame (layer budgets full)");
    }
}

/// Minimal executor for wgpu's one-shot startup futures.
///
/// ponytail: parks/wakes the calling thread rather than running a real
/// reactor; fine for a couple of startup awaits.
fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWaker(std::thread::Thread);

    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let mut future = std::pin::pin!(future);
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}
