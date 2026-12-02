//! The main window's colours: HDT's MahApps themes (BaseLight, BaseDark) with its
//! accent colours. Set once a frame from the settings; read wherever the window draws.

use eframe::egui::Color32;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static DARK: AtomicBool = AtomicBool::new(false);
/// The accent's colour, 0xRRGGBB.
static ACCENT_RGB: AtomicU32 = AtomicU32::new(0x119EDA);
static SQUARE_ICONS: AtomicBool = AtomicBool::new(false);

/// MahApps' accents, as HDT offers them.
pub const ACCENTS: [(&str, u32); 23] = [
    ("Red", 0xE51400),
    ("Green", 0x60A917),
    ("Blue", 0x119EDA),
    ("Purple", 0x6459DF),
    ("Orange", 0xFA6800),
    ("Lime", 0xA4C400),
    ("Emerald", 0x008A00),
    ("Teal", 0x00ABA9),
    ("Cyan", 0x1BA1E2),
    ("Cobalt", 0x0050EF),
    ("Indigo", 0x6A00FF),
    ("Violet", 0xAA00FF),
    ("Pink", 0xF472D0),
    ("Magenta", 0xD80073),
    ("Crimson", 0xA20025),
    ("Amber", 0xF0A30A),
    ("Yellow", 0xFEDE06),
    ("Brown", 0x825A2C),
    ("Olive", 0x6D8764),
    ("Steel", 0x647687),
    ("Mauve", 0x76608A),
    ("Taupe", 0x87794E),
    ("Sienna", 0xA0522D),
];

/// Sets the theme and accent (by name) for this frame.
pub fn set(dark: bool, accent: &str, square_icons: bool) {
    DARK.store(dark, Ordering::Relaxed);
    let rgb = ACCENTS.iter().find(|(n, _)| n.eq_ignore_ascii_case(accent)).map_or(0x119EDA, |(_, c)| *c);
    ACCENT_RGB.store(rgb, Ordering::Relaxed);
    SQUARE_ICONS.store(square_icons, Ordering::Relaxed);
}

pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn square_icons() -> bool {
    SQUARE_ICONS.load(Ordering::Relaxed)
}

fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// `a` over `b` at `t` (0 = all `b`).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) * t + f32::from(y) * (1.0 - t)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn base() -> Color32 {
    rgb(ACCENT_RGB.load(Ordering::Relaxed))
}

/// The window's background.
pub fn bg() -> Color32 {
    if dark() { Color32::from_rgb(0x25, 0x25, 0x25) } else { Color32::WHITE }
}

/// MahApps' accent: the colour at 80% over the background (#41B1E1 for Blue on white).
pub fn accent() -> Color32 {
    mix(base(), bg(), 0.8)
}

/// The accent at 20%: hovered things.
pub fn accent_soft() -> Color32 {
    mix(base(), bg(), 0.2)
}

/// The accent, deeper on light and lighter on dark: links and pressed things.
pub fn highlight() -> Color32 {
    if dark() { mix(base(), Color32::WHITE, 0.7) } else { mix(base(), Color32::BLACK, 0.72) }
}

pub fn text() -> Color32 {
    if dark() { Color32::WHITE } else { Color32::BLACK }
}

pub fn muted() -> Color32 {
    if dark() { Color32::from_gray(0x9F) } else { Color32::from_gray(0x7F) }
}

pub fn line() -> Color32 {
    if dark() { Color32::from_gray(0x46) } else { Color32::from_gray(0xCC) }
}

pub fn button() -> Color32 {
    if dark() { Color32::from_gray(0x3C) } else { Color32::from_gray(0xE6) }
}

pub fn button_hover() -> Color32 {
    if dark() { Color32::from_gray(0x50) } else { Color32::from_gray(0xD5) }
}

/// A slightly different background: stripes, the news bar.
pub fn faint() -> Color32 {
    if dark() { Color32::from_gray(0x2E) } else { Color32::from_gray(0xF2) }
}

pub fn good() -> Color32 {
    if dark() { Color32::from_rgb(0x6C, 0xC8, 0x5A) } else { Color32::from_rgb(0x2E, 0x8B, 0x3A) }
}

pub fn error() -> Color32 {
    if dark() { Color32::from_rgb(0xF0, 0x6A, 0x60) } else { Color32::from_rgb(0xC8, 0x2E, 0x2E) }
}

pub fn warn() -> Color32 {
    if dark() { Color32::from_rgb(0xF0, 0xB0, 0x40) } else { Color32::from_rgb(0xB0, 0x6A, 0x00) }
}

/// A colour picked to read on white, made to read on the dark background too.
pub fn readable(c: Color32) -> Color32 {
    if dark() { mix(c, Color32::WHITE, 0.6) } else { c }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blue_on_white_is_hdts_accent() {
        set(false, "Blue", false);
        let a = accent();
        assert!((i32::from(a.r()) - 0x41).abs() <= 2 && (i32::from(a.g()) - 0xB1).abs() <= 2 && (i32::from(a.b()) - 0xE1).abs() <= 2, "{a:?}");
    }
}
