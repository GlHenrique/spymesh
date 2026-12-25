//! Filas globais de pedidos vindos do sistema: arquivos ("Abrir com…" no Finder) e
//! itens do menu do app no macOS ("Sobre", "Verificar atualizações…").

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static QUEUE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static UI_QUEUE: Mutex<Vec<UiRequest>> = Mutex::new(Vec::new());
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiRequest {
    /// Só o menu do macOS pede; nos outros sistemas o botão abre a janela direto.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    About,
    CheckForUpdates,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn push_ui(request: UiRequest) {
    UI_QUEUE.lock().unwrap().push(request);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

pub fn take_ui() -> Vec<UiRequest> {
    std::mem::take(&mut *UI_QUEUE.lock().unwrap())
}
