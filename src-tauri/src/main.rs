#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controllers;
mod metar;
mod tiles;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

const INSTRUMENT_WINDOW: &str = "instruments";

/// Opens the detached instrument window, or focuses it when it already exists.
#[tauri::command]
async fn open_instruments(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(INSTRUMENT_WINDOW) {
        return window.set_focus().map_err(|error| error.to_string());
    }
    WebviewWindowBuilder::new(
        &app,
        INSTRUMENT_WINDOW,
        WebviewUrl::App("index.html?instruments=1".into()),
    )
    .title("VectorFS Instruments")
    .inner_size(960.0, 560.0)
    .min_inner_size(480.0, 280.0)
    .build()
    .map(|_| ())
    .map_err(|error| error.to_string())
}

fn main() {
    tauri::Builder::default()
        .manage(controllers::Controllers::default())
        .setup(|app| {
            let cache = app.path().app_cache_dir()?;
            app.manage(metar::MetarCache::new(cache.join("metar"))?);
            app.manage(tiles::TileCache::new(cache.join("tiles"))?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_instruments,
            metar::fetch_metar,
            tiles::fetch_tile,
            tiles::cache_status,
            tiles::clear_cache,
            controllers::start_controllers,
            controllers::stop_controllers,
        ])
        .run(tauri::generate_context!())
        .expect("VectorFS desktop shell failed to start");
}
