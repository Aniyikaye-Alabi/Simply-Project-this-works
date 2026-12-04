//! Prints the screens Windows reports. Run it with your projector plugged in:
//! `cargo run -p sp-display --example list_displays`

#[cfg(windows)]
fn main() {
    use sp_display::{identify_numbers, DisplayProvider, WindowsDisplayProvider};

    let provider = WindowsDisplayProvider::new();
    match provider.displays() {
        Ok(displays) => {
            let numbers = identify_numbers(&displays);
            println!("{} screen(s) found", displays.len());
            for display in &displays {
                let number = numbers
                    .iter()
                    .find(|(id, _)| id == &display.id)
                    .map_or(0, |(_, n)| *n);
                println!(
                    "#{number} {} {}x{} at ({}, {}) scale {}%{}\n    id: {}",
                    display.name,
                    display.width,
                    display.height,
                    display.x,
                    display.y,
                    display.scale_percent,
                    if display.is_primary { " [main]" } else { "" },
                    display.id.0,
                );
            }
        }
        Err(error) => println!("{error}"),
    }
}

#[cfg(not(windows))]
fn main() {
    println!("This example only runs on Windows.");
}
