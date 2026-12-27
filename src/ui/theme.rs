use std::sync::atomic::{AtomicU32, Ordering};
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
pub const WARN: Color32 = Color32::from_rgb(255, 186, 74);

/// The theme colors to choose from. The first is the usual one.
pub const ACCENTS: [(&str, [u8; 3]); 9] = [
    ("Red", gmatrix::config::RED),
    ("Orange", [255, 122, 24]),
    ("Yellow", [250, 204, 21]),
    ("Green", [52, 211, 90]),
    ("Teal", [20, 214, 196]),
    ("Blue", [56, 132, 255]),
    ("Purple", [156, 92, 255]),
    ("Pink", [255, 72, 164]),
    ("White", [222, 226, 232]),
];
static ACCENT: AtomicU32 = AtomicU32::new(u32::from_be_bytes([0, 255, 25, 41]));

/// The color of marks, lines and buttons, as the user chose it.
pub fn accent() -> Color32 {
    let [_, r, g, b] = ACCENT.load(Ordering::Relaxed).to_be_bytes();
    Color32::from_rgb(r, g, b)
}
/// A dark or pale shade of the theme color, given as it looks in the red theme.
pub fn tone(r: u8, g: u8, b: u8) -> Color32 {
    toned(accent(), Color32::from_rgb(r, g, b))
}
/// The theme color behind white text.
pub fn deep() -> Color32 {
    tone(86, 18, 24)
}
/// Where scales begin that end in the theme color.
pub fn cool() -> Color32 {
    if accent() == RED { Color32::from_rgb(62, 72, 255) } else { tone(110, 20, 26) }
}
/// Text on a surface filled with the theme color.
pub fn on_accent() -> Color32 {
    if brightness(tone(232, 26, 44)) > 0.25 { WELL } else { TEXT }
}

/// Uses another theme color in this window.
pub fn set_accent(ctx: &egui::Context, color: [u8; 3]) {
    let [r, g, b, _] = readable(Color32::from_rgb(color[0], color[1], color[2])).to_array();
    let new = u32::from_be_bytes([0, r, g, b]);
    if ACCENT.swap(new, Ordering::Relaxed) != new {
        ctx.all_styles_mut(color_style);
        ctx.request_repaint();
    }
}
fn color_style(style: &mut egui::Style) {
    style.visuals.selection.bg_fill = deep();
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent());
}

/// A shade of red is some grey plus a share of the theme color.
fn toned(accent: Color32, shade: Color32) -> Color32 {
    if accent == RED {
        return shade;
    }
    let (grey, share) = (shade.g() as f32, (shade.r() - shade.g()) as f32 / (RED.r() - RED.g()) as f32);
    let part = |a: u8| (grey + share * (a as f32 - RED.g() as f32)).round() as u8;
    Color32::from_rgb(part(accent.r()), part(accent.g()), part(accent.b()))
}
/// How bright a color looks, from 0 to 1.
fn brightness(c: Color32) -> f32 {
    let c = egui::Rgba::from(c);
    0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
}
/// Dark colors get lighter until they can be seen on the dark window.
fn readable(color: Color32) -> Color32 {
    // The same hue at full strength comes first, then paler ones.
    let most = color.r().max(color.g()).max(color.b()).max(1) as f32;
    let full = |c: u8| (c as f32 / most * 255.0).round() as u8;
    let full = Color32::from_rgb(full(color.r()), full(color.g()), full(color.b()));
    let steps = |from: Color32, to: Color32| (0..=20).map(move |i| from.lerp_to_gamma(to, i as f32 / 20.0));
    steps(color, full).chain(steps(full, Color32::WHITE)).find(|c| brightness(*c) >= 0.14).unwrap_or(Color32::WHITE)
}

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
    // ASUS laptops usually have the ROG font installed. It is not part of GMatrix.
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
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, TRACK);
        color_style(style);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_red_theme_looks_as_before() {
        assert_eq!(RED, readable(RED));
        for (r, g, b) in [(86, 18, 24), (232, 26, 44), (30, 22, 23)] {
            assert_eq!(toned(RED, Color32::from_rgb(r, g, b)), Color32::from_rgb(r, g, b));
        }
    }

    #[test]
    fn every_color_can_be_seen() {
        let contrast = |a: f32, b: f32| (a.max(b) + 0.05) / (a.min(b) + 0.05);
        let own = [[0, 0, 0], [0, 0, 255], [40, 0, 0], [255, 255, 255], [0, 255, 0]];
        for color in ACCENTS.iter().map(|a| a.1).chain(own) {
            let accent = readable(Color32::from_rgb(color[0], color[1], color[2]));
            assert!(contrast(brightness(accent), brightness(CARD)) >= 2.9, "{color:?} on the window");
            // White text stays readable on the darker shades.
            for (r, g, b) in [(86, 18, 24), (112, 22, 30)] {
                assert!(contrast(brightness(toned(accent, Color32::from_rgb(r, g, b))), brightness(TEXT)) >= 4.0, "{color:?} under text");
            }
            let button = brightness(toned(accent, Color32::from_rgb(232, 26, 44)));
            let ink = if button > 0.25 { WELL } else { TEXT };
            assert!(contrast(button, brightness(ink)) >= 3.0, "{color:?} button");
        }
    }
}
