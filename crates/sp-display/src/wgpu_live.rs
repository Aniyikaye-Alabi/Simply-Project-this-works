//! The native surface that draws a live window or screen on the output display with
//! `wgpu` (PRD CAP-2, ADR 0004).
//!
//! It runs its own window on its own thread, so a slow or crashed control window never
//! freezes the picture. Only the newest captured picture is kept; older ones are dropped,
//! never queued. The window is excluded from screen capture and kept out of Alt+Tab, the
//! taskbar and keyboard focus (CAP-3, OUT-4).
//!
//! This file has no `unsafe`: `wgpu` and `winit` wrap the Windows calls. The one raw
//! handle we need goes to [`crate::windows_provider::protect_output_window`].

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use sp_core::UserError;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::windows::EventLoopBuilderExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Fullscreen, Window, WindowId, WindowLevel};

use crate::display::Display;
use crate::live::{letterbox, FrameSink, LiveFrame, LiveSurface};
use crate::windows_provider::{protect_output_window, raise_output_window};

/// How long to wait for the window to appear before giving up.
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);

const SHADER: &str = r"
struct Scale { xy: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> scale: Scale;

struct Out { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    var p = array<vec2<f32>, 4>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 1.0));
    let q = p[i];
    var o: Out;
    o.pos = vec4<f32>(q * scale.xy, 0.0, 1.0);
    o.uv = vec2<f32>((q.x + 1.0) * 0.5, (1.0 - q.y) * 0.5);
    return o;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return textureSample(tex, samp, in.uv);
}
";

fn failed() -> UserError {
    UserError::new(
        "live_surface_failed",
        "The live picture could not be put on that screen.",
        "Pictures still work. Restart SimplyProject if live windows do not appear.",
    )
}

/// What the app thread tells the window thread. Each carries a generation number so
/// late pictures from an old stream can never be shown.
enum Command {
    /// New pictures are available.
    Wake,
    /// Hide and wait for the first picture of this generation.
    Begin(u64),
    /// Hide and forget.
    Hide(u64),
    /// Move to another display.
    Place(i32, i32, u32, u32),
    /// End the thread.
    Close,
}

#[derive(Default)]
struct Shared {
    generation: AtomicU64,
    slot: Mutex<Option<(u64, LiveFrame)>>,
    wake_pending: AtomicBool,
}

impl Shared {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<(u64, LiveFrame)>> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Runtime {
    proxy: EventLoopProxy<Command>,
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

/// The live surface. Create it closed with [`WgpuSurface::new`], then `open` it.
#[derive(Default)]
pub struct WgpuSurface {
    runtime: Option<Runtime>,
}

impl WgpuSurface {
    /// A closed surface.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl LiveSurface for WgpuSurface {
    fn open(&mut self, display: &Display) -> Result<(), UserError> {
        if let Some(runtime) = &self.runtime {
            let generation = runtime.shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
            *runtime.shared.slot() = None;
            let placed = runtime
                .proxy
                .send_event(Command::Place(
                    display.x,
                    display.y,
                    display.width,
                    display.height,
                ))
                .and_then(|()| runtime.proxy.send_event(Command::Hide(generation)));
            return placed.map_err(|_| failed());
        }
        let shared = Arc::new(Shared::default());
        let (proxy_tx, proxy_rx) = mpsc::channel();
        let (window_tx, window_rx) = mpsc::channel();
        let (x, y, width, height) = (display.x, display.y, display.width, display.height);
        let thread_shared = shared.clone();
        let thread = std::thread::spawn(move || {
            let built = EventLoop::<Command>::with_user_event()
                .with_any_thread(true)
                .build();
            let event_loop = match built {
                Ok(event_loop) => event_loop,
                Err(_) => {
                    let _ = proxy_tx.send(None);
                    return;
                }
            };
            event_loop.set_control_flow(ControlFlow::Wait);
            let _ = proxy_tx.send(Some(event_loop.create_proxy()));
            let mut app = App {
                shared: thread_shared,
                area: (x, y, width, height),
                gfx: None,
                current_generation: 0,
                visible: false,
                ready: window_tx,
            };
            let _ = event_loop.run_app(&mut app);
        });
        let proxy = proxy_rx
            .recv_timeout(OPEN_TIMEOUT)
            .ok()
            .flatten()
            .ok_or_else(failed)?;
        let opened = window_rx.recv_timeout(OPEN_TIMEOUT);
        if !matches!(opened, Ok(true)) {
            let _ = proxy.send_event(Command::Close);
            let _ = thread.join();
            return Err(failed());
        }
        self.runtime = Some(Runtime {
            proxy,
            shared,
            thread,
        });
        Ok(())
    }

    fn begin(&mut self) -> FrameSink {
        let Some(runtime) = &self.runtime else {
            return Arc::new(|_| {});
        };
        let generation = runtime.shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *runtime.shared.slot() = None;
        let _ = runtime.proxy.send_event(Command::Begin(generation));
        let shared = runtime.shared.clone();
        let proxy = runtime.proxy.clone();
        Arc::new(move |frame| {
            if shared.generation.load(Ordering::SeqCst) != generation {
                return;
            }
            *shared.slot() = Some((generation, frame));
            if !shared.wake_pending.swap(true, Ordering::SeqCst) {
                let _ = proxy.send_event(Command::Wake);
            }
        })
    }

    fn hide(&mut self) {
        if let Some(runtime) = &self.runtime {
            let generation = runtime.shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
            *runtime.shared.slot() = None;
            let _ = runtime.proxy.send_event(Command::Hide(generation));
        }
    }

    fn close(&mut self) {
        // Keep the thread: it cannot be recreated. Hiding is all that "closed" needs.
        self.hide();
    }
}

impl WgpuSurface {
    /// End the window thread for good. Only when the surface is dropped: Windows allows
    /// one event loop per process, so it cannot be started again.
    fn shutdown(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            let _ = runtime.proxy.send_event(Command::Close);
            let _ = runtime.thread.join();
        }
    }
}

impl Drop for WgpuSurface {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct Picture {
    texture: wgpu::Texture,
    bind: wgpu::BindGroup,
    size: (u32, u32),
}

struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    scale: wgpu::Buffer,
    picture: Option<Picture>,
}

type GfxError = Box<dyn std::error::Error + Send + Sync>;

impl Gfx {
    fn new(window: Arc<Window>) -> Result<Self, GfxError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or("no surface format")?;
        // Lowest delay first (ADR 0004): draw straight away, otherwise the newest wins.
        let present_mode = [
            wgpu::PresentMode::Immediate,
            wgpu::PresentMode::Mailbox,
            wgpu::PresentMode::Fifo,
        ]
        .into_iter()
        .find(|m| caps.present_modes.contains(m))
        .unwrap_or(wgpu::PresentMode::Fifo);
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &config);

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("live"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(config.format.into())],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let scale = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            window,
            surface,
            device,
            queue,
            config,
            pipeline,
            layout,
            sampler,
            scale,
            picture: None,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Upload a picture, making a new texture when the size changes. A picture whose
    /// buffer does not match its size is ignored, never trusted.
    fn upload(&mut self, frame: &LiveFrame) {
        let expected = u64::from(frame.width) * u64::from(frame.height) * 4;
        if frame.width == 0 || frame.height == 0 || expected != frame.bgra.len() as u64 {
            return;
        }
        let size = (frame.width, frame.height);
        if self.picture.as_ref().map(|p| p.size) != Some(size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: frame.width,
                    height: frame.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.scale.as_entire_binding(),
                    },
                ],
            });
            self.picture = Some(Picture {
                texture,
                bind,
                size,
            });
        }
        if let Some(picture) = &self.picture {
            self.queue.write_texture(
                picture.texture.as_image_copy(),
                &frame.bgra,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.width * 4),
                    rows_per_image: Some(frame.height),
                },
                wgpu::Extent3d {
                    width: frame.width,
                    height: frame.height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn draw(&mut self) {
        let Some(picture) = &self.picture else {
            return;
        };
        let (sx, sy) = letterbox(picture.size, (self.config.width, self.config.height));
        let mut bytes = [0u8; 16];
        for (chunk, value) in bytes.chunks_exact_mut(4).zip([sx, sy, 0.0, 0.0]) {
            chunk.copy_from_slice(&value.to_le_bytes());
        }
        self.queue.write_buffer(&self.scale, 0, &bytes);
        let Ok(output) = self.surface.get_current_texture() else {
            self.surface.configure(&self.device, &self.config);
            return;
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &picture.bind, &[]);
            pass.draw(0..4, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        output.present();
    }
}

struct App {
    shared: Arc<Shared>,
    /// Left, top, width and height of the display, in pixels.
    area: (i32, i32, u32, u32),
    gfx: Option<Gfx>,
    /// The newest generation seen. Older pictures are dropped.
    current_generation: u64,
    visible: bool,
    /// Tells `open` whether the window came up.
    ready: mpsc::Sender<bool>,
}

impl App {
    fn set_visible(&mut self, visible: bool) {
        if self.visible != visible {
            if let Some(gfx) = &self.gfx {
                gfx.window.set_visible(visible);
                if visible {
                    // Above the output window, which is also always on top.
                    if let Ok(handle) = gfx.window.window_handle() {
                        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                            raise_output_window(win32.hwnd.get());
                        }
                    }
                }
            }
            self.visible = visible;
        }
    }

    fn start_generation(&mut self, generation: u64) {
        if generation > self.current_generation {
            self.current_generation = generation;
            self.set_visible(false);
            if let Some(gfx) = &mut self.gfx {
                gfx.picture = None;
            }
        }
    }

    fn take_newest(&mut self) {
        // (debug) frame sizes are logged below
        self.shared.wake_pending.store(false, Ordering::SeqCst);
        let taken = self.shared.slot().take();
        let Some((generation, frame)) = taken else {
            return;
        };
        if generation < self.current_generation {
            return;
        }
        self.current_generation = generation;
        if let Some(gfx) = &mut self.gfx {
            gfx.upload(&frame);
            gfx.draw();
        }
        // Drawn first, shown after, so the first thing seen is the picture itself.
        if self.gfx.as_ref().is_some_and(|g| g.picture.is_some()) {
            self.set_visible(true);
        }
    }
}

impl ApplicationHandler<Command> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let (x, y, width, height) = self.area;
        // Fill exactly the chosen display, whatever its scaling: borderless fullscreen on
        // the monitor that sits at the display's position.
        let monitor = event_loop
            .available_monitors()
            .find(|m| m.position() == PhysicalPosition::new(x, y));
        let attributes = Window::default_attributes()
            .with_fullscreen(monitor.map(|m| Fullscreen::Borderless(Some(m))))
            .with_title("SimplyProject live output")
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(false)
            .with_active(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(x, y))
            .with_inner_size(PhysicalSize::new(width, height));
        let built = event_loop
            .create_window(attributes)
            .map_err(|e| Box::new(e) as GfxError)
            .and_then(|window| {
                window.set_cursor_visible(false);
                if let Ok(handle) = window.window_handle() {
                    if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                        protect_output_window(win32.hwnd.get());
                    }
                }
                Gfx::new(Arc::new(window))
            });
        match built {
            Ok(gfx) => {
                self.gfx = Some(gfx);
                let _ = self.ready.send(true);
            }
            Err(_) => {
                let _ = self.ready.send(false);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, command: Command) {
        match command {
            Command::Wake => self.take_newest(),
            Command::Begin(generation) => self.start_generation(generation),
            Command::Hide(generation) => self.start_generation(generation),
            Command::Place(x, y, width, height) => {
                self.area = (x, y, width, height);
                if let Some(gfx) = &self.gfx {
                    let monitor = event_loop
                        .available_monitors()
                        .find(|m| m.position() == PhysicalPosition::new(x, y));
                    gfx.window
                        .set_fullscreen(monitor.map(|m| Fullscreen::Borderless(Some(m))));
                }
            }
            Command::Close => event_loop.exit(),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized(size) => {
                if let Some(gfx) = &mut self.gfx {
                    gfx.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(gfx) = &mut self.gfx {
                    gfx.draw();
                }
            }
            // Nobody should close this window from the keyboard or mouse.
            WindowEvent::CloseRequested => {}
            WindowEvent::Destroyed => event_loop.exit(),
            _ => {}
        }
    }
}
