//! M2 spike, step 1: how fast and how late does Windows Graphics Capture deliver frames?
//!
//! Run: `cargo run --release -p sp-capture --example capture_latency`
//! A Windows picker opens. Choose a window or screen that is changing (a video, a
//! clock). After 10 seconds the numbers are printed.

#[cfg(windows)]
mod spike {
    use std::error::Error;
    use std::time::{Duration, Instant};

    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
    use windows_capture::frame::Frame;
    use windows_capture::graphics_capture_api::InternalCaptureControl;
    use windows_capture::graphics_capture_picker::GraphicsCapturePicker;
    use windows_capture::settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    };

    const RUN_FOR: Duration = Duration::from_secs(10);

    type BoxError = Box<dyn Error + Send + Sync>;

    struct Stats {
        started: Instant,
        frames: u32,
        /// Milliseconds between the frame being captured and our code seeing it.
        age_ms: Vec<f64>,
        /// Milliseconds spent copying the frame from the GPU to memory.
        readback_ms: Vec<f64>,
        size: (u32, u32),
        ticks_per_second: f64,
    }

    fn now_ticks() -> Result<i64, BoxError> {
        let mut ticks = 0i64;
        // SAFETY: the pointer is to a local integer that outlives the call.
        unsafe { QueryPerformanceCounter(&mut ticks)? };
        Ok(ticks)
    }

    impl Stats {
        fn print(&mut self) {
            let seconds = self.started.elapsed().as_secs_f64().max(0.001);
            println!(
                "{} x {} px, {} frames, {:.1} frames per second",
                self.size.0,
                self.size.1,
                self.frames,
                f64::from(self.frames) / seconds
            );
            report("Frame age when received", &mut self.age_ms);
            report("GPU to memory copy", &mut self.readback_ms);
        }
    }

    impl GraphicsCaptureApiHandler for Stats {
        type Flags = ();
        type Error = BoxError;

        fn new(_ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
            let mut freq = 0i64;
            // SAFETY: the pointer is to a local integer that outlives the call.
            unsafe { QueryPerformanceFrequency(&mut freq)? };
            Ok(Self {
                started: Instant::now(),
                frames: 0,
                age_ms: Vec::new(),
                readback_ms: Vec::new(),
                size: (0, 0),
                ticks_per_second: freq as f64,
            })
        }

        fn on_frame_arrived(
            &mut self,
            frame: &mut Frame,
            control: InternalCaptureControl,
        ) -> Result<(), Self::Error> {
            // The capture time is in 100 ns units on the same clock as the counter.
            let captured = frame.timestamp()?.Duration as f64 / 10_000_000.0;
            let seen = now_ticks()? as f64 / self.ticks_per_second;
            self.age_ms.push((seen - captured) * 1000.0);

            let copy_started = Instant::now();
            let buffer = frame.buffer()?;
            self.size = (buffer.width(), buffer.height());
            let mut packed = Vec::new();
            let _bytes = buffer.as_nopadding_buffer(&mut packed);
            self.readback_ms
                .push(copy_started.elapsed().as_secs_f64() * 1000.0);

            self.frames += 1;
            if self.started.elapsed() >= RUN_FOR {
                self.print();
                control.stop();
            }
            Ok(())
        }

        fn on_closed(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    fn percentile(values: &mut [f64], p: f64) -> f64 {
        values.sort_by(f64::total_cmp);
        let index = ((values.len() as f64 - 1.0) * p).round() as usize;
        values.get(index).copied().unwrap_or(0.0)
    }

    fn report(name: &str, values: &mut [f64]) {
        let mean = values.iter().sum::<f64>() / values.len().max(1) as f64;
        println!(
            "{name}: mean {mean:.1} ms, median {:.1}, 95th {:.1}, worst {:.1}",
            percentile(values, 0.5),
            percentile(values, 0.95),
            percentile(values, 1.0),
        );
    }

    pub fn run() -> Result<(), BoxError> {
        let Some(item) = GraphicsCapturePicker::pick_item()? else {
            println!("Nothing was picked.");
            return Ok(());
        };
        let settings = Settings::new(
            item,
            CursorCaptureSettings::Default,
            DrawBorderSettings::Default,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Bgra8,
            (),
        );
        println!("Capturing for {} seconds...", RUN_FOR.as_secs());
        let started = Instant::now();
        Stats::start(settings)?;
        println!(
            "Capture ended after {:.1} s",
            started.elapsed().as_secs_f64()
        );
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
