#![windows_subsystem = "windows"]

mod blueprints;
mod context;
mod controls;
mod debug;
// the simulator runs in the desktop app
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
mod demo;
#[cfg(not(target_arch = "wasm32"))]
mod focus;
#[cfg(not(target_arch = "wasm32"))]
mod fonts;
#[cfg(not(target_arch = "wasm32"))]
mod gamedata;
#[cfg(not(target_arch = "wasm32"))]
mod gamelog;
#[cfg(not(target_arch = "wasm32"))]
mod gamemodel;
#[cfg(not(target_arch = "wasm32"))]
mod gametext;
mod gpu;
mod i18n;
mod icons;
#[cfg(not(target_arch = "wasm32"))]
mod keys;
mod model;
mod pages;
mod paint;
mod proto;
#[cfg(not(target_arch = "wasm32"))]
mod profile;
mod readings;
#[cfg(target_arch = "wasm32")]
mod remote;
#[cfg(not(target_arch = "wasm32"))]
mod screen;
mod signature;
mod skin;
mod sound;
mod stats;
#[cfg(not(target_arch = "wasm32"))]
mod telemetry;
mod theme;
mod tiles;
mod ui;
#[cfg(not(target_arch = "wasm32"))]
mod update;
#[cfg(not(target_arch = "wasm32"))]
mod web;
mod wire;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let mut opts = ui::Options { app_name: "StarMFD".into(), demo: false, fullscreen: false, headless: false };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--demo" => opts.demo = true,
            "--fullscreen" => opts.fullscreen = true,
            // server mode: no MFDs on the PC, only the iPad
            "--headless" => opts.headless = true,
            // Each profile keeps its own settings and window position, so several windows can run.
            "--profile" => {
                if let Some(name) = args.next() {
                    opts.app_name = format!("StarMFD-{name}");
                }
            }
            _ => {}
        }
    }
    let Some(_claim) = profile::open(&opts.app_name) else { return Ok(()) };
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(opts.app_name.clone())
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../web/icon-192.png")).expect("valid png"))
            .with_inner_size([1024.0, 640.0])
            .with_min_inner_size([320.0, 240.0])
            .with_fullscreen(opts.fullscreen),
        ..Default::default()
    };
    let name = opts.app_name.clone();
    eframe::run_native(&name, native, Box::new(|cc| Ok(Box::new(ui::App::new(cc, opts)))))
}

/// Web client (iPad), built with trunk: the same UI on the canvas of web/index.html.
#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast;
    wasm_bindgen_futures::spawn_local(async {
        let canvas = eframe::web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("mfd"))
            .and_then(|e| e.dyn_into::<eframe::web_sys::HtmlCanvasElement>().ok())
            .expect("canvas #mfd");
        let opts = ui::Options { app_name: "StarMFD".into(), demo: false, fullscreen: false, headless: false };
        eframe::WebRunner::new()
            .start(canvas, eframe::WebOptions::default(), Box::new(|cc| Ok(Box::new(ui::App::new(cc, opts)))))
            .await
            .expect("start web client");
    });
}
