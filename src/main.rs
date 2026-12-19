#![windows_subsystem = "windows"]

mod context;
mod debug;
mod demo;
mod i18n;
mod icons;
mod pages;
mod telemetry;
mod theme;
mod ui;
mod update;
mod widgets;

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let mut opts = ui::Options { app_name: "StarMFD".into(), demo: false, fullscreen: false };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--demo" => opts.demo = true,
            "--fullscreen" => opts.fullscreen = true,
            // Each profile keeps its own settings and window position, so several windows can run.
            "--profile" => {
                if let Some(name) = args.next() {
                    opts.app_name = format!("StarMFD-{name}");
                }
            }
            _ => {}
        }
    }
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(opts.app_name.clone())
            .with_inner_size([1024.0, 640.0])
            .with_min_inner_size([320.0, 240.0])
            .with_fullscreen(opts.fullscreen),
        ..Default::default()
    };
    let name = opts.app_name.clone();
    eframe::run_native(&name, native, Box::new(|cc| Ok(Box::new(ui::App::new(cc, opts)))))
}
