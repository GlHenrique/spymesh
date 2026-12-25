#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod logo;
#[cfg(target_os = "macos")]
mod macos_menu;
#[cfg(target_os = "macos")]
mod macos_open;
mod open_requests;
mod update;
mod viewer;
#[cfg(windows)]
mod windows_register;

use eframe::egui;
pub use spymesh::{i18n, mesh};

/// `spymesh --thumbnail <entrada> <saida.png> [tamanho]`: gera a miniatura sem abrir janela
/// (usado para testes e pelo thumbnailer do Linux).
fn thumbnail_cli(args: &[std::ffi::OsString]) -> Option<i32> {
    if args.first()?.to_str()? != "--thumbnail" {
        return None;
    }
    let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: spymesh --thumbnail <input> <output.png> [size]");
        return Some(2);
    };
    let size = args.get(3).and_then(|s| s.to_str()?.parse().ok()).unwrap_or(256);
    match spymesh::raster::thumbnail_png(input.as_ref(), size).and_then(|png| std::fs::write(output, png).map_err(|e| e.to_string())) {
        Ok(()) => Some(0),
        Err(e) => {
            eprintln!("{e}");
            Some(1)
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = thumbnail_cli(&args) {
        std::process::exit(code);
    }
    #[cfg(windows)]
    {
        if args.first().and_then(|a| a.to_str()) == Some("--unregister-thumbnails") {
            std::process::exit(windows_register::unregister().map_or(1, |_| 0));
        }
        windows_register::ensure_registered();
    }

    #[cfg(target_os = "macos")]
    macos_open::install();

    let initial = std::env::args_os()
        .skip(1)
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file());

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SpyMesh")
            .with_inner_size([900.0, 700.0])
            .with_min_inner_size([300.0, 240.0])
            .with_drag_and_drop(true)
            .with_icon({
                // Ícone da janela/barra de tarefas (Windows e Linux; no macOS vem do .app).
                let (width, height, rgba) = logo::rgba();
                egui::IconData { rgba, width, height }
            }),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native(
        "SpyMesh",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, initial)?))),
    )
}
