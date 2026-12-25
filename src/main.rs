mod ai_prompt;
mod cli;
mod docker;
mod i18n;
mod rules;
mod scanner;
mod storage;
mod style;
mod symbols;
mod updater;

use eframe::egui::{self, Color32, FontId, RichText, Sense, Stroke};
use i18n::{t, tf};
use scanner::{Item, Progress, display_path, human};
use storage::Storage;
use style::{Kind, button, palette, semibold};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the "currently scanning" path is refreshed.
const SHOWN_PATH_INTERVAL: Duration = Duration::from_secs(1);
const FDA_POLL_INTERVAL: Duration = Duration::from_secs(2);
const TRASH_POLL_INTERVAL: Duration = Duration::from_secs(15);
const ROW_HEIGHT: f32 = 46.0;
/// The window at the start; the storage panel is added to the right of it.
const WINDOW_SIZE: egui::Vec2 = egui::vec2(664.0, 712.0);
const MIN_WINDOW_SIZE: egui::Vec2 = egui::vec2(600.0, 480.0);
const STORAGE_PANEL_WIDTH: f32 = 320.0;
/// The title bar with the buttons in it; its height puts them in line with the window buttons.
const TITLE_BAR_HEIGHT: f32 = 36.0;
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Cleaner")
        .with_title_shown(false)
        .with_titlebar_shown(false)
        .with_fullsize_content_view(true)
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "Cleaner",
        options,
        Box::new(|cc| {
            style::install(&cc.egui_ctx);
            updater::spawn();
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}

enum State {
    Idle,
    Scanning(Arc<Progress>),
    Results,
    Deleting(Arc<Progress>),
}

#[derive(Default)]
struct TrashState {
    size: Option<u64>,
    busy: bool,
    /// The size is being computed; a big Trash can take longer than the poll interval.
    checking: bool,
}

struct App {
    icon: Option<egui::TextureHandle>,
    state: State,
    items: Vec<Item>,
    fda: bool,
    fda_checked_at: Instant,
    shown_path: String,
    shown_path_at: Instant,
    to_trash: bool,
    confirm_delete: bool,
    confirm_empty_trash: bool,
    explain_fda: bool,
    /// AI prompt dialog: the prompt text and when it was last copied.
    ai_prompt: Option<(String, Option<Instant>)>,
    message: Option<String>,
    errors: Vec<String>,
    trash: Arc<Mutex<TrashState>>,
    trash_checked_at: Instant,
    trash_result: Arc<Mutex<Option<Result<(), String>>>>,
    /// The latest count of the disk space, and the last complete one, shown until the next is ready.
    storage_job: Option<Arc<storage::Job>>,
    storage: Option<Storage>,
    /// The window was made wider for the storage panel.
    widened: bool,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let icon = eframe::icon_data::from_png_bytes(APP_ICON_PNG).ok().map(|icon| {
            let size = [icon.width as usize, icon.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
            // The picture is much bigger than it is shown.
            let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ctx.load_texture("app icon", image, options)
        });
        Self {
            icon,
            state: State::Idle,
            items: vec![],
            fda: scanner::has_full_disk_access(),
            fda_checked_at: Instant::now(),
            shown_path: String::new(),
            shown_path_at: Instant::now() - SHOWN_PATH_INTERVAL,
            to_trash: true,
            confirm_delete: false,
            confirm_empty_trash: false,
            explain_fda: false,
            ai_prompt: None,
            message: None,
            errors: vec![],
            trash: Arc::new(Mutex::new(TrashState::default())),
            trash_checked_at: Instant::now() - TRASH_POLL_INTERVAL,
            trash_result: Arc::new(Mutex::new(None)),
            storage_job: None,
            storage: None,
            widened: false,
        }
    }

    fn selection(&self) -> (usize, u64) {
        self.items.iter().filter(|i| i.checked).fold((0, 0), |(n, b), i| (n + 1, b + i.size))
    }

    // ── Scan / delete workers ──────────────────────────────────────────────

    fn start_scan(&mut self) {
        let (rules, warning) = rules::load();
        self.message = warning;
        self.errors.clear();
        self.items.clear();
        self.shown_path.clear();
        self.shown_path_at = Instant::now() - SHOWN_PATH_INTERVAL;
        let progress = Arc::new(Progress::default());
        let p = progress.clone();
        std::thread::spawn(move || scanner::scan(rules, p));
        self.state = State::Scanning(progress);
        self.count_storage();
    }

    fn start_delete(&mut self) {
        let selected: Vec<Item> = self.items.iter().filter(|i| i.checked).cloned().collect();
        if selected.is_empty() {
            return;
        }
        self.errors.clear();
        self.message = None;
        self.shown_path_at = Instant::now() - SHOWN_PATH_INTERVAL;
        let progress = Arc::new(Progress::default());
        let p = progress.clone();
        let to_trash = self.to_trash;
        std::thread::spawn(move || scanner::delete(selected, to_trash, p));
        self.state = State::Deleting(progress);
    }

    /// (Re)counts what takes up the disk, in the background.
    fn count_storage(&mut self) {
        if let Some(old) = self.storage_job.replace(storage::start(self.fda)) {
            old.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn poll_storage(&mut self) {
        if let Some(job) = &self.storage_job
            && job.is_finished()
        {
            let data = job.data.lock().unwrap().clone();
            if data.complete || self.storage.is_none() {
                self.storage = Some(data);
            }
            self.storage_job = None;
        }
    }

    /// Refreshes the "currently scanning" label at most once per [`SHOWN_PATH_INTERVAL`].
    fn tick_shown_path(&mut self, progress: &Progress) {
        if self.shown_path_at.elapsed() < SHOWN_PATH_INTERVAL {
            return;
        }
        if let Ok(current) = progress.current.lock()
            && !current.as_os_str().is_empty()
        {
            self.shown_path = display_path(&current);
            self.shown_path_at = Instant::now();
        }
    }

    fn poll_workers(&mut self) {
        match &self.state {
            State::Scanning(p) if p.finished.load(Ordering::Relaxed) => {
                let mut items = std::mem::take(&mut *p.results.lock().unwrap());
                items.sort_by_key(|i| (i.may_hold_data(), std::cmp::Reverse(i.size)));
                self.items = items;
                self.errors = std::mem::take(&mut *p.errors.lock().unwrap());
                if p.cancel.load(Ordering::Relaxed) {
                    self.message = Some(t("scan_stopped").to_string());
                    if let Some(job) = &self.storage_job {
                        job.cancel.store(true, Ordering::Relaxed);
                    }
                }
                self.state = State::Results;
            }
            State::Deleting(p) if p.finished.load(Ordering::Relaxed) => {
                let deleted = std::mem::take(&mut *p.results.lock().unwrap());
                self.errors = std::mem::take(&mut *p.errors.lock().unwrap());
                let gone: std::collections::HashSet<PathBuf> = deleted.into_iter().map(|i| i.path).collect();
                self.items.retain(|i| !gone.contains(&i.path));
                self.message = Some(deleted_text(p));
                self.trash_checked_at = Instant::now() - TRASH_POLL_INTERVAL;
                self.state = State::Results;
                self.count_storage();
            }
            _ => {}
        }
    }

    // ── Trash ──────────────────────────────────────────────────────────────

    /// Recomputes the Trash size in the background.
    fn refresh_trash(&mut self) {
        self.trash_checked_at = Instant::now();
        if std::mem::replace(&mut self.trash.lock().unwrap().checking, true) {
            return;
        }
        let trash = self.trash.clone();
        std::thread::spawn(move || {
            let size = scanner::trash_size();
            let mut s = trash.lock().unwrap();
            s.size = size;
            s.checking = false;
        });
    }

    fn empty_trash(&mut self, ctx: &egui::Context) {
        self.trash.lock().unwrap().busy = true;
        let trash = self.trash.clone();
        let result = self.trash_result.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = scanner::empty_trash();
            let size = scanner::trash_size();
            {
                let mut s = trash.lock().unwrap();
                s.busy = false;
                s.size = size;
            }
            *result.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    fn poll_trash(&mut self) {
        if self.trash_checked_at.elapsed() >= TRASH_POLL_INTERVAL && !self.trash.lock().unwrap().busy {
            self.refresh_trash();
        }
        let result = self.trash_result.lock().unwrap().take();
        if let Some(r) = result {
            match r {
                Ok(()) => {
                    self.message = Some(t("trash_emptied").to_string());
                    if self.widened {
                        self.count_storage();
                    }
                }
                Err(e) => self.errors = vec![tf("trash_failed", &[("err", &e)])],
            }
        }
    }

    // ── UI pieces ──────────────────────────────────────────────────────────

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let bar = ui.max_rect();
        // Under the buttons: the bar moves the window, a double click zooms it.
        let drag = ui.interact(bar, ui.scope_id().with("title bar"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let window = ui.input(|i| i.viewport().clone());
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(window.maximized != Some(true)));
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            // The close, minimize and zoom buttons are here, except in full screen.
            ui.add_space(if window.fullscreen == Some(true) { 12.0 } else { 80.0 });
            ui.label(semibold("Cleaner"));
            ui.label(RichText::new(env!("CARGO_PKG_VERSION")).small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                ui.spacing_mut().button_padding.x = 8.0;
                if toolbar_button(ui, "slider.horizontal.3", t("rules")).clicked() {
                    match rules::ensure_user_rules() {
                        Ok(p) => {
                            open(&["-t".as_ref(), p.as_os_str()]);
                        }
                        Err(e) => self.errors = vec![e.to_string()],
                    }
                }
                if toolbar_button(ui, "sparkles", t("ai_button")).clicked() {
                    self.ai_prompt = Some((ai_prompt::prompt(), None));
                }
                self.trash_button(ui);
            });
        });
    }

    fn trash_button(&mut self, ui: &mut egui::Ui) {
        let (size, busy) = {
            let s = self.trash.lock().unwrap();
            (s.size, s.busy)
        };
        let label = match (busy, size) {
            (true, _) => t("emptying_trash").to_string(),
            (_, Some(0)) => t("trash_is_empty").to_string(),
            (_, Some(b)) => format!("{} ({})", t("empty_trash"), human(b)),
            (_, None) => t("empty_trash").to_string(),
        };
        let enabled = !busy && size != Some(0);
        if ui.add_enabled(enabled, button(ui, Kind::Toolbar, Some("trash"), &label)).clicked() {
            self.confirm_empty_trash = true;
        }
    }

    fn fda_banner(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            let size = egui::vec2(ui.available_width(), 32.0);
            ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(button(ui, Kind::Normal, None, t("fda_grant"))).clicked() {
                    self.explain_fda = true;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(26.0), Sense::hover());
                    style::paint_badge(ui.painter(), rect, "lock.fill", palette(ui).orange);
                    ui.add(egui::Label::new(t("fda_missing")).wrap());
                });
            });
        });
    }

    fn start_view(&mut self, ui: &mut egui::Ui) {
        ui.add_space((ui.available_height() - 300.0).max(0.0) / 2.0);
        ui.vertical_centered(|ui| {
            if let Some(icon) = &self.icon {
                ui.add(egui::Image::new((icon.id(), egui::Vec2::splat(128.0))));
            }
            ui.add_space(8.0);
            ui.label(semibold("Cleaner").size(26.0));
            ui.add_space(2.0);
            ui.label(RichText::new(t("tagline")).weak());
            ui.add_space(20.0);
            let scan = button(ui, Kind::Primary, None, t("scan")).min_size(egui::vec2(180.0, 34.0)).corner_radius(17);
            if ui.add(scan).clicked() {
                self.start_scan();
            }
        });
    }

    fn progress_view(&mut self, ui: &mut egui::Ui, progress: Arc<Progress>, deleting: bool) {
        self.tick_shown_path(&progress);
        ui.add_space((ui.available_height() - 170.0).max(0.0) / 2.0);
        ui.vertical_centered(|ui| {
            ui.label(semibold(if deleting { t("deleting") } else { t("scanning") }).size(20.0));
            ui.add_space(2.0);
            let bytes = human(progress.found_bytes.load(Ordering::Relaxed));
            ui.label(if deleting {
                deleted_text(&progress)
            } else {
                let n = progress.found_count.load(Ordering::Relaxed).to_string();
                tf("found", &[("n", &n), ("size", &bytes)])
            });
            ui.add_space(14.0);
            let width = (ui.available_width() - 40.0).min(380.0);
            let (rect, bar) = ui.allocate_exact_size(egui::vec2(width, 6.0), Sense::hover());
            let done = progress.fraction().clamp(0.0, 1.0);
            bar.widget_info(|| {
                let mut info = egui::WidgetInfo::new(egui::Role::ProgressIndicator);
                info.value = Some((done * 100.0) as f64);
                info
            });
            ui.painter().rect_filled(rect, 3, palette(ui).control);
            let filled = rect.with_max_x(rect.left() + (rect.width() * done).max(6.0));
            ui.painter().rect_filled(filled, 3, palette(ui).accent);
            ui.add_space(6.0);
            let shown = if self.shown_path.is_empty() { "…" } else { &self.shown_path };
            ui.allocate_ui(egui::vec2(width, 16.0), |ui| {
                ui.add(egui::Label::new(RichText::new(shown).small().weak()).truncate());
            });
            ui.add_space(14.0);
            if ui.add(button(ui, Kind::Normal, None, t("stop")).min_size(egui::vec2(100.0, 28.0))).clicked() {
                progress.cancel.store(true, Ordering::Relaxed);
            }
            // The bar and the path move on without any input.
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        });
    }

    fn results_toolbar(&mut self, ui: &mut egui::Ui) {
        let total: u64 = self.items.iter().map(|i| i.size).sum();
        ui.horizontal(|ui| {
            // Master checkbox: checked when all rows are checked, empty when none,
            // a square dot (indeterminate) when some. A click while it is empty or
            // indeterminate checks everything; a click while it is checked clears everything.
            // What only its owner can judge is never checked this way, only cleared.
            let (mut all, some) = master_state(&self.items);
            let partial = some && !all;
            ui.add_space(10.0);
            let mut master = style::checkbox(ui, &mut all, partial, "");
            if self.items.iter().any(Item::by_hand) {
                master = master.on_hover_text(t("by_hand"));
            }
            if master.clicked() {
                self.items.iter_mut().for_each(|i| i.checked = all && !i.by_hand());
            }
            let n = self.items.len().to_string();
            ui.add_space(2.0);
            ui.label(semibold(tf("found", &[("n", &n), ("size", &human(total))])));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(button(ui, Kind::Normal, Some("arrow.clockwise"), t("rescan"))).clicked() {
                    self.start_scan();
                }
            });
        });
    }

    fn results_view(&mut self, ui: &mut egui::Ui) {
        if !self.items.is_empty() {
            card(ui, |ui| usage_bar(ui, &self.items));
            ui.add_space(6.0);
        }
        self.results_toolbar(ui);
        ui.add_space(2.0);
        if self.items.is_empty() {
            ui.add_space((ui.available_height() - 100.0).max(0.0) / 2.0);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(52.0), Sense::hover());
                symbols::paint(ui.painter(), rect.center(), "checkmark.circle", 42.0, palette(ui).secondary);
                ui.label(t("nothing"));
            });
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_HEIGHT, self.items.len(), |ui, range| {
            for (i, item) in self.items[range.clone()].iter_mut().enumerate() {
                item_row(ui, item, range.start + i > 0);
            }
        });
    }

    /// What takes up the disk, like System Settings → General → Storage.
    fn storage_panel(&self, ui: &mut egui::Ui) {
        let counting = self.storage_job.is_some();
        let data = match (&self.storage, &self.storage_job) {
            (Some(s), _) => s.clone(),
            (None, Some(job)) => job.data.lock().unwrap().clone(),
            (None, None) => return,
        };
        let dark = ui.visuals().dark_mode;
        ui.add_space(8.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(semibold(&data.volume));
                    if counting {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::Spinner::new().size(14.0));
                        });
                    }
                });
                if data.total > 0 {
                    let (used, total) = (human(data.used()), human(data.total));
                    ui.label(RichText::new(tf("disk_used", &[("used", &used), ("total", &total)])).weak());
                }
                ui.add_space(4.0);
                segmented_bar(ui, &disk_segments(&data, dark));
            });
            ui.add_space(8.0);
            // An unknown size is still being counted, or can't be read.
            let unknown = if counting { "…" } else { "—" };
            let free = (data.total > 0).then_some(data.free);
            card(ui, |ui| {
                disk_row(ui, "internaldrive.fill", FREE, t("disk_free"), free, unknown);
                for (icon, color, name, size) in [
                    ("square.grid.2x2.fill", APPLICATIONS, t("disk_apps"), data.applications),
                    ("hammer.fill", DEVELOPER, t("disk_developer"), data.developer),
                    ("doc.fill", DOCUMENTS, t("disk_documents"), data.documents),
                    ("icloud.fill", ICLOUD, "iCloud Drive", data.icloud),
                    ("envelope.fill", MAIL, t("disk_mail"), data.mail),
                    ("photo.fill", PHOTOS, t("disk_photos"), data.photos),
                ] {
                    ui.separator();
                    disk_row(ui, icon, color, name, size, unknown);
                }
            });
            ui.add_space(8.0);
            card(ui, |ui| {
                disk_row(ui, "laptopcomputer", MACOS, "macOS", data.macos, unknown);
                ui.separator();
                disk_row(ui, "gearshape.fill", SYSTEM_DATA, t("disk_system"), data.system_data(), unknown);
            });
        });
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        let (n, bytes) = self.selection();
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(tf("selected", &[("n", &n.to_string()), ("size", &human(bytes))])).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                let kind = if n > 0 { Kind::Destructive } else { Kind::Normal };
                let delete = button(ui, kind, None, t("delete")).min_size(egui::vec2(110.0, 30.0)).corner_radius(15);
                if ui.add_enabled(n > 0, delete).clicked() {
                    self.confirm_delete = true;
                }
                ui.add_space(12.0);
                style::checkbox(ui, &mut self.to_trash, false, t("to_trash"));
            });
        });
        ui.add_space(10.0);
    }

    fn confirm_delete_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm_delete {
            return;
        }
        let (n, bytes) = self.selection();
        let to_trash = self.to_trash;
        let selected = || self.items.iter().filter(|i| i.checked);
        let mut body = format!("{n} · {}.", human(bytes));
        if selected().any(|i| i.docker.is_none()) {
            body = format!("{body} {}", if to_trash { t("confirm_trash") } else { t("confirm_permanent") });
        }
        if selected().any(|i| i.docker.is_some() && !i.may_hold_data()) {
            body = format!("{body} {}", t("confirm_docker"));
        }
        let named = |i: &&Item| matches!(&i.docker, Some(docker::Target::Image { names, .. }) if !names.is_empty());
        let images: Vec<String> = selected().filter(named).map(|i| i.path.display().to_string()).collect();
        if !images.is_empty() {
            let more = if images.len() > MAX_NAMES { ", …" } else { "" };
            body = format!("{body}\n\nDocker: {}{more}", images[..images.len().min(MAX_NAMES)].join(", "));
        }
        let volumes: Vec<String> = selected().filter(|i| i.may_hold_data()).map(|i| display_path(&i.path)).collect();
        if !volumes.is_empty() {
            body = format!("{body}\n\n{}", tf("confirm_volumes", &[("names", &volumes.join(", "))]));
        }
        match confirm_modal(ctx, "confirm_delete", DELETING, t("confirm_title"), &body, t("delete")) {
            Some(true) => {
                self.confirm_delete = false;
                self.start_delete();
            }
            Some(false) => self.confirm_delete = false,
            None => {}
        }
    }

    fn ai_prompt_modal(&mut self, ctx: &egui::Context) {
        let Some((prompt, copied_at)) = &mut self.ai_prompt else { return };
        let mut close = false;
        egui::Modal::new(egui::Id::unique("ai_prompt")).frame(dialog_frame(ctx)).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(400.0, 760.0));
            ui.label(semibold(t("ai_button")).size(17.0));
            ui.add_space(4.0);
            ui.label(t("ai_intro"));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 220.0).max(160.0)).show(ui, |ui| {
                let mut text = prompt.as_str(); // read-only, but selectable
                ui.add(egui::TextEdit::multiline(&mut text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let copied = copied_at.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
                let (symbol, label) = if copied { ("checkmark", t("copied")) } else { ("doc.on.doc", t("copy")) };
                if ui.add(button(ui, Kind::Primary, Some(symbol), label)).clicked() {
                    ctx.copy_text(prompt.clone());
                    *copied_at = Some(Instant::now());
                }
                if ui.button(t("close")).clicked() {
                    close = true;
                }
            });
        });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.ai_prompt = None;
        }
    }

    /// Says what to do in the two windows that are about to open.
    fn explain_fda_modal(&mut self, ctx: &egui::Context) {
        if !self.explain_fda {
            return;
        }
        let look = Dialog { symbol: "lock.fill", kind: Kind::Primary };
        if let Some(go) = confirm_modal(ctx, "explain_fda", look, t("fda_grant"), t("fda_steps"), t("continue")) {
            self.explain_fda = false;
            if go {
                grant_full_disk_access();
            }
        }
    }

    fn confirm_empty_trash_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm_empty_trash {
            return;
        }
        match confirm_modal(ctx, "confirm_empty_trash", DELETING, t("empty_trash_title"), t("cannot_undo"), t("empty_trash")) {
            Some(true) => {
                self.confirm_empty_trash = false;
                self.empty_trash(ctx);
            }
            Some(false) => self.confirm_empty_trash = false,
            None => {}
        }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self) {
        updater::install_on_exit();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if self.fda_checked_at.elapsed() >= FDA_POLL_INTERVAL {
            self.fda = scanner::has_full_disk_access();
            self.fda_checked_at = Instant::now();
        }
        self.poll_workers();
        self.poll_trash();
        self.poll_storage();

        egui::Panel::top("top").exact_size(TITLE_BAR_HEIGHT).frame(egui::Frame::new().fill(palette(ui).window)).show(ui, |ui| self.top_bar(ui));

        if self.storage.is_some() || self.storage_job.is_some() {
            if !std::mem::replace(&mut self.widened, true) {
                widen_window(&ctx, STORAGE_PANEL_WIDTH);
            }
            egui::Panel::right("storage")
                .resizable(false)
                .exact_size(STORAGE_PANEL_WIDTH)
                .frame(egui::Frame::new().fill(palette(ui).sidebar).inner_margin(egui::Margin::symmetric(12, 4)))
                .show(ui, |ui| self.storage_panel(ui));
        }

        if matches!(self.state, State::Results) && !self.items.is_empty() {
            egui::Panel::bottom("bottom").show(ui, |ui| self.bottom_bar(ui));
        }

        let margin = egui::Margin::symmetric(12, 10);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(palette(ui).window).inner_margin(margin)).show(ui, |ui| {
            if !self.fda {
                self.fda_banner(ui);
                ui.add_space(8.0);
            }
            if let Some(m) = &self.message {
                ui.label(RichText::new(m).weak());
            }
            if !self.errors.is_empty() {
                let title = tf("errors", &[("n", &self.errors.len().to_string())]);
                ui.collapsing(RichText::new(title).color(palette(ui).red), |ui| {
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        for e in &self.errors {
                            ui.label(RichText::new(e).small().monospace());
                        }
                    });
                });
            }

            match &self.state {
                State::Idle => self.start_view(ui),
                State::Scanning(p) => {
                    let p = p.clone();
                    self.progress_view(ui, p, false);
                }
                State::Deleting(p) => {
                    let p = p.clone();
                    self.progress_view(ui, p, true);
                }
                State::Results => self.results_view(ui),
            }
        });

        self.confirm_delete_modal(&ctx);
        self.confirm_empty_trash_modal(&ctx);
        self.explain_fda_modal(&ctx);
        self.ai_prompt_modal(&ctx);

        let busy = matches!(self.state, State::Scanning(_) | State::Deleting(_));
        ctx.request_repaint_after(if busy { Duration::from_millis(200) } else { FDA_POLL_INTERVAL });
    }
}

/// Everything found in one category: a segment of the usage bar.
#[derive(Debug, PartialEq)]
struct Usage<'a> {
    category: &'a str,
    size: u64,
    count: usize,
}

/// Totals per category, in the fixed order of [`rules::CATEGORIES`]; unknown ones go last.
fn usage_by_category(items: &[Item]) -> Vec<Usage<'_>> {
    let mut usage: Vec<Usage> = Vec::new();
    for item in items {
        match usage.iter_mut().find(|u| u.category == item.category) {
            Some(u) => {
                u.size += item.size;
                u.count += 1;
            }
            None => usage.push(Usage { category: &item.category, size: item.size, count: 1 }),
        }
    }
    usage.sort_by_key(|u| rules::CATEGORIES.iter().position(|c| *c == u.category).unwrap_or(usize::MAX));
    usage
}

/// Splits `width` between the segments in proportion to their sizes; each one gets
/// at least `min`, so that small categories stay visible.
fn segment_widths(sizes: &[u64], width: f32, min: f32) -> Vec<f32> {
    let total = sizes.iter().sum::<u64>().max(1) as f64;
    let spare = (width - min * sizes.len() as f32).max(0.0);
    sizes.iter().map(|size| min + spare * (*size as f64 / total) as f32).collect()
}

fn category_color(category: &str, dark: bool) -> Color32 {
    let (on_light, on_dark) = match category {
        "dev" => (0x257de0, 0x338ced),
        "ide" => (0xf47230, 0xe76624),
        "apps" => (0x00b894, 0x00a888),
        "caches" => (0xf2a600, 0xd28e05),
        "logs" => (0xee7fac, 0xe24d8b),
        "downloads" => (0x008a17, 0x0aac23),
        "projects" => (0x6a4ce2, 0x9887ef),
        _ => (0x8a8a8a, 0x7a7a7a),
    };
    let [_, r, g, b] = u32::to_be_bytes(if dark { on_dark } else { on_light });
    Color32::from_rgb(r, g, b)
}

/// Black or white, whichever is easier to read on `fill`.
fn text_on(fill: Color32) -> Color32 {
    let [r, g, b, _] = egui::Rgba::from(fill).to_array();
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    // Both have the same contrast (WCAG) at this luminance.
    if luminance > 0.179 { Color32::BLACK } else { Color32::WHITE }
}

/// What was found, by category.
fn usage_bar(ui: &mut egui::Ui, items: &[Item]) {
    let dark = ui.visuals().dark_mode;
    let segments: Vec<Segment> = usage_by_category(items)
        .iter()
        .map(|u| Segment {
            name: i18n::category(u.category),
            size: u.size,
            details: format!("{} · {}", human(u.size), u.count),
            color: category_color(u.category, dark),
            in_legend: true,
        })
        .collect();
    segmented_bar(ui, &segments);
}

const DOCUMENTS: Color32 = Color32::from_rgb(0xff, 0x3b, 0x40);
const APPLICATIONS: Color32 = Color32::from_rgb(0xff, 0x8a, 0x35);
const DEVELOPER: Color32 = Color32::from_rgb(0xff, 0xd0, 0x30);
const ICLOUD: Color32 = Color32::from_rgb(0x33, 0x8c, 0xed);
const MAIL: Color32 = Color32::from_rgb(0x00, 0xa8, 0x88);
const PHOTOS: Color32 = Color32::from_rgb(0xe2, 0x4d, 0x8b);
const SYSTEM_DATA: Color32 = Color32::from_rgb(0x74, 0x74, 0x74);
const MACOS: Color32 = Color32::from_rgb(0x96, 0x96, 0x96);
/// Of the icon; in the bar the free space is close to the background.
const FREE: Color32 = Color32::from_rgb(0x0a, 0xac, 0x23);

/// The whole disk, colored like in System Settings. Until everything is counted it is one empty bar.
fn disk_segments(data: &Storage, dark: bool) -> Vec<Segment> {
    let segment = |name: &str, size: u64, color: Color32, in_legend: bool| Segment {
        name: name.to_string(),
        size,
        details: human(size),
        color,
        in_legend,
    };
    let empty = if dark { Color32::from_gray(0x46) } else { Color32::from_gray(0xd4) };
    let Some(system_data) = data.system_data() else {
        return vec![Segment { name: String::new(), size: 0, details: String::new(), color: empty, in_legend: false }];
    };
    let mut segments: Vec<Segment> = [
        (t("disk_documents"), data.documents, DOCUMENTS),
        (t("disk_apps"), data.applications, APPLICATIONS),
        (t("disk_developer"), data.developer, DEVELOPER),
        ("iCloud Drive", data.icloud, ICLOUD),
        (t("disk_mail"), data.mail, MAIL),
        (t("disk_photos"), data.photos, PHOTOS),
        (t("disk_system"), Some(system_data), SYSTEM_DATA),
        ("macOS", data.macos, MACOS),
    ]
    .into_iter()
    .filter_map(|(name, size, color)| Some(segment(name, size?, color, true)))
    // Less than a thousandth of the disk can't be seen; the list below has it.
    .filter(|s| s.size >= data.total / 1000)
    .collect();
    segments.push(segment(t("disk_free"), data.free, empty, false));
    segments
}

struct Segment {
    name: String,
    size: u64,
    /// Shown under the name on hover; no tooltip if empty.
    details: String,
    color: Color32,
    in_legend: bool,
}

/// A bar like the one of the macOS storage settings, with a legend below.
fn segmented_bar(ui: &mut egui::Ui, segments: &[Segment]) {
    const HEIGHT: f32 = 22.0;
    const GAP: f32 = 2.0;
    const RADIUS: u8 = 5;
    const LABEL_MARGIN: f32 = 6.0;
    const DOT: f32 = 8.0;
    let hover = |r: egui::Response, s: &Segment| {
        if !s.details.is_empty() {
            r.on_hover_ui(|ui| {
                ui.label(RichText::new(&s.name).strong());
                ui.label(&s.details);
            });
        }
    };

    let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEIGHT), Sense::hover());
    let gaps = GAP * segments.len().saturating_sub(1) as f32;
    let sizes: Vec<u64> = segments.iter().map(|s| s.size).collect();
    let mut widths = segment_widths(&sizes, bar.width() - gaps, 6.0);
    if let [only] = &mut widths[..] {
        *only = bar.width(); // also when its size is 0
    }
    let mut x = bar.left();
    for (i, (s, w)) in segments.iter().zip(widths).enumerate() {
        let rect = egui::Rect::from_min_size(egui::pos2(x, bar.top()), egui::vec2(w, HEIGHT));
        x += w + GAP;
        let left = if i == 0 { RADIUS } else { 0 };
        let right = if i + 1 == segments.len() { RADIUS } else { 0 };
        let corners = egui::CornerRadius { nw: left, sw: left, ne: right, se: right };
        ui.painter().rect_filled(rect, corners, s.color);
        if s.details.is_empty() {
            continue;
        }
        // The size is written inside only when it fits as a whole.
        let ink = text_on(s.color);
        let label = ui.painter().layout_no_wrap(human(s.size), FontId::proportional(12.0), ink);
        if label.size().x + 2.0 * LABEL_MARGIN <= w {
            ui.painter().galley(rect.center() - label.size() / 2.0, label, ink);
        }
        hover(ui.interact(rect, ui.scope_id().with(("segment", &s.name)), Sense::hover()), s);
    }

    if !segments.iter().any(|s| s.in_legend) {
        return;
    }
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for s in segments.iter().filter(|s| s.in_legend) {
            // Allocated as one piece, so that an entry that doesn't fit goes to the next line.
            let ink = ui.visuals().text_color();
            let name = ui.painter().layout_no_wrap(s.name.clone(), FontId::proportional(12.0), ink);
            let (rect, entry) = ui.allocate_exact_size(name.size() + egui::vec2(DOT + 5.0, 0.0), Sense::hover());
            ui.painter().circle_filled(rect.left_center() + egui::vec2(DOT / 2.0, 0.0), DOT / 2.0, s.color);
            ui.painter().galley(rect.min + egui::vec2(DOT + 5.0, 0.0), name, ink);
            hover(entry, s);
        }
    });
}

/// A group of related things.
fn card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let p = palette(ui);
    let frame = egui::Frame::new().fill(p.card).stroke(Stroke::new(1.0, p.separator)).corner_radius(10);
    frame.inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
}

/// A button of the title bar: only a symbol, its name is shown on hover.
fn toolbar_button(ui: &mut egui::Ui, symbol: &str, name: &str) -> egui::Response {
    let response = ui.add(button(ui, Kind::Toolbar, Some(symbol), "")).on_hover_text(name);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    response
}

fn category_symbol(category: &str) -> &'static str {
    match category {
        "dev" => "hammer.fill",
        "ide" => "curlybraces",
        "apps" => "square.grid.2x2.fill",
        "caches" => "internaldrive.fill",
        "logs" => "doc.text.fill",
        "downloads" => "arrow.down.circle.fill",
        "projects" => "folder.fill",
        _ => "archivebox.fill",
    }
}

/// Something that can be deleted. A click anywhere on the row checks it; the button at the end shows it in Finder.
fn item_row(ui: &mut egui::Ui, item: &mut Item, separator: bool) {
    let p = palette(ui);
    let (rect, row) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if row.clicked() {
        item.checked = !item.checked;
    }
    let name = i18n::rule_text(&item.name);
    let size = human(item.size);
    let path = display_path(&item.path);
    row.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, true, item.checked, format!("{name}, {size}, {path}"))
    });
    if row.gained_focus() {
        // The rows out of sight are not there for the Tab key: keep a neighbour on each side in view.
        ui.scroll_to_rect(rect.expand2(egui::vec2(0.0, ROW_HEIGHT)), None);
    }
    // There is no file to show for a thing inside Docker.
    let in_finder = item.docker.is_none();
    let show_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 22.0, rect.center().y), egui::Vec2::splat(26.0));
    let show = ui
        .interact(show_rect, row.id.with("show"), if in_finder { Sense::click() } else { Sense::hover() })
        .on_hover_text(if in_finder { format!("{}\n{path}", t("show_in_finder")) } else { path.clone() });
    if in_finder {
        show.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t("show_in_finder")));
    }
    if show.clicked() {
        open(&["-R".as_ref(), item.path.as_os_str()]);
    }

    let painter = ui.painter();
    let text_left = rect.left() + 78.0;
    if separator {
        painter.hline(text_left..=rect.right() - 10.0, rect.top(), Stroke::new(1.0, p.separator));
    }
    if row.hovered() || row.has_focus() || show.hovered() || show.has_focus() {
        painter.rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 8, p.card);
    }
    let show_color = if show.hovered() || show.has_focus() { p.accent } else { p.secondary };
    if in_finder {
        symbols::paint(painter, show_rect.center(), "magnifyingglass", 12.0, show_color);
    }

    let check = egui::Rect::from_min_size(egui::pos2(rect.left() + 10.0, rect.top()), egui::vec2(20.0, ROW_HEIGHT));
    style::paint_check(ui, check, item.checked, false);
    let badge = egui::Rect::from_center_size(egui::pos2(rect.left() + 54.0, rect.center().y), egui::Vec2::splat(28.0));
    let color = category_color(&item.category, ui.visuals().dark_mode);
    let symbol = if item.may_hold_data() {
        "exclamationmark.triangle.fill"
    } else if in_finder { category_symbol(&item.category) } else { "shippingbox.fill" };
    style::paint_badge(painter, badge, symbol, color);

    let size = painter.layout_no_wrap(size, FontId::proportional(13.0), p.secondary);
    let size_left = show_rect.left() - 8.0 - size.size().x;
    painter.galley(egui::pos2(size_left, rect.center().y - size.size().y / 2.0), size, p.secondary);

    // The path is shortened in the middle to fit.
    let width = size_left - 12.0 - text_left;
    let small = FontId::proportional(11.0);
    let mut line = painter.layout_no_wrap(path.clone(), small.clone(), p.secondary);
    let mut chars = path.chars().count();
    while line.size().x > width && chars > 5 {
        chars = ((chars as f32 * width.max(1.0) / line.size().x) as usize).clamp(5, chars - 1);
        line = painter.layout_no_wrap(elide_middle(&path, chars), small.clone(), p.secondary);
    }
    let title = painter.layout_no_wrap(name, FontId::proportional(13.0), p.text);
    let top = rect.center().y - (title.size().y + 1.0 + line.size().y) / 2.0;
    let line_top = top + title.size().y + 1.0;
    let clip = painter.with_clip_rect(rect.with_max_x(size_left - 8.0).intersect(ui.clip_rect()));
    clip.galley(egui::pos2(text_left, top), title, p.text);
    clip.galley(egui::pos2(text_left, line_top), line, p.secondary);
}

/// A line of the storage panel: icon, name, size.
fn disk_row(ui: &mut egui::Ui, symbol: &str, color: Color32, name: &str, size: Option<u64>, unknown: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(24.0), Sense::hover());
        style::paint_badge(ui.painter(), rect, symbol, color);
        ui.label(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(size.map_or_else(|| unknown.to_string(), human)).weak());
        });
    });
}

/// Makes the window wider to the right, or moves it left if there is no room on the screen.
fn widen_window(ctx: &egui::Context, extra: f32) {
    let extra = egui::vec2(extra, 0.0);
    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(MIN_WINDOW_SIZE + extra));
    let window = ctx.input(|i| i.viewport().clone());
    if window.maximized == Some(true) || window.fullscreen == Some(true) {
        return;
    }
    let Some(inner) = window.inner_rect else { return };
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(inner.size() + extra));
    // The position is known relative to the main screen only.
    if let (Some(outer), Some(screen)) = (window.outer_rect, window.monitor_size)
        && (0.0..screen.x).contains(&outer.left())
    {
        let left = outer.left().min(screen.x - outer.width() - extra.x).max(0.0);
        if left < outer.left() {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(left, outer.top())));
        }
    }
}

/// Names of Docker images shown before deleting them.
const MAX_NAMES: usize = 12;

/// What the deletion did: files in the Trash still take up the disk.
fn deleted_text(p: &Progress) -> String {
    let (freed, trashed) = (p.found_bytes.load(Ordering::Relaxed), p.trashed_bytes.load(Ordering::Relaxed));
    let mut parts = vec![];
    if trashed > 0 {
        parts.push(tf("trashed", &[("size", &human(trashed))]));
    }
    if freed > 0 || trashed == 0 {
        parts.push(tf("freed", &[("size", &human(freed))]));
    }
    parts.join(" · ")
}

/// State of the master checkbox: (every item checked, apart from those to check by hand; at least one item checked).
fn master_state(items: &[Item]) -> (bool, bool) {
    let mut plain = items.iter().filter(|i| !i.by_hand()).peekable();
    let all = plain.peek().is_some() && plain.all(|i| i.checked);
    (all, items.iter().any(|i| i.checked))
}

/// The symbol above the title of a dialog, and the look of its main button.
struct Dialog {
    symbol: &'static str,
    kind: Kind,
}

const DELETING: Dialog = Dialog { symbol: "trash.fill", kind: Kind::Destructive };

fn dialog_frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::window(&ctx.global_style()).inner_margin(20)
}

/// A confirmation dialog. Returns `Some(true)` on confirm, `Some(false)` on cancel/Escape.
fn confirm_modal(
    ctx: &egui::Context,
    id: &str,
    look: Dialog,
    title: &str,
    body: &str,
    confirm: &str,
) -> Option<bool> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique(id)).frame(dialog_frame(ctx)).show(ctx, |ui| {
        ui.set_width(300.0);
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(48.0), Sense::hover());
            let color = if look.kind == Kind::Destructive { palette(ui).red } else { palette(ui).orange };
            style::paint_badge(ui.painter(), rect, look.symbol, color);
            ui.add_space(8.0);
            ui.label(semibold(title).size(14.0));
            ui.add_space(2.0);
            ui.label(RichText::new(body).size(12.0).weak());
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let size = egui::vec2((ui.available_width() - ui.spacing().item_spacing.x) / 2.0, 30.0);
            if ui.add(button(ui, Kind::Normal, None, t("cancel")).min_size(size).corner_radius(15)).clicked() {
                answer = Some(false);
            }
            if ui.add(button(ui, look.kind, None, confirm).min_size(size).corner_radius(15)).clicked() {
                answer = Some(true);
            }
        });
    });
    if answer.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        answer = Some(false);
    }
    answer
}

/// Shortens `s` to at most `max` characters by replacing its middle with "…".
fn elide_middle(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max || max < 5 {
        return s.to_string();
    }
    let keep = max - 1;
    let head = keep / 2;
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// Runs `open` and waits for it in the background, so it doesn't stay behind as a zombie process.
fn open(args: &[&OsStr]) {
    let mut command = std::process::Command::new("open");
    command.args(args);
    std::thread::spawn(move || command.status());
}

/// Opens Privacy & Security, and Finder with this app selected: macOS doesn't put an app that wants
/// Full Disk Access on the list, it has to be dragged there.
fn grant_full_disk_access() {
    std::thread::spawn(|| {
        // Without a certificate every update is a new app for macOS. The record of the old one stays on the
        // list, switched on but useless, and is in the way of the new one. It is only about this app, which
        // has no access now, so nothing is lost.
        if let Some(id) = objc2_foundation::NSBundle::mainBundle().bundleIdentifier() {
            let mut reset = std::process::Command::new("/usr/bin/tccutil");
            let _ = reset.args(["reset", "SystemPolicyAllFiles", &id.to_string()]).output();
        }
        open(&["x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles".as_ref()]);
        if let Some(bundle) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).map(PathBuf::from))
        {
            open(&["-R".as_ref(), bundle.as_os_str()]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Item, category_color, elide_middle, master_state, segment_widths, usage_by_category};
    use super::egui::{self, Event, Shape, pos2, vec2};
    use crate::rules::CATEGORIES;

    fn items(checked: &[bool]) -> Vec<Item> {
        checked
            .iter()
            .map(|&c| Item {
                path: "/x".into(),
                name: String::new(),
                category: String::new(),
                size: 0,
                permanent: false,
                checked: c,
                docker: None,
            })
            .collect()
    }

    #[test]
    fn master_checkbox_states() {
        assert_eq!(master_state(&items(&[false, false])), (false, false)); // empty
        assert_eq!(master_state(&items(&[true, false])), (false, true)); // indeterminate
        assert_eq!(master_state(&items(&[true, true])), (true, true)); // checked
        assert_eq!(master_state(&items(&[])), (false, false));
        // A volume is not needed for "all".
        let mut list = items(&[true, false]);
        list[1].docker = Some(crate::docker::Target::Volume("v".into()));
        assert_eq!(master_state(&list), (true, true));
        list.remove(0);
        assert_eq!(master_state(&list), (false, false));
        let image = |names: Vec<String>| Item {
            docker: Some(crate::docker::Target::Image { id: "sha256:1".into(), names }),
            ..items(&[false]).remove(0)
        };
        assert!(image(vec!["app:latest".into()]).by_hand() && !image(vec![]).by_hand());
        assert!(sized("downloads", 1).by_hand() && !sized("dev", 1).by_hand());
    }

    #[test]
    fn the_trash_does_not_count_as_freed() {
        use std::sync::atomic::Ordering::Relaxed;
        let p = crate::scanner::Progress::default();
        p.trashed_bytes.store(5_000_000, Relaxed);
        assert!(!super::deleted_text(&p).contains(&super::tf("freed", &[("size", "")])));
        p.found_bytes.store(7_000_000, Relaxed);
        let text = super::deleted_text(&p);
        assert!(text.contains(&super::human(5_000_000)) && text.contains(&super::human(7_000_000)), "{text}");
    }

    fn sized(category: &str, size: u64) -> Item {
        Item { category: category.into(), size, ..items(&[false]).remove(0) }
    }

    #[test]
    fn usage_sums_categories_in_fixed_order() {
        let items = [sized("custom", 1), sized("projects", 5), sized("dev", 2), sized("projects", 7)];
        let usage = usage_by_category(&items);
        let got: Vec<_> = usage.iter().map(|u| (u.category, u.size, u.count)).collect();
        assert_eq!(got, [("dev", 2, 1), ("projects", 12, 2), ("custom", 1, 1)]);
    }

    #[test]
    fn segments_fill_the_bar_and_stay_visible() {
        let items = [sized("dev", 1_000_000_000), sized("ide", 1), sized("logs", 0)];
        let sizes: Vec<u64> = items.iter().map(|i| i.size).collect();
        let widths = segment_widths(&sizes, 600.0, 6.0);
        assert!((widths.iter().sum::<f32>() - 600.0).abs() < 0.01);
        assert!(widths.iter().all(|w| *w >= 6.0));
    }

    fn has_text(shape: &Shape, text: &str) -> bool {
        match shape {
            Shape::Text(t) => t.galley.text().contains(text),
            Shape::Vec(v) => v.iter().any(|s| has_text(s, text)),
            _ => false,
        }
    }

    #[test]
    fn sizes_are_written_only_in_segments_they_fit() {
        let items = [sized("dev", 90 << 20), sized("logs", 1 << 20)];
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| super::usage_bar(ui, &items));
        out.textures_delta.clear(); // nothing is painted here
        let shown = |bytes| out.shapes.iter().any(|s| has_text(&s.shape, &crate::scanner::human(bytes)));
        assert!(shown(90 << 20));
        assert!(!shown(1 << 20));
    }

    #[test]
    fn the_bar_with_its_legend_stays_within_a_narrow_panel() {
        let items: Vec<Item> = CATEGORIES.iter().map(|c| sized(c, 1 << 30)).collect();
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 400.0))),
            ..Default::default()
        };
        let mut width = 0.0;
        let mut out = ctx.run_ui(input, |ui| {
            super::usage_bar(ui, &items);
            width = ui.min_rect().width();
        });
        out.textures_delta.clear(); // nothing is painted here
        assert!(width <= 300.0, "{width}");
    }

    #[test]
    fn a_click_on_a_row_checks_it() {
        let mut item = sized("dev", 1 << 20);
        let ctx = egui::Context::default();
        let at = pos2(200.0, 20.0);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [vec![Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| super::item_row(ui, &mut item, false));
            out.textures_delta.clear(); // nothing is painted here
        }
        assert!(item.checked);
    }

    #[test]
    fn the_tab_key_reaches_every_row() {
        let mut list: Vec<Item> = (0..40).map(|n| sized("dev", n)).collect();
        let ctx = egui::Context::default();
        let key = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        // Tab goes to the row, Space checks it, the next Tab goes to its button.
        let keys = [egui::Key::Tab, egui::Key::Space, egui::Key::Tab];
        for frame in 0..40 * 3 * 12 {
            let events = if frame % 12 == 0 { vec![key(keys[frame / 12 % 3])] } else { vec![] };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 300.0))),
                time: Some(frame as f64 / 60.0),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::vertical().show_rows(ui, super::ROW_HEIGHT, 40, |ui, range| {
                    for item in &mut list[range] {
                        super::item_row(ui, item, false);
                    }
                });
            });
            out.textures_delta.clear(); // nothing is painted here
        }
        let missed: Vec<u64> = list.iter().filter(|i| !i.checked).map(|i| i.size).collect();
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn hovering_a_segment_shows_its_size() {
        let items = [sized("dev", 90 << 20), sized("projects", 10 << 20)];
        let size = format!("{} · 1", crate::scanner::human(90 << 20));
        let ctx = egui::Context::default();
        let mut shown = false;
        for frame in 0..20 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0))),
                time: Some(frame as f64 * 0.2),
                events: if frame == 1 { vec![Event::PointerMoved(pos2(100.0, 15.0))] } else { vec![] },
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| super::usage_bar(ui, &items));
            out.textures_delta.clear(); // nothing is painted here
            shown |= out.shapes.iter().any(|s| has_text(&s.shape, &size));
        }
        assert!(shown);
    }

    #[test]
    fn the_disk_bar_waits_for_the_count_and_hides_specks() {
        let mut data = super::Storage {
            total: 100_000,
            free: 40_000,
            documents: Some(30_000),
            mail: Some(5),
            macos: Some(20_000),
            ..Default::default()
        };
        assert_eq!(super::disk_segments(&data, true).len(), 1);
        data.complete = true;
        let sizes: Vec<u64> = super::disk_segments(&data, true).iter().map(|s| s.size).collect();
        assert_eq!(sizes, [30_000, 9_995, 20_000, 40_000]); // documents, system data, macOS, free
    }

    #[test]
    fn every_category_has_its_own_color() {
        for dark in [false, true] {
            let colors: std::collections::HashSet<_> =
                CATEGORIES.iter().chain(&["custom"]).map(|c| category_color(c, dark)).collect();
            assert_eq!(colors.len(), CATEGORIES.len() + 1);
        }
    }

    #[test]
    fn elide_keeps_short_strings() {
        assert_eq!(elide_middle("~/a/b", 20), "~/a/b");
    }

    #[test]
    fn elide_cuts_middle() {
        let s = elide_middle("~/Library/Application Support/Slack/Cache", 20);
        assert_eq!(s.chars().count(), 20);
        assert!(s.starts_with("~/Library") && s.ends_with("ack/Cache") && s.contains('…'));
    }
}

#[cfg(test)]
mod symbol_tests {
    /// A symbol with a wrong name would just be missing.
    #[test]
    fn symbols_exist() {
        let source = concat!(include_str!("main.rs"), include_str!("style.rs"));
        let used = ["hammer.fill", "slider.horizontal.3", "sparkles", "trash", "trash.fill", "lock.fill", "arrow.clockwise"];
        let used = used.iter().chain(&["checkmark.circle", "internaldrive.fill", "square.grid.2x2.fill", "doc.fill"]);
        let used = used.chain(&["icloud.fill", "envelope.fill", "photo.fill", "laptopcomputer", "gearshape.fill"]);
        let used = used.chain(&["checkmark", "minus", "doc.on.doc", "magnifyingglass", "curlybraces", "doc.text.fill"]);
        for name in used.chain(&["arrow.down.circle.fill", "folder.fill", "archivebox.fill", "shippingbox.fill", "exclamationmark.triangle.fill"]) {
            assert!(source.contains(&format!("\"{name}\"")), "{name} is not used");
            assert!(crate::symbols::exists(name), "no symbol {name}");
        }
        assert!(!crate::symbols::exists("no.such.symbol"));
    }
}
