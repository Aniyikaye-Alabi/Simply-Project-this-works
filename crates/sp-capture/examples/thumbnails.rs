//! Takes a thumbnail of every screen and open window and saves them as PNG files (CAP-1).
//!
//! Run: `cargo run --release -p sp-capture --example thumbnails -- <folder>`

#[cfg(windows)]
fn main() {
    use std::time::Instant;

    use sp_capture::{group, CaptureProvider, SourceId, Thumbnailer, WindowsCaptureProvider};
    use sp_display::{monitor_handle, DisplayId, DisplayProvider, WindowsDisplayProvider};

    let Some(folder) = std::env::args().nth(1) else {
        println!("Give a folder to save the pictures in.");
        return;
    };
    if std::fs::create_dir_all(&folder).is_err() {
        println!("Could not create {folder}");
        return;
    }
    let screens = || {
        WindowsDisplayProvider::default()
            .displays()
            .unwrap_or_default()
            .into_iter()
            .map(|d| sp_capture::Candidate {
                id: SourceId::Screen(d.id.0.clone()),
                title: d.name.clone(),
                app: None,
                width: d.width,
                height: d.height,
            })
            .collect::<Vec<_>>()
    };
    let provider = WindowsCaptureProvider::new(screens);
    let thumbnailer =
        sp_capture::WindowsThumbnailer::new(|path| monitor_handle(&DisplayId(path.to_owned())));
    let Ok(found) = provider.candidates() else {
        println!("Could not list sources.");
        return;
    };
    let groups = group(&found);
    for (number, candidate) in groups.screens.iter().chain(&groups.windows).enumerate() {
        let started = Instant::now();
        let result = thumbnailer.thumbnail(&candidate.id, 320, 180);
        let took = started.elapsed().as_millis();
        match result {
            Ok(thumb) => {
                let file = format!("{folder}/{number}.png");
                let saved = std::fs::write(&file, &thumb.png).is_ok();
                println!(
                    "{number}: {} ({}x{}) -> {}x{} png, {} bytes, {took} ms, saved={saved}",
                    candidate.title,
                    candidate.width,
                    candidate.height,
                    thumb.width,
                    thumb.height,
                    thumb.png.len()
                );
            }
            Err(error) => println!(
                "{number}: {} -> {} ({took} ms)",
                candidate.title, error.message
            ),
        }
    }
}

#[cfg(not(windows))]
fn main() {
    println!("This example only runs on Windows.");
}
