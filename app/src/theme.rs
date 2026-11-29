//! The editor's design system: one dark (or light) base, one accent for main actions and
//! selection, 8 px corners, an 8 px spacing grid, Inter at 13 px (15 px headings).

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle};
use std::sync::Arc;

pub const ACCENT: Color32 = Color32::from_rgb(0x10, 0xB9, 0x81);
pub const MODIFIED: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
pub const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub field: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: Color32::from_rgb(0x16, 0x18, 0x1D),
            panel: Color32::from_rgb(0x1F, 0x22, 0x28),
            border: Color32::from_rgb(0x2C, 0x30, 0x38),
            text: Color32::from_rgb(0xE6, 0xE8, 0xEC),
            muted: Color32::from_rgb(0x8B, 0x91, 0x9C),
            field: Color32::from_rgb(0x16, 0x18, 0x1D),
        }
    } else {
        Palette {
            bg: Color32::from_rgb(0xF3, 0xF4, 0xF6),
            panel: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            border: Color32::from_rgb(0xDD, 0xE0, 0xE5),
            text: Color32::from_rgb(0x1F, 0x22, 0x28),
            muted: Color32::from_rgb(0x6B, 0x72, 0x80),
            field: Color32::from_rgb(0xF3, 0xF4, 0xF6),
        }
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    f.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Inter-Regular.ttf"))));
    f.font_data.insert("inter-semibold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/Inter-SemiBold.ttf"))));
    // Inter first; egui's own fonts stay behind it for symbols and emoji.
    f.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    let mut semi = vec!["inter-semibold".to_string()];
    semi.extend(f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default().into_iter().filter(|n| n != "inter"));
    f.families.insert(FontFamily::Name("semibold".into()), semi);
    ctx.set_fonts(f);
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn apply(ctx: &egui::Context, dark: bool, accent: Color32) {
    let p = palette(dark);
    let theme = if dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Heading, bold(15.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.window_margin = Margin::same(16);
        let v = &mut s.visuals;
        *v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        let r = CornerRadius::same(8);
        v.window_fill = p.panel;
        v.panel_fill = p.panel;
        v.extreme_bg_color = p.field;
        v.faint_bg_color = p.bg;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.window_corner_radius = r;
        v.menu_corner_radius = r;
        v.selection.bg_fill = accent;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = accent;
        v.override_text_color = Some(p.text);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = r;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.noninteractive.bg_fill = p.panel;
        v.widgets.inactive.bg_fill = p.border;
        v.widgets.inactive.weak_bg_fill = p.border;
        v.widgets.hovered.bg_fill = p.border.gamma_multiply(1.4);
        v.widgets.hovered.weak_bg_fill = p.border.gamma_multiply(1.4);
        v.widgets.active.bg_fill = accent;
        v.widgets.active.weak_bg_fill = accent;
    });
}

/// A rounded panel-coloured card with a border.
pub fn card(dark: bool) -> egui::Frame {
    let p = palette(dark);
    egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.border)).corner_radius(8).inner_margin(Margin::same(8))
}

/// Square icon button; filled with the accent when `active`.
pub fn icon_button(ui: &mut egui::Ui, icon: &str, active: bool, tip: &str) -> egui::Response {
    let b = egui::Button::new(egui::RichText::new(icon).size(16.0).color(if active { Color32::WHITE } else { ui.visuals().text_color() }))
        .min_size(egui::vec2(32.0, 32.0))
        .corner_radius(8)
        .fill(if active { ACCENT } else { Color32::TRANSPARENT });
    ui.add(b).on_hover_text(tip)
}
