use tauri::{menu::{Menu, MenuItem}, tray::TrayIconBuilder};

mod scanner;
mod ocr;
mod ollama;
mod filesystem;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Create tray icon
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&quit])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .on_menu_event(move |app, event| {
                    if event.id().as_ref() == "quit" {
                        app.exit(0);
                    }
                })
                .build(app)?;

            // For now, show in dock. Later we can make it tray-only with a menu to open window
            // #[cfg(target_os = "macos")]
            // app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            Ok(())
        })
        .manage(scanner::ScanSession::new())
        .invoke_handler(tauri::generate_handler![
            scanner::discover_scanners,
            scanner::start_scan_session,
            scanner::scan_page,
            scanner::save_as_pdf,
            scanner::get_session_pages,
            ocr::ocr_image,
            ollama::suggest_filename,
            ollama::suggest_folder,
            filesystem::get_directory_tree
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
