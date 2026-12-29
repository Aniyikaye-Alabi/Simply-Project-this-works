//! Build script: lets Tauri generate the window and permission metadata.
//!
//! Listing the commands here means a window can only call the ones its capability
//! names, so the output window cannot edit anything (ADR 0003).

fn main() {
    let commands = tauri_build::AppManifest::new().commands(&[
        "show_list_get",
        "show_list_add",
        "show_list_add_with_picker",
        "show_list_set_visible",
        "show_list_move",
        "show_list_remove",
        "show_list_set_video",
        "show_list_skip_video",
        "capture_sources",
        "capture_thumbnail",
        "capture_add",
        "output_status",
        "output_start",
        "output_stop",
        "output_frame",
        "output_choose",
        "output_identify",
        "output_extend_screens",
        "output_open_display_settings",
    ]);
    if let Err(err) = tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
    {
        println!("cargo::error={err}");
        std::process::exit(1);
    }
}
