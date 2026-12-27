//! Material 3 Expressive "Blue" token set exported by M3E Canvas
//! (design/prompt.zh.md). Every colour in the UI comes from these roles.

use eframe::egui::{self, Color32, FontDefinitions, FontFamily, Stroke};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub tertiary_container: Color32,
    pub on_tertiary_container: Color32,
    pub surface: Color32,
    pub surface_container_low: Color32,
    pub surface_container: Color32,
    pub surface_container_high: Color32,
    pub surface_container_highest: Color32,
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub outline: Color32,
    pub outline_variant: Color32,
    pub inverse_surface: Color32,
    pub error: Color32,
    pub error_container: Color32,
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            primary: rgb(0xC0, 0xC2, 0xFD),
            on_primary: rgb(0x04, 0x2C, 0x71),
            primary_container: rgb(0x04, 0x40, 0x9F),
            on_primary_container: rgb(0xE0, 0xE0, 0xFC),
            secondary_container: rgb(0x42, 0x44, 0x63),
            on_secondary_container: rgb(0xE0, 0xE0, 0xFE),
            tertiary_container: rgb(0x6E, 0x33, 0x4E),
            on_tertiary_container: rgb(0xFF, 0xD8, 0xE7),
            surface: rgb(0x13, 0x13, 0x17),
            surface_container_low: rgb(0x1B, 0x1B, 0x1F),
            surface_container: rgb(0x1F, 0x1F, 0x23),
            surface_container_high: rgb(0x2A, 0x2A, 0x2E),
            surface_container_highest: rgb(0x34, 0x34, 0x39),
            on_surface: rgb(0xE2, 0xE2, 0xE8),
            on_surface_variant: rgb(0xC6, 0xC5, 0xD2),
            outline: rgb(0x90, 0x90, 0x9C),
            outline_variant: rgb(0x46, 0x46, 0x51),
            inverse_surface: rgb(0xE2, 0xE2, 0xE8),
            error: rgb(0xF2, 0xB8, 0xB5),
            error_container: rgb(0x8C, 0x1D, 0x18),
        }
    } else {
        Palette {
            primary: rgb(0x0B, 0x57, 0xD0),
            on_primary: rgb(0xFF, 0xFF, 0xFF),
            primary_container: rgb(0xD3, 0xE3, 0xFD),
            on_primary_container: rgb(0x04, 0x1E, 0x49),
            secondary_container: rgb(0xDC, 0xE2, 0xF9),
            on_secondary_container: rgb(0x13, 0x1C, 0x2B),
            tertiary_container: rgb(0xFF, 0xD8, 0xEE),
            on_tertiary_container: rgb(0x2E, 0x11, 0x25),
            surface: rgb(0xFA, 0xF9, 0xFD),
            surface_container_low: rgb(0xF3, 0xF3, 0xFA),
            surface_container: rgb(0xEE, 0xED, 0xF3),
            surface_container_high: rgb(0xE9, 0xE8, 0xEF),
            surface_container_highest: rgb(0xE3, 0xE2, 0xE6),
            on_surface: rgb(0x1B, 0x1B, 0x1F),
            on_surface_variant: rgb(0x44, 0x47, 0x4E),
            outline: rgb(0x74, 0x77, 0x7F),
            outline_variant: rgb(0xC4, 0xC6, 0xD0),
            inverse_surface: rgb(0x30, 0x30, 0x34),
            error: rgb(0xB3, 0x26, 0x1E),
            error_container: rgb(0xF9, 0xDE, 0xDC),
        }
    }
}

/// Load a Windows CJK UI font at runtime so Chinese labels render without bundling
/// a 16 MB font into the executable.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "m3e-cjk".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            // Put the CJK font first so both Latin and Chinese use one coherent UI face.
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.get_mut(&family).unwrap().insert(0, "m3e-cjk".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    ctx.set_visuals(egui::Visuals {
        dark_mode: dark,
        override_text_color: Some(p.on_surface),
        panel_fill: p.surface,
        window_fill: p.surface,
        code_bg_color: p.surface_container_low,
        selection: egui::style::Selection {
            bg_fill: p.primary_container,
            stroke: Stroke::new(0.0, egui::Color32::TRANSPARENT),
        },
        hyperlink_color: p.primary,
        faint_bg_color: p.surface_container_low,
        extreme_bg_color: p.surface_container_high,
        widgets: egui::style::Widgets {
            noninteractive: widget_visual(p.surface_container_low, p.on_surface_variant, p.outline_variant, 12.0),
            inactive: widget_visual(p.surface_container_highest, p.on_surface, p.outline, 20.0),
            hovered: widget_visual(p.surface_container_high, p.on_surface, p.outline, 20.0),
            active: widget_visual(p.primary_container, p.on_primary_container, p.primary, 20.0),
            open: widget_visual(p.surface_container_low, p.on_surface_variant, p.outline_variant, 20.0),
        },
        ..Default::default()
    });
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(12.0, 10.0);
        s.spacing.button_padding = egui::vec2(20.0, 12.0);
        s.spacing.window_margin = egui::Margin::same(0);
        s.visuals.text_cursor.stroke = Stroke::new(2.0, p.primary);
    });
}

fn widget_visual(
    fill: Color32,
    text: Color32,
    border: Color32,
    radius: f32,
) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, border),
        fg_stroke: Stroke::new(1.5, text),
        corner_radius: egui::CornerRadius::from(radius),
        expansion: 0.0,
    }
}
