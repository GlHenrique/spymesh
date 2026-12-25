use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

use eframe::egui::{self, Color32, Key, Modifiers, PointerButton, Sense};
use eframe::{egui_glow, glow};
use glam::Vec3;

use crate::i18n::{self as t, fill};
use crate::mesh::{self, Mesh};
use crate::open_requests::UiRequest;
use crate::update::{self, Checker, Status};
use crate::viewer::{Camera, Renderer};

/// Cores no estilo do Quick Look: fundo escuro ou claro conforme o tema do sistema.
const BACKGROUND_DARK: Color32 = Color32::from_rgb(30, 30, 30);
const BACKGROUND_LIGHT: Color32 = Color32::from_rgb(236, 236, 236);
/// Cinza do modelo (0–1): um pouco mais escuro no tema claro para não sumir no fundo.
const MODEL_DARK: f32 = 0.86;
const MODEL_LIGHT: f32 = 0.74;
/// A fonte do egui não tem o símbolo ⌘, então o atalho vai por extenso.
const OPEN_SHORTCUT: &str = if cfg!(target_os = "macos") { "(Cmd+O)" } else { "(Ctrl+O)" };

enum State {
    Empty,
    Loading(String),
    Error(String),
    Ready,
}

pub struct App {
    renderer: Arc<Mutex<Renderer>>,
    camera: Camera,
    home: Camera,
    state: State,
    rx: mpsc::Receiver<(PathBuf, Result<Mesh, String>)>,
    tx: mpsc::Sender<(PathBuf, Result<Mesh, String>)>,
    logo: egui::TextureHandle,
    updates: Checker,
    show_about: bool,
    /// Aviso de nova versão encontrado na verificação automática (fecha com "Agora não").
    show_update_banner: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>) -> Result<Self, String> {
        let gl = cc.gl.as_ref().ok_or(t::err_opengl())?;
        let renderer = Renderer::new(gl)?;
        // Segue o tema do sistema; SPYMESH_THEME=light|dark força um (útil para testes).
        let theme = match std::env::var("SPYMESH_THEME").as_deref() {
            Ok("light") => egui::ThemePreference::Light,
            Ok("dark") => egui::ThemePreference::Dark,
            _ => egui::ThemePreference::System,
        };
        cc.egui_ctx.set_theme(theme);
        crate::open_requests::set_context(cc.egui_ctx.clone());

        let (w, h, rgba) = crate::logo::rgba();
        let logo = cc.egui_ctx.load_texture(
            "spymesh-logo",
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba),
            egui::TextureOptions::LINEAR,
        );

        let (tx, rx) = mpsc::channel();
        let camera = Camera::framing(Vec3::ZERO, 1.0);
        let mut app = Self { renderer: Arc::new(Mutex::new(renderer)), camera, home: camera, state: State::Empty,
            rx,
            tx,
            logo,
            updates: Checker::new(),
            show_about: false,
            show_update_banner: true,
        };
        // Verificação silenciosa ao abrir: só aparece algo se houver versão nova.
        app.updates.check(&cc.egui_ctx);
        #[cfg(target_os = "macos")]
        crate::macos_menu::install();
        if let Some(path) = initial {
            app.open(&cc.egui_ctx, path);
        }
        Ok(app)
    }

    fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        let name = file_name(&path);
        if !mesh::is_supported(&path) {
            self.state = State::Error(format!("{name}: {}", t::err_format()));
            return;
        }
        self.state = State::Loading(name);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = mesh::load(&path);
            let _ = tx.send((path, result));
            ctx.request_repaint();
        });
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(t::models_filter(), mesh::EXTENSIONS)
            .pick_file()
        {
            self.open(ctx, path);
        }
    }

    fn finish_load(&mut self, ctx: &egui::Context, frame: &eframe::Frame, path: PathBuf, result: Result<Mesh, String>) {
        let name = file_name(&path);
        match result {
            Ok(mesh) => {
                let (min, max) = mesh.bounds();
                let (min, max) = (Vec3::from(min), Vec3::from(max));
                if let Some(gl) = frame.gl() {
                    self.renderer.lock().unwrap().set_mesh(gl, &mesh);
                }
                self.home = Camera::framing((min + max) / 2.0, (max - min).length() / 2.0);
                self.camera = self.home;
                self.state = State::Ready;
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(name));
            }
            Err(e) => self.state = State::Error(format!("{name}: {e}")),
        }
    }
}

impl App {
    /// Botão/janela "Sobre" (com "Verificar atualizações") e o aviso de nova versão.
    fn about_and_updates(&mut self, ctx: &egui::Context) {
        let status = self.updates.status();

        // No macOS o "Sobre" fica no menu do app (macos_menu.rs); nos outros, num botão.
        if !cfg!(target_os = "macos") {
            egui::Area::new(egui::Id::unique("about-button"))
                .anchor(egui::Align2::RIGHT_TOP, [-10.0, 10.0])
                .show(ctx, |ui| {
                    if ui.small_button(t::about()).clicked() {
                        self.show_about = !self.show_about;
                    }
                });
        }

        if let (true, Status::Available { version, url }) = (self.show_update_banner && !self.show_about, &status) {
            egui::Area::new(egui::Id::unique("update-banner"))
                .anchor(egui::Align2::CENTER_TOP, [0.0, 10.0])
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(fill(t::new_version(), version));
                            if ui.button(t::download()).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(url));
                            }
                            if ui.button(t::not_now()).clicked() {
                                self.show_update_banner = false;
                            }
                        });
                    });
                });
        }

        if !self.show_about {
            return;
        }
        let mut open = true;
        let mut check = false;
        let logo = (self.logo.id(), egui::vec2(72.0, 72.0));
        egui::Window::new(t::about_app())
            .id(egui::Id::unique("about-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(280.0);
                ui.vertical_centered(|ui| {
                    ui.add(egui::Image::new(logo));
                    ui.heading("SpyMesh");
                    ui.label(fill(t::version(), update::CURRENT_VERSION));
                    ui.add_space(4.0);
                    ui.label(t::tagline());
                    ui.hyperlink_to(t::source_code(), update::REPOSITORY_PAGE);
                    ui.add_space(8.0);
                    language_picker(ui);
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    let checking = status == Status::Checking;
                    if ui.add_enabled(!checking, egui::Button::new(t::check_updates())).clicked() {
                        check = true;
                    }
                    ui.add_space(4.0);
                    match &status {
                        Status::Idle => {}
                        Status::Checking => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(t::checking());
                            });
                        }
                        Status::UpToDate => {
                            ui.label(t::up_to_date());
                        }
                        Status::Available { version, url } => {
                            ui.label(egui::RichText::new(fill(t::new_version(), version)).strong());
                            if ui.button(t::download()).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(url));
                            }
                        }
                        Status::Failed(e) => {
                            ui.label(fill(t::check_failed(), e));
                        }
                    }
                });
            });
        self.show_about = open;
        if check {
            self.updates.check(ctx);
        }
    }
}

/// Lista de idiomas, cada um escrito no próprio idioma.
fn language_picker(ui: &mut egui::Ui) {
    let before = t::chosen();
    let mut choice = before;
    let name = |c: Option<t::Lang>| c.map_or(t::language_auto(), |l| t::LANGS[l as usize].2);
    ui.label(t::language());
    egui::ComboBox::from_id_salt("language").width(180.0).selected_text(name(before)).show_ui(ui, |ui| {
        ui.selectable_value(&mut choice, None, name(None));
        for (lang, _, own_name) in t::LANGS {
            ui.selectable_value(&mut choice, Some(lang), own_name);
        }
    });
    if choice != before {
        t::choose(choice);
        #[cfg(target_os = "macos")]
        crate::macos_menu::set_titles();
        #[cfg(windows)]
        crate::windows_register::ensure_registered();
        ui.ctx().request_repaint();
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        while let Ok((path, result)) = self.rx.try_recv() {
            self.finish_load(ctx, frame, path, result);
        }
        // Arquivos vindos do Finder ("Abrir com…") ou arrastados para a janela.
        let mut incoming = crate::open_requests::take();
        incoming.extend(ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>()));
        if let Some(path) = incoming.pop() {
            self.open(ctx, path);
        }
        for request in crate::open_requests::take_ui() {
            self.show_about = true;
            if request == UiRequest::CheckForUpdates {
                self.updates.check(ctx);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
            self.open_dialog(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let dark = ui.visuals().dark_mode;
        painter.rect_filled(rect, 0.0, if dark { BACKGROUND_DARK } else { BACKGROUND_LIGHT });
        let model_gray = if dark { MODEL_DARK } else { MODEL_LIGHT };
        let hint = if dark { Color32::GRAY } else { Color32::from_gray(80) };

        if let State::Ready = self.state {
            let pan = response.dragged_by(PointerButton::Secondary)
                || response.dragged_by(PointerButton::Middle)
                || (response.dragged_by(PointerButton::Primary) && ui.input(|i| i.modifiers.shift));
            let delta = response.drag_delta();
            if pan {
                self.camera.pan(delta.x, delta.y, rect.height());
            } else if response.dragged_by(PointerButton::Primary) {
                self.camera.rotate(delta.x, delta.y);
            }
            if response.hovered() {
                let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                if scroll != 0.0 || pinch != 1.0 {
                    self.camera.zoom((-scroll * 0.003).exp() / pinch);
                }
            }
            if response.double_clicked() {
                self.camera = self.home;
            }

            let renderer = self.renderer.clone();
            let camera = self.camera;
            let aspect = rect.width() / rect.height().max(1.0);
            let callback = egui_glow::CallbackFn::new(move |_info, painter| {
                renderer.lock().unwrap().paint(painter.gl(), &camera, aspect, model_gray);
            });
            painter.add(egui::PaintCallback { rect, callback: Arc::new(callback) });

            let hint_color = if dark { Color32::from_gray(120) } else { Color32::from_gray(110) };
            painter.text(
                rect.center_bottom() - egui::vec2(0.0, 8.0),
                egui::Align2::CENTER_BOTTOM,
                t::hint(),
                egui::FontId::proportional(11.0),
                hint_color,
            );
        }

        let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            painter.rect_stroke(rect.shrink(8.0), 12.0, (2.0, Color32::from_rgb(90, 140, 255)), egui::StrokeKind::Inside);
        }

        let message = match &self.state {
            State::Empty => Some((t::drop_here().to_string(), hint)),
            State::Loading(name) => Some((fill(t::opening(), name), hint)),
            State::Error(e) => Some((e.clone(), if dark { Color32::from_rgb(240, 120, 110) } else { Color32::from_rgb(190, 40, 30) })),
            State::Ready => None,
        };
        if let (Some((text, color)), false) = (message, self.show_about) {
            let show_button = !matches!(self.state, State::Loading(_));
            let show_logo = matches!(self.state, State::Empty) && rect.height() > 320.0;
            let logo = (self.logo.id(), egui::vec2(112.0, 112.0));
            let mut open = false;
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.vertical_centered(|ui| {
                    if show_logo {
                        ui.add_space(rect.height() / 2.0 - 30.0 - 128.0);
                        ui.add(egui::Image::new(logo));
                        ui.add_space(16.0);
                    } else {
                        ui.add_space(rect.height() / 2.0 - 30.0);
                    }
                    ui.label(egui::RichText::new(text).size(16.0).color(color));
                    ui.add_space(10.0);
                    if show_button && ui.button(format!("{}  {OPEN_SHORTCUT}", t::open_file())).clicked() {
                        open = true;
                    }
                });
            });
            if open {
                self.open_dialog(ui.ctx());
            }
        }

        self.about_and_updates(ui.ctx());
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        if let Some(gl) = gl {
            self.renderer.lock().unwrap().destroy(gl);
        }
    }
}
