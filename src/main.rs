//! SimplePresenter: Bible and lyrics projection.
#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod audio;
mod bible;
mod browser;
mod canvas;
mod displays;
mod fonts;
#[cfg(target_os = "macos")]
mod macos_open;
mod media;
mod offscreen;
mod paths;
mod player;
mod playlist;
mod ppt;
mod server;
mod settings;
mod settings_ui;
mod songs;
mod theme;
mod update;

fn main() -> eframe::Result {
    env_logger::init();
    // Leave a crash log in the data directory: a GUI build shows no console,
    // so a panic would otherwise vanish without a trace.
    std::panic::set_hook(Box::new(|info| {
        let trace = std::backtrace::Backtrace::capture();
        let msg = format!("{info}\n\n{trace}");
        let _ = std::fs::write(paths::data_dir().join("crash.log"), &msg);
        eprintln!("{msg}");
    }));
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--youtube-player") {
        return player::run(&args[2..]);
    }
    let icon = std::fs::read(paths::resource_dir().join("Logo.png"))
        .ok()
        .and_then(|b| image::load_from_memory(&b).ok())
        .map(|i| {
            let i = i
                .resize(256, 256, image::imageops::FilterType::Triangle)
                .to_rgba8();
            egui::IconData {
                width: i.width(),
                height: i.height(),
                rgba: i.into_raw(),
            }
        });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SimplePresenter")
        .with_inner_size([1400.0, 860.0])
        .with_min_inner_size([900.0, 600.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        persist_window: false,
        window_builder: Some(Box::new(|mut viewport| {
            viewport.position = None;
            viewport.fullscreen = Some(false);
            viewport.maximized = Some(false);
            viewport
        })),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    {
        use winit::event_loop::EventLoop;

        // macOS sends double-clicked documents as Apple events rather than
        // command-line arguments. Create the event loop explicitly so the
        // open-file handlers can be installed before the event loop starts.
        let event_loop = EventLoop::<eframe::UserEvent>::with_user_event().build()?;
        let mut winit_app = eframe::create_native(
            "SimplePresenter",
            options,
            Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
            &event_loop,
        );
        // winit creates its application delegate during create_native; install
        // the Finder document handlers only after that delegate exists.
        macos_open::install_open_file_handlers();
        event_loop.run_app(&mut winit_app)?;
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    eframe::run_native(
        "SimplePresenter",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
