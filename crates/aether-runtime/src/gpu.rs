//! Janela desktop da tela gerada: winit para janela e input, wgpu para os
//! quads (retângulos, círculos, triângulos, bordas) e glyphon/cosmic-text para texto.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use glyphon::{
    Attrs, Buffer, Cache, Color as GlyphColor, Family, FontSystem, Metrics, Resolution, Shaping,
    SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport,
};
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize, Size};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::{
    app::{App, seed_state},
    interact::{self, Fired, Interaction},
    layout::{RectF, flatten, layout},
    scene::{self, Scene, Shape},
    widget::Widget,
};

const QUAD_SHADER: &str = r#"
struct Uniforms {
    rect: vec4<f32>,
    radius: f32,
    border_width: f32,
    mode: f32,
    pad: f32,
    fill: vec4<f32>,
    border_color: vec4<f32>,
    viewport: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
};

@vertex
fn vs_main(@location(0) corner: vec2<f32>) -> VertexOut {
    var out: VertexOut;
    let point = u.rect.xy + corner * u.rect.zw;
    out.local = (corner - vec2<f32>(0.5)) * u.rect.zw;
    out.clip = vec4<f32>(
        point.x / u.viewport.x * 2.0 - 1.0,
        1.0 - point.y / u.viewport.y * 2.0,
        0.0,
        1.0,
    );
    return out;
}

fn triangle_sdf(p: vec2<f32>) -> f32 {
    let d_top = -(p.y + 1.0);
    let d_left = -dot(p - vec2<f32>(-1.0, -1.0), vec2<f32>(2.0, -1.0)) * 0.4472136;
    let d_right = -dot(p - vec2<f32>(1.0, -1.0), vec2<f32>(-2.0, -1.0)) * 0.4472136;
    return max(max(d_top, d_left), d_right);
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let half = u.rect.zw * 0.5;
    var d: f32;
    if (u.mode < 0.5) {
        let r = min(u.radius, min(half.x, half.y));
        let q = max(abs(input.local) - (half - vec2<f32>(r)), vec2<f32>(0.0));
        d = length(q) - r;
    } else if (u.mode < 1.5) {
        d = length(input.local) - min(half.x, half.y);
    } else {
        var p = input.local / half;
        if (u.mode > 2.5) {
            p.y = -p.y;
        }
        d = triangle_sdf(p) * min(half.x, half.y);
    }
    let fill = 1.0 - smoothstep(-0.5, 0.5, d);
    var rgb = u.fill.rgb;
    var alpha = fill * u.fill.a;
    if (u.border_width > 0.0) {
        let inner = smoothstep(-u.border_width - 0.5, -u.border_width + 0.5, d);
        let ring = fill * inner;
        rgb = mix(u.border_color.rgb, u.fill.rgb, 1.0 - ring);
        alpha = fill * mix(u.border_color.a, u.fill.a, 1.0 - ring);
    }
    return vec4<f32>(rgb * alpha, alpha);
}
"#;

#[derive(Copy, Clone)]
struct QuadUniforms {
    values: [f32; 20],
}

impl QuadUniforms {
    fn new(
        rect: [f32; 4],
        radius: f32,
        border_width: f32,
        mode: f32,
        fill: [f32; 4],
        border: [f32; 4],
        viewport: [f32; 4],
    ) -> Self {
        let mut values = [0.0f32; 20];
        values[0..4].copy_from_slice(&rect);
        values[4] = radius;
        values[5] = border_width;
        values[6] = mode;
        values[8..12].copy_from_slice(&fill);
        values[12..16].copy_from_slice(&border);
        values[16..20].copy_from_slice(&viewport);
        Self { values }
    }

    fn bytes(&self) -> [u8; 80] {
        let mut out = [0u8; 80];
        for (index, value) in self.values.iter().enumerate() {
            out[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        out
    }
}

struct TextCache {
    signature: (String, f32, bool),
    buffer: Buffer,
}

struct Gpu {
    // O Instance precisa sobreviver ao Surface e o Cache ao atlas/viewport;
    // ficam guardados só para controlar a ordem de drop.
    #[allow(dead_code)]
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    #[allow(dead_code)]
    cache: Cache,
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderer: TextRenderer,
    quad_pipeline: wgpu::RenderPipeline,
    quad_bind_layout: wgpu::BindGroupLayout,
    corner_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
}

fn widgets_of(root: &Widget) -> Vec<&Widget> {
    let mut flat: Vec<&Widget> = Vec::new();
    flatten(root, &mut flat);
    flat
}

fn caret_offset(buffer: &Buffer, caret: usize, line_width: f32) -> f32 {
    for run in buffer.layout_runs() {
        for glyph in run.glyphs {
            if caret >= glyph.start && caret < glyph.end {
                return glyph.x_offset;
            }
            if caret == glyph.end {
                return glyph.x_offset + glyph.w;
            }
        }
    }
    line_width
}

fn text_key(spec: &scene::TextSpec) -> String {
    format!(
        "{}|{}|{}|{}",
        spec.key, spec.size as i32, spec.rect.width as i32, spec.wrap
    )
}

pub struct Runner {
    root: Widget,
    app: App,
    inter: Interaction,
    gpu: Option<Gpu>,
    buffers: HashMap<String, TextCache>,
    shift: bool,
    last_position: PhysicalPosition<f64>,
    // Última: o surface do wgpu mantém o próprio handle da janela e precisa
    // ser derrubado antes dela.
    window: Arc<Window>,
}

impl Runner {
    fn new(root: Widget, window: Arc<Window>) -> Self {
        let mut app = App::new(HashMap::new());
        seed_state(&root, &mut app.state);
        Self {
            root,
            app,
            inter: Interaction::default(),
            gpu: None,
            buffers: HashMap::new(),
            shift: false,
            last_position: PhysicalPosition::new(0.0, 0.0),
            window,
        }
    }

    fn scale(&self) -> f32 {
        self.window.scale_factor() as f32
    }

    fn dispatch(&mut self, fired: Vec<Fired>) {
        let flat = widgets_of(&self.root);
        for fired in fired {
            if let Some((_, handler)) = flat[fired.widget]
                .handlers
                .iter()
                .find(|(name, _)| *name == fired.event)
            {
                handler(&mut self.app);
            }
        }
        self.window.request_redraw();
    }

    fn pointer_logical(&self, position: PhysicalPosition<f64>) -> (f32, f32) {
        let scale = self.scale();
        ((position.x as f32) / scale, (position.y as f32) / scale)
    }

    fn on_cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        self.last_position = position;
        let point = self.pointer_logical(position);
        let flat = widgets_of(&self.root);
        let rects = layout(&self.root);
        let fired = interact::pointer_move(&mut self.inter, &flat, &rects, &mut self.app, point);
        self.dispatch(fired);
    }

    fn on_mouse_button(&mut self, state: ElementState, button: MouseButton) {
        if button != MouseButton::Left {
            return;
        }
        let flat = widgets_of(&self.root);
        let rects = layout(&self.root);
        let point = self.pointer_logical(self.last_position);
        let fired = match state {
            ElementState::Pressed => {
                interact::pointer_down(&mut self.inter, &flat, &rects, &self.app, point)
            }
            ElementState::Released => {
                interact::pointer_up(&mut self.inter, &flat, &rects, &mut self.app, point)
            }
        };
        self.dispatch(fired);
    }

    fn on_keyboard(&mut self, input: KeyEvent) {
        if input.state != ElementState::Pressed {
            return;
        }
        let Some(index) = self.inter.focused else {
            return;
        };
        let shift = self.shift;
        let flat = widgets_of(&self.root);
        let widget = flat[index];
        let fired: Vec<Fired> = if let Some(text) = input
            .text
            .as_deref()
            // Enter chega como texto "\r"; caracteres de controle não são input.
            .filter(|text| !text.is_empty() && !text.chars().all(char::is_control))
        {
            interact::type_text(&mut self.app, widget, &mut self.inter, index, text)
        } else {
            match input.logical_key {
                Key::Named(NamedKey::Backspace) => {
                    interact::backspace(&mut self.app, widget, &mut self.inter, index)
                }
                Key::Named(NamedKey::Delete) => {
                    interact::delete_forward(&mut self.app, widget, &mut self.inter, index)
                }
                Key::Named(NamedKey::ArrowLeft) => {
                    interact::move_caret(widget, &self.app, &mut self.inter, -1, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::ArrowRight) => {
                    interact::move_caret(widget, &self.app, &mut self.inter, 1, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::Home) => {
                    let delta = -(self.inter.caret as isize);
                    interact::move_caret(widget, &self.app, &mut self.inter, delta, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::End) => {
                    let length = self
                        .app
                        .text(&widget.name)
                        .map_or(0, |text| text.chars().count());
                    let delta = length as isize - self.inter.caret as isize;
                    interact::move_caret(widget, &self.app, &mut self.inter, delta, shift);
                    Vec::new()
                }
                Key::Named(NamedKey::Enter) => interact::submit(widget, index),
                Key::Named(NamedKey::Escape) => interact::blur(&mut self.inter, &flat),
                _ => Vec::new(),
            }
        };
        self.dispatch(fired);
    }

    fn on_ime(&mut self, text: String) {
        let Some(index) = self.inter.focused else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let flat = widgets_of(&self.root);
        let fired = interact::type_text(&mut self.app, flat[index], &mut self.inter, index, &text);
        self.dispatch(fired);
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.surface_config.width = size.width.max(1);
            gpu.surface_config.height = size.height.max(1);
            gpu.surface.configure(&gpu.device, &gpu.surface_config);
        }
        self.window.request_redraw();
    }

    fn init_gpu(&mut self) {
        let size = self.window.inner_size();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let surface = instance
            .create_surface(Arc::clone(&self.window))
            .expect("surface wgpu");
        let (adapter, device, queue) = pollster::block_on(async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .expect("adapter wgpu");
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .expect("device wgpu");
            (adapter, device, queue)
        });
        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(capabilities.formats[0]);
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);
        let cache = Cache::new(&device);
        let viewport = Viewport::new(&device, &cache);
        let mut atlas = TextAtlas::new(&device, &queue, &cache, format);
        let text_renderer =
            TextRenderer::new(&mut atlas, &device, wgpu::MultisampleState::default(), None);
        let quad_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("quad layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // O vertex shader lê `u.viewport`; o fragment lê o resto.
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quad pipeline layout"),
            bind_group_layouts: &[Some(&quad_bind_layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("quad shader"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(QUAD_SHADER)),
        });
        let quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quad pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 0,
                        shader_location: 0,
                    }],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let corner_bytes: Vec<u8> = [0.0f32, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let index_bytes: Vec<u8> = [0u16, 1, 2, 0, 2, 3]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        self.gpu = Some(Gpu {
            instance,
            device: device.clone(),
            queue: queue.clone(),
            surface,
            surface_config,
            cache,
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            viewport,
            atlas,
            text_renderer,
            quad_pipeline,
            quad_bind_layout,
            corner_buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("quad corners"),
                contents: &corner_bytes,
                usage: wgpu::BufferUsages::VERTEX,
            }),
            index_buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("quad indices"),
                contents: &index_bytes,
                usage: wgpu::BufferUsages::INDEX,
            }),
        });
    }

    fn draw(&mut self) {
        if self.gpu.is_none() {
            self.init_gpu();
        }
        let gpu = self.gpu.as_mut().expect("gpu inicializado");
        let scale = self.window.scale_factor() as f32;
        let size = self.window.inner_size();
        gpu.viewport.update(
            &gpu.queue,
            Resolution {
                width: size.width,
                height: size.height,
            },
        );

        let rects = layout(&self.root);
        let scene: Scene = scene::build(&self.root, &rects, &self.app, &self.inter);

        for spec in scene.texts.iter() {
            let key = text_key(spec);
            let entry = self.buffers.entry(key).or_insert_with(|| TextCache {
                signature: (String::new(), 0.0, false),
                buffer: Buffer::new(
                    &mut gpu.font_system,
                    Metrics::new(spec.size, spec.size * 1.35),
                ),
            });
            let signature = (spec.text.clone(), spec.size, spec.wrap);
            if entry.signature != signature {
                entry.buffer.set_size(
                    spec.wrap.then_some(spec.rect.width),
                    spec.wrap.then_some(spec.rect.height),
                );
                entry.buffer.set_text(
                    &spec.text,
                    &Attrs::new()
                        .family(Family::SansSerif)
                        .color(GlyphColor::rgb(
                            (spec.color[0] * 255.0) as u8,
                            (spec.color[1] * 255.0) as u8,
                            (spec.color[2] * 255.0) as u8,
                        ))
                        .metrics(Metrics::new(spec.size, spec.size * 1.35)),
                    Shaping::Advanced,
                    None,
                );
                entry.buffer.shape_until_scroll(&mut gpu.font_system, false);
                entry.signature = signature;
            }
        }

        let mut areas: Vec<TextArea<'_>> = Vec::new();
        let mut caret_quads = Vec::new();
        for spec in scene.texts.iter() {
            let entry = self.buffers.get(&text_key(spec)).expect("buffer de texto");
            let line_width = entry
                .buffer
                .layout_runs()
                .next()
                .map_or(0.0, |run| run.line_w);
            let left = if spec.center {
                spec.rect.x + ((spec.rect.width - line_width) / 2.0).max(0.0)
            } else {
                spec.rect.x
            };
            let top = if spec.wrap {
                spec.rect.y
            } else {
                spec.rect.y + (spec.rect.height - spec.size * 1.35) / 2.0
            };
            if let Some(caret) = spec.caret {
                let offset = caret_offset(&entry.buffer, caret, line_width);
                caret_quads.push(scene::Quad {
                    rect: RectF::new(
                        spec.rect.x + offset,
                        spec.rect.y + 4.0,
                        2.0,
                        spec.rect.height - 8.0,
                    ),
                    fill: scene::ACCENT,
                    radius: 0.0,
                    border_width: 0.0,
                    border: scene::TRANSPARENT,
                    shape: Shape::Rect,
                });
            }
            areas.push(TextArea {
                buffer: &entry.buffer,
                left: left * scale,
                top: top * scale,
                scale,
                bounds: TextBounds {
                    left: (spec.rect.x * scale) as i32,
                    top: (spec.rect.y * scale) as i32,
                    right: (spec.rect.right() * scale) as i32,
                    bottom: (spec.rect.bottom() * scale) as i32,
                },
                default_color: GlyphColor::rgb(255, 255, 255),
                custom_glyphs: &[],
            });
        }

        if let Err(error) = gpu.text_renderer.prepare(
            &gpu.device,
            &gpu.queue,
            &mut gpu.font_system,
            &mut gpu.atlas,
            &gpu.viewport,
            areas,
            &mut gpu.swash_cache,
        ) {
            eprintln!("aether-runtime: texto: {error}");
        }

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.window.request_redraw();
                return;
            }
            wgpu::CurrentSurfaceTexture::Outdated
            | wgpu::CurrentSurfaceTexture::Suboptimal(_)
            | wgpu::CurrentSurfaceTexture::Lost => {
                gpu.surface.configure(&gpu.device, &gpu.surface_config);
                self.window.request_redraw();
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: scene::CANVAS[0] as f64,
                            g: scene::CANVAS[1] as f64,
                            b: scene::CANVAS[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let viewport = [size.width as f32, size.height as f32, 0.0, 0.0];
            let mut quads = scene.quads.clone();
            quads.extend(caret_quads);
            for quad in quads {
                let uniforms = QuadUniforms::new(
                    [
                        quad.rect.x * scale,
                        quad.rect.y * scale,
                        quad.rect.width * scale,
                        quad.rect.height * scale,
                    ],
                    quad.radius * scale,
                    quad.border_width * scale,
                    match quad.shape {
                        Shape::Rect => 0.0,
                        Shape::Circle => 1.0,
                        Shape::TriangleDown => 2.0,
                        Shape::TriangleUp => 3.0,
                    },
                    quad.fill,
                    quad.border,
                    viewport,
                );
                let buffer = gpu
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: &uniforms.bytes(),
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    });
                let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &gpu.quad_bind_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                });
                pass.set_pipeline(&gpu.quad_pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.set_vertex_buffer(0, gpu.corner_buffer.slice(..));
                pass.set_index_buffer(gpu.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..6, 0, 0..1);
            }
            if let Err(error) = gpu
                .text_renderer
                .render(&gpu.atlas, &gpu.viewport, &mut pass)
            {
                eprintln!("aether-runtime: texto: {error}");
            }
        }
        gpu.queue.submit(Some(encoder.finish()));
        gpu.queue.present(frame);
        gpu.atlas.trim();
    }
}

struct Application {
    title: String,
    root: Option<Widget>,
    runner: Option<Runner>,
}

impl ApplicationHandler for Application {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.runner.is_some() {
            return;
        }
        let root = self.root.take().expect("root da tela");
        let attributes = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(Size::Logical(LogicalSize::new(
                (root.width.max(240.0) + 16.0) as f64,
                (root.height.max(320.0) + 16.0) as f64,
            )));
        let window = Arc::new(event_loop.create_window(attributes).expect("janela winit"));
        self.runner = Some(Runner::new(root, window));
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(runner) = self.runner.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => runner.resize(size),
            WindowEvent::RedrawRequested => runner.draw(),
            WindowEvent::CursorMoved { position, .. } => runner.on_cursor_moved(position),
            WindowEvent::MouseInput { state, button, .. } => runner.on_mouse_button(state, button),
            WindowEvent::KeyboardInput { event, .. } => runner.on_keyboard(event),
            WindowEvent::ModifiersChanged(modifiers) => {
                runner.shift = modifiers.state().shift_key()
            }
            WindowEvent::Ime(Ime::Commit(text)) => runner.on_ime(text),
            _ => {}
        }
    }
}

/// Abre a janela desktop com a tela gerada.
pub fn run(title: &str, root: Widget) {
    let event_loop = EventLoop::new().expect("winit event loop");
    let mut app = Application {
        title: title.to_string(),
        root: Some(root),
        runner: None,
    };
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("aether-runtime: event loop: {error}");
    }
}
