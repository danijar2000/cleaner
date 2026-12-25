//! The look of macOS: its font, colors and controls.

use crate::symbols;
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, RichText, Sense, Stroke, TextStyle, Theme};
use std::sync::Arc;

/// Colors of the system for the light and the dark appearance.
pub struct Palette {
    pub window: Color32,
    pub sidebar: Color32,
    /// Groups of rows.
    pub card: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub separator: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub control_pressed: Color32,
    pub accent: Color32,
    pub red: Color32,
    pub orange: Color32,
}

const LIGHT: Palette = Palette {
    window: Color32::from_rgb(0xff, 0xff, 0xff),
    sidebar: Color32::from_rgb(0xf2, 0xf2, 0xf5),
    card: Color32::from_rgb(0xf7, 0xf7, 0xf9),
    text: Color32::from_rgb(0x1d, 0x1d, 0x1f),
    secondary: Color32::from_rgb(0x6a, 0x6a, 0x6f),
    separator: Color32::from_rgb(0xe2, 0xe2, 0xe6),
    control: Color32::from_rgb(0xe8, 0xe8, 0xec),
    control_hover: Color32::from_rgb(0xde, 0xde, 0xe3),
    control_pressed: Color32::from_rgb(0xd0, 0xd0, 0xd6),
    accent: Color32::from_rgb(0x00, 0x7a, 0xff),
    red: Color32::from_rgb(0xe5, 0x2d, 0x26),
    orange: Color32::from_rgb(0xff, 0x95, 0x00),
};

const DARK: Palette = Palette {
    window: Color32::from_rgb(0x1e, 0x1e, 0x20),
    sidebar: Color32::from_rgb(0x26, 0x26, 0x29),
    card: Color32::from_rgb(0x2a, 0x2a, 0x2d),
    text: Color32::from_rgb(0xec, 0xec, 0xee),
    secondary: Color32::from_rgb(0x9d, 0x9d, 0xa3),
    separator: Color32::from_rgb(0x3a, 0x3a, 0x3e),
    control: Color32::from_rgb(0x3a, 0x3a, 0x3e),
    control_hover: Color32::from_rgb(0x46, 0x46, 0x4b),
    control_pressed: Color32::from_rgb(0x52, 0x52, 0x58),
    accent: Color32::from_rgb(0x0a, 0x84, 0xff),
    red: Color32::from_rgb(0xff, 0x45, 0x3a),
    orange: Color32::from_rgb(0xff, 0x9f, 0x0a),
};

pub fn palette(ui: &egui::Ui) -> &'static Palette {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    for (theme, p) in [(Theme::Light, &LIGHT), (Theme::Dark, &DARK)] {
        ctx.style_mut_of(theme, |style| {
            style.text_styles = [
                (TextStyle::Small, FontId::proportional(11.0)),
                (TextStyle::Body, FontId::proportional(13.0)),
                (TextStyle::Button, FontId::proportional(13.0)),
                (TextStyle::Heading, FontId::proportional(20.0)),
                (TextStyle::Monospace, FontId::monospace(12.0)),
            ]
            .into();
            style.spacing.button_padding = egui::vec2(12.0, 5.0);
            style.spacing.interact_size.y = 26.0;
            style.spacing.window_margin = egui::Margin::same(20);
            style.interaction.selectable_labels = false;

            let v = &mut style.visuals;
            v.panel_fill = p.window;
            v.window_fill = p.sidebar;
            v.window_stroke = Stroke::new(1.0, p.separator);
            v.window_corner_radius = CornerRadius::same(14);
            v.menu_corner_radius = CornerRadius::same(8);
            v.faint_bg_color = p.card;
            v.extreme_bg_color = p.window;
            v.weak_text_color = Some(p.secondary);
            v.hyperlink_color = p.accent;
            v.selection.bg_fill = p.accent;
            v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
            let states = [
                (&mut v.widgets.noninteractive, p.card),
                (&mut v.widgets.inactive, p.control),
                (&mut v.widgets.hovered, p.control_hover),
                (&mut v.widgets.active, p.control_pressed),
                (&mut v.widgets.open, p.control_hover),
            ];
            for (widget, fill) in states {
                widget.bg_fill = fill;
                widget.weak_bg_fill = fill;
                widget.bg_stroke = Stroke::NONE;
                widget.fg_stroke = Stroke::new(1.0, p.text);
                widget.corner_radius = CornerRadius::same(7);
                widget.expansion = 0.0;
            }
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.separator); // separators
        });
    }
}

/// San Francisco from the system; egui's own fonts stay as the fallback.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (family, path) in [
        (FontFamily::Proportional, "/System/Library/Fonts/SFNS.ttf"),
        (FontFamily::Monospace, "/System/Library/Fonts/SFNSMono.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(path.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(family).or_default().insert(0, path.to_string());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn semibold(text: impl Into<String>) -> RichText {
    RichText::new(text).variation(b"wght", 600.0)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Normal,
    /// The main action.
    Primary,
    Destructive,
    /// Without a background until the pointer is over it.
    Toolbar,
}

/// A push button with an optional symbol before the text (which may be empty).
pub fn button(ui: &egui::Ui, kind: Kind, symbol: Option<&str>, text: &str) -> egui::Button<'static> {
    let p = palette(ui);
    let (fill, ink) = match kind {
        Kind::Normal => (None, p.text),
        Kind::Primary => (Some(p.accent), Color32::WHITE),
        Kind::Destructive => (Some(p.red), Color32::WHITE),
        Kind::Toolbar => (None, p.text),
    };
    let label = RichText::new(text).color(ink);
    let label = if fill.is_some() { label.variation(b"wght", 600.0) } else { label };
    let image = symbol.and_then(|s| symbols::image(ui.ctx(), s, 13.0, ink));
    let button = match image {
        Some(image) if text.is_empty() => egui::Button::image(image),
        Some(image) => egui::Button::image_and_text(image, label),
        None => egui::Button::new(label),
    };
    let button = match fill {
        Some(fill) => button.fill(fill),
        None => button,
    };
    button.frame_when_inactive(kind != Kind::Toolbar)
}

/// Paints a checkbox in the middle of `rect`: checked, empty or (`partial`) with a dash.
pub fn paint_check(ui: &egui::Ui, rect: egui::Rect, checked: bool, partial: bool) {
    let p = palette(ui);
    let square = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.0));
    if checked || partial {
        ui.painter().rect_filled(square, 5, p.accent);
        let symbol = if partial { "minus" } else { "checkmark" };
        symbols::paint(ui.painter(), square.center(), symbol, 9.0, Color32::WHITE);
    } else {
        let border = Stroke::new(1.0, p.secondary.gamma_multiply(0.8));
        ui.painter().rect(square, 5, p.control, border, egui::StrokeKind::Inside);
    }
}

/// A checkbox with a label (which may be empty). A click on a partial one checks it.
pub fn checkbox(ui: &mut egui::Ui, checked: &mut bool, partial: bool, label: &str) -> egui::Response {
    let ink = palette(ui).text;
    let text = ui.painter().layout_no_wrap(label.to_string(), TextStyle::Body.resolve(ui.style()), ink);
    let gap = if label.is_empty() { 0.0 } else { 6.0 };
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(20.0 + gap + text.size().x, 24.0), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let info = *checked;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, info, label));
    if response.has_focus() {
        ui.painter().rect_filled(rect.expand(2.0), 6, palette(ui).control);
    }
    paint_check(ui, rect.with_max_x(rect.left() + 20.0), *checked, partial);
    let at = egui::pos2(rect.left() + 20.0 + gap, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, ink);
    response
}

/// The colored square with a white symbol that System Settings puts before each row.
pub fn paint_badge(painter: &egui::Painter, rect: egui::Rect, symbol: &str, color: Color32) {
    painter.rect_filled(rect, (rect.height() * 0.25) as u8, color);
    symbols::paint(painter, rect.center(), symbol, rect.height() * 0.5, Color32::WHITE);
}
