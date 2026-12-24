//! Theme constants and small custom-drawn widgets used by the egui UI.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontFamily, FontId, Frame, Margin, Painter, Rect, Response,
    RichText, Rounding, Sense, Stroke, Ui, Vec2,
};
use eframe::egui::{pos2, vec2};

pub const INK: Color32 = Color32::from_rgb(0x24, 0x2A, 0x24);
pub const INK_DEEP: Color32 = Color32::from_rgb(0x18, 0x1D, 0x19);
pub const PAPER: Color32 = Color32::from_rgb(0xF3, 0xED, 0xDF);
pub const PAPER_LIGHT: Color32 = Color32::from_rgb(0xFC, 0xF9, 0xF1);
pub const VERMILION: Color32 = Color32::from_rgb(0xAE, 0x49, 0x37);
pub const VERMILION_DARK: Color32 = Color32::from_rgb(0x8F, 0x37, 0x2B);
pub const MOSS: Color32 = Color32::from_rgb(0x58, 0x70, 0x5A);
pub const GOLD: Color32 = Color32::from_rgb(0xAE, 0x8B, 0x52);
pub const MUTED: Color32 = Color32::from_rgb(0x7D, 0x79, 0x6C);
pub const LINE: Color32 = Color32::from_rgb(0xD8, 0xCE, 0xBB);
pub const DARK_HIGHLIGHT: Color32 = Color32::from_rgb(0xF8, 0xEE, 0xD8);
pub const DARK_SECONDARY: Color32 = Color32::from_rgb(0xD2, 0xD8, 0xCB);
pub const DARK_GOLD: Color32 = Color32::from_rgb(0xE7, 0xC6, 0x8E);
pub const CREAM: Color32 = Color32::from_rgb(0xFF, 0xF9, 0xEE);
pub const HINT: Color32 = Color32::from_rgb(0xA5, 0x9D, 0x8D);

pub fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub fn serif_family() -> FontFamily {
    FontFamily::Name("kyoto-serif".into())
}

pub fn serif(size: f32) -> FontId {
    FontId::new(size, serif_family())
}

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Parse `#RRGGBB`; falls back on parse failure.
pub fn hex_color(hex: &str, fallback: Color32) -> Color32 {
    let h = hex.trim().trim_start_matches('#');
    if h.len() >= 6 && h.is_ascii() {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    fallback
}

pub fn label(ui: &mut Ui, text: impl Into<String>, font: FontId, color: Color32) -> Response {
    ui.add(
        egui::Label::new(RichText::new(text.into()).font(font).color(color))
            .selectable(false)
            .extend(),
    )
}

pub fn wrapped_label(
    ui: &mut Ui,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) -> Response {
    ui.add(
        egui::Label::new(RichText::new(text.into()).font(font).color(color))
            .selectable(false)
            .wrap(),
    )
}

pub fn card_frame(padding: Margin) -> Frame {
    Frame::none()
        .fill(PAPER_LIGHT)
        .stroke(Stroke::new(1.0_f32, LINE))
        .rounding(Rounding::same(5.0))
        .inner_margin(padding)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Secondary,
    Quiet,
    DangerQuiet,
}

/// Custom-painted button with the original visual styles.
pub fn button(
    ui: &mut Ui,
    text: &str,
    kind: BtnKind,
    enabled: bool,
    width: Option<f32>,
) -> Response {
    let (font, pad, radius) = match kind {
        BtnKind::Primary => (sans(13.0), vec2(22.0, 12.0), 4.0),
        BtnKind::Secondary => (sans(12.0), vec2(16.0, 9.0), 3.0),
        BtnKind::Quiet | BtnKind::DangerQuiet => (sans(11.0), vec2(8.0, 6.0), 3.0),
    };
    let galley_size = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size();
    let mut size = vec2(galley_size.x + pad.x * 2.0, galley_size.y + pad.y * 2.0);
    if let Some(w) = width {
        size.x = w.max(size.x);
    }
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && resp.hovered();
    let (bg, fg, stroke) = match kind {
        BtnKind::Primary => {
            if !enabled {
                (
                    rgba(0xB9, 0xAE, 0x9C, 158),
                    rgba(0xFF, 0xF9, 0xEE, 180),
                    None,
                )
            } else if hovered {
                (VERMILION_DARK, CREAM, None)
            } else {
                (VERMILION, CREAM, None)
            }
        }
        BtnKind::Secondary => {
            if hovered {
                (rgb(0xF0, 0xE7, 0xD6), INK, Some(GOLD))
            } else {
                (Color32::TRANSPARENT, INK, Some(LINE))
            }
        }
        BtnKind::Quiet => {
            if hovered {
                (rgb(0xED, 0xE5, 0xD5), INK, None)
            } else {
                (Color32::TRANSPARENT, MUTED, None)
            }
        }
        BtnKind::DangerQuiet => {
            if hovered {
                (rgb(0xF5, 0xE5, 0xDE), VERMILION, None)
            } else {
                (Color32::TRANSPARENT, VERMILION, None)
            }
        }
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, Rounding::same(radius), bg);
    }
    if let Some(color) = stroke {
        painter.rect_stroke(rect, Rounding::same(radius), Stroke::new(1.0_f32, color));
    }
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// Rounded pill button used for filters and presets.
pub fn pill(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let font = sans(11.0);
    let galley_size = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size();
    let size = vec2(galley_size.x + 26.0, galley_size.y + 14.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    let (bg, border, fg) = if selected {
        (rgb(0xE7, 0xDA, 0xC4), VERMILION, INK)
    } else if hovered {
        (Color32::TRANSPARENT, GOLD, MUTED)
    } else {
        (Color32::TRANSPARENT, LINE, MUTED)
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, Rounding::same(14.0), bg);
    }
    painter.rect_stroke(rect, Rounding::same(14.0), Stroke::new(1.0_f32, border));
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

/// On/off switch with a label to its right. Returns true when toggled.
pub fn toggle(ui: &mut Ui, checked: bool, label_text: &str) -> bool {
    let font = sans(12.0);
    let text_size = ui
        .painter()
        .layout_no_wrap(label_text.to_owned(), font.clone(), Color32::WHITE)
        .size();
    let size = vec2(46.0 + text_size.x, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let track = Rect::from_min_size(rect.min, vec2(36.0, 20.0));
    let track_color = if checked {
        MOSS
    } else {
        rgb(0xD6, 0xCD, 0xBD)
    };
    painter.rect_filled(track, Rounding::same(10.0), track_color);
    let knob_x = if checked {
        track.right() - 10.0
    } else {
        track.left() + 10.0
    };
    painter.circle_filled(pos2(knob_x, track.center().y), 7.0, rgb(0xFF, 0xFD, 0xF7));
    painter.text(
        pos2(rect.left() + 46.0, rect.center().y),
        Align2::LEFT_CENTER,
        label_text,
        font,
        INK,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Text input styled as a bordered paper field.
pub fn text_field(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    max_chars: usize,
) -> Response {
    let inner_width = (width - 24.0).max(10.0);
    let frame = Frame::none()
        .fill(rgb(0xFF, 0xFD, 0xF7))
        .stroke(Stroke::new(1.0_f32, LINE))
        .rounding(Rounding::same(3.0))
        .inner_margin(Margin::symmetric(11.0, 0.0));
    let inner = frame.show(ui, |ui| {
        ui.add_sized(
            [inner_width, (height - 2.0).max(10.0)],
            egui::TextEdit::singleline(text)
                .frame(false)
                .margin(Margin::ZERO)
                .vertical_align(egui::Align::Center)
                .font(sans(13.0))
                .text_color(INK)
                .hint_text(
                    RichText::new(hint)
                        .font(sans(11.0))
                        .color(HINT),
                )
                .char_limit(max_chars),
        )
    });
    let resp = inner.inner;
    if resp.has_focus() {
        ui.painter().rect_stroke(
            inner.response.rect,
            Rounding::same(3.0),
            Stroke::new(1.0_f32, GOLD),
        );
    }
    resp
}

pub fn progress_bar(ui: &mut Ui, fraction: f32, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(height / 2.0), rgb(0xDE, 0xD5, 0xC4));
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.0 {
        let w = (rect.width() * f).max(height);
        let fill_rect = Rect::from_min_size(rect.min, vec2(w, rect.height()));
        painter.rect_filled(fill_rect, Rounding::same(height / 2.0), MOSS);
    }
}

/// Custom discrete slider. Returns true when the value changed.
pub fn slider_step(ui: &mut Ui, value: &mut i32, min: i32, max: i32, step: i32, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let mut changed = false;
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = ui.ctx().pointer_interact_pos() {
            let pad = 8.0;
            let usable = (rect.width() - pad * 2.0).max(1.0);
            let t = ((pos.x - rect.left() - pad) / usable).clamp(0.0, 1.0);
            let raw = min as f32 + t * (max - min) as f32;
            let stepped = (((raw - min as f32) / step as f32).round() as i32) * step + min;
            let new_value = stepped.clamp(min, max);
            if new_value != *value {
                *value = new_value;
                changed = true;
            }
        }
    }
    let painter = ui.painter();
    let cy = rect.center().y;
    let track = Rect::from_min_max(
        pos2(rect.left() + 8.0, cy - 2.0),
        pos2(rect.right() - 8.0, cy + 2.0),
    );
    painter.rect_filled(track, Rounding::same(2.0), rgb(0xDE, 0xD5, 0xC4));
    let frac = ((*value - min) as f32 / (max - min) as f32).clamp(0.0, 1.0);
    let handle_x = track.left() + track.width() * frac;
    if handle_x > track.left() {
        painter.rect_filled(
            Rect::from_min_max(track.min, pos2(handle_x, track.max.y)),
            Rounding::same(2.0),
            MOSS,
        );
    }
    let highlighted = resp.hovered() || resp.dragged();
    painter.circle_filled(pos2(handle_x, cy), 7.0, rgb(0xFF, 0xFD, 0xF7));
    painter.circle_stroke(
        pos2(handle_x, cy),
        7.0,
        Stroke::new(1.0_f32, if highlighted { MOSS } else { LINE }),
    );
    if highlighted {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    changed
}

/// Fit a source-size rectangle inside `bounds` while preserving aspect ratio.
pub fn fit_rect(src: Vec2, bounds: Rect) -> Rect {
    if src.x <= 0.0 || src.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / src.x).min(bounds.height() / src.y);
    Rect::from_center_size(bounds.center(), src * scale)
}

/// Cover `bounds` with a source-size rectangle while preserving aspect ratio.
pub fn cover_rect(src: Vec2, bounds: Rect) -> Rect {
    if src.x <= 0.0 || src.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / src.x).max(bounds.height() / src.y);
    Rect::from_center_size(bounds.center(), src * scale)
}

pub fn draw_image_contain(
    painter: &Painter,
    texture: Option<(egui::TextureId, Vec2)>,
    bounds: Rect,
    tint: Color32,
) {
    let Some((id, size)) = texture else { return };
    let rect = fit_rect(size, bounds);
    painter.image(
        id,
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
}

pub fn draw_image_cover(
    painter: &Painter,
    texture: Option<(egui::TextureId, Vec2)>,
    bounds: Rect,
    tint: Color32,
) {
    let Some((id, size)) = texture else { return };
    let rect = cover_rect(size, bounds);
    let clipped = painter.with_clip_rect(bounds);
    clipped.image(
        id,
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
}

/// Vertical multi-stop gradient overlay painted as a triangle mesh.
pub fn paint_vertical_gradient(painter: &Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if stops.len() < 2 {
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    for (t, color) in stops {
        let y = rect.top() + rect.height() * t.clamp(0.0, 1.0);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pos2(rect.left(), y),
            uv: egui::epaint::WHITE_UV,
            color: *color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pos2(rect.right(), y),
            uv: egui::epaint::WHITE_UV,
            color: *color,
        });
    }
    for i in 0..(stops.len() - 1) {
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(c, b, d);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Small `×` button used in modal title bars.
pub fn close_button(ui: &mut Ui, rect: Rect, id_salt: &str) -> Response {
    let resp = ui.interact(rect, ui.id().with(id_salt), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, Rounding::same(2.0), VERMILION);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "×",
        sans(14.0),
        if hovered { Color32::WHITE } else { rgb(0xC7, 0xCA, 0xBB) },
    );
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_color_parses_rgb_and_falls_back_safely() {
        assert_eq!(hex_color("#ae4937", INK), rgb(0xAE, 0x49, 0x37));
        assert_eq!(hex_color("ae4937", INK), rgb(0xAE, 0x49, 0x37));
        assert_eq!(hex_color("nothex", INK), INK);
        assert_eq!(hex_color("aééé", INK), INK);
        assert_eq!(hex_color("", INK), INK);
    }
}
