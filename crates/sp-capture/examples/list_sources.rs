//! Prints the windows the picker would list on this PC (CAP-1).
//!
//! Run: `cargo run -p sp-capture --example list_sources`

#[cfg(windows)]
fn main() {
    use sp_capture::{group, CaptureProvider, WindowsCaptureProvider};

    let provider = WindowsCaptureProvider::new(Vec::new);
    match provider.candidates() {
        Ok(found) => {
            let groups = group(&found);
            println!("{} windows:", groups.windows.len());
            for window in &groups.windows {
                println!(
                    "  {} - {} ({} x {})",
                    window.app.as_deref().unwrap_or("?"),
                    window.title,
                    window.width,
                    window.height
                );
            }
        }
        Err(error) => println!("{}", error.message),
    }
}

#[cfg(not(windows))]
fn main() {
    println!("This example only runs on Windows.");
}
