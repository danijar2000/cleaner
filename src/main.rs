mod ai_prompt;
mod cli;
mod i18n;
mod rules;
mod scanner;
mod updater;

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};
use i18n::{t, tf};
use scanner::{Item, Progress, display_path, human};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the "currently scanning" path is refreshed.
const SHOWN_PATH_INTERVAL: Duration = Duration::from_secs(1);
const FDA_POLL_INTERVAL: Duration = Duration::from_secs(2);
const TRASH_POLL_INTERVAL: Duration = Duration::from_secs(15);
const ROW_HEIGHT: f32 = 30.0;
const ACCENT: Color32 = Color32::from_rgb(0x2f, 0x80, 0xed);
const DANGER: Color32 = Color32::from_rgb(0xe0, 0x3e, 0x3e);
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Cleaner")
        .with_inner_size([860.0, 680.0])
        .with_min_inner_size([600.0, 480.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "Cleaner",
        options,
        Box::new(|cc| {
            cc.egui_ctx.all_styles_mut(|style| {
                // Bigger checkboxes.
                style.spacing.icon_width = 22.0;
                style.spacing.icon_width_inner = 12.0;
                style.spacing.icon_spacing = 8.0;
            });
            updater::spawn();
            Ok(Box::new(App::new()))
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
    state: State,
    items: Vec<Item>,
    fda: bool,
    fda_checked_at: Instant,
    shown_path: String,
    shown_path_at: Instant,
    to_trash: bool,
    confirm_delete: bool,
    confirm_empty_trash: bool,
    /// AI prompt dialog: the prompt text and when it was last copied.
    ai_prompt: Option<(String, Option<Instant>)>,
    message: Option<String>,
    errors: Vec<String>,
    trash: Arc<Mutex<TrashState>>,
    trash_checked_at: Instant,
    trash_result: Arc<Mutex<Option<Result<(), String>>>>,
}

impl App {
    fn new() -> Self {
        Self {
            state: State::Idle,
            items: vec![],
            fda: scanner::has_full_disk_access(),
            fda_checked_at: Instant::now(),
            shown_path: String::new(),
            shown_path_at: Instant::now() - SHOWN_PATH_INTERVAL,
            to_trash: true,
            confirm_delete: false,
            confirm_empty_trash: false,
            ai_prompt: None,
            message: None,
            errors: vec![],
            trash: Arc::new(Mutex::new(TrashState::default())),
            trash_checked_at: Instant::now() - TRASH_POLL_INTERVAL,
            trash_result: Arc::new(Mutex::new(None)),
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
                items.sort_by(|a, b| b.size.cmp(&a.size));
                self.items = items;
                self.errors = std::mem::take(&mut *p.errors.lock().unwrap());
                if p.cancel.load(Ordering::Relaxed) {
                    self.message = Some(t("scan_stopped").to_string());
                }
                self.state = State::Results;
            }
            State::Deleting(p) if p.finished.load(Ordering::Relaxed) => {
                let deleted = std::mem::take(&mut *p.results.lock().unwrap());
                self.errors = std::mem::take(&mut *p.errors.lock().unwrap());
                let freed: u64 = deleted.iter().map(|i| i.size).sum();
                let gone: std::collections::HashSet<PathBuf> = deleted.into_iter().map(|i| i.path).collect();
                self.items.retain(|i| !gone.contains(&i.path));
                self.message = Some(tf("freed", &[("size", &human(freed))]));
                self.trash_checked_at = Instant::now() - TRASH_POLL_INTERVAL;
                self.state = State::Results;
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
        if let Some(r) = self.trash_result.lock().unwrap().take() {
            match r {
                Ok(()) => self.message = Some(t("trash_emptied").to_string()),
                Err(e) => self.errors = vec![tf("trash_failed", &[("err", &e)])],
            }
        }
    }

    // ── UI pieces ──────────────────────────────────────────────────────────

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Cleaner").strong());
            ui.label(RichText::new(env!("CARGO_PKG_VERSION")).small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(format!("⚙ {}", t("rules"))).clicked() {
                    match rules::ensure_user_rules() {
                        Ok(p) => {
                            open(&["-t".as_ref(), p.as_os_str()]);
                        }
                        Err(e) => self.errors = vec![e.to_string()],
                    }
                }
                if ui.button(format!("✨ {}", t("ai_button"))).clicked() {
                    self.ai_prompt = Some((ai_prompt::prompt(), None));
                }
                self.trash_button(ui);
            });
        });
        ui.add_space(6.0);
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
        if ui.add_enabled(enabled, egui::Button::new(format!("🗑 {label}"))).clicked() {
            self.confirm_empty_trash = true;
        }
    }

    fn fda_banner(&mut self, ui: &mut egui::Ui) {
        let text_color = Color32::from_rgb(0x6b, 0x45, 0x00);
        egui::Frame::new()
            .fill(Color32::from_rgb(0xff, 0xf4, 0xe0))
            .stroke(Stroke::new(1.0, Color32::from_rgb(0xf0, 0xb4, 0x50)))
            .corner_radius(8)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("fda_missing")).color(text_color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new(format!("🔓 {}", t("fda_grant"))).strong()).clicked() {
                            open_fda_settings();
                        }
                    });
                });
            });
    }

    fn scan_button(&mut self, ui: &mut egui::Ui) {
        let d = 200.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(d, d), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if resp.is_pointer_button_down_on() {
            ACCENT.gamma_multiply(0.8)
        } else if resp.hovered() {
            Color32::from_rgb(0x45, 0x92, 0xf5)
        } else {
            ACCENT
        };
        let p = ui.painter();
        p.circle_filled(rect.center() + egui::vec2(0.0, 4.0), d / 2.0, Color32::from_black_alpha(40));
        p.circle_filled(rect.center(), d / 2.0, color);
        p.circle_stroke(rect.center(), d / 2.0 - 8.0, Stroke::new(2.0, Color32::from_white_alpha(60)));
        p.text(rect.center(), Align2::CENTER_CENTER, "SCAN", FontId::proportional(44.0), Color32::WHITE);
        if resp.clicked() {
            self.start_scan();
        }
    }

    fn progress_view(&mut self, ui: &mut egui::Ui, progress: Arc<Progress>, deleting: bool) {
        self.tick_shown_path(&progress);
        ui.add_space(ui.available_height() * 0.3);
        ui.vertical_centered(|ui| {
            ui.heading(if deleting { t("deleting") } else { t("scanning") });
            ui.add_space(12.0);
            ui.add(egui::ProgressBar::new(progress.fraction()).show_percentage().animate(true));
            ui.add_space(8.0);
            let shown = if self.shown_path.is_empty() { "…" } else { &self.shown_path };
            ui.add(egui::Label::new(RichText::new(shown).monospace().weak()).truncate());
            ui.add_space(8.0);
            let bytes = human(progress.found_bytes.load(Ordering::Relaxed));
            if deleting {
                ui.label(tf("freed", &[("size", &bytes)]));
            } else {
                let n = progress.found_count.load(Ordering::Relaxed).to_string();
                ui.label(tf("found", &[("n", &n), ("size", &bytes)]));
            }
            ui.add_space(16.0);
            if ui.button(format!("⏹ {}", t("stop"))).clicked() {
                progress.cancel.store(true, Ordering::Relaxed);
            }
        });
    }

    fn results_toolbar(&mut self, ui: &mut egui::Ui) {
        let total: u64 = self.items.iter().map(|i| i.size).sum();
        ui.horizontal(|ui| {
            // Master checkbox: checked when all rows are checked, empty when none,
            // a square dot (indeterminate) when some. A click while it is empty or
            // indeterminate checks everything; a click while it is checked clears everything.
            let (mut all, some) = master_state(&self.items);
            let partial = some && !all;
            let master = egui::Checkbox::without_text(&mut all).indeterminate(partial);
            if ui.add(master).clicked() {
                self.items.iter_mut().for_each(|i| i.checked = all);
            }
            let n = self.items.len().to_string();
            ui.label(RichText::new(tf("found", &[("n", &n), ("size", &human(total))])).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(format!("🔄 {}", t("rescan"))).clicked() {
                    self.start_scan();
                }
            });
        });
    }

    fn results_view(&mut self, ui: &mut egui::Ui) {
        self.results_toolbar(ui);
        ui.separator();
        if self.items.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.label(t("nothing")));
            return;
        }
        let path_font = FontId::monospace(12.0);
        let char_w = ui.painter().layout_no_wrap("M".into(), path_font.clone(), Color32::WHITE).size().x;
        let row_step = ROW_HEIGHT + ui.spacing().item_spacing.y;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_step, self.items.len(), |ui, range| {
            for item in &mut self.items[range] {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), ROW_HEIGHT),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_height(ROW_HEIGHT);
                        ui.checkbox(&mut item.checked, "");
                        ui.add_sized(
                            [80.0, ROW_HEIGHT],
                            egui::Label::new(RichText::new(human(item.size)).strong().monospace()),
                        );
                        ui.label(RichText::new(i18n::rule_text(&item.name)).strong());
                        ui.label(RichText::new(i18n::category(&item.category)).small().color(ACCENT));
                        // The path takes the rest of the row and is shortened in the middle to fit.
                        let full = display_path(&item.path);
                        let max_chars = (ui.available_width() / char_w).floor() as usize;
                        let shown = elide_middle(&full, max_chars);
                        let r = ui
                            .add(
                                egui::Label::new(RichText::new(shown).font(path_font.clone()).weak())
                                    .truncate()
                                    .sense(Sense::click()),
                            )
                            .on_hover_text(&full)
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.clicked() {
                            open(&["-R".as_ref(), item.path.as_os_str()]);
                        }
                    },
                );
            }
        });
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        let (n, bytes) = self.selection();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(tf("selected", &[("n", &n.to_string()), ("size", &human(bytes))]));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn = egui::Button::new(RichText::new("DELETE").strong().size(18.0).color(Color32::WHITE))
                    .fill(if n > 0 { DANGER } else { Color32::GRAY })
                    .min_size(egui::vec2(140.0, 36.0))
                    .corner_radius(8);
                if ui.add_enabled(n > 0, btn).clicked() {
                    self.confirm_delete = true;
                }
                ui.add_space(12.0);
                ui.checkbox(&mut self.to_trash, t("to_trash"));
            });
        });
        ui.add_space(8.0);
    }

    fn confirm_delete_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm_delete {
            return;
        }
        let (n, bytes) = self.selection();
        let to_trash = self.to_trash;
        let body = format!("{n} · {}. {}", human(bytes), if to_trash { t("confirm_trash") } else { t("confirm_permanent") });
        match confirm_modal(ctx, "confirm_delete", t("confirm_title"), &body, t("delete")) {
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
        egui::Modal::new(egui::Id::unique("ai_prompt")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).clamp(400.0, 760.0));
            ui.heading(format!("✨ {}", t("ai_button")));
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
                let label = if copied { format!("✔ {}", t("copied")) } else { format!("📋 {}", t("copy")) };
                if ui.add(egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(ACCENT)).clicked() {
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

    fn confirm_empty_trash_modal(&mut self, ctx: &egui::Context) {
        if !self.confirm_empty_trash {
            return;
        }
        match confirm_modal(ctx, "confirm_empty_trash", t("empty_trash_title"), t("cannot_undo"), t("empty_trash")) {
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

        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));

        if matches!(self.state, State::Results) && !self.items.is_empty() {
            egui::Panel::bottom("bottom").show(ui, |ui| self.bottom_bar(ui));
        }

        egui::CentralPanel::default().show(ui, |ui| {
            if !self.fda {
                self.fda_banner(ui);
                ui.add_space(8.0);
            }
            if let Some(m) = &self.message {
                ui.label(RichText::new(m).color(ACCENT));
            }
            if !self.errors.is_empty() {
                let title = tf("errors", &[("n", &self.errors.len().to_string())]);
                ui.collapsing(RichText::new(title).color(DANGER), |ui| {
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        for e in &self.errors {
                            ui.label(RichText::new(e).small().monospace());
                        }
                    });
                });
            }

            match &self.state {
                State::Idle => {
                    ui.add_space((ui.available_height() - 200.0).max(0.0) / 2.0);
                    ui.vertical_centered(|ui| self.scan_button(ui));
                }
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
        self.ai_prompt_modal(&ctx);

        let busy = matches!(self.state, State::Scanning(_) | State::Deleting(_));
        ctx.request_repaint_after(if busy { Duration::from_millis(200) } else { FDA_POLL_INTERVAL });
    }
}

/// State of the master checkbox: (every item checked, at least one item checked).
fn master_state(items: &[Item]) -> (bool, bool) {
    let checked = items.iter().filter(|i| i.checked).count();
    (!items.is_empty() && checked == items.len(), checked > 0)
}

/// A confirmation dialog. Returns `Some(true)` on confirm, `Some(false)` on cancel/Escape.
fn confirm_modal(ctx: &egui::Context, id: &str, title: &str, body: &str, confirm: &str) -> Option<bool> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.heading(title);
        ui.add_space(6.0);
        ui.label(body);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new(confirm).color(Color32::WHITE)).fill(DANGER)).clicked() {
                answer = Some(true);
            }
            if ui.button(t("cancel")).clicked() {
                answer = Some(false);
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

fn open_fda_settings() {
    open(&["x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles".as_ref()]);
    // When running from a .app bundle, reveal it in Finder so it can be dragged into the list.
    if let Some(bundle) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).map(|p| p.to_path_buf()))
    {
        open(&["-R".as_ref(), bundle.as_os_str()]);
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, elide_middle, master_state};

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
            })
            .collect()
    }

    #[test]
    fn master_checkbox_states() {
        assert_eq!(master_state(&items(&[false, false])), (false, false)); // empty
        assert_eq!(master_state(&items(&[true, false])), (false, true)); // indeterminate
        assert_eq!(master_state(&items(&[true, true])), (true, true)); // checked
        assert_eq!(master_state(&items(&[])), (false, false));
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
mod glyph_tests {
    use eframe::egui;

    /// The button icons must exist in egui's bundled fonts (otherwise they render as boxes).
    #[test]
    fn button_icons_are_in_bundled_fonts() {
        let ctx = egui::Context::default();
        let font = egui::FontId::proportional(14.0);
        for c in ["☑", "☐", "🔄", "🗑", "⚙", "🔓", "⏹", "…", "·", "✨", "📋", "✔"] {
            let ok = ctx.fonts_mut(|f| f.has_glyphs(&font, c));
            assert!(ok, "missing glyph {c}");
        }
    }
}
