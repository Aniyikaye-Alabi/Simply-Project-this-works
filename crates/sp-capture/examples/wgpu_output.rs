//! M2 spike, step 2: draw a captured window on the second monitor with `wgpu`.
//!
//! Run: `cargo run --release -p sp-capture --example wgpu_output`
//! 1. A Windows picker opens. Choose a window that shows a running clock or stopwatch.
//! 2. A borderless window fills your second monitor (or the main one if there is only one).
//! 3. Film both screens with a phone at 60 fps. The gap between the two clocks is the delay.
//! 4. Press Esc to stop. The program prints how long each frame took inside the app.

#[cfg(windows)]
mod spike {
    use std::error::Error;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
    use windows_capture::frame::Frame;
    use windows_capture::graphics_capture_api::InternalCaptureControl;
    use windows_capture::graphics_capture_picker::GraphicsCapturePicker;
    use windows_capture::settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    };
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::keyboard::{Key, NamedKey};
    use winit::platform::windows::EventLoopBuilderExtWindows;
    use winit::window::{Fullscreen, Window, WindowId};

    type BoxError = Box<dyn Error + Send + Sync>;

    /// The newest captured frame. Older frames are dropped, never queued.
    struct Latest {
        width: u32,
        height: u32,
        bgra: Vec<u8>,
        arrived: Instant,
        serial: u64,
    }

    type Slot = Arc<Mutex<Option<Latest>>>;

    struct Grabber {
        slot: Slot,
        serial: u64,
    }

    impl GraphicsCaptureApiHandler for Grabber {
        type Flags = Slot;
        type Error = BoxError;

        fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
            Ok(Self {
                slot: ctx.flags,
                serial: 0,
            })
        }

        fn on_frame_arrived(
            &mut self,
            frame: &mut Frame,
            _control: InternalCaptureControl,
        ) -> Result<(), Self::Error> {
            let arrived = Instant::now();
            let buffer = frame.buffer()?;
            let (width, height) = (buffer.width(), buffer.height());
            let mut packed = Vec::new();
            let bytes = buffer.as_nopadding_buffer(&mut packed).to_vec();
            self.serial += 1;
            if let Ok(mut slot) = self.slot.lock() {
                *slot = Some(Latest {
                    width,
                    height,
                    bgra: bytes,
                    arrived,
                    serial: self.serial,
                });
            }
            Ok(())
        }

        fn on_closed(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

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

    impl Gfx {
        fn new(window: Arc<Window>) -> Result<Self, BoxError> {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
            let surface = instance.create_surface(window.clone())?;
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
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
            // Lowest delay first: draw straight away, otherwise the newest frame wins.
            let present_mode = [
                wgpu::PresentMode::Immediate,
                wgpu::PresentMode::Mailbox,
                wgpu::PresentMode::Fifo,
            ]
            .into_iter()
            .find(|m| caps.present_modes.contains(m))
            .unwrap_or(wgpu::PresentMode::Fifo);
            println!(
                "Graphics: {}, present mode {present_mode:?}",
                adapter.get_info().name
            );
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
                label: Some("spike"),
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

        /// Uploads a frame, replacing the texture when the source size changes.
        fn upload(&mut self, frame: &Latest) {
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

        /// Draws the current picture, letterboxed so it is never stretched.
        fn draw(&mut self) -> Result<(), BoxError> {
            let Some(picture) = &self.picture else {
                return Ok(());
            };
            let source = picture.size.0 as f32 / picture.size.1 as f32;
            let target = self.config.width as f32 / self.config.height as f32;
            let (sx, sy) = if source > target {
                (1.0, target / source)
            } else {
                (source / target, 1.0)
            };
            let mut bytes = [0u8; 16];
            for (chunk, value) in bytes.chunks_exact_mut(4).zip([sx, sy, 0.0, 0.0]) {
                chunk.copy_from_slice(&value.to_le_bytes());
            }
            self.queue.write_buffer(&self.scale, 0, &bytes);

            let output = match self.surface.get_current_texture() {
                Ok(texture) => texture,
                Err(_) => {
                    self.surface.configure(&self.device, &self.config);
                    return Ok(());
                }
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
            Ok(())
        }
    }

    struct App {
        slot: Slot,
        gfx: Option<Gfx>,
        shown_serial: u64,
        started: Instant,
        shown: u32,
        dropped: u64,
        in_app_ms: Vec<f64>,
        error: Option<BoxError>,
    }

    impl App {
        fn report(&mut self) {
            let seconds = self.started.elapsed().as_secs_f64().max(0.001);
            println!(
                "Shown {} frames in {:.1} s = {:.1} per second, {} captured frames skipped",
                self.shown,
                seconds,
                f64::from(self.shown) / seconds,
                self.dropped
            );
            let values = &mut self.in_app_ms;
            values.sort_by(f64::total_cmp);
            let at = |p: f64| {
                let index = ((values.len() as f64 - 1.0) * p).round() as usize;
                values.get(index).copied().unwrap_or(0.0)
            };
            let mean = values.iter().sum::<f64>() / values.len().max(1) as f64;
            println!(
                "Inside the app, capture to draw call: mean {mean:.1} ms, median {:.1}, 95th {:.1}, worst {:.1}",
                at(0.5),
                at(0.95),
                at(1.0)
            );
            println!("(The screen adds roughly 10 to 20 ms more. Use the phone film for the real figure.)");
        }
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.gfx.is_some() {
                return;
            }
            let primary = event_loop.primary_monitor();
            let monitor = event_loop
                .available_monitors()
                .find(|m| Some(m) != primary.as_ref())
                .or(primary);
            let attributes = Window::default_attributes()
                .with_title("wgpu output test")
                .with_decorations(false)
                .with_fullscreen(Some(Fullscreen::Borderless(monitor)));
            let result = event_loop
                .create_window(attributes)
                .map_err(BoxError::from)
                .and_then(|window| Gfx::new(Arc::new(window)));
            match result {
                Ok(gfx) => {
                    self.started = Instant::now();
                    self.gfx = Some(gfx);
                }
                Err(error) => {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::KeyboardInput { event, .. }
                    if event.state.is_pressed()
                        && event.logical_key == Key::Named(NamedKey::Escape) =>
                {
                    event_loop.exit();
                }
                WindowEvent::Resized(size) => {
                    if let Some(gfx) = &mut self.gfx {
                        gfx.resize(size.width, size.height);
                    }
                }
                WindowEvent::RedrawRequested => {
                    let newest = self.slot.lock().ok().and_then(|mut slot| {
                        let fresh = slot.as_ref().is_some_and(|f| f.serial != self.shown_serial);
                        if fresh {
                            slot.take()
                        } else {
                            None
                        }
                    });
                    let Some(gfx) = &mut self.gfx else { return };
                    if let Some(frame) = newest {
                        self.dropped += frame.serial.saturating_sub(self.shown_serial + 1);
                        self.shown_serial = frame.serial;
                        gfx.upload(&frame);
                        if let Err(error) = gfx.draw() {
                            self.error = Some(error);
                            event_loop.exit();
                            return;
                        }
                        self.shown += 1;
                        self.in_app_ms
                            .push(frame.arrived.elapsed().as_secs_f64() * 1000.0);
                    }
                }
                _ => {}
            }
        }

        fn about_to_wait(&mut self, _: &ActiveEventLoop) {
            if let Some(gfx) = &self.gfx {
                gfx.window.request_redraw();
            }
        }
    }

    pub fn run() -> Result<(), BoxError> {
        let Some(item) = GraphicsCapturePicker::pick_item()? else {
            println!("Nothing was picked.");
            return Ok(());
        };
        let slot: Slot = Arc::new(Mutex::new(None));
        let settings = Settings::new(
            item,
            CursorCaptureSettings::Default,
            DrawBorderSettings::Default,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            slot.clone(),
        );
        println!("Showing the picked window on the second monitor. Press Esc to stop.");

        // The window runs on its own thread; the picked item cannot leave this one.
        let window_slot = slot.clone();
        std::thread::spawn(move || {
            let outcome = show(window_slot);
            if let Err(error) = outcome {
                println!("The spike could not run: {error}");
                std::process::exit(1);
            }
            std::process::exit(0);
        });
        Grabber::start(settings)?;
        Ok(())
    }

    fn show(slot: Slot) -> Result<(), BoxError> {
        let event_loop = EventLoop::builder().with_any_thread(true).build()?;
        event_loop.set_control_flow(ControlFlow::Poll);
        let mut app = App {
            slot,
            gfx: None,
            shown_serial: 0,
            started: Instant::now(),
            shown: 0,
            dropped: 0,
            in_app_ms: Vec::new(),
            error: None,
        };
        event_loop.run_app(&mut app)?;
        if let Some(error) = app.error.take() {
            return Err(error);
        }
        app.report();
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = spike::run() {
        println!("The spike could not run: {error}");
    }
}

#[cfg(not(windows))]
fn main() {
    println!("This example only runs on Windows.");
}
