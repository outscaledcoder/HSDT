//! The in-game overlay: everything drawn on top of the Hearthstone window.
//!
//! The overlay window is click-through, so nothing here gets mouse events outside
//! edit mode: hovering is worked out from the cursor position the app passes in.

use super::images::Images;
use super::widgets::*;
use crate::cards::{CardDb, class_name};
use crate::settings::{CardTheme, Placement, Settings};
use crate::tracker::{HandCard, Mark, Overlay, Row, SecretGroup, Status, Timers};
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

/// Hearthstone gives each turn 75 seconds.
const TURN_SECONDS: f64 = 75.0;

pub struct Frame<'a> {
    pub view: &'a Overlay,
    pub db: &'a CardDb,
    pub locale: &'a str,
    /// (text, good news, seconds since it was posted)
    pub toast: Option<(&'a str, bool, f32)>,
    pub battery: Option<(u8, bool)>,
    pub edit: bool,
    /// Mouse position in overlay coordinates.
    pub cursor: Option<Pos2>,
    /// Wins and losses with the tracked deck.
    pub record: Option<(u32, u32)>,
}

/// A card under the mouse, to be shown in full next to `near`.
struct Hover {
    card_id: String,
    near: Rect,
    left: bool,
}

pub fn draw(ui: &mut Ui, settings: &mut Settings, images: &Images, f: &Frame) {
    let win = ui.max_rect().size();
    let base = (win.y / 1080.0).clamp(0.5, 3.0);
    let mut hover: Option<Hover> = None;
    let mut related: Option<Related> = None;
    let constructed = !f.view.battlegrounds;
    let style = RowStyle {
        theme: settings.theme,
        show_chance: settings.draw_chances,
        highlight_hand: settings.highlight_in_hand,
        highlight_drawn: settings.highlight_last_drawn,
        highlight_discarded: settings.highlight_discarded,
        rarity_mana: settings.rarity_mana,
        mana_crystal: settings.mana_crystal,
    };
    let framed = settings.theme == CardTheme::Framed;
    // HDT keeps created cards in the main list, marked with a gift, sorted in by cost.
    let merged = |rows: &[Row], created: &[Row]| -> Vec<Row> {
        let mut all: Vec<Row> = rows.iter().chain(created).cloned().collect();
        all.sort_by(|a, b| (a.unknown, a.cost, &a.name).cmp(&(b.unknown, b.cost, &b.name)));
        all
    };

    if settings.player_deck.show && (constructed || f.edit) {
        let v = &f.view.player;
        let player_rows = if framed { merged(&v.rows, &v.created_rows) } else { v.rows.clone() };
        let record = f.record.filter(|(w, l)| settings.deck_record && w + l > 0).map(|(w, l)| format!("{w}–{l}"));
        let with_record = |text: &str| match &record {
            Some(r) if text.is_empty() => r.clone(),
            Some(r) => format!("{text} · {r}"),
            None => text.to_string(),
        };
        let subtitle = with_record(&v.subtitle);
        let title = if settings.deck_title { v.title.as_str() } else { "" };
        let created: &[Row] = if framed { &[] } else { &v.created_rows };
        let mut sections = vec![
            (Some("On top"), v.top_rows.as_slice()),
            (None, player_rows.as_slice()),
            (Some("On bottom"), v.bottom_rows.as_slice()),
            (Some("Created"), created),
        ];
        sections.extend(v.sideboards.iter().map(|(label, rows)| (Some(label.as_str()), rows.as_slice())));
        let panel = Panel {
            key: "player",
            label: "Your deck",
            title,
            subtitle: &subtitle,
            counts: v.counts,
            sections: &sections,
            warning: v.warning.as_deref(),
            hand: None,
            images_left: true,
            max_height: settings.player_deck_height,
            animate: settings.card_animations,
            chances: v.counts.filter(|_| settings.draw_chance_box).map(|(_, deck)| ChanceBox::Player { deck }),
        };
        hover = hover.or(deck_panel(ui, images, f, &style, &mut settings.player_deck, &panel, win));
    }

    if settings.opponent_deck.show && (constructed && f.view.active || f.edit) {
        let o = &f.view.opponent;
        let opponent_rows = if framed { merged(&o.rows, &o.created_rows) } else { o.rows.clone() };
        let created: &[Row] = if framed { &[] } else { &o.created_rows };
        let sections = [
            (None, opponent_rows.as_slice()),
            (Some("Created"), created),
            (Some("Known to be in their deck"), o.known_in_deck.as_slice()),
        ];
        let in_panel = settings.opponent_hand && !settings.opponent_hand_on_cards;
        let hand = (in_panel && !f.view.opponent_hand.is_empty()).then_some(f.view.opponent_hand.as_slice());
        let opp_style = RowStyle { show_chance: false, highlight_hand: false, highlight_drawn: false, highlight_discarded: false, ..style };
        let v = &f.view.opponent;
        let panel = Panel {
            key: "opponent",
            label: "Opponent",
            // HDT shows no title over the opponent's list.
            title: if framed { "" } else { &v.title },
            subtitle: &v.subtitle,
            counts: v.counts,
            sections: &sections,
            warning: f.view.opponent.warning.as_deref(),
            hand,
            images_left: false,
            max_height: settings.opponent_deck_height,
            animate: settings.card_animations,
            chances: v.counts.filter(|_| settings.opponent_draw_chance_box).map(|(hand, deck)| ChanceBox::Opponent {
                deck,
                hand,
                coin: f.view.opponent_hand.iter().any(|c| c.marks.contains(&Mark::Coin)),
            }),
        };
        hover = hover.or(deck_panel(ui, images, f, &opp_style, &mut settings.opponent_deck, &panel, win));
    }

    let on_cards = settings.opponent_hand && settings.opponent_hand_on_cards;
    if on_cards && f.view.in_game && f.view.play_started && !f.view.battlegrounds && !f.edit {
        hover = hover.or(hand_marks(ui, f, images, &f.view.opponent_hand, &settings.opponent_deck, win));
    }

    if settings.secrets.show && (!f.view.secrets.is_empty() || f.edit) {
        let remove = settings.remove_eliminated_secrets;
        hover = hover.or(secrets_panel(ui, f, &mut settings.secrets, remove, win, base));
    }

    if settings.timers.show && (f.view.timers.is_some() || f.edit) {
        timers_panel(ui, f, &mut settings.timers, settings.timer_alert_seconds, win, base);
    }

    if f.view.in_game || f.edit {
        let shown = Shown {
            attack: settings.show_attack,
            fatigue: settings.show_fatigue,
            max: settings.show_max_resources,
            effects: settings.show_active_effects,
        };
        if settings.player_counters.show {
            let (card, cards) = status_row(ui, f, "player_counters", "Your counters", &mut settings.player_counters, &f.view.player_status, shown, images, win, base);
            hover = hover.or(card);
            related = related.or(cards);
        }
        if settings.opponent_counters.show {
            let (card, cards) = status_row(ui, f, "opponent_counters", "Opponent counters", &mut settings.opponent_counters, &f.view.opponent_status, shown, images, win, base);
            hover = hover.or(card);
            related = related.or(cards);
        }
    }

    if settings.battlegrounds.show && (f.view.battlegrounds && f.view.in_game || f.edit) {
        battlegrounds_panel(ui, f, &mut settings.battlegrounds, win, base);
    }

    if settings.battery.show {
        if let Some((percent, on_battery)) = f.battery.or(f.edit.then_some((100, false))) {
            let p = painter(ui, settings.battery.opacity);
            let s = scale_of(&settings.battery, base);
            let text = format!("🔋 {percent}%");
            let size = chip_size(&p, &text, 12.0 * s);
            let rect = place(ui, "battery", "Battery", &mut settings.battery, win, size, f.edit);
            let color = if on_battery && percent <= 20 { ERROR } else { Color32::WHITE };
            chip(&painter(ui, settings.battery.opacity), rect.min, &text, 12.0 * s, color, Color32::from_black_alpha(190));
        }
    }

    if let Some((text, good, age)) = f.toast {
        toast(ui, text, good, age, win, base);
    }

    match hover.filter(|_| settings.card_images) {
        Some(h) => card_image(ui, images, f, &h, win, base),
        None => pop_reset(ui, "card"),
    }
    match related.filter(|_| !f.edit) {
        Some(r) => related_panel(ui, images, f, &r, win, base),
        None => pop_reset(ui, "related"),
    }

    if f.edit {
        edit_banner(ui, win, base);
    }
}

fn scale_of(p: &Placement, base: f32) -> f32 {
    (p.scale * base).clamp(0.3, 4.0)
}

fn painter(ui: &Ui, opacity: f32) -> Painter {
    let mut p = ui.painter().clone();
    p.multiply_opacity(opacity.clamp(0.05, 1.0));
    p
}

/// Where an element goes; in edit mode it can be dragged, and gets an outline.
fn place(ui: &mut Ui, key: &str, label: &str, placement: &mut Placement, win: Vec2, size: Vec2, edit: bool) -> Rect {
    let mut rect = Rect::from_min_size(placement.top_left(win, size), size);
    if edit {
        let resp = ui.interact(rect, ui.scope_id().with(("overlay-element", key)), Sense::drag());
        if resp.dragged() {
            rect = rect.translate(resp.drag_delta());
            placement.set_top_left(rect.min, win, size);
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        let p = ui.painter();
        p.rect_filled(rect.expand(3.0), 4.0, Color32::from_rgba_unmultiplied(90, 170, 255, 25));
        p.rect_stroke(rect.expand(3.0), 4.0, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
        outlined_text(p, rect.left_top() + vec2(0.0, -6.0), Align2::LEFT_BOTTOM, label, 13.0, ACCENT);
    }
    rect
}

struct Panel<'a> {
    key: &'a str,
    label: &'a str,
    title: &'a str,
    subtitle: &'a str,
    /// Cards in hand and in the deck.
    counts: Option<(usize, usize)>,
    sections: &'a [(Option<&'a str>, &'a [Row])],
    warning: Option<&'a str>,
    hand: Option<&'a [HandCard]>,
    images_left: bool,
    /// The most of the window's height the list may take (HDT: 88% for yours, 72%
    /// for the opponent's); longer lists shrink their rows.
    max_height: f32,
    /// HDT's card animations: new rows grow in, changed counts flash.
    animate: bool,
    /// HDT's draw-chance box, under the counter box (Framed lists, in a game).
    chances: Option<ChanceBox>,
}

/// HDT's draw-chance box under a list.
#[derive(Clone, Copy)]
enum ChanceBox {
    /// Your deck: the chance the next draw is a given card with 1 or 2 copies left.
    Player { deck: usize },
    /// Theirs: the same, and the chance they hold a given 1- or 2-copy card next turn.
    Opponent { deck: usize, hand: usize, coin: bool },
}

/// HDT's chance that `draw` cards from `deck` include one of `copies` copies.
fn draw_probability(copies: usize, deck: usize, draw: usize) -> f64 {
    let choose = |n: f64, k: usize| (1..=k).fold(1.0, |acc, i| acc * (n - (k - i) as f64) / i as f64);
    1.0 - choose(deck as f64 - copies as f64, draw) / choose(deck as f64, draw)
}

/// A percentage as HDT prints it: rounded to one decimal, without a trailing ".0".
fn percent(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 { format!("{r:.0}%") } else { format!("{r:.1}%") }
}

/// The box's numbers, row by row (1 copy, 2 copies), as HDT works them out.
fn chance_texts(chances: ChanceBox) -> Vec<[String; 2]> {
    let draws = |deck: usize| {
        if deck == 0 {
            return ["0%".to_string(), "0%".to_string()];
        }
        let two = if deck == 1 { 100.0 } else { 200.0 / deck as f64 };
        [percent(100.0 / deck as f64), percent(two)]
    };
    match chances {
        ChanceBox::Player { deck } => vec![draws(deck)],
        ChanceBox::Opponent { deck, hand, coin } => {
            if deck == 0 {
                let held = if hand == 0 { "0%" } else { "100%" };
                return vec![draws(0), [held.to_string(), held.to_string()]];
            }
            let cards = hand.saturating_sub(usize::from(coin));
            let held = |copies| percent(100.0 * draw_probability(copies, deck + cards, cards + 1));
            vec![draws(deck), [held(1), held(2)]]
        }
    }
}

/// Draws HDT's chance box (from its install when it's there) at `rect`.
fn chance_box(p: &Painter, images: &Images, rect: Rect, chances: ChanceBox) {
    let (picture, height) = match chances {
        ChanceBox::Player { .. } => ("Overlay/default/player-chance-frame.png", 40.0),
        ChanceBox::Opponent { .. } => ("Overlay/default/opponent-chance-frame.png", 71.0),
    };
    match images.hdt(picture) {
        Some(t) => {
            p.image(t, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.rect_filled(rect, 0.0, BAR_BG);
        }
    }
    let (kx, ky) = (rect.width() / 218.0, rect.height() / height);
    for (row, texts) in chance_texts(chances).iter().enumerate() {
        for (text, right) in texts.iter().zip([124.0, 202.0]) {
            let at = pos2(rect.left() + right * kx, rect.top() + (8.0 + 31.0 * row as f32) * ky);
            outlined_text_font(p, at, Align2::RIGHT_TOP, text, card_font(16.0 * ky), Color32::WHITE);
        }
    }
}

/// One row's animation state, kept between frames.
#[derive(Clone)]
struct RowAnim {
    /// The row as last shown, to keep drawing it while it fades out.
    row: Row,
    /// Where it was: its section and place in it.
    section: usize,
    index: usize,
    /// When it appeared (it grows in over 0.5 s and fades in over 1 s).
    born: f64,
    /// When its count last changed (HDT's highlight flashes over 1 s).
    flash: f64,
    /// When it left the list (it flashes first if it still had copies, then fades out
    /// over 0.7 s and shrinks away over the last 0.3 s).
    gone: Option<f64>,
}

/// A row to draw, with how far it has grown in (0..1), how opaque it is and how
/// bright HDT's highlight over it is.
type ShownRow<'a> = (std::borrow::Cow<'a, Row>, f32, f32, f32);

/// HDT's list animations: the sections' rows, plus those that just left (fading out
/// where they were). A whole new list (the start of a game) appears and goes at
/// once, as in HDT.
fn row_animations<'a>(ui: &Ui, key: &str, sections: &[(Option<&'a str>, &'a [Row])], on: bool) -> Vec<(Option<&'a str>, Vec<ShownRow<'a>>)> {
    use std::borrow::Cow;
    use std::collections::HashMap;
    const FLASH: f64 = 1.0;
    const FADE: f64 = 0.7;
    let now = ui.input(|i| i.time);
    let id = egui::Id::unique(("row-anims", key));
    let old: HashMap<String, RowAnim> = ui.ctx().data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let row_key = |s: usize, r: &Row| format!("{s}|{}|{}|{}", r.card_id, r.name, r.created);
    let current: Vec<String> = sections.iter().enumerate().flat_map(|(s, (_, rows))| rows.iter().map(move |r| row_key(s, r))).collect();
    let newcomers = current.iter().filter(|k| !old.contains_key(*k)).count();
    let leavers = old.iter().filter(|(k, a)| a.gone.is_none() && !current.contains(k)).count();
    let reset = old.is_empty() || newcomers > 4 || leavers > 4;
    let flash_at = |since: f64| -> f32 {
        let t = since as f32;
        if t < 0.5 { t / 0.5 } else if t < 1.0 { (1.0 - t) / 0.5 } else { 0.0 }
    };

    let mut next: HashMap<String, RowAnim> = HashMap::new();
    let mut out: Vec<(Option<&'a str>, Vec<ShownRow<'a>>)> = Vec::new();
    let mut moving = false;
    for (s, (label, rows)) in sections.iter().enumerate() {
        let mut shown: Vec<ShownRow<'a>> = Vec::with_capacity(rows.len());
        for (i, r) in rows.iter().enumerate() {
            let k = row_key(s, r);
            let a = match old.get(&k).filter(|a| a.gone.is_none()) {
                Some(p) => RowAnim { flash: if p.row.count != r.count { now } else { p.flash }, ..p.clone() },
                None => RowAnim { row: r.clone(), section: s, index: i, born: if reset { f64::MIN } else { now }, flash: f64::MIN, gone: None },
            };
            let (age, since) = (now - a.born, now - a.flash);
            moving |= on && (age < 1.0 || since < FLASH);
            shown.push(if on {
                (Cow::Borrowed(r), (age / 0.5).clamp(0.0, 1.0) as f32, age.clamp(0.0, 1.0) as f32, flash_at(since))
            } else {
                (Cow::Borrowed(r), 1.0, 1.0, 0.0)
            });
            next.insert(k, RowAnim { row: r.clone(), section: s, index: i, ..a });
        }
        // Rows that left: shown where they were until they've faded out.
        if on && !reset {
            let mut leaving: Vec<(&String, &RowAnim)> = old.iter().filter(|(k, a)| a.section == s && !next.contains_key(*k)).collect();
            leaving.sort_by_key(|(_, a)| a.index);
            for (k, a) in leaving {
                let gone = a.gone.unwrap_or(now);
                let lead = if a.row.count > 0 { FLASH } else { 0.0 };
                let t = now - gone - lead;
                if t >= FADE {
                    continue;
                }
                moving = true;
                let (grow, opacity, flash) = if t < 0.0 {
                    (1.0, 1.0, flash_at(now - gone))
                } else {
                    let shrink = if t < 0.4 { 1.0 } else { 1.0 - (t - 0.4) / 0.3 };
                    (shrink as f32, (1.0 - t / FADE) as f32, 0.0)
                };
                shown.insert(a.index.min(shown.len()), (Cow::Owned(a.row.clone()), grow, opacity, flash));
                next.insert(k.clone(), RowAnim { gone: Some(gone), ..a.clone() });
            }
        }
        out.push((*label, shown));
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, next));
    if moving {
        ui.ctx().request_repaint();
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn deck_panel(
    ui: &mut Ui,
    images: &Images,
    f: &Frame,
    style: &RowStyle,
    placement: &mut Placement,
    panel: &Panel,
    win: Vec2,
) -> Option<Hover> {
    let framed = style.theme == CardTheme::Framed;
    // Framed bars sit flush like HDT's: their black edges make the line between them.
    let gap_unit = if framed { 0.0 } else { 2.0 };
    // Sized like HDT's lists: bars 217 wide and 34 apart at 100%, whatever the
    // window's size (a long list still shrinks to fit, below).
    let scale = placement.scale.clamp(0.3, 3.0);
    let s = scale * BAR_PITCH / (ROW_H + gap_unit);
    let pad = 7.0 * s;
    // Framed: HDT's stack. The bars on their own (no table around them), the deck's
    // name above them when it's shown, and HDT's counter box (218 x 40) 2 below.
    let edge = if framed { 0.0 } else { pad };
    let w = BAR_W * scale + 2.0 * edge;
    let header = match (framed, panel.title.is_empty()) {
        (true, true) => 0.0,
        (true, false) => 24.0 * scale,
        (false, true) => 22.0 * s,
        (false, false) => 40.0 * s,
    };
    // HDT's boxes under the list, each with 2 above and below: the counter box (40
    // tall), then the draw chances (40 for yours, 71 for theirs).
    let chances = panel.chances.filter(|_| framed && panel.counts.is_some());
    let chances_h = match chances {
        Some(ChanceBox::Player { .. }) => 44.0 * scale,
        Some(ChanceBox::Opponent { .. }) => 75.0 * scale,
        None => 0.0,
    };
    let footer = if framed && panel.counts.is_some() { 44.0 * scale + chances_h } else { 0.0 };
    let label_h = 17.0 * s;
    let chip_w = 25.0 * s;
    let chip_h = 30.0 * s;
    let per_line = (((w - 2.0 * pad) / (chip_w + 3.0 * s)).floor() as usize).max(1);
    let hand_h = panel.hand.map_or(0.0, |h| (h.len().div_ceil(per_line)) as f32 * (chip_h + 3.0 * s) + 4.0 * s);
    // The rows to draw, with HDT's animations (rows that just left still fade out).
    // The main list always shows; the labelled extras only when they have cards.
    let sections: Vec<_> = row_animations(ui, panel.key, panel.sections, panel.animate && !f.edit)
        .into_iter()
        .filter(|(label, rows)| label.is_none() || !rows.is_empty())
        .collect();
    let n_rows: usize = sections.iter().map(|(_, rows)| rows.len()).sum();
    let n_labels = sections.iter().filter(|(l, _)| l.is_some()).count();
    let p = painter(ui, placement.opacity);
    let warning = panel
        .warning
        .map(|t| p.layout(t.to_string(), FontId::proportional(11.5 * s), WARN, w - 2.0 * pad));
    let warn_h = warning.as_ref().map_or(0.0, |g| g.size().y + 4.0 * s);

    // Space above the first bar and below the last.
    let pad_v = if framed { 0.0 } else { pad };
    let grown: f32 = sections.iter().flat_map(|(_, rows)| rows.iter().map(|r| r.1)).sum();

    // Shrink the rows to fit if the list is long: within the window, and within the
    // share of its height the list may take.
    let fixed = 2.0 * pad_v + header + hand_h + n_labels as f32 * label_h + warn_h + footer;
    let row_full = (ROW_H + gap_unit) * s;
    let avail = (win.y - placement.y * win.y - 4.0).min(win.y * panel.max_height);
    let fit = if n_rows == 0 { 1.0 } else { ((avail - fixed) / (grown.max(1.0) * row_full)).clamp(0.55, 1.0) };
    let row_h = ROW_H * s * fit;
    let gap = gap_unit * s * fit;
    let size = vec2(w, fixed + grown * (row_h + gap));

    let rect = place(ui, panel.key, panel.label, placement, win, size, f.edit);
    let p = painter(ui, placement.opacity);
    let mut y;
    if framed {
        // HDT's deck title: centred, in its font, straight on the game.
        y = rect.top();
        if header > 0.0 {
            let full = p.layout_no_wrap(panel.title.to_string(), card_font(16.0 * scale), Color32::WHITE).size().x;
            let room = 200.0 * scale;
            let size = if full > room { (16.0 * scale * room / full).max(11.0 * scale) } else { 16.0 * scale };
            let at = pos2(rect.center().x, y + header / 2.0);
            outlined_text_font(&p, at, Align2::CENTER_CENTER, panel.title, card_font(size), Color32::WHITE);
            y += header;
        }
    } else {
        p.rect_filled(rect, 8.0 * s, PANEL_BG);
        p.rect_stroke(rect, 8.0 * s, Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
        y = rect.top() + pad;
        let text_clip = p.with_clip_rect(Rect::from_min_max(rect.min, pos2(rect.right() - pad, rect.bottom())));
        if !panel.title.is_empty() {
            text_clip.text(pos2(rect.left() + pad, y), Align2::LEFT_TOP, panel.title, FontId::proportional(15.5 * s), Color32::WHITE);
            y += 20.0 * s;
        }
        text_clip.text(pos2(rect.left() + pad, y), Align2::LEFT_TOP, panel.subtitle, FontId::proportional(11.5 * s), MUTED);
        y = rect.top() + pad + header;
    }

    let mut hover = None;
    if let Some(hand) = panel.hand {
        let mut hovered_chip = None;
        for (i, card) in hand.iter().enumerate() {
            let col = (i % per_line) as f32;
            let line = (i / per_line) as f32;
            let r = Rect::from_min_size(
                pos2(rect.left() + pad + col * (chip_w + 3.0 * s), y + line * (chip_h + 3.0 * s)),
                vec2(chip_w, chip_h),
            );
            hand_chip(&p, r, card, s);
            if f.cursor.is_some_and(|c| r.contains(c)) {
                hovered_chip = Some((r, card));
            }
        }
        y += hand_h;
        if let Some((r, card)) = hovered_chip {
            hand_tooltip(ui, f, r, card, s);
            if let Some(id) = &card.card_id {
                hover = Some(Hover { card_id: id.clone(), near: rect, left: panel.images_left });
            }
        }
    }

    for (label, rows) in &sections {
        if let Some(label) = label {
            if framed {
                // Like HDT's deck lenses: a label in its font over the cards.
                outlined_text_font(&p, pos2(rect.center().x, y + label_h * 0.5), Align2::CENTER_CENTER, label, card_font(13.0 * scale), Color32::WHITE);
            } else {
                p.text(pos2(rect.left() + pad, y + label_h * 0.5), Align2::LEFT_CENTER, *label, FontId::proportional(11.0 * s), MUTED);
            }
            y += label_h;
        }
        for (row, grow, opacity, flash) in rows {
            let (row, grow, opacity, flash) = (row.as_ref(), *grow, *opacity, *flash);
            let r = Rect::from_min_size(pos2(rect.left() + edge, y), vec2(w - 2.0 * edge, row_h * grow));
            y += (row_h + gap) * grow;
            if grow <= 0.0 {
                continue;
            }
            let hovered = f.cursor.is_some_and(|c| r.contains(c));
            let mut rp = p.clone();
            rp.multiply_opacity(opacity);
            card_row(&rp, images, r, row, style, hovered);
            if flash > 0.0 {
                match images.hdt("Bars/dark/highlight.png") {
                    Some(t) => {
                        rp.image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(flash));
                    }
                    None => {
                        rp.rect_filled(r, 0.0, Color32::from_white_alpha((90.0 * flash) as u8));
                    }
                }
            }
            if hovered && !row.card_id.is_empty() {
                hover = Some(Hover { card_id: row.card_id.clone(), near: rect, left: panel.images_left });
            }
        }
    }
    if let Some((hand, deck)) = panel.counts.filter(|_| framed) {
        let frame = Rect::from_min_size(pos2(rect.left(), y + 2.0 * scale), vec2(218.0, 40.0) * scale);
        counts_bar(&p, images, frame, hand, deck, scale * BAR_PITCH / ROW_H);
        if let Some(c) = chances {
            let height = if matches!(c, ChanceBox::Player { .. }) { 40.0 } else { 71.0 };
            chance_box(&p, images, Rect::from_min_size(pos2(rect.left(), y + 46.0 * scale), vec2(218.0, height) * scale), c);
        }
        y += footer;
    }
    if let Some(g) = warning {
        p.galley(pos2(rect.left() + pad, y + 2.0 * s), g, WARN);
    }
    hover
}

/// Where to mark the opponent's card `i` of `n` (left to right) at the top of the
/// board: the middle of its visible part. Measured in games at 1440p (sizes here are
/// fractions of the window's height, as Hearthstone scales with it): the hand is
/// centred, cards are 0.0972 wide and at most 0.098 apart, and the whole hand spans at
/// most 0.285 (so from five cards on they overlap, each covering the right part of the
/// one before). The marks follow an arc along the bottom of the cards, lowest just
/// left of the middle (fitted on a 1024 x 768 frame, the 4:3 middle of the window).
fn hand_mark_pos(n: usize, i: usize, win: Vec2) -> Pos2 {
    const CARD_W: f32 = 0.0972;
    let h = win.y;
    let spacing = if n < 2 { 0.0 } else { (0.285 / (n - 1) as f32).min(0.098) };
    let centre = win.x / 2.0 + (spacing * (i as f32 - (n as f32 - 1.0) / 2.0)) * h;
    let visible = if i + 1 < n { spacing.min(CARD_W) } else { CARD_W };
    let x = centre - (CARD_W - visible) / 2.0 * h;
    let frame_w = h * 4.0 / 3.0;
    let fx = (x - win.x / 2.0) / frame_w * 1024.0 + 512.0;
    let y = 48.2 - 0.002028 * (fx - 502.7).powi(2);
    pos2(x, y / 768.0 * h)
}

/// HDT's card markers on the opponent's hand: a round stone badge with the turn the
/// card arrived and an icon for its mark, and under it a square of art from the card
/// itself if it's known, or else from the card that created it, so you can see what
/// kind of card it is. Hovering one shows that card in full and explains the mark.
/// Like HDT's, they're a fixed size (36 points at 100%) whatever the window's size.
fn hand_marks(ui: &Ui, f: &Frame, images: &Images, hand: &[HandCard], placement: &Placement, win: Vec2) -> Option<Hover> {
    let p = painter(ui, placement.opacity);
    let k = placement.scale.clamp(0.3, 3.0);
    let n = hand.len().min(10);
    let mut hovered = None;
    for (i, card) in hand.iter().take(n).enumerate() {
        let at = hand_mark_pos(n, i, win);
        // Mostly below the point, so it sits on the card rather than off screen.
        let top_left = pos2(at.x - 18.0 * k, (at.y - 34.0 * k / 3.0).max(5.0));
        let r = hand_marker(&p, images, top_left, card, k);
        if f.cursor.is_some_and(|c| r.contains(c)) {
            hovered = Some((r, card));
        }
    }
    let (r, card) = hovered?;
    hand_tooltip(ui, f, r, card, k * 1.1);
    card.source.as_ref().map(|id| Hover { card_id: id.clone(), near: r, left: false })
}

/// The mark whose icon a hand card's marker shows. As in HDT: a card that's known
/// shows only that it came back (its picture says the rest); otherwise the most
/// telling of its marks. Taken cards have no icon in HDT.
fn main_mark(card: &HandCard) -> Option<&Mark> {
    if card.card_id.is_some() {
        return card.marks.iter().find(|m| **m == Mark::Returned);
    }
    let rank = |m: &Mark| match m {
        Mark::Coin => 0,
        Mark::Returned => 1,
        Mark::Forged => 2,
        Mark::Created(_) => 3,
        Mark::DrawnBy(_) => 4,
        Mark::Mulligan => 5,
        Mark::Kept => 6,
        Mark::Stolen => 7,
    };
    card.marks.iter().filter(|m| **m != Mark::Stolen).min_by_key(|m| rank(m))
}

/// HDT's picture for a mark, as named inside its program.
fn mark_picture(mark: &Mark) -> Option<&'static str> {
    Some(match mark {
        Mark::Coin => "images/card-icon-coin.png",
        Mark::Returned => "images/card-icon-returned.png",
        Mark::Mulligan => "images/card-icon-mulligan.png",
        Mark::Created(_) => "images/card-icon-created.png",
        Mark::DrawnBy(_) => "images/card-icon-drawn.png",
        Mark::Kept => "images/card-icon-keep.png",
        Mark::Forged => "images/card-icon-forged.png",
        Mark::Stolen => return None,
    })
}

/// One marker with its top left at `at`, `k` times HDT's size, laid out as HDT's is:
/// a 36-point box with the 32-point badge in it and the turn on top; the mark's icon
/// at (20, 20); or, when there's a card to picture, a 24-point square of its art (in
/// a 2-point dark frame) under the box at (6, 34), with the icon over its corner.
/// Uses HDT's own pictures when it's installed. Returns the area it covers.
fn hand_marker(p: &Painter, images: &Images, at: Pos2, card: &HandCard, k: f32) -> Rect {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let grid = |x: f32, y: f32, size: f32| Rect::from_min_size(at + vec2(x, y) * k, vec2(size, size) * k);
    let badge = grid(0.0, 0.0, 36.0);
    match images.hdt_embedded("images/card-marker.png") {
        Some(t) => {
            p.image(t, grid(2.0, 2.0, 32.0), whole, Color32::WHITE);
        }
        None => hero_power_back(p, badge.center(), 16.0 * k, k),
    }
    // HDT's text block: 32 tall from y=2, the text at its top.
    outlined_text_font(p, pos2(badge.center().x, at.y + 2.0 * k), Align2::CENTER_TOP, &card.turn.to_string(), card_font(18.0 * k), Color32::WHITE);

    let icon = |r: Rect, m: &Mark| match mark_picture(m).and_then(|name| images.hdt_embedded(name)) {
        Some(t) => {
            p.image(t, r, whole, Color32::WHITE);
        }
        None => mark_icon(p, r, m),
    };
    let mark = main_mark(card);
    let picture = card.source.as_ref().and_then(|id| images.tile(id));
    let mut area = badge;
    if let Some(texture) = picture {
        let frame = grid(6.0, 34.0, 24.0);
        // HDT crops a 59 x 59 square from the art strip, from x = 126.
        let uv = Rect::from_min_max(pos2(126.0 / 256.0, 0.0), pos2(185.0 / 256.0, 1.0));
        p.image(texture, grid(8.0, 36.0, 20.0), uv, Color32::WHITE);
        p.rect_stroke(frame, 3.0 * k, Stroke::new(2.0 * k, Color32::from_rgb(0x14, 0x16, 0x17)), StrokeKind::Inside);
        if let Some(m) = mark {
            icon(grid(0.0, 28.0, 16.0), m);
        }
        area = area.union(frame);
    } else if let Some(m) = mark {
        icon(grid(20.0, 20.0, 16.0), m);
    }
    area
}

/// The back of a used hero power, radius `r`: a dark stone disc with the Hearthstone
/// swirl raised on it, in a worn brown rim.
fn hero_power_back(p: &Painter, c: Pos2, r: f32, k: f32) {
    p.circle_filled(c + vec2(0.0, 1.5 * k), r, Color32::from_black_alpha(150));
    // The rim: brown, catching the light along its top.
    p.circle_filled(c, r, Color32::from_rgb(62, 49, 42));
    p.add(egui::Shape::line(
        (0..=16).map(|i| (200.0 + 140.0 * i as f32 / 16.0).to_radians()).map(|a| c + vec2(a.cos(), a.sin()) * (r - 1.2 * k)).collect(),
        Stroke::new(1.4 * k, Color32::from_rgb(122, 98, 76)),
    ));
    p.circle_stroke(c, r, Stroke::new(1.0 * k, Color32::from_rgb(28, 22, 20)));
    // The stone face: dark grey, a little lighter towards the top.
    let face = r * 0.8;
    for step in 0..6 {
        let t = step as f32 / 5.0;
        let shade = Color32::from_rgb(52, 49, 52).lerp_to_gamma(Color32::from_rgb(78, 74, 77), t);
        p.circle_filled(c - vec2(0.0, 1.2 * k * t), face * (1.0 - 0.35 * t), shade);
    }
    p.circle_stroke(c, face, Stroke::new(1.2 * k, Color32::from_rgb(30, 27, 29)));
    // The swirl: a spiral of about a turn and a quarter from the middle, raised (a
    // dark edge below it and a light one on top).
    let spiral: Vec<Pos2> = (0..=36)
        .map(|i| i as f32 / 36.0)
        .map(|t| {
            let a = std::f32::consts::PI * (0.35 + 2.6 * t);
            c + vec2(a.cos(), -a.sin()) * face * (0.12 + 0.76 * t)
        })
        .collect();
    let shadow: Vec<Pos2> = spiral.iter().map(|q| *q + vec2(0.6, 1.0) * k).collect();
    p.add(egui::Shape::line(shadow, Stroke::new(3.4 * k, Color32::from_rgb(18, 16, 18))));
    p.add(egui::Shape::line(spiral.clone(), Stroke::new(2.8 * k, Color32::from_rgb(132, 126, 129))));
    let top: Vec<Pos2> = spiral.iter().map(|q| *q - vec2(0.4, 0.6) * k).collect();
    p.add(egui::Shape::line(top, Stroke::new(0.9 * k, Color32::from_rgb(176, 170, 172))));
}

/// The small icon for a mark, in the spirit of HDT's: a coin, a gift for a created
/// card, a U-turn arrow for a returned one, M for a mulligan, K for kept, S for stolen.
fn mark_icon(p: &Painter, r: Rect, mark: &Mark) {
    let c = r.center();
    let u = r.width() / 16.0;
    let letter = |text: &str, color: Color32| {
        outlined_text_font(p, c, Align2::CENTER_CENTER, text, card_font(15.0 * u), color);
    };
    match mark {
        Mark::Coin => {
            p.circle_filled(c, 7.0 * u, Color32::from_rgb(214, 160, 48));
            p.circle_stroke(c, 7.0 * u, Stroke::new(1.0 * u, Color32::from_rgb(120, 80, 20)));
            p.circle_filled(c, 3.6 * u, Color32::from_rgb(170, 215, 245));
            p.circle_filled(c - vec2(1.2, 1.2) * u, 1.3 * u, Color32::WHITE);
        }
        Mark::Created(_) => {
            let purple = Color32::from_rgb(150, 110, 220);
            let body = Rect::from_min_max(pos2(r.left() + 2.5 * u, c.y - 1.0 * u), pos2(r.right() - 2.5 * u, r.bottom() - 1.5 * u));
            let lid = Rect::from_min_max(pos2(r.left() + 1.5 * u, c.y - 4.0 * u), pos2(r.right() - 1.5 * u, c.y - 0.5 * u));
            p.rect_filled(body, 1.0 * u, purple);
            p.rect_filled(lid, 1.0 * u, purple.lerp_to_gamma(Color32::WHITE, 0.2));
            p.rect_stroke(body.union(lid), 1.0 * u, Stroke::new(0.8 * u, Color32::from_rgb(50, 30, 90)), StrokeKind::Outside);
            p.line_segment([pos2(c.x, lid.top()), pos2(c.x, body.bottom())], Stroke::new(1.6 * u, Color32::from_rgb(230, 215, 255)));
            p.circle_filled(pos2(c.x - 2.2 * u, lid.top() - 1.4 * u), 1.8 * u, purple);
            p.circle_filled(pos2(c.x + 2.2 * u, lid.top() - 1.4 * u), 1.8 * u, purple);
        }
        Mark::Returned => {
            let blue = Color32::from_rgb(70, 160, 255);
            let stroke = Stroke::new(2.4 * u, blue);
            // A U: down the left, round the bottom, up the right to an arrowhead.
            let (left, right, top) = (c.x - 4.0 * u, c.x + 4.0 * u, c.y - 3.0 * u);
            let bend = c.y + 1.0 * u;
            let arc: Vec<Pos2> = (0..=10)
                .map(|i| std::f32::consts::PI * (1.0 - i as f32 / 10.0))
                .map(|a| pos2(c.x + 4.0 * u * a.cos(), bend + 4.0 * u * a.sin()))
                .collect();
            p.line_segment([pos2(left, top), pos2(left, bend)], stroke);
            p.add(egui::Shape::line(arc, stroke));
            p.line_segment([pos2(right, bend), pos2(right, top + 1.0 * u)], stroke);
            let head = vec![pos2(right - 3.4 * u, top + 2.0 * u), pos2(right + 3.4 * u, top + 2.0 * u), pos2(right, top - 3.0 * u)];
            p.add(egui::Shape::convex_polygon(head, blue, Stroke::NONE));
        }
        Mark::Mulligan => letter("M", Color32::from_rgb(232, 70, 50)),
        Mark::Kept => letter("K", Color32::from_rgb(60, 190, 70)),
        Mark::Stolen => letter("S", Color32::from_rgb(245, 160, 40)),
        Mark::DrawnBy(_) => letter("D", Color32::from_rgb(120, 200, 255)),
        Mark::Forged => letter("F", Color32::from_rgb(255, 150, 60)),
    }
}

fn hand_chip(p: &Painter, r: Rect, card: &HandCard, s: f32) {
    let coin = card.marks.contains(&Mark::Coin);
    let created = card.marks.iter().any(|m| matches!(m, Mark::Created(_)));
    let bg = if coin {
        Color32::from_rgb(120, 95, 20)
    } else if created {
        Color32::from_rgb(85, 50, 120)
    } else if card.card_id.is_some() {
        Color32::from_rgb(25, 95, 100)
    } else {
        ROW_BG
    };
    p.rect_filled(r, 4.0 * s, bg);
    p.rect_stroke(r, 4.0 * s, Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
    let top = if coin { "C".to_string() } else { card.turn.to_string() };
    p.text(pos2(r.center().x, r.top() + r.height() * 0.36), Align2::CENTER_CENTER, top, FontId::proportional(13.0 * s), Color32::WHITE);
    let letters: String = card
        .marks
        .iter()
        .filter_map(|m| match m {
            Mark::Mulligan => Some('M'),
            Mark::Returned => Some('R'),
            Mark::Created(_) => Some('+'),
            Mark::Stolen => Some('S'),
            Mark::Kept => Some('K'),
            Mark::DrawnBy(_) => Some('D'),
            Mark::Forged => Some('F'),
            Mark::Coin => None,
        })
        .collect();
    if !letters.is_empty() {
        p.text(pos2(r.center().x, r.bottom() - 7.0 * s), Align2::CENTER_CENTER, letters, FontId::proportional(9.5 * s), GOLD);
    }
}

fn hand_tooltip(ui: &Ui, f: &Frame, chip: Rect, card: &HandCard, s: f32) {
    let mut lines = Vec::new();
    if card.marks.contains(&Mark::Coin) {
        lines.push("The Coin".to_string());
    } else if card.turn == 0 {
        lines.push("In their hand from the start".to_string());
    } else {
        lines.push(format!("Arrived on their turn {}", card.turn));
    }
    for m in &card.marks {
        match m {
            Mark::Mulligan => lines.push("Drawn in the mulligan".into()),
            Mark::Returned => lines.push("Returned to their hand".into()),
            Mark::Created(by) => lines.push(format!("Created by {by}")),
            Mark::Stolen => lines.push("Taken from you".into()),
            Mark::Kept => lines.push("Kept in the mulligan".into()),
            Mark::DrawnBy(by) => lines.push(format!("Drawn by {by}")),
            Mark::Forged => lines.push("Forged".into()),
            Mark::Coin => {}
        }
    }
    if let Some(id) = &card.card_id {
        lines.push(format!("It's {}", f.db.name(id)));
    }
    let p = ui.painter();
    let galley = p.layout(lines.join("\n"), FontId::proportional(12.0 * s), Color32::WHITE, 260.0 * s);
    let pad = vec2(7.0, 5.0) * s;
    let box_rect = Rect::from_min_size(pos2(chip.left(), chip.bottom() + 4.0 * s), galley.size() + pad * 2.0);
    p.rect_filled(box_rect, 4.0 * s, Color32::from_black_alpha(235));
    p.rect_stroke(box_rect, 4.0 * s, Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
    p.galley(box_rect.min + pad, galley, Color32::WHITE);
}

fn secrets_panel(ui: &mut Ui, f: &Frame, placement: &mut Placement, remove_ruled_out: bool, win: Vec2, base: f32) -> Option<Hover> {
    let s = scale_of(placement, base);
    let w = 190.0 * s;
    let pad = 7.0 * s;
    let line = 19.0 * s;
    let placeholder;
    let groups: &[SecretGroup] = if f.view.secrets.is_empty() {
        placeholder = [SecretGroup {
            class: "MAGE".into(),
            count: 1,
            options: vec![crate::tracker::SecretOption { card_id: String::new(), name: "(appears when they play one)".into(), ruled_out: false }],
        }];
        &placeholder
    } else {
        &f.view.secrets
    };
    let visible = |g: &SecretGroup| g.options.iter().filter(|o| !(remove_ruled_out && o.ruled_out)).count();
    let lines: usize = groups.iter().map(|g| 1 + visible(g)).sum();
    let size = vec2(w, 2.0 * pad + lines as f32 * line);
    let rect = place(ui, "secrets", "Secrets", placement, win, size, f.edit);
    let p = painter(ui, placement.opacity);
    p.rect_filled(rect, 8.0 * s, PANEL_BG);
    p.rect_stroke(rect, 8.0 * s, Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);

    let mut y = rect.top() + pad;
    let mut hover = None;
    for g in groups {
        let heading = match g.count {
            1 => format!("{} secret", class_name(&g.class)),
            n => format!("{n} {} secrets", class_name(&g.class)),
        };
        p.text(pos2(rect.left() + pad, y + line / 2.0), Align2::LEFT_CENTER, heading, FontId::proportional(12.5 * s), class_color(&g.class));
        y += line;
        for o in g.options.iter().filter(|o| !(remove_ruled_out && o.ruled_out)) {
            let r = Rect::from_min_size(pos2(rect.left() + pad, y), vec2(w - 2.0 * pad, line));
            let color = if o.ruled_out { Color32::from_gray(95) } else { Color32::WHITE };
            let text_rect = p.text(pos2(r.left() + 6.0 * s, r.center().y), Align2::LEFT_CENTER, &o.name, FontId::proportional(12.0 * s), color);
            if o.ruled_out {
                p.line_segment([pos2(text_rect.left(), r.center().y), pos2(text_rect.right(), r.center().y)], Stroke::new(1.0, color));
            }
            if f.cursor.is_some_and(|c| r.contains(c)) && !o.card_id.is_empty() {
                hover = Some(Hover { card_id: o.card_id.clone(), near: rect, left: false });
            }
            y += line;
        }
    }
    hover
}

fn timers_panel(ui: &mut Ui, f: &Frame, placement: &mut Placement, alert: u32, win: Vec2, base: f32) {
    let s = scale_of(placement, base);
    let size = vec2(132.0 * s, 52.0 * s);
    let rect = place(ui, "timers", "Timers", placement, win, size, f.edit);
    let p = painter(ui, placement.opacity);
    p.rect_filled(rect, 8.0 * s, Color32::from_black_alpha(200));
    let demo = Timers { turn: 12.0, yours: 95.0, theirs: 80.0, your_turn: true };
    let t = f.view.timers.as_ref().unwrap_or(&demo);
    let left = TURN_SECONDS - t.turn;
    let color = if t.your_turn && alert > 0 && left <= f64::from(alert) {
        ERROR
    } else if t.your_turn {
        GOOD
    } else {
        Color32::from_gray(200)
    };
    p.text(pos2(rect.center().x, rect.top() + 17.0 * s), Align2::CENTER_CENTER, clock(t.turn), FontId::proportional(20.0 * s), color);
    let totals = format!("You {} · Opp {}", clock(t.yours), clock(t.theirs));
    p.text(pos2(rect.center().x, rect.bottom() - 11.0 * s), Align2::CENTER_CENTER, totals, FontId::proportional(11.0 * s), MUTED);
}

/// Which of the optional chips a status row shows.
#[derive(Clone, Copy)]
struct Shown {
    attack: bool,
    fatigue: bool,
    max: bool,
    effects: bool,
}

#[allow(clippy::too_many_arguments)]
fn status_row(
    ui: &mut Ui,
    f: &Frame,
    key: &str,
    label: &str,
    placement: &mut Placement,
    status: &Status,
    shown: Shown,
    images: &Images,
    win: Vec2,
    base: f32,
) -> (Option<Hover>, Option<Related>) {
    let s = scale_of(placement, base);
    let font = 12.5 * s;
    let plain = |text: String, color: Color32| StatusChip { text, color, icon: None, card: None, related: None };
    let mut items: Vec<StatusChip> = Vec::new();
    if shown.attack && status.attack > 0 {
        items.push(plain(format!("⚔ {}", status.attack), Color32::from_rgb(255, 210, 120)));
    }
    if shown.fatigue {
        if let Some(next) = status.fatigue {
            items.push(plain(format!("Fatigue {next}"), ERROR));
        }
    }
    if shown.max {
        if let Some(health) = status.max_health {
            items.push(plain(format!("♥ {health} max"), Color32::from_rgb(255, 140, 130)));
        }
        if let Some(mana) = status.max_mana {
            items.push(plain(format!("◆ {mana} max mana"), Color32::from_rgb(120, 180, 255)));
        }
        if let Some(hand) = status.max_hand {
            items.push(plain(format!("Hand limit {hand}"), Color32::WHITE));
        }
    }
    // Counters, the way HDT shows them: the card that cares about the count as an
    // icon, then the count. Hovering names the counter and shows its cards (the
    // treasures the next Excavate can give, say), or the card itself.
    for c in &status.counters {
        let related = if c.related.is_empty() { c.icon.iter().cloned().collect() } else { c.related.clone() };
        items.push(StatusChip {
            text: if c.icon.is_some() { c.value.clone() } else { format!("{} {}", c.label, c.value) },
            color: Color32::WHITE,
            icon: c.icon.as_deref(),
            card: None,
            related: (!related.is_empty()).then(|| (c.label, related)),
        });
    }
    if shown.effects {
        for e in &status.effects {
            let text = if e.count > 1 { format!("✦ {} ×{}", e.name, e.count) } else { format!("✦ {}", e.name) };
            items.push(StatusChip { card: e.source.as_deref(), ..plain(text, Color32::from_rgb(205, 170, 255)) });
        }
    }
    if items.is_empty() {
        if !f.edit {
            return (None, None);
        }
        items.push(plain("⚔ 5 · counters".into(), Color32::WHITE));
    }
    // Chips flow left to right and wrap onto more lines.
    let p = painter(ui, placement.opacity);
    let gap = 4.0 * s;
    let max_w = 560.0 * s;
    let sizes: Vec<Vec2> = items
        .iter()
        .map(|c| if c.icon.is_some() { icon_chip_size(&p, &c.text, font) } else { chip_size(&p, &c.text, font) })
        .collect();
    let mut spots = Vec::with_capacity(sizes.len());
    let (mut x, mut y, mut line_h, mut width) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for sz in &sizes {
        if x > 0.0 && x + sz.x > max_w {
            x = 0.0;
            y += line_h + gap;
            line_h = 0.0;
        }
        spots.push(vec2(x, y));
        x += sz.x + gap;
        width = width.max(x - gap);
        line_h = line_h.max(sz.y);
    }
    let rect = place(ui, key, label, placement, win, vec2(width, y + line_h), f.edit);
    let p = painter(ui, placement.opacity);
    let (mut hover, mut related) = (None, None);
    for (i, item) in items.into_iter().enumerate() {
        // Chips in a line share its middle, whatever their height.
        let line_top = rect.min + spots[i];
        let r = match item.icon {
            Some(icon) => icon_chip(&p, images, line_top, icon, &item.text, font, item.color),
            None => chip(&p, line_top, &item.text, font, item.color, Color32::from_black_alpha(200)),
        };
        if !f.cursor.is_some_and(|c| r.contains(c)) {
            continue;
        }
        if let Some(card_id) = item.card {
            hover = Some(Hover { card_id: card_id.to_string(), near: r, left: false });
        }
        if let Some((title, cards)) = item.related {
            related = Some(Related { title: title.to_string(), cards, near: r });
        }
    }
    (hover, related)
}

/// One chip in a status row, and what hovering it shows.
struct StatusChip<'a> {
    text: String,
    color: Color32,
    /// Round card art before the text (counters).
    icon: Option<&'a str>,
    /// Hovering shows this card in full (active effects).
    card: Option<&'a str>,
    /// Hovering shows a panel of these cards under this title (counters).
    related: Option<(&'static str, Vec<String>)>,
}

/// A panel of cards to show for the chip under the mouse.
struct Related {
    title: String,
    cards: Vec<String>,
    near: Rect,
}

/// The cards behind a counter, in a grid of up to three across, above or below
/// the chip (whichever has room), like HDT's "Excavate Tier" panel.
fn related_panel(ui: &Ui, images: &Images, f: &Frame, rel: &Related, win: Vec2, base: f32) {
    let n = rel.cards.len().max(1);
    let cols = n.min(3);
    let rows = n.div_ceil(cols);
    let card_w = 160.0 * base;
    let card_h = card_w * 1.52; // card pictures are 256x388
    let (pad, gap, title_h) = (12.0 * base, 6.0 * base, 34.0 * base);
    let size = vec2(cols as f32 * card_w + (cols - 1) as f32 * gap + 2.0 * pad, title_h + rows as f32 * card_h + (rows - 1) as f32 * gap + 2.0 * pad);
    let x = (rel.near.center().x - size.x / 2.0).clamp(0.0, (win.x - size.x).max(0.0));
    let above = rel.near.center().y > win.y / 2.0;
    let y = if above { rel.near.top() - 8.0 - size.y } else { rel.near.bottom() + 8.0 };
    let rect = Rect::from_min_size(pos2(x, y.clamp(0.0, (win.y - size.y).max(0.0))), size);
    // It pops out of the edge facing the chip.
    let anchor = pos2(rel.near.center().x.clamp(rect.left(), rect.right()), if above { rect.bottom() } else { rect.top() });
    let key = format!("{}{:?}", rel.title, rel.cards);
    let p = &pop_painter(ui, "related", &key, anchor);
    p.rect_filled(rect, 10.0 * base, Color32::from_rgba_unmultiplied(48, 46, 44, 240));
    let title = Rect::from_min_size(rect.min, vec2(size.x, title_h));
    p.rect_filled(title, egui::CornerRadius { nw: (10.0 * base) as u8, ne: (10.0 * base) as u8, sw: 0, se: 0 }, Color32::from_rgb(24, 24, 27));
    outlined_text_font(p, title.center(), Align2::CENTER_CENTER, &rel.title, card_font(16.0 * base), Color32::WHITE);
    for (i, id) in rel.cards.iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(rect.left() + pad + (i % cols) as f32 * (card_w + gap), title.bottom() + pad + (i / cols) as f32 * (card_h + gap)),
            vec2(card_w, card_h),
        );
        match images.render(id, f.locale) {
            Some((texture, _)) => {
                p.image(texture, cell, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                p.rect_filled(cell.shrink(card_w * 0.08), 8.0 * base, ROW_BG);
                p.text(cell.center(), Align2::CENTER_CENTER, f.db.name(id), FontId::proportional(13.0 * base), MUTED);
            }
        }
    }
}

fn battlegrounds_panel(ui: &mut Ui, f: &Frame, placement: &mut Placement, win: Vec2, base: f32) {
    let s = scale_of(placement, base);
    let pad = 7.0 * s;
    let button = 26.0 * s;
    let size = vec2(7.0 * (button + 4.0 * s) + 2.0 * pad, 30.0 * s + button + 2.0 * pad);
    let rect = place(ui, "battlegrounds", "Battlegrounds", placement, win, size, f.edit);
    let p = painter(ui, placement.opacity);
    p.rect_filled(rect, 8.0 * s, PANEL_BG);
    let header = format!("Tavern tier {} · Turn {}", f.view.bg_tier.max(1), f.view.bg_turn.max(1));
    p.text(pos2(rect.left() + pad, rect.top() + pad), Align2::LEFT_TOP, header, FontId::proportional(14.0 * s), Color32::WHITE);
    let mut hovered_tier = None;
    for tier in 1..=7u32 {
        let r = Rect::from_min_size(
            pos2(rect.left() + pad + (tier - 1) as f32 * (button + 4.0 * s), rect.top() + pad + 26.0 * s),
            vec2(button, button),
        );
        let current = i64::from(tier) == f.view.bg_tier;
        p.rect_filled(r, 4.0 * s, if current { Color32::from_rgb(120, 90, 20) } else { ROW_BG });
        p.text(r.center(), Align2::CENTER_CENTER, tier.to_string(), FontId::proportional(13.0 * s), GOLD);
        if f.cursor.is_some_and(|c| r.contains(c)) {
            hovered_tier = Some((tier, r));
        }
    }
    if let Some((tier, r)) = hovered_tier {
        let minions = f.db.battlegrounds_minions(tier);
        let mut text = format!("Tier {tier} minions\n");
        let mut last_tribe = None;
        for m in &minions {
            let tribe = m.races.first().map(|r| class_name(r)).unwrap_or_else(|| "No tribe".into());
            if last_tribe.as_ref() != Some(&tribe) {
                text += &format!("\n{tribe}\n");
                last_tribe = Some(tribe);
            }
            text += &format!("  {} ({}/{})\n", m.name, m.attack.unwrap_or(0), m.health.unwrap_or(0));
        }
        let galley = ui.painter().layout(text, FontId::proportional(11.0 * s), Color32::WHITE, 230.0 * s);
        let pad = vec2(8.0, 6.0) * s;
        let mut box_rect = Rect::from_min_size(pos2(r.left(), rect.bottom() + 4.0 * s), galley.size() + pad * 2.0);
        if box_rect.bottom() > win.y {
            box_rect = box_rect.translate(vec2(0.0, win.y - box_rect.bottom()));
        }
        ui.painter().rect_filled(box_rect, 6.0 * s, Color32::from_black_alpha(235));
        ui.painter().galley(box_rect.min + pad, galley, Color32::WHITE);
    }
}

fn toast(ui: &Ui, text: &str, good: bool, age: f32, win: Vec2, base: f32) {
    // Fade out over the last second of six.
    let alpha = ((6.0 - age).clamp(0.0, 1.0) * 255.0) as u8;
    if alpha == 0 {
        return;
    }
    let mut p = ui.painter().clone();
    p.multiply_opacity(f32::from(alpha) / 255.0);
    let s = base;
    let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(22.0 * s), Color32::WHITE);
    let pad = vec2(18.0, 10.0) * s;
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_min_size(pos2((win.x - size.x) / 2.0, win.y * 0.30), size);
    p.rect_filled(rect, 10.0 * s, Color32::from_black_alpha(220));
    p.rect_stroke(rect, 10.0 * s, Stroke::new(2.0 * s, if good { GOOD } else { ERROR }), StrokeKind::Inside);
    p.galley(rect.min + pad, galley, Color32::WHITE);
}

/// How long a hover popup takes to pop in.
const POP_SECONDS: f64 = 1.0;

/// A painter for a popup that pops in: for its first moments it grows from a little
/// smaller (overshooting slightly) out of `anchor`, and fades in. Showing a
/// different `key` in the same `slot` (another card) pops again. The popup gets a
/// layer of its own, so the whole of it can be scaled at once.
fn pop_painter(ui: &Ui, slot: &str, key: &str, anchor: Pos2) -> Painter {
    let ctx = ui.ctx();
    let id = egui::Id::unique(("pop", slot));
    let now = ui.input(|i| i.time);
    let start = match ctx.data(|d| d.get_temp::<(String, f64)>(id)) {
        Some((shown, start)) if shown == key => start,
        _ => {
            ctx.data_mut(|d| d.insert_temp(id, (key.to_string(), now)));
            now
        }
    };
    let t = ((now - start) / POP_SECONDS).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        // The overlay normally redraws ten times a second; animate smoothly.
        ctx.request_repaint();
    }
    let scale = 0.8 + 0.2 * ease_out_back(t);
    let layer = egui::LayerId::new(egui::Order::Tooltip, id);
    // Scale around the anchor: p -> anchor + (p - anchor) * scale.
    ctx.set_transform_layer(layer, egui::emath::TSTransform::new(anchor.to_vec2() * (1.0 - scale), scale));
    let mut p = Painter::new(ctx.clone(), layer, Rect::EVERYTHING);
    p.multiply_opacity((t * 2.5).min(1.0));
    p
}

/// The popup in `slot` is gone: the next one pops in from the start.
fn pop_reset(ui: &Ui, slot: &str) {
    ui.ctx().data_mut(|d| d.remove::<(String, f64)>(egui::Id::unique(("pop", slot))));
}

/// 0 -> 1, overshooting a little before settling: the "pop".
fn ease_out_back(t: f32) -> f32 {
    let (c1, c3) = (1.70158, 2.70158);
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn card_image(ui: &Ui, images: &Images, f: &Frame, hover: &Hover, win: Vec2, base: f32) {
    let Some((texture, px)) = images.render(&hover.card_id, f.locale) else { return };
    let size = px * (0.85 * base * 256.0 / px.x.max(1.0));
    let x = if hover.left { hover.near.left() - size.x - 6.0 } else { hover.near.right() + 6.0 };
    let y = (f.cursor.map_or(hover.near.top(), |c| c.y) - size.y / 2.0).clamp(0.0, (win.y - size.y).max(0.0));
    let rect = Rect::from_min_size(pos2(x.clamp(0.0, (win.x - size.x).max(0.0)), y), size);
    // It pops out of the side facing the list it came from.
    let anchor = if hover.left { rect.right_center() } else { rect.left_center() };
    let p = pop_painter(ui, "card", &hover.card_id, anchor);
    p.image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

fn edit_banner(ui: &Ui, win: Vec2, base: f32) {
    let text = "Editing the overlay: drag the outlined parts where you want them.\nPress Ctrl+Shift+E, or \"Done\" in the main window, when finished.";
    let p = ui.painter();
    let galley = p.layout(text.to_string(), FontId::proportional(15.0 * base), Color32::WHITE, 900.0 * base);
    let pad = vec2(16.0, 10.0) * base;
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_min_size(pos2((win.x - size.x) / 2.0, win.y * 0.42), size);
    p.rect_filled(rect, 10.0 * base, Color32::from_rgba_unmultiplied(20, 40, 70, 235));
    p.rect_stroke(rect, 10.0 * base, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
    p.galley(rect.min + pad, galley, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_marks_follow_the_hand() {
        let win = vec2(2560.0, 1440.0);
        // Six cards at 1440p are about 82 apart (measured in a game).
        let gap = hand_mark_pos(6, 1, win).x - hand_mark_pos(6, 0, win).x;
        assert!((gap - 82.5).abs() < 2.0, "{gap}");
        // Lowest in the middle, higher at the ends.
        assert!(hand_mark_pos(6, 3, win).y > hand_mark_pos(6, 0, win).y);
        // Left to right.
        assert!((0..9).all(|i| hand_mark_pos(10, i, win).x < hand_mark_pos(10, i + 1, win).x));
        // On an ultrawide window the hand stays in the middle.
        let wide = vec2(3440.0, 1440.0);
        assert!((hand_mark_pos(3, 0, wide).x - hand_mark_pos(3, 0, win).x - 440.0).abs() < 0.5);
    }
}

#[cfg(test)]
mod chance_tests {
    use super::*;

    #[test]
    fn draw_chances_like_hdt() {
        // 25 cards left: 4% for a single copy, 8% for two.
        assert_eq!(chance_texts(ChanceBox::Player { deck: 25 }), vec![["4%".to_string(), "8%".to_string()]]);
        assert_eq!(chance_texts(ChanceBox::Player { deck: 30 })[0], ["3.3%".to_string(), "6.7%".to_string()]);
        assert_eq!(chance_texts(ChanceBox::Player { deck: 1 })[0], ["100%".to_string(), "100%".to_string()]);
        // Theirs: 20 in deck and 4 in hand, one of them the Coin: 3 cards, so the
        // chance a given card is among 4 cards out of 23.
        let rows = chance_texts(ChanceBox::Opponent { deck: 20, hand: 4, coin: true });
        assert_eq!(rows[0], ["5%".to_string(), "10%".to_string()]);
        assert_eq!(rows[1][0], "17.4%"); // 4/23
        assert_eq!(rows[1][1], "32.4%"); // 1 - C(21,4)/C(23,4) = 1 - 5985/8855
        // An empty deck.
        assert_eq!(chance_texts(ChanceBox::Opponent { deck: 0, hand: 2, coin: false })[1], ["100%".to_string(), "100%".to_string()]);
    }
}
