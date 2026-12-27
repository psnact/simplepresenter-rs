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
mod lyrics_import;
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

#[cfg(target_os = "windows")]
fn registered_target_exists(value: &str) -> bool {
    let value = value.trim();
    let path = if let Some(rest) = value.strip_prefix('"') {
        rest.split('"').next()
    } else {
        value.split([',', ' ']).next()
    };
    path.is_some_and(|p| !p.is_empty() && std::path::Path::new(p).exists())
}

#[cfg(target_os = "windows")]
fn ensure_playlist_file_association() {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};

    const PROGID: &str = "SimplePresenter.Playlist";

    let classes_root = RegKey::predef(HKEY_CLASSES_ROOT);
    if let Ok(ext) = classes_root.open_subkey(".spp")
        && let Ok(owner) = ext.get_value::<String, _>("")
    {
        if !owner.is_empty() && owner != PROGID {
            return;
        }
        if owner == PROGID {
            let command_ok = classes_root
                .open_subkey(format!(r"{PROGID}\shell\open\command"))
                .and_then(|k| k.get_value::<String, _>(""))
                .is_ok_and(|v| registered_target_exists(&v));
            let icon_ok = classes_root
                .open_subkey(format!(r"{PROGID}\DefaultIcon"))
                .and_then(|k| k.get_value::<String, _>(""))
                .is_ok_and(|v| registered_target_exists(&v));
            if command_ok && icon_ok {
                return;
            }
        }
    }

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.to_string_lossy().replace('/', "\\");
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok((classes, _)) = hkcu.create_subkey(r"Software\Classes") else {
        return;
    };
    let Ok((ext, _)) = classes.create_subkey(".spp") else {
        return;
    };
    let _ = ext.set_value("", &PROGID.to_string());
    let Ok((progid, _)) = classes.create_subkey(PROGID) else {
        return;
    };
    let _ = progid.set_value("", &"SimplePresenter Playlist".to_string());
    if let Ok((icon, _)) = progid.create_subkey("DefaultIcon") {
        let _ = icon.set_value("", &format!("\"{exe}\",0"));
    }
    if let Ok((command, _)) = progid.create_subkey(r"shell\open\command") {
        let _ = command.set_value("", &format!("\"{exe}\" \"%1\""));
    }
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let ie4uinit = std::path::PathBuf::from(system_root).join(r"System32\ie4uinit.exe");
    let _ = std::process::Command::new(ie4uinit).arg("-show").spawn();
}

fn main() -> eframe::Result {
    env_logger::init();
    #[cfg(target_os = "windows")]
    ensure_playlist_file_association();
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
    if std::env::consts::OS == "macos" {
        // eframe substitutes its own default application icon when no viewport
        // icon is present. An explicitly empty icon makes it leave the bundle
        // icon alone, preserving the correct macOS artwork and dark treatment.
        viewport = viewport.with_icon(std::sync::Arc::new(egui::IconData::default()));
    } else if let Some(icon) = icon {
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
