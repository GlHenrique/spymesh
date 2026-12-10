//! Fila global de arquivos pedidos pelo sistema (ex.: "Abrir com…" no Finder).

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static QUEUE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CONTEXT: OnceLock<eframe::egui::Context> = OnceLock::new();

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn push(path: PathBuf) {
    QUEUE.lock().unwrap().push(path);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

pub fn take() -> Vec<PathBuf> {
    std::mem::take(&mut *QUEUE.lock().unwrap())
}

pub fn set_context(ctx: eframe::egui::Context) {
    let _ = CONTEXT.set(ctx);
}
