//! Drawing helpers shared by the overlay and the main window.

use super::images::Images;
use crate::cards::Rarity;
use crate::settings::CardTheme;
use crate::tracker::Row;
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether a bold serif for card names was found (see `load_card_font`).
static CARD_FONT: AtomicBool = AtomicBool::new(false);
static BOLD_FONT: AtomicBool = AtomicBool::new(false);

/// Loads a bold serif from Windows' fonts for card names and numbers, close to the
/// game's own lettering: Bookman Old Style (comes with Office), else Georgia (comes
/// with Windows). Without either, card names use the normal UI font.
pub fn load_card_font(ctx: &egui::Context) {
    // Chunkfive, the slab serif HDT writes its bars in (SIL Open Font License, see
    // assets/fonts/ChunkFive-OFL.md). Bookman or Georgia cover the characters it
    // lacks (accented letters in some languages).
    const CHUNKFIVE: &[u8] = include_bytes!("../../assets/fonts/ChunkFive-Regular.ttf");
    let add = |name: &str, data: egui::FontData, priority: egui::FontPriority| {
        ctx.add_font(egui::FontInsert {
            name: name.into(),
            data,
            families: vec![egui::InsertFontFamily { family: FontFamily::Name("cards".into()), priority }],
        });
    };
    add("chunkfive", egui::FontData::from_static(CHUNKFIVE), egui::FontPriority::Highest);
    let dir = std::env::var_os("WINDIR").map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), std::path::PathBuf::from).join("Fonts");
    if let Some(bytes) = ["BOOKOSB.TTF", "georgiab.ttf"].iter().find_map(|f| std::fs::read(dir.join(f)).ok()) {
        add("card-names-fallback", egui::FontData::from_owned(bytes), egui::FontPriority::Lowest);
    }
    CARD_FONT.store(true, Ordering::Relaxed);
    // Windows' bold UI font, for HDT's plain bold labels (the board entry order).
    if let Ok(bytes) = std::fs::read(dir.join("segoeuib.ttf")) {
        ctx.add_font(egui::FontInsert {
            name: "ui-bold".into(),
            data: egui::FontData::from_owned(bytes),
            families: vec![egui::InsertFontFamily { family: FontFamily::Name("bold".into()), priority: egui::FontPriority::Highest }],
        });
        BOLD_FONT.store(true, Ordering::Relaxed);
    }
}

/// Whether Windows' Segoe UI was loaded (see `load_ui_fonts`).
static UI_FONTS: AtomicBool = AtomicBool::new(false);

/// Windows' Segoe UI, the font HDT's window is written in: regular as the default UI
/// font, and semibold and light by name. Without it, egui's own font stays.
pub fn load_ui_fonts(ctx: &egui::Context) {
    let dir = std::env::var_os("WINDIR").map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), std::path::PathBuf::from).join("Fonts");
    let load = |file: &str| std::fs::read(dir.join(file)).ok();
    let (Some(regular), Some(semibold), Some(light)) = (load("segoeui.ttf"), load("seguisb.ttf"), load("segoeuil.ttf")) else { return };
    let add = |name: &str, bytes: Vec<u8>, families: Vec<FontFamily>| {
        ctx.add_font(egui::FontInsert {
            name: name.into(),
            data: egui::FontData::from_owned(bytes),
            families: families.into_iter().map(|family| egui::InsertFontFamily { family, priority: egui::FontPriority::Highest }).collect(),
        });
    };
    add("segoe", regular, vec![FontFamily::Proportional]);
    add("segoe-sb", semibold, vec![FontFamily::Name("segoe-sb".into())]);
    add("segoe-light", light, vec![FontFamily::Name("segoe-light".into())]);
    UI_FONTS.store(true, Ordering::Relaxed);
}

/// Segoe UI Semibold at `size` (the normal UI font without it).
pub fn ui_semibold(size: f32) -> FontId {
    if UI_FONTS.load(Ordering::Relaxed) { FontId::new(size, FontFamily::Name("segoe-sb".into())) } else { FontId::proportional(size) }
}

/// Segoe UI Light at `size` (the normal UI font without it).
pub fn ui_light(size: f32) -> FontId {
    if UI_FONTS.load(Ordering::Relaxed) { FontId::new(size, FontFamily::Name("segoe-light".into())) } else { FontId::proportional(size) }
}

/// A bold UI font at `size` (the normal one if Windows' isn't there).
pub fn bold_font(size: f32) -> FontId {
    if BOLD_FONT.load(Ordering::Relaxed) { FontId::new(size, FontFamily::Name("bold".into())) } else { FontId::proportional(size) }
}

/// The card-name font at `size`. (Asking egui for a family it doesn't have panics,
/// so this falls back to the UI font when none was loaded.)
pub fn card_font(size: f32) -> FontId {
    if CARD_FONT.load(Ordering::Relaxed) { FontId::new(size, FontFamily::Name("cards".into())) } else { FontId::proportional(size) }
}

/// The bar height the row drawing is laid out for; bars of other heights scale it.
pub const ROW_H: f32 = 26.0;

/// HDT's card bars at 100%: 217 points wide, 34 apart (33 plus a 1-point line).
/// Unlike the rest of the overlay they don't grow with the Hearthstone window.
pub const BAR_W: f32 = 217.0;
pub const BAR_PITCH: f32 = 34.0;

pub const PANEL_BG: Color32 = Color32::from_rgb(13, 15, 20);
pub const ROW_BG: Color32 = Color32::from_rgb(30, 33, 42);
pub const GOLD: Color32 = Color32::from_rgb(255, 196, 64);
pub const MUTED: Color32 = Color32::from_gray(150);
pub const WARN: Color32 = Color32::from_rgb(255, 196, 92);
pub const ERROR: Color32 = Color32::from_rgb(255, 120, 110);
pub const GOOD: Color32 = Color32::from_rgb(110, 210, 120);
pub const ACCENT: Color32 = Color32::from_rgb(90, 170, 255);

pub struct RowStyle {
    pub theme: CardTheme,
    pub show_chance: bool,
    pub highlight_hand: bool,
    pub highlight_drawn: bool,
    pub highlight_discarded: bool,
    /// Tint the mana crystal by the card's rarity instead of mana blue.
    pub rarity_mana: bool,
    /// Show the cost on a mana crystal instead of HDT's cost box (Framed bars).
    pub mana_crystal: bool,
}

/// Hearthstone's mana crystal in `rect`: a cut gem turned 15° off upright, with a
/// small table facet in the middle, a pale facet catching the light at the upper
/// right, darker ones below, a navy outline and a glint. `color` is its body (mana
/// blue unless tinted by rarity); `glow` adds a halo in that colour.
fn mana_crystal(p: &Painter, rect: Rect, color: Color32, glow: bool) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.47;
    // Corners clockwise from the top one, the whole stone turned 15° clockwise.
    let hexagon = |center: Pos2, scale: f32| -> Vec<Pos2> {
        (0..6).map(|i| (i as f32 * 60.0 - 75.0).to_radians()).map(|a| center + vec2(a.cos(), a.sin()) * r * scale).collect()
    };
    let outer = hexagon(c, 1.0);
    let table_center = c + vec2(r * 0.05, -r * 0.05);
    let inner = hexagon(table_center, 0.5);

    if glow {
        for i in (1..=4).rev() {
            p.add(Shape::convex_polygon(hexagon(c, 1.0 + 0.07 * i as f32), color.gamma_multiply(0.13), Stroke::NONE));
        }
    }
    let shadow: Vec<Pos2> = outer.iter().map(|q| *q + vec2(r * 0.05, r * 0.1)).collect();
    p.add(Shape::convex_polygon(shadow, Color32::from_black_alpha(150), Stroke::NONE));

    // Facets lit from the upper right: the one facing it goes pale, the lower left
    // ones dark. One mesh, so neighbouring facets meet without seams.
    let light = vec2(0.54, -0.84);
    let facing: Vec<f32> = (0..6).map(|i| ((outer[i] - c) + (outer[(i + 1) % 6] - c)).normalized().dot(light)).collect();
    let shade = |f: f32| {
        if f >= 0.0 { color.lerp_to_gamma(Color32::WHITE, 0.68 * f.powf(1.6)) } else { color.lerp_to_gamma(Color32::BLACK, 0.5 * -f) }
    };
    let mut mesh = Mesh::default();
    for i in 0..6 {
        let j = (i + 1) % 6;
        let face = shade(facing[i]);
        let b = mesh.vertices.len() as u32;
        mesh.colored_vertex(outer[i], face.lerp_to_gamma(Color32::BLACK, 0.15));
        mesh.colored_vertex(outer[j], face.lerp_to_gamma(Color32::BLACK, 0.15));
        mesh.colored_vertex(inner[j], face.lerp_to_gamma(Color32::WHITE, 0.08));
        mesh.colored_vertex(inner[i], face.lerp_to_gamma(Color32::WHITE, 0.08));
        mesh.add_triangle(b, b + 1, b + 2);
        mesh.add_triangle(b, b + 2, b + 3);
    }
    // The table: deep blue, lighter towards the middle.
    let b = mesh.vertices.len() as u32;
    mesh.colored_vertex(table_center, color.lerp_to_gamma(Color32::WHITE, 0.28));
    for q in &inner {
        mesh.colored_vertex(*q, color.lerp_to_gamma(Color32::BLACK, 0.05));
    }
    for i in 0..6 {
        mesh.add_triangle(b, b + 1 + i, b + 1 + (i + 1) % 6);
    }
    p.add(Shape::mesh(mesh));

    // Facet edges, then the navy outline.
    let edge = Stroke::new((r * 0.05).max(0.6), color.lerp_to_gamma(Color32::BLACK, 0.55).gamma_multiply(0.7));
    for i in 0..6 {
        p.line_segment([outer[i], inner[i]], edge);
    }
    p.add(Shape::closed_line(inner.clone(), edge));
    p.add(Shape::closed_line(outer.clone(), Stroke::new((r * 0.1).max(1.0), Color32::from_rgb(8, 16, 44))));

    // A glint on the pale facet.
    let glint = outer[0].lerp(outer[1], 0.5).lerp(inner[0].lerp(inner[1], 0.5), 0.45);
    p.circle_filled(glint, r * 0.11, Color32::from_white_alpha(170));
    p.circle_filled(glint, r * 0.05, Color32::WHITE);
}

/// Epic and legendary crystals glow when tinted, unless the card is used up.
fn crystal_glows(row: &Row, style: &RowStyle) -> bool {
    style.rarity_mana && !row.dimmed && !row.unknown && matches!(row.rarity, Rarity::Epic | Rarity::Legendary)
}

/// The colour of a card's mana crystal.
fn crystal_color(row: &Row, style: &RowStyle) -> Color32 {
    if row.unknown || row.dimmed {
        return Color32::from_gray(70);
    }
    if !style.rarity_mana {
        return MANA_BLUE;
    }
    match row.rarity {
        Rarity::Free => Color32::from_rgb(88, 95, 108),
        Rarity::Common => Color32::from_rgb(160, 163, 172),
        Rarity::Rare => MANA_BLUE,
        Rarity::Epic => Color32::from_rgb(136, 60, 196),
        Rarity::Legendary => Color32::from_rgb(222, 128, 26),
    }
}

/// The Framed theme's grays: the table around and between the bars, the title,
/// label and counter bars, and the card bars themselves.
pub const BAR_BG: Color32 = Color32::from_rgb(46, 48, 55);
/// HDT's dark bars are this neutral gray.
pub const FRAME_BG: Color32 = Color32::from_rgb(49, 49, 49);
/// The deep blue of Hearthstone's mana crystals.
const MANA_BLUE: Color32 = Color32::from_rgb(26, 92, 212);
const COUNT_GOLD: Color32 = Color32::from_rgb(246, 200, 72);

/// One card bar: cost gem, name, art, copy count. Its size follows `rect`.
pub fn card_row(p: &Painter, images: &Images, rect: Rect, row: &Row, style: &RowStyle, hovered: bool) {
    if style.theme == CardTheme::Framed {
        return framed_row(p, images, rect, row, style, hovered);
    }
    let s = rect.height() / ROW_H;
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    p.rect_filled(rect, 3.0 * s, ROW_BG);

    if !row.card_id.is_empty() && style.theme != CardTheme::Minimal {
        let art_w = rect.height() * TILE_ASPECT;
        let art = match style.theme {
            CardTheme::Classic => Rect::from_min_max(pos2(rect.right() - art_w.max(rect.width()), rect.top()), rect.max),
            _ => Rect::from_min_max(pos2(rect.right() - art_w, rect.top()), rect.max),
        };
        if let Some(texture) = images.tile(&row.card_id) {
            p.image(texture, art, tile_uv(), Color32::WHITE);
        }
        if style.theme == CardTheme::Classic {
            p.rect_filled(rect, 0.0, Color32::from_black_alpha(90));
        } else {
            let fade = Rect::from_min_max(art.min, pos2(art.left() + art.width() * 0.65, art.bottom()));
            h_gradient(&p, fade, ROW_BG, Color32::TRANSPARENT);
        }
    }

    let gem = Rect::from_min_size(rect.min, vec2(rect.height(), rect.height())).shrink(1.0 * s);
    mana_crystal(&p, gem, crystal_color(row, style), crystal_glows(row, style));
    let cost = if row.unknown { "?".to_string() } else { row.cost.to_string() };
    outlined_text(&p, gem.center(), Align2::CENTER_CENTER, &cost, 14.0 * s, Color32::WHITE);

    let show_count = row.count > 1 || row.rarity == Rarity::Legendary;
    let right_edge = if show_count { rect.right() - 24.0 * s } else { rect.right() - 4.0 * s };
    let name_clip = Rect::from_min_max(pos2(gem.right() + 4.0 * s, rect.top()), pos2(right_edge, rect.bottom()));
    outlined_text(
        &p.with_clip_rect(name_clip),
        pos2(name_clip.left() + 2.0 * s, rect.center().y),
        Align2::LEFT_CENTER,
        &row.name,
        13.0 * s,
        Color32::WHITE,
    );

    if show_count {
        let count_box =
            Rect::from_min_size(pos2(rect.right() - 21.0 * s, rect.top() + 3.0 * s), vec2(18.0 * s, rect.height() - 6.0 * s));
        p.rect_filled(count_box, 3.0 * s, Color32::from_black_alpha(210));
        let label = if row.count > 1 { row.count.to_string() } else { "★".to_string() };
        p.text(count_box.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0 * s), GOLD);
    }

    if hovered && style.show_chance {
        draw_chance(&p, row, right_edge, rect, s);
    }
    if row.dimmed {
        p.rect_filled(rect, 3.0 * s, Color32::from_black_alpha(165));
    }
    highlights(&p, rect, row, style, s, 3.0 * s);
}

/// Tiles (the art strips) are 256x59. A few end in a band of white or black left over
/// from the source picture (3 px on Arrow Retriever, about 7 on Light's Justice), which
/// showed as a line against the count box, so the last 10 columns are never drawn.
const TILE_SHOWN: f32 = 246.0;
const TILE_ASPECT: f32 = TILE_SHOWN / 59.0;

fn tile_uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(TILE_SHOWN / 256.0, 1.0))
}

/// HDT's text colours on a bar: yellow-green for a card in your hand and red for one
/// you discarded (when those highlights are on), white otherwise.
fn hdt_text_color(row: &Row, style: &RowStyle) -> Color32 {
    if style.highlight_hand && row.in_hand > 0 {
        Color32::from_rgb(173, 255, 47)
    } else if style.highlight_discarded && row.discarded > 0 {
        Color32::from_rgb(205, 92, 92)
    } else {
        Color32::WHITE
    }
}

/// The Framed theme: HDT's dark bars, drawn from HDT's own pictures when it's
/// installed, in the order and places its dark-theme bar builder uses (on a 217 x 34
/// grid): the card's art in the right 134, HDT's fade over it, the count box, the
/// created and legendary icons, the frame, the cost box, the cost and the name in
/// Chunkfive, and HDT's darkening over a used-up card. With a count box (two or more
/// copies, or a legendary) the art and fade move 23 to the left. Without HDT, a drawn
/// copy of the same.
fn framed_row(p: &Painter, images: &Images, rect: Rect, row: &Row, style: &RowStyle, hovered: bool) {
    let Some(frame) = images.hdt("Bars/dark/frame.png") else {
        return drawn_framed_row(p, images, rect, row, style, hovered);
    };
    let (kx, ky) = (rect.width() / BAR_W, rect.height() / 34.0);
    let grid = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pos2(rect.left() + x * kx, rect.top() + y * ky), vec2(w * kx, h * ky));
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let picture = |path: &'static str, at: Rect| {
        if let Some(t) = images.hdt(path) {
            p.image(t, at, whole, Color32::WHITE);
        }
    };
    let legendary = row.rarity == Rarity::Legendary;
    let count_box = row.count > 1 || legendary;
    let shift = if count_box { -23.0 } else { 0.0 };

    if let Some(t) = images.tile(&row.card_id).filter(|_| !row.card_id.is_empty()) {
        p.image(t, grid(83.0 + shift, 0.0, 134.0, 34.0), whole, Color32::WHITE);
    }
    picture("Bars/dark/fade.png", grid(34.0 + shift, 0.0, 183.0, 34.0));
    if count_box {
        picture("Bars/dark/countbox.png", grid(183.0, 0.0, 34.0, 34.0));
        if row.count > 1 {
            let at = grid(198.0, 0.0, 14.0, 34.0).center();
            outlined_text_font(&p, at, Align2::CENTER_CENTER, &row.count.to_string(), card_font(17.0 * ky), Color32::from_rgb(240, 195, 72));
        }
    }
    if row.created {
        picture("Bars/dark/icon_created.png", grid(183.0 + shift, 0.0, 34.0, 34.0));
    }
    if row.count <= 1 && legendary {
        picture("Bars/dark/icon_legendary.png", grid(183.0, 0.0, 34.0, 34.0));
    }
    p.image(frame, rect, whole, Color32::WHITE);
    let cost_box = grid(0.0, 0.0, 34.0, 34.0);
    if style.mana_crystal {
        mana_crystal(&p, cost_box.shrink(1.0), crystal_color(row, style), crystal_glows(row, style));
    } else {
        picture("Bars/dark/gem.png", cost_box);
    }
    let color = hdt_text_color(row, style);
    let cost = if row.unknown { "?".to_string() } else { row.cost.to_string() };
    outlined_text_font(&p, cost_box.center(), Align2::CENTER_CENTER, &cost, card_font(20.0 * ky), color);
    let name = grid(38.0, 0.0, BAR_W - 34.0 - 38.0, 34.0);
    outlined_text_font(&p.with_clip_rect(name.intersect(p.clip_rect())), pos2(name.left(), name.center().y), Align2::LEFT_CENTER, &row.name, card_font(13.0 * ky), color);
    if row.count == 0 || row.dimmed {
        picture("Bars/dark/dark.png", rect);
    }
    if hovered && style.show_chance {
        draw_chance(&p, row, grid(183.0 + shift, 0.0, 0.0, 34.0).left() - 3.0, rect, ky * 34.0 / ROW_H);
    }
}

/// The Framed bar drawn without HDT's pictures (HDT isn't installed): the same layout.
fn drawn_framed_row(p: &Painter, images: &Images, rect: Rect, row: &Row, style: &RowStyle, hovered: bool) {
    let s = rect.height() / ROW_H;
    let h = rect.height();
    let grid = |u: f32| rect.left() + u * rect.width() / BAR_W;
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    p.rect_filled(rect, 0.0, FRAME_BG);

    // A used-up card loses its count box, star included.
    let show_count = !row.dimmed && (row.count > 1 || row.rarity == Rarity::Legendary);
    let shift = if show_count { -23.0 } else { 0.0 };
    let body_right = if show_count { grid(193.0) } else { rect.right() };
    if !row.card_id.is_empty() {
        let art = Rect::from_x_y_ranges(grid(83.0 + shift)..=grid(217.0 + shift), rect.y_range());
        if let Some(texture) = images.tile(&row.card_id) {
            p.image(texture, art, tile_uv(), Color32::WHITE);
        }
        let (solid, clear) = (grid(112.0 + shift), grid(184.0 + shift));
        p.rect_filled(Rect::from_x_y_ranges(rect.left()..=solid, rect.y_range()), 0.0, FRAME_BG);
        h_gradient(&p, Rect::from_x_y_ranges(solid..=clear, rect.y_range()), FRAME_BG, Color32::TRANSPARENT);
    }
    // Drawn cards: darken the bar under the text, so the text stays crisp but grey.
    if row.dimmed {
        p.rect_filled(rect, 0.0, Color32::from_black_alpha(175));
    }

    let cost_box = Rect::from_min_size(rect.min, vec2(h, h));
    if style.mana_crystal {
        v_gradient(&p, cost_box, Color32::from_gray(60), Color32::from_gray(38));
        mana_crystal(&p, cost_box, crystal_color(row, style), crystal_glows(row, style));
    } else {
        // HDT's dark cost box: flat slate blue.
        p.rect_filled(cost_box, 0.0, Color32::from_rgb(44, 72, 106));
    }
    p.line_segment([cost_box.right_top(), cost_box.right_bottom()], Stroke::new(1.0, Color32::from_black_alpha(220)));
    let text_color = if row.dimmed { Color32::from_gray(128) } else { hdt_text_color(row, style) };
    let cost = if row.unknown { "?".to_string() } else { row.cost.to_string() };
    outlined_text_font(&p, cost_box.center(), Align2::CENTER_CENTER, &cost, card_font(h * 0.52), text_color);

    let name_clip = Rect::from_min_max(pos2(cost_box.right() + 4.0 * s, rect.top()), pos2(body_right - 3.0 * s, rect.bottom()));
    outlined_text_font(
        &p.with_clip_rect(name_clip),
        pos2(name_clip.left(), rect.center().y),
        Align2::LEFT_CENTER,
        &row.name,
        card_font(10.0 * s),
        text_color,
    );

    if show_count {
        // Same gray as the bar, set off from the art by a black line (not a light one,
        // which looked like a gap between the art and the box).
        let count_box = Rect::from_min_max(pos2(body_right, rect.top()), rect.max);
        p.rect_filled(count_box, 0.0, FRAME_BG);
        p.line_segment([count_box.left_top(), count_box.left_bottom()], Stroke::new(1.0, Color32::BLACK));
        if row.count > 1 {
            outlined_text_font(&p, count_box.center(), Align2::CENTER_CENTER, &row.count.to_string(), card_font(h * 0.52), COUNT_GOLD);
        } else {
            p.text(count_box.center(), Align2::CENTER_CENTER, "★", FontId::proportional(h * 0.46), COUNT_GOLD);
        }
    }
    if hovered && style.show_chance {
        draw_chance(&p, row, body_right - 3.0 * s, rect, s);
    }
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_black_alpha(255)), StrokeKind::Inside);
}

/// The chance of drawing this card next, in a pill ending at `right`.
fn draw_chance(p: &Painter, row: &Row, right: f32, rect: Rect, s: f32) {
    if let Some(chance) = row.draw_chance {
        let pill = Rect::from_min_size(pos2(right - 40.0 * s, rect.top() + 4.0 * s), vec2(38.0 * s, rect.height() - 8.0 * s));
        p.rect_filled(pill, 3.0 * s, Color32::from_black_alpha(220));
        let text = format!("{:.0}%", chance * 100.0);
        p.text(pill.center(), Align2::CENTER_CENTER, text, FontId::proportional(12.0 * s), Color32::WHITE);
    }
}

/// In hand, last drawn, discarded.
fn highlights(p: &Painter, rect: Rect, row: &Row, style: &RowStyle, s: f32, rounding: f32) {
    if style.highlight_discarded && row.discarded > 0 {
        p.rect_filled(rect, rounding, Color32::from_rgba_unmultiplied(200, 45, 35, 70));
    }
    if style.highlight_hand && row.in_hand > 0 {
        p.rect_stroke(rect, rounding, Stroke::new(2.0 * s, Color32::from_rgba_unmultiplied(255, 196, 64, 200)), StrokeKind::Inside);
    }
    if style.highlight_drawn && row.last_drawn {
        let stripe = Rect::from_min_size(rect.min, vec2(3.0 * s, rect.height()));
        p.rect_filled(stripe, 0.0, ACCENT);
    }
}

/// The bar under a Framed list: cards in hand and cards left in the deck.
pub fn counts_bar(p: &Painter, images: &Images, rect: Rect, hand: usize, deck: usize, s: f32) {
    // HDT's counter box (218 x 40) from its install, with the counts in its two boxes.
    if let Some(frame) = images.hdt("Overlay/default/card-counter-frame.png") {
        p.image(frame, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let (kx, ky) = (rect.width() / 218.0, rect.height() / 40.0);
        for (n, left) in [(hand, 57.0), (deck, 152.0)] {
            // In the middle of HDT's number box (56 x 25 from y = 8), by its drawn digits.
            let at = pos2(rect.left() + (left + 28.0) * kx, rect.top() + (8.0 + 12.5) * ky);
            outlined_glyphs(p, at, Align2::CENTER_CENTER, &n.to_string(), card_font(16.0 * ky), Color32::WHITE);
        }
        return;
    }
    p.rect_filled(rect, 0.0, BAR_BG);
    let half = rect.width() / 2.0;
    for (i, n) in [hand, deck].into_iter().enumerate() {
        let cell = Rect::from_min_size(pos2(rect.left() + i as f32 * half, rect.top()), vec2(half, rect.height()));
        let icon = Rect::from_center_size(pos2(cell.left() + 16.0 * s, cell.center().y), vec2(18.0, 18.0) * s);
        if i == 0 { hand_icon(p, icon) } else { deck_icon(p, icon) }
        let number = Rect::from_min_max(pos2(icon.right() + 6.0 * s, cell.top() + 4.0 * s), pos2(cell.right() - 6.0 * s, cell.bottom() - 4.0 * s));
        p.rect_filled(number, 2.0 * s, Color32::from_rgb(32, 34, 39));
        p.rect_stroke(number, 2.0 * s, Stroke::new(1.0, Color32::from_black_alpha(255)), StrokeKind::Inside);
        outlined_text_font(p, number.center(), Align2::CENTER_CENTER, &n.to_string(), card_font(14.0 * s), Color32::WHITE);
    }
}

const ICON: Color32 = Color32::from_rgb(214, 196, 150);

/// Three cards fanned out.
fn hand_icon(p: &Painter, r: Rect) {
    let (w, h) = (r.width() * 0.42, r.height() * 0.78);
    for (dx, tilt) in [(-0.28f32, -0.35f32), (0.0, 0.0), (0.28, 0.35)] {
        let c = pos2(r.center().x + dx * r.width(), r.center().y + tilt.abs() * 2.0);
        let (sin, cos) = tilt.sin_cos();
        let corner = |x: f32, y: f32| pos2(c.x + x * cos - y * sin, c.y + x * sin + y * cos);
        let pts = vec![corner(-w / 2.0, -h / 2.0), corner(w / 2.0, -h / 2.0), corner(w / 2.0, h / 2.0), corner(-w / 2.0, h / 2.0)];
        p.add(Shape::convex_polygon(pts, ICON, Stroke::new(1.0, Color32::from_black_alpha(255))));
    }
}

/// A stack of cards.
fn deck_icon(p: &Painter, r: Rect) {
    for i in (0..3).rev() {
        let off = i as f32 * r.width() * 0.09;
        let card = Rect::from_min_size(pos2(r.left() + r.width() * 0.2 + off, r.top() + r.height() * 0.08 + off), vec2(r.width() * 0.55, r.height() * 0.72));
        p.rect_filled(card, 1.5, ICON);
        p.rect_stroke(card, 1.5, Stroke::new(1.0, Color32::from_black_alpha(255)), StrokeKind::Inside);
    }
}

pub fn outlined_text(p: &Painter, pos: Pos2, anchor: Align2, text: &str, size: f32, color: Color32) -> Rect {
    outlined_text_font(p, pos, anchor, text, FontId::proportional(size), color)
}

/// Outlined text whose drawn glyphs (not its line box, which has room for accents
/// above and descenders below) are centred on `center`: numbers sit in the middle of
/// a round badge.
pub fn outlined_glyphs_centered(p: &Painter, center: Pos2, text: &str, font: FontId, color: Color32) {
    outlined_glyphs(p, center, Align2::CENTER_CENTER, text, font, color);
}

/// Outlined text placed by its drawn glyphs: `align` says which point of them sits
/// at `pos` (e.g. right-centre for a number right-aligned in a box).
pub fn outlined_glyphs(p: &Painter, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32) {
    let galley = p.layout_no_wrap(text.to_string(), font, color);
    let glyphs = galley.mesh_bounds;
    let origin = align.anchor_size(pos, glyphs.size()).min - glyphs.min.to_vec2();
    let shadow = Color32::from_black_alpha(220);
    for offset in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0), vec2(0.0, 1.5)] {
        p.galley_with_override_text_color(origin + offset, galley.clone(), shadow);
    }
    p.galley(origin, galley, color);
}

/// A laid-out text (maybe several lines) with its top left at `pos`, outlined in black
/// like the rest of the overlay's text.
pub fn outlined_galley(p: &Painter, pos: Pos2, galley: std::sync::Arc<egui::Galley>) {
    let shadow = Color32::from_black_alpha(220);
    for offset in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0), vec2(0.0, 1.5)] {
        p.galley_with_override_text_color(pos + offset, galley.clone(), shadow);
    }
    p.galley(pos, galley, Color32::WHITE);
}

/// A rounded rectangle filled with a gradient: `color_at` gives the colour at each
/// point (a fan of triangles from the middle, round the corners' arcs).
pub fn gradient_rounded_rect(p: &Painter, rect: Rect, radius: f32, color_at: impl Fn(Pos2) -> Color32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    for (c, start) in corners {
        for step in 0..=6 {
            let a = (start + 15.0 * step as f32).to_radians();
            let q = c + vec2(a.cos(), a.sin()) * r;
            mesh.colored_vertex(q, color_at(q));
        }
    }
    let n = mesh.vertices.len() as u32 - 1;
    for i in 1..=n {
        mesh.add_triangle(0, i, if i == n { 1 } else { i + 1 });
    }
    p.add(Shape::mesh(mesh));
}

pub fn outlined_text_font(p: &Painter, pos: Pos2, anchor: Align2, text: &str, font: FontId, color: Color32) -> Rect {
    let shadow = Color32::from_black_alpha(220);
    for offset in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0), vec2(0.0, 1.5)] {
        p.text(pos + offset, anchor, text, font.clone(), shadow);
    }
    p.text(pos, anchor, text, font, color)
}

pub fn v_gradient(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

pub fn h_gradient(p: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

/// A rounded label, placed with its left-top corner at `pos`. Returns its rect.
pub fn chip(p: &Painter, pos: Pos2, text: &str, size: f32, fg: Color32, bg: Color32) -> Rect {
    let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(size), fg);
    let pad = vec2(size * 0.55, size * 0.3);
    let rect = Rect::from_min_size(pos, galley.size() + pad * 2.0);
    p.rect_filled(rect, size * 0.45, bg);
    p.rect_stroke(rect, size * 0.45, Stroke::new(1.0, Color32::from_white_alpha(30)), StrokeKind::Inside);
    p.galley(rect.min + pad, galley, fg);
    rect
}

pub fn chip_size(p: &Painter, text: &str, size: f32) -> eframe::egui::Vec2 {
    p.layout_no_wrap(text.to_string(), FontId::proportional(size), Color32::WHITE).size() + vec2(size * 1.1, size * 0.6)
}

/// "1:05"
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
