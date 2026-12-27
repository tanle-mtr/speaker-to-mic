use super::theme::Palette;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

/// Convert an f32 corner radius to the u8-backed M3 corner token.
pub fn corner(r: f32) -> CornerRadius {
    CornerRadius::from(r.max(0.0))
}

pub fn corners(nw: f32, ne: f32, sw: f32, se: f32) -> CornerRadius {
    CornerRadius {
        nw: corner(nw).nw,
        ne: corner(ne).ne,
        sw: corner(sw).sw,
        se: corner(se).se,
    }
}

pub fn paint_round_rect(
    painter: &egui::Painter,
    rect: Rect,
    rounding: CornerRadius,
    fill: Color32,
    stroke: Stroke,
) {
    painter.rect(rect, rounding, fill, stroke, egui::StrokeKind::Middle);
}

pub fn paint_arc(painter: &egui::Painter, rect: Rect, a0: f32, a1: f32, stroke: Stroke) {
    let r = rect.width().min(rect.height()) / 2.0;
    let c = rect.center();
    let steps = ((a1 - a0).abs() / 0.15).max(8.0) as usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
        pts.push(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r));
    }
    painter.add(Shape::line(pts, stroke));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Wave,
    Sliders,
    Document,
    Gear,
    Back,
    Refresh,
    Check,
    Download,
    Trash,
    Info,
    Power,
    Menu,
    Folder,
    Apps,
    Mic,
}

/// Minimal vector icons drawn with egui primitives (no external icon font required).
pub fn draw_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.10).max(1.5), color);
    let cx = rect.center().x;
    let cy = rect.center().y;
    let line = |painter: &egui::Painter, a: (f32, f32), b: (f32, f32)| {
        painter.line_segment(
            [Pos2::new(cx + a.0 * s, cy + a.1 * s), Pos2::new(cx + b.0 * s, cy + b.1 * s)],
            stroke,
        );
    };
    match icon {
        Icon::Wave => {
            for (x, h) in [(-0.30, 0.14), (-0.10, 0.32), (0.10, 0.24), (0.30, 0.12)] {
                painter.line_segment(
                    [Pos2::new(cx + x * s, cy - h * s), Pos2::new(cx + x * s, cy + h * s)],
                    stroke,
                );
            }
        }
        Icon::Sliders => {
            for (x, y) in [(-0.24, -0.12), (0.0, 0.16), (0.24, -0.04)] {
                line(painter, (-0.34, y), (0.34, y));
                painter.circle_filled(Pos2::new(cx + x * s, cy + y * s), s * 0.08, color);
            }
        }
        Icon::Document => {
            painter.add(Shape::rect_stroke(
                Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(s * 0.58)),
                corner(s * 0.07),
                stroke,
                egui::StrokeKind::Middle,
            ));
            for y in [-0.10, 0.04, 0.18] {
                line(painter, (-0.18, y), (0.18, y));
            }
        }
        Icon::Gear => {
            painter.circle_stroke(Pos2::new(cx, cy), s * 0.18, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (dx, dy) = (a.cos(), a.sin());
                painter.line_segment(
                    [Pos2::new(cx + dx * s * 0.25, cy + dy * s * 0.25),
                     Pos2::new(cx + dx * s * 0.38, cy + dy * s * 0.38)],
                    stroke,
                );
            }
        }
        Icon::Back => {
            line(painter, (-0.30, 0.0), (0.30, 0.0));
            line(painter, (-0.30, 0.0), (-0.10, -0.20));
            line(painter, (-0.30, 0.0), (-0.10, 0.20));
        }
        Icon::Refresh => {
            paint_arc(painter, 
                Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(s * 0.62)),
                std::f32::consts::FRAC_PI_3,
                std::f32::consts::TAU - std::f32::consts::FRAC_PI_4,
                stroke,
            );
            line(painter, (0.28, -0.10), (0.34, 0.14));
        }
        Icon::Check => {
            line(painter, (-0.28, 0.02), (-0.06, 0.22));
            line(painter, (-0.06, 0.22), (0.30, -0.22));
        }
        Icon::Download => {
            line(painter, (0.0, -0.30), (0.0, 0.16));
            line(painter, (0.0, 0.16), (-0.18, -0.02));
            line(painter, (0.0, 0.16), (0.18, -0.02));
            line(painter, (-0.28, 0.30), (0.28, 0.30));
        }
        Icon::Trash => {
            line(painter, (-0.26, -0.12), (0.26, -0.12));
            painter.add(Shape::rect_stroke(
                Rect::from_min_max(
                    Pos2::new(cx - 0.20 * s, cy - 0.12 * s),
                    Pos2::new(cx + 0.20 * s, cy + 0.26 * s),
                ),
                corner(s * 0.04),
                stroke,
                egui::StrokeKind::Middle,
            ));
            line(painter, (-0.08, -0.20), (0.08, -0.20));
        }
        Icon::Info => {
            painter.circle_stroke(Pos2::new(cx, cy), s * 0.32, stroke);
            painter.circle_filled(Pos2::new(cx, cy - 0.12 * s), s * 0.045, color);
            line(painter, (0.0, -0.02), (0.0, 0.18));
        }
        Icon::Power => {
            paint_arc(painter, 
                Rect::from_center_size(Pos2::new(cx, cy + 0.03 * s), Vec2::splat(s * 0.56)),
                -std::f32::consts::FRAC_PI_3,
                std::f32::consts::PI + std::f32::consts::FRAC_PI_3,
                stroke,
            );
            line(painter, (0.0, -0.34), (0.0, -0.02));
        }
        Icon::Menu | Icon::Folder => {
            for y in [-0.16, 0.0, 0.16] {
                line(painter, (-0.28, y), (0.28, y));
            }
        }
        Icon::Apps => {
            for (x, y) in [(-0.16, -0.16), (0.16, -0.16), (-0.16, 0.16), (0.16, 0.16)] {
                painter.add(Shape::rect_stroke(
                    Rect::from_center_size(Pos2::new(cx + x * s, cy + y * s), Vec2::splat(s * 0.22)),
                    corner(s * 0.04),
                    stroke,
                    egui::StrokeKind::Middle,
                ));
            }
        }
        Icon::Mic => {
            painter.add(Shape::rect_stroke(
                Rect::from_center_size(Pos2::new(cx, cy - 0.12 * s), Vec2::new(s * 0.24, s * 0.38)),
                corner(s * 0.12),
                stroke,
                egui::StrokeKind::Middle,
            ));
            paint_arc(painter, 
                Rect::from_center_size(Pos2::new(cx, cy - 0.02 * s), Vec2::splat(s * 0.52)),
                std::f32::consts::FRAC_PI_4,
                std::f32::consts::PI - std::f32::consts::FRAC_PI_4,
                stroke,
            );
            line(painter, (0.0, 0.24), (0.0, 0.36));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Filled,
    Tonal,
    Outlined,
    Text,
}

/// Connected button group side: shrink the inner corner radius to 8dp (M3 Expressive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectedSide {
    None,
    Left,
    Middle,
    Right,
}

pub fn m3_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<Icon>,
    variant: ButtonVariant,
    p: Palette,
    connected: ConnectedSide,
    width: Option<f32>,
) -> bool {
    let height = 44.0;
    let default_w = 152.0 + if icon.is_some() { 22.0 } else { 0.0 };
    let w = width.unwrap_or(default_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();

    let (fill, fg, border) = match variant {
        ButtonVariant::Filled => (p.primary, p.on_primary, Stroke::NONE),
        ButtonVariant::Tonal => (p.secondary_container, p.on_secondary_container, Stroke::NONE),
        ButtonVariant::Outlined => (Color32::TRANSPARENT, p.primary, Stroke::new(1.0, p.outline)),
        ButtonVariant::Text => (Color32::TRANSPARENT, p.primary, Stroke::NONE),
    };
    let fill = if hovered && variant != ButtonVariant::Filled {
        match variant {
            ButtonVariant::Tonal => p.surface_container_high,
            _ => p.primary_container,
        }
    } else {
        fill
    };
    let radius = if pressed { 12.0 } else { height / 2.0 };
    let rounding = match connected {
        ConnectedSide::None => corner(radius),
        ConnectedSide::Left => corners(radius, 8.0, radius, 8.0),
        ConnectedSide::Middle => corner(8.0),
        ConnectedSide::Right => corners(8.0, radius, 8.0, radius),
    };
    paint_round_rect(ui.painter(), rect, rounding, fill, border);

    let mut content_x = rect.left() + 16.0;
    if let Some(ic) = icon {
        let ir = Rect::from_min_size(Pos2::new(content_x, rect.center().y - 10.0), Vec2::splat(20.0));
        draw_icon(ui.painter(), ir, ic, fg);
        content_x += 28.0;
    }
    ui.painter().text(
        Pos2::new(content_x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.5),
        fg,
    );
    resp.clicked()
}

/// M3 switch: label on the left, 52×32 track with a spring-animated thumb on the right.
pub fn m3_switch(ui: &mut egui::Ui, label: &str, checked: bool, p: Palette) -> bool {
    let track_w = 52.0;
    let track_h = 32.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(200.0), 56.0), Sense::click());
    let id = ui.make_persistent_id(label);
    let anim = ui.ctx().animate_value_with_time(id, if checked { 1.0 } else { 0.0 }, 0.16);

    let track = Rect::from_min_size(
        Pos2::new(rect.right() - track_w, rect.center().y - track_h / 2.0),
        Vec2::new(track_w, track_h),
    );
    let track_fill = if checked { p.primary } else { p.surface_container_highest };
    let border = if checked { Stroke::NONE } else { Stroke::new(1.5, p.outline) };
    paint_round_rect(ui.painter(), track, corner(track_h / 2.0), track_fill, border);

    let thumb_r = if checked { 12.0 } else { 9.0 };
    let thumb_cx = track.left() + 16.0 + anim * (track_w - 32.0);
    let thumb_color = if checked { p.on_primary } else { p.outline };
    ui.painter().circle_filled(Pos2::new(thumb_cx, track.center().y), thumb_r, thumb_color);

    ui.painter().text(
        Pos2::new(rect.left() + 4.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(15.0),
        p.on_surface,
    );
    resp.clicked()
}

/// M3 Expressive slider: thick 16dp track, vertical pill thumb, primary left / container right.
pub fn m3_slider(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, p: Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(200.0), 44.0), Sense::drag());
    let min = *range.start();
    let max = *range.end();
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let track = Rect::from_min_max(
        Pos2::new(rect.left() + 8.0, rect.center().y - 8.0),
        Pos2::new(rect.right() - 8.0, rect.center().y + 8.0),
    );
    paint_round_rect(ui.painter(), track, corner(8.0), p.secondary_container, Stroke::NONE);
    let filled_w = track.width() * t;
    if filled_w > 0.0 {
        let filled = Rect::from_min_size(track.min, Vec2::new(filled_w.max(16.0), track.height()));
        paint_round_rect(ui.painter(), filled, corner(8.0), p.primary, Stroke::NONE);
    }
    let thumb_x = track.left() + filled_w;
    let thumb = Rect::from_center_size(
        Pos2::new(thumb_x, rect.center().y),
        Vec2::new(6.0, 40.0),
    );
    paint_round_rect(ui.painter(), thumb, corner(3.0), p.primary, Stroke::NONE);

    if resp.dragged() {
        let new_t = ((resp.interact_pointer_pos().map(|pos| pos.x).unwrap_or(thumb_x) - track.left())
            / track.width())
            .clamp(0.0, 1.0);
        *value = min + (max - min) * new_t;
        return true;
    }
    false
}

/// M3 Expressive wavy linear progress indicator.
pub fn m3_wavy_progress(ui: &mut egui::Ui, ratio: f32, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(160.0), 24.0), Sense::hover());
    let track = Rect::from_min_max(
        Pos2::new(rect.left(), rect.center().y - 5.0),
        Pos2::new(rect.right(), rect.center().y + 5.0),
    );
    paint_round_rect(ui.painter(), track, corner(5.0), p.secondary_container, Stroke::NONE);
    let w = track.width() * ratio.clamp(0.0, 1.0);
    if w > 2.0 {
        let t = ui.ctx().input(|i| i.time) as f32;
        let mut pts = Vec::new();
        let steps = (w / 3.0).max(8.0) as usize;
        for i in 0..=steps {
            let x = track.left() + (i as f32 / steps as f32) * w;
            let y = track.center().y + ((x * 0.06 + t * 5.0).sin()) * 2.5;
            pts.push(Pos2::new(x, y));
        }
        ui.painter().add(Shape::line(pts, Stroke::new(8.0, p.primary)));
        ui.painter().circle_filled(Pos2::new(track.left() + w, track.center().y), 5.0, p.primary);
    }
}

pub fn m3_card(ui: &mut egui::Ui, p: Palette, fill: Color32, border: bool, add_contents: impl FnOnce(&mut egui::Ui)) {
    let frame = egui::Frame::default()
        .fill(fill)
        .stroke(if border { Stroke::new(1.0, p.outline_variant) } else { Stroke::NONE })
        .corner_radius(corner(20.0))
        .inner_margin(egui::Margin::same(20));
    frame.show(ui, add_contents);
}

pub fn headline(ui: &mut egui::Ui, text: &str, p: Palette) {
    ui.label(RichText::new(text).size(26.0).strong().color(p.on_surface));
}

pub fn body(ui: &mut egui::Ui, text: &str, p: Palette, size: f32) {
    ui.label(RichText::new(text).size(size).color(p.on_surface));
}

pub fn muted(ui: &mut egui::Ui, text: &str, p: Palette, size: f32) {
    ui.label(RichText::new(text).size(size).color(p.on_surface_variant));
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, p: Palette) -> bool {
    let size = 40.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let fill = if resp.hovered() { p.primary_container } else { Color32::TRANSPARENT };
    paint_round_rect(ui.painter(), rect, corner(size / 2.0), fill, Stroke::NONE);
    draw_icon(ui.painter(), rect.shrink(9.0), icon, p.on_surface);
    resp.clicked()
}
