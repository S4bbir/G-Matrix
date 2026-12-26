use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, vec2};

pub const BACK: Color32 = Color32::from_rgb(16, 16, 16);
pub const RAIL: Color32 = Color32::from_rgb(25, 25, 25);
pub const CARD: Color32 = Color32::from_rgb(28, 28, 28);
pub const WELL: Color32 = Color32::from_rgb(18, 18, 18);
pub const LINE: Color32 = Color32::from_rgb(74, 74, 74);
pub const TRACK: Color32 = Color32::from_rgb(52, 52, 52);
pub const TEXT: Color32 = Color32::from_rgb(240, 240, 240);
pub const SOFT: Color32 = Color32::from_rgb(200, 200, 200);
pub const MUTED: Color32 = Color32::from_rgb(158, 158, 158);
pub const RED: Color32 = Color32::from_rgb(255, 25, 41);
pub const DEEP_RED: Color32 = Color32::from_rgb(86, 18, 24);
pub const BLUE: Color32 = Color32::from_rgb(62, 72, 255);
pub const WARN: Color32 = Color32::from_rgb(255, 186, 74);

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn wide(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("wide".into()))
}
pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &egui::Context) {
    // Fonts that ship with Windows; egui's own font is the fallback.
    let folder = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    // ASUS laptops usually have the ROG font installed. It is not part of G-Matrix.
    let rog = "ROGFonts-Regular.otf";
    let title = if std::path::Path::new(&format!(r"{folder}\Fonts\{rog}")).exists() { rog } else { "bahnschrift.ttf" };
    for (family, file, name) in [
        (FontFamily::Proportional, "segoeui.ttf", "text"),
        (FontFamily::Name("bold".into()), "seguisb.ttf", "bold"),
        (FontFamily::Name("wide".into()), title, "wide"),
    ] {
        let mut list = fallback.clone();
        if let Ok(bytes) = std::fs::read(format!(r"{folder}\Fonts\{file}")) {
            fonts.font_data.insert(name.into(), FontData::from_owned(bytes).into());
            list.insert(0, name.into());
        }
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
    super::motion::install(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, bold(19.0)),
            (TextStyle::Body, font(13.5)),
            (TextStyle::Button, font(13.5)),
            (TextStyle::Small, font(11.5)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 4.0);
        style.spacing.interact_size.y = 26.0;
        style.interaction.selectable_labels = false;
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(TEXT);
        v.panel_fill = BACK;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.extreme_bg_color = WELL;
        v.selection.bg_fill = DEEP_RED;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(2);
            w.weak_bg_fill = WELL;
            w.bg_fill = WELL;
            w.bg_stroke = Stroke::new(1.0, SOFT);
            w.expansion = 0.0;
        }
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 48, 48);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.active.bg_stroke = Stroke::new(1.0, RED);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, TRACK);
    });
}
