//! The in-game overlay: everything drawn on top of the Hearthstone window.
//!
//! The overlay window is click-through, so nothing here gets mouse events outside
//! edit mode: hovering is worked out from the cursor position the app passes in.

use super::i18n::{tr, trf};
use super::images::Images;
use super::widgets::*;
use crate::cards::{Card, CardDb, class_name};
use crate::settings::{CardTheme, Placement, Settings};
use crate::tracker::{Effect, HandCard, Mark, Overlay, Row, Status, Timers};
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

/// Hearthstone gives each turn 75 seconds.
const TURN_SECONDS: f64 = 75.0;

#[derive(Clone, Copy)]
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
    /// The hovered card's flavor text under its picture.
    pub flavor_text: bool,
    /// In the Battlegrounds lobby, between games.
    pub bg_lobby: bool,
    /// HDT's Battlegrounds session: its games, oldest first.
    pub session: &'a [crate::store::GameRecord],
    /// Your class and whether the game (or deck) is Standard: the Outfinder's pools.
    pub my_class: &'a str,
    pub standard: bool,
    /// The Outfinder's pool by the card's picture, with percentages or counts.
    pub outfinder: Option<bool>,
    /// Bob's Buddy: the latest combat's odds, and whether it's going on now.
    pub bobs_buddy: Option<(&'a crate::bobs_buddy::Outcome, bool)>,
    /// The mulligan guide from your games with the deck, during the mulligan.
    pub mulligan: Option<&'a crate::mulligan::Guide>,
}

/// A card under the mouse, to be shown in full next to `near`.
struct Hover {
    card_id: String,
    near: Rect,
    left: bool,
    /// HDT's related cards: show what it makes or names beside it (your list and the
    /// opponent's, each with its own setting).
    related: bool,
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
    // Between Battlegrounds games, in its lobby: only the minion book (HDT's minion
    // browser) and the session recap.
    if f.bg_lobby && !f.edit {
        if settings.bg_book_between_games && settings.battlegrounds.show {
            hover = battlegrounds_panel(ui, f, images, &style, &mut settings.battlegrounds, win);
        }
        if settings.bg_session_recap && settings.bg_session_between_games && settings.bg_session.show {
            let opts = (settings.bg_session_tribes, settings.bg_session_banned, settings.bg_session_games);
            bg_session_panel(ui, f, images, &mut settings.bg_session, opts, win);
        }
        match hover.filter(|_| settings.card_images) {
            Some(h) => card_image(ui, images, f, &h, &[], win, base),
            None => pop_reset(ui, "card"),
        }
        return;
    }
    // HDT keeps created cards in the main list, marked with a gift, sorted in by cost.
    let merged = |rows: &[Row], created: &[Row]| -> Vec<Row> {
        let mut all: Vec<Row> = rows.iter().chain(created).cloned().collect();
        all.sort_by(|a, b| (a.unknown, a.cost, &a.name).cmp(&(b.unknown, b.cost, &b.name)));
        all
    };

    if settings.player_deck.show && (constructed || f.edit) {
        let v = &f.view.player;
        let mine_created: &[Row] = if settings.player_created { &v.created_rows } else { &[] };
        let player_rows = if framed { merged(&v.rows, mine_created) } else { v.rows.clone() };
        let record = f.record.filter(|(w, l)| settings.deck_record && w + l > 0).map(|(w, l)| format!("{w}–{l}"));
        let with_record = |text: &str| match &record {
            Some(r) if text.is_empty() => r.clone(),
            Some(r) => format!("{text} · {r}"),
            None => text.to_string(),
        };
        let subtitle = with_record(&v.subtitle);
        let title = if settings.deck_title { v.title.as_str() } else { "" };
        let created: &[Row] = if framed { &[] } else { mine_created };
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
            related: settings.related_cards,
            center: settings.center_player_deck,
            synergies: settings.highlight_synergies,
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
            related: settings.opponent_related_cards,
            center: settings.center_opponent_deck,
            synergies: false,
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

    if let Some(guide) = f.mulligan.filter(|_| settings.mulligan_guide && !f.view.mulligan.is_empty() && !f.edit) {
        mulligan_guide(ui, guide, &f.view.mulligan, win);
    }

    if settings.secrets.show && (!f.view.secrets.is_empty() || f.edit) {
        let remove = settings.remove_eliminated_secrets;
        hover = hover.or(secrets_panel(ui, f, images, &style, &mut settings.secrets, remove, win));
    }

    if settings.timers.show && (f.view.timers.is_some() || f.edit) {
        timers_panel(ui, f, &mut settings.timers, settings.timer_alert_seconds, win);
    }

    // HDT's widgets by each hero: counters, ongoing effects, changed max resources,
    // and the board's attack (not in Battlegrounds, nor before the mulligan is done).
    if f.view.in_game || f.edit {
        let (you, them) = (&f.view.player_status, &f.view.opponent_status);
        if settings.player_counters.show {
            related = related.or(counters_panel(ui, f, images, "player_counters", "Your counters", &mut settings.player_counters, you, settings.show_fatigue && !f.view.battlegrounds, win));
        }
        if settings.opponent_counters.show && !f.view.battlegrounds {
            related = related.or(counters_panel(ui, f, images, "opponent_counters", "Opponent counters", &mut settings.opponent_counters, them, settings.show_fatigue && !f.view.battlegrounds, win));
        }
        if settings.show_active_effects {
            if settings.player_effects.show {
                hover = hover.or(effects_panel(ui, f, images, "player_effects", "Your effects", &mut settings.player_effects, &you.effects, true, win));
            }
            if settings.opponent_effects.show {
                hover = hover.or(effects_panel(ui, f, images, "opponent_effects", "Opponent effects", &mut settings.opponent_effects, &them.effects, false, win));
            }
        }
        if settings.show_max_resources {
            if settings.player_resources.show {
                resources_panel(ui, f, images, "player_resources", "Your max resources", &mut settings.player_resources, you, win);
            }
            if settings.opponent_resources.show {
                resources_panel(ui, f, images, "opponent_resources", "Opponent max resources", &mut settings.opponent_resources, them, win);
            }
        }
        if settings.show_attack && ((f.view.play_started && !f.view.battlegrounds) || f.edit) {
            if settings.player_attack.show {
                attack_panel(ui, f, images, "player_attack", "Your attack", &mut settings.player_attack, you.attack, win);
            }
            if settings.opponent_attack.show {
                attack_panel(ui, f, images, "opponent_attack", "Opponent attack", &mut settings.opponent_attack, them.attack, win);
            }
        }
    }

    if settings.board_entry_order && f.view.in_game && f.view.play_started && !f.view.battlegrounds {
        board_order_badges(ui, &f.view.board_order, win);
    }

    if settings.battlegrounds.show && (f.view.battlegrounds && f.view.in_game || f.edit) {
        hover = hover.or(battlegrounds_panel(ui, f, images, &style, &mut settings.battlegrounds, win));
    }
    if f.view.battlegrounds && f.view.in_game && !f.edit {
        hover = hover.or(bg_opponent_board(ui, f, images, win));
    }
    if settings.bobs_buddy && settings.bobs_buddy_panel.show && (f.view.battlegrounds && f.view.in_game || f.edit) {
        let shown = f.bobs_buddy.filter(|(_, now)| if *now { settings.bobs_buddy_in_combat } else { settings.bobs_buddy_in_shop });
        if shown.is_some() || f.edit {
            bobs_buddy_panel(ui, f, shown, &mut settings.bobs_buddy_panel, settings.bobs_buddy_damage, win);
        }
    }
    if settings.bg_session_recap && settings.bg_session.show && (f.view.battlegrounds && f.view.in_game || f.edit) {
        let opts = (settings.bg_session_tribes, settings.bg_session_banned, settings.bg_session_games);
        bg_session_panel(ui, f, images, &mut settings.bg_session, opts, win);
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
        Some(h) => {
            let related = if h.related { f.db.related(&h.card_id) } else { Vec::new() };
            card_image(ui, images, f, &h, &related, win, base);
        }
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
    /// Whether hovering its cards shows their related cards too.
    related: bool,
    /// HDT's "centre vertically": the list in the middle of the height it may take.
    center: bool,
    /// HDT's synergy highlighting: hovering a card outlines those it works with.
    synergies: bool,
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
            // Right-aligned in HDT's box (25 tall from y = 8, then 31 lower), centred top to bottom.
            let at = pos2(rect.left() + right * kx, rect.top() + (8.0 + 12.5 + 31.0 * row as f32) * ky);
            outlined_glyphs(p, at, Align2::RIGHT_CENTER, text, card_font(16.0 * ky), Color32::WHITE);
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
    let rect = if panel.center && !f.edit { rect.translate(vec2(0.0, ((avail - size.y) / 2.0).max(0.0))) } else { rect };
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
                hover = Some(Hover { card_id: id.clone(), near: rect, left: panel.images_left, related: panel.related });
            }
        }
    }

    // HDT's synergy highlighting: what the card under the mouse (last frame) works with.
    let synergy_key = egui::Id::unique(("synergy", panel.key));
    let synergy = if panel.synergies {
        ui.ctx().data(|d| d.get_temp::<String>(synergy_key)).and_then(|id| f.db.get(&id)).map(|c| (c, crate::pools::synergies(c)))
    } else {
        None
    };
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
            if let Some((card, kinds)) = synergy.as_ref().filter(|_| !hovered && !row.dimmed) {
                if f.db.get(&row.card_id).is_some_and(|c| c.id != card.id && crate::pools::works_with(card, kinds, c)) {
                    rp.rect_filled(r, 3.0 * s, Color32::from_rgba_unmultiplied(255, 205, 60, 40));
                    rp.rect_stroke(r.shrink(1.0), 3.0 * s, Stroke::new(2.0 * s, Color32::from_rgb(255, 205, 60)), StrokeKind::Inside);
                }
            }
            if hovered && !row.card_id.is_empty() {
                hover = Some(Hover { card_id: row.card_id.clone(), near: rect, left: panel.images_left, related: panel.related });
            }
        }
    }
    ui.ctx().data_mut(|d| match hover.as_ref() {
        Some(h) => {
            d.insert_temp(synergy_key, h.card_id.clone());
        }
        None => {
            d.remove::<String>(synergy_key);
        }
    });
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
/// board: the gold curl at the bottom middle of the card, or as near as fits on what
/// shows of it when the next card covers its right part. Measured in games at 1440p (sizes
/// are fractions of the window's height, as Hearthstone scales with it): the hand is
/// centred; cards are 0.0972 wide and 0.345/n apart, but never more than their width
/// (so two or three sit side by side; 124, 100 and 83 points apart for 4, 5 and 6
/// cards). The curls follow the fan's arc: 0.0535 down at its lowest, just left of the
/// middle, rising 0.82 x (offset)^2 towards the ends (within 5 points of 5- and
/// 6-card hands).
fn hand_mark_pos(n: usize, i: usize, win: Vec2) -> Pos2 {
    const CARD_W: f32 = 0.0972;
    let h = win.y;
    let spacing = if n < 2 { 0.0 } else { (0.345 / n as f32).min(0.098) };
    let offset = spacing * (i as f32 - (n as f32 - 1.0) / 2.0);
    // On the curl, unless the next card covers it: then left just enough for the
    // badge (radius 16 at 1440p) to sit on what shows.
    let visible = if i + 1 < n { spacing.min(CARD_W) } else { CARD_W };
    let u = offset - (CARD_W / 2.0 + 0.0111 - visible).max(0.0);
    let y = 0.0535 - 0.82 * (u + 0.0194).powi(2);
    pos2(win.x / 2.0 + u * h, y * h)
}

/// HDT's card markers on the opponent's hand: a round stone badge with the turn the
/// card arrived and an icon for its mark, and under it a square of art from the card
/// itself if it's known, or else from the card that created it, so you can see what
/// kind of card it is. Hovering one shows that card in full and explains the mark.
/// Like HDT's, they're a fixed size (36 points at 100%) whatever the window's size.
fn hand_marks(ui: &Ui, f: &Frame, images: &Images, hand: &[HandCard], placement: &Placement, win: Vec2) -> Option<Hover> {
    let k = placement.scale.clamp(0.3, 3.0);
    let n = hand.len().min(10);
    // Each marker follows its card: when the hand grows or shrinks the cards slide
    // to their new places, and so do the markers (most of the way in about 0.2 s, as
    // Hearthstone's cards do). A new card's marker fades in where its card lands.
    let id = egui::Id::unique("hand-marker-spots");
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let follow = 1.0 - (-dt / 0.07).exp();
    let old: std::collections::HashMap<u32, (Pos2, f32)> = ui.ctx().data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let mut spots = std::collections::HashMap::new();
    let mut moving = false;
    let mut hovered = None;
    for (i, card) in hand.iter().take(n).enumerate() {
        let at = hand_mark_pos(n, i, win);
        // Mostly below the point, so it sits on the card rather than off screen.
        let target = pos2(at.x - 18.0 * k, (at.y - 34.0 * k / 3.0).max(5.0));
        let (spot, shown) = match old.get(&card.entity) {
            Some(&(was, shown)) => (was + (target - was) * follow, (shown + dt / 0.25).min(1.0)),
            None => (target, 0.0),
        };
        moving |= (target - spot).length() > 0.5 || shown < 1.0;
        spots.insert(card.entity, (spot, shown));
        let mut p = painter(ui, placement.opacity);
        p.multiply_opacity(shown);
        let r = hand_marker(&p, images, spot, card, k);
        if f.cursor.is_some_and(|c| r.contains(c)) {
            hovered = Some((r, card));
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, spots));
    if moving {
        ui.ctx().request_repaint();
    }
    let (r, card) = hovered?;
    hand_tooltip(ui, f, r, card, k * 1.1);
    card.source.as_ref().map(|id| Hover { card_id: id.clone(), near: r, left: false, related: false })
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
    // The turn, centred on the badge by its drawn digits.
    outlined_glyphs_centered(p, badge.center(), &card.turn.to_string(), card_font(18.0 * k), Color32::WHITE);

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

/// HDT's secrets list: its card bars for every secret the enemy's face-down ones can
/// still be (darkened once ruled out, or left out), 217 wide at 100%.
#[allow(clippy::too_many_arguments)]
fn secrets_panel(ui: &mut Ui, f: &Frame, images: &Images, style: &RowStyle, placement: &mut Placement, remove_ruled_out: bool, win: Vec2) -> Option<Hover> {
    let scale = placement.scale.clamp(0.3, 3.0);
    let mut rows: Vec<Row> = f
        .view
        .secrets
        .iter()
        .flat_map(|g| g.options.iter())
        .filter(|o| !(remove_ruled_out && o.ruled_out))
        .map(|o| Row { dimmed: o.ruled_out, ..crate::tracker::make_row(f.db, &o.card_id, 1) })
        .collect();
    if rows.is_empty() {
        rows.push(Row { name: "Secrets".into(), ..crate::tracker::make_row(f.db, "", 1) });
    }
    // HDT's bars, flush; shrunk to fit if the list is long (HDT: 40% of the height).
    let bar = BAR_PITCH * scale;
    let fit = ((win.y * 0.4) / (rows.len() as f32 * bar)).clamp(0.55, 1.0);
    let size = vec2(BAR_W * scale, rows.len() as f32 * bar * fit);
    let rect = place(ui, "secrets", "Secrets", placement, win, size, f.edit);
    let p = painter(ui, placement.opacity);
    let mut hover = None;
    for (i, row) in rows.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left(), rect.top() + i as f32 * bar * fit), vec2(size.x, bar * fit));
        let hovered = f.cursor.is_some_and(|c| r.contains(c));
        card_row(&p, images, r, row, style, hovered);
        if hovered && !row.card_id.is_empty() {
            hover = Some(Hover { card_id: row.card_id.clone(), near: rect, left: false, related: false });
        }
    }
    hover
}

/// HDT's turn timer: outlined text, no box. The time left in the turn (28), the
/// opponent's total above (20) and yours below, 48 to the right and 42 up or down.
fn timers_panel(ui: &mut Ui, f: &Frame, placement: &mut Placement, alert: u32, win: Vec2) {
    let k = placement.scale.clamp(0.3, 3.0);
    let demo = Timers { turn: 12.0, yours: 95.0, theirs: 80.0, your_turn: true };
    let t = f.view.timers.as_ref().unwrap_or(&demo);
    let left = TURN_SECONDS - t.turn;
    let p = painter(ui, placement.opacity);
    let turn_font = card_font(28.0 * k);
    let total_font = card_font(20.0 * k);
    let total_w = p.layout_no_wrap("00:00".into(), total_font.clone(), Color32::WHITE).size().x;
    // The block: from the opponent's total (42 above the turn time) to yours below.
    let size = vec2(48.0 * k + total_w, 84.0 * k + 26.0 * k);
    let mut block = *placement;
    block.y -= 42.0 * k / win.y.max(1.0);
    let rect = place(ui, "timers", "Timers", &mut block, win, size, f.edit);
    placement.x = block.x;
    placement.y = block.y + 42.0 * k / win.y.max(1.0);
    let at = pos2(rect.left(), rect.top() + 42.0 * k);
    // HDT's "01:15".
    let mmss = |seconds: f64| {
        let s = seconds.max(0.0) as u64;
        format!("{:02}:{:02}", s / 60 % 60, s % 60)
    };
    // White, lime green once it's over (as in HDT), red near the end of your turn.
    let color = if left < 0.0 {
        Color32::from_rgb(50, 205, 50)
    } else if t.your_turn && alert > 0 && left <= f64::from(alert) {
        ERROR
    } else {
        Color32::WHITE
    };
    outlined_text_font(&p, at - vec2(0.0, 5.0 * k), Align2::LEFT_TOP, &mmss(left), turn_font, color);
    outlined_text_font(&p, at + vec2(48.0 * k, -42.0 * k), Align2::LEFT_TOP, &mmss(t.theirs), total_font.clone(), Color32::WHITE);
    outlined_text_font(&p, at + vec2(48.0 * k, 42.0 * k), Align2::LEFT_TOP, &mmss(t.yours), total_font, Color32::WHITE);
}

/// HDT's board entry order: over each minion, a black pill with a 1-point white rim
/// and its rank in bold white (14% of the board row's height, poking 60% of itself
/// above the minion); weapons at their own spots. Laid out as HDT lays out the board:
/// rows 15.8% of the height tall, their tops at 29.7% (theirs) and 47% (yours);
/// minions 12% of the height wide plus 0.39% each side, centred.
fn board_order_badges(ui: &Ui, order: &crate::tracker::BoardOrder, win: Vec2) {
    let p = ui.painter();
    let h = win.y;
    let badge = 0.158 * 0.14 * h;
    let pitch = (0.12 + 2.0 * 0.003867) * h;
    let pill = |center: Pos2, rank: u32| {
        let galley = p.layout_no_wrap(rank.to_string(), bold_font(badge * 0.6), Color32::WHITE);
        let size = vec2((galley.size().x + 8.0).max(badge), badge);
        let r = Rect::from_center_size(center, size);
        p.rect_filled(r, badge / 2.0, Color32::BLACK);
        p.rect_stroke(r, badge / 2.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
        p.galley(r.center() - galley.mesh_bounds.center().to_vec2(), galley, Color32::WHITE);
    };
    for (top, ranks) in [(0.297 * h, &order.opponent), (0.47 * h, &order.player)] {
        let left = win.x / 2.0 - ranks.len() as f32 * pitch / 2.0;
        for (i, &rank) in ranks.iter().enumerate().filter(|(_, r)| **r > 0) {
            pill(pos2(left + pitch * (i as f32 + 0.5), top - badge * 0.1), rank);
        }
    }
    let board_x = |x: f32| win.x / 2.0 + (x - 0.5) * h * 4.0 / 3.0;
    if let Some(rank) = order.player_weapon.filter(|r| *r > 0) {
        pill(pos2(board_x(0.364), 0.7 * h), rank);
    }
    if let Some(rank) = order.opponent_weapon.filter(|r| *r > 0) {
        pill(pos2(board_x(0.380), 0.144 * h), rank);
    }
}

/// HDT scales its widgets by the heroes with the window: its height over 1080.
fn widget_scale(placement: &Placement, win: Vec2) -> f32 {
    win.y / 1080.0 * placement.scale.clamp(0.3, 3.0)
}

/// The part of a card's square portrait HDT shows in its round and square icons (the
/// art zoomed 1.5x around a point a little above the middle).
fn portrait_uv() -> Rect {
    Rect::from_min_max(pos2(0.180, 0.126), pos2(0.846, 0.792))
}

/// One of HDT's counter pills, before it's laid out.
struct Pill<'a> {
    icon: Option<&'a str>,
    text: String,
    title: &'a str,
    cards: Vec<String>,
}

/// HDT's counters: pills (#23272A at 80%, a 2-point #141617 rim, round ends), each
/// with the card that counts as a 37-point round picture and the count in Chunkfive
/// (15, or 16 and wrapped at 100 when it's long), 5 apart. Hovering one shows the
/// cards behind it. `fatigue` adds the next fatigue damage as a pill of its own.
#[allow(clippy::too_many_arguments)]
fn counters_panel(ui: &mut Ui, f: &Frame, images: &Images, key: &str, label: &str, placement: &mut Placement, status: &Status, fatigue: bool, win: Vec2) -> Option<Related> {
    let k = widget_scale(placement, win);
    let mut pills: Vec<Pill> = status
        .counters
        .iter()
        .map(|c| Pill {
            icon: c.icon.as_deref(),
            text: if c.icon.is_some() { c.value.clone() } else { format!("{} {}", c.title, c.value) },
            title: &c.title,
            cards: if c.related.is_empty() { c.icon.iter().cloned().collect() } else { c.related.clone() },
        })
        .collect();
    if let Some(next) = status.fatigue.filter(|_| fatigue) {
        pills.push(Pill { icon: None, text: format!("{} {next}", tr("Fatigue")), title: tr("Fatigue"), cards: Vec::new() });
    }
    if pills.is_empty() {
        if !f.edit {
            return None;
        }
        pills.push(Pill { icon: None, text: label.to_string(), title: "", cards: Vec::new() });
    }
    let p = painter(ui, placement.opacity);
    let galleys: Vec<_> = pills
        .iter()
        .map(|pill| {
            if pill.text.chars().count() > 6 {
                p.layout(pill.text.clone(), card_font(16.0 * k), Color32::WHITE, 100.0 * k)
            } else {
                p.layout_no_wrap(pill.text.clone(), card_font(15.0 * k), Color32::WHITE)
            }
        })
        .collect();
    let widths: Vec<f32> = pills
        .iter()
        .zip(&galleys)
        .map(|(pill, g)| if pill.icon.is_some() { (2.0 + 37.0 + 10.0 + 10.0 + 2.0) * k + g.size().x } else { (2.0 + 15.0 + 15.0 + 2.0) * k + g.size().x })
        .collect();
    let height = galleys.iter().map(|g| g.size().y + 8.0 * k).fold(41.0 * k, f32::max);
    let size = vec2(widths.iter().map(|w| w + 10.0 * k).sum(), height + 10.0 * k);
    let rect = place(ui, key, label, placement, win, size, f.edit);
    let mut x = rect.left() + 5.0 * k;
    let mut related = None;
    for ((pill, galley), w) in pills.iter().zip(galleys).zip(widths) {
        let r = Rect::from_min_size(pos2(x, rect.top() + 5.0 * k), vec2(w, height));
        x += w + 10.0 * k;
        let round = 20.0 * k;
        p.rect_filled(r, round, Color32::from_rgba_unmultiplied(0x23, 0x27, 0x2A, 0xCC));
        p.rect_stroke(r, round, Stroke::new(2.0 * k, Color32::from_rgb(0x14, 0x16, 0x17)), StrokeKind::Inside);
        let text_left = match pill.icon {
            Some(id) => {
                let circle = Rect::from_center_size(pos2(r.left() + (2.0 + 18.5) * k, r.center().y), vec2(37.0, 37.0) * k);
                match images.portrait(id) {
                    Some(t) => {
                        p.add(egui::epaint::RectShape::filled(circle, 18.5 * k, Color32::WHITE).with_texture(t, portrait_uv()));
                    }
                    None => {
                        p.circle_filled(circle.center(), 18.5 * k, ROW_BG);
                    }
                }
                circle.right() + 10.0 * k
            }
            None => r.left() + 17.0 * k,
        };
        outlined_galley(&p, pos2(text_left, r.center().y - galley.size().y / 2.0), galley);
        if f.cursor.is_some_and(|c| r.contains(c)) && !pill.cards.is_empty() {
            related = Some(Related { title: pill.title.to_string(), cards: pill.cards.clone(), near: r });
        }
    }
    related
}

/// HDT's active effects: the card behind each as a 37-point square picture in a
/// double rim (purple for yours, red for theirs) with a soft glow, and a round badge
/// with the count when there's more than one. Up to 4 across, 49 apart plus 6 each
/// side, inside a 20 margin; the opponent's rows build upwards. Hovering one shows
/// its card.
#[allow(clippy::too_many_arguments)]
fn effects_panel(ui: &mut Ui, f: &Frame, images: &Images, key: &str, label: &str, placement: &mut Placement, effects: &[Effect], player: bool, win: Vec2) -> Option<Hover> {
    let demo = [Effect { name: "Effect".into(), source: None, count: 2 }];
    let effects = if effects.is_empty() && f.edit { &demo[..] } else { effects };
    if effects.is_empty() {
        return None;
    }
    let k = widget_scale(placement, win);
    let (shadow, border, darker) = if player {
        (Color32::from_rgb(0xc4, 0xbc, 0xd1), Color32::from_rgb(0x8c, 0x7c, 0xa3), Color32::from_rgb(0x29, 0x29, 0x3d))
    } else {
        (Color32::from_rgb(0xe3, 0x9d, 0x91), Color32::from_rgb(0xb8, 0x34, 0x24), Color32::from_rgb(0x67, 0x1e, 0x14))
    };
    let cols = effects.len().min(4);
    let rows = effects.len().div_ceil(cols);
    let pitch = 61.0 * k;
    let size = vec2(cols as f32 * pitch + 40.0 * k, rows as f32 * pitch + 40.0 * k);
    let rect = place(ui, key, label, placement, win, size, f.edit);
    let p = painter(ui, placement.opacity);
    let mut hover = None;
    for (i, e) in effects.iter().enumerate() {
        let (col, row) = (i % cols, i / cols);
        let row = if player { row } else { rows - 1 - row };
        let cell = Rect::from_min_size(rect.min + vec2(26.0 * k + col as f32 * pitch, 26.0 * k + row as f32 * pitch), vec2(49.0, 49.0) * k);
        for (grow, alpha) in [(11.0, 0.10), (7.0, 0.18), (3.0, 0.28)] {
            p.rect_filled(cell.expand(grow * k), (8.0 + grow) * k, shadow.gamma_multiply(alpha));
        }
        // The rims: darker towards the bottom left, as HDT's gradients run.
        gradient_rounded_rect(&p, cell, 8.0 * k, |q| {
            let t = ((q.x - cell.left()) / cell.width() + (cell.bottom() - q.y) / cell.height()) / 2.0;
            darker.lerp_to_gamma(border, t.clamp(0.0, 1.0))
        });
        let inner = cell.shrink(3.0 * k);
        gradient_rounded_rect(&p, inner, 5.0 * k, |q| {
            let t = ((q.x - inner.left()) / inner.width() * 0.6 + (q.y - inner.top()) / inner.height() * 0.4).clamp(0.0, 1.0);
            border.lerp_to_gamma(darker, t)
        });
        let picture = inner.shrink(3.0 * k);
        match e.source.as_deref().and_then(|id| images.portrait(id)) {
            Some(t) => {
                p.add(egui::epaint::RectShape::filled(picture, 4.0 * k, Color32::WHITE).with_texture(t, portrait_uv()));
            }
            None => {
                p.rect_filled(picture, 4.0 * k, ROW_BG);
                let initial: String = e.name.chars().take(1).collect();
                outlined_glyphs_centered(&p, picture.center(), &initial, card_font(20.0 * k), Color32::WHITE);
            }
        }
        if e.count > 1 {
            let c = cell.min + vec2(44.0, 44.0) * k;
            p.circle_filled(c, 14.0 * k, darker.gamma_multiply(0.6));
            gradient_rounded_rect(&p, Rect::from_center_size(c, vec2(24.0, 24.0) * k), 12.0 * k, |q| {
                let t = (((q.x - c.x) + (q.y - c.y)) / (24.0 * k) + 0.5).clamp(0.0, 1.0);
                border.lerp_to_gamma(darker, t)
            });
            outlined_glyphs_centered(&p, c, &e.count.to_string(), card_font(16.0 * k), Color32::WHITE);
        }
        if f.cursor.is_some_and(|c| cell.contains(c)) {
            if let Some(id) = &e.source {
                hover = Some(Hover { card_id: id.clone(), near: cell, left: false, related: false });
            }
        }
    }
    hover
}

/// HDT's max-resources box: black at 67%, rounded 8, padding 8; for each limit a card
/// has changed, HDT's 20-point icon (health, mana, hand) and the value.
#[allow(clippy::too_many_arguments)]
fn resources_panel(ui: &mut Ui, f: &Frame, images: &Images, key: &str, label: &str, placement: &mut Placement, status: &Status, win: Vec2) {
    let mut items: Vec<(&'static str, &'static str, i64)> = Vec::new();
    if let Some(v) = status.max_health {
        items.push(("images/health.png", "♥", v));
    }
    if let Some(v) = status.max_mana {
        items.push(("images/mana.png", "◆", v));
    }
    if let Some(v) = status.max_hand {
        items.push(("images/card-icon-drawn.png", "✋", v));
    }
    if items.is_empty() {
        if !f.edit {
            return;
        }
        items.push(("images/mana.png", "◆", 10));
    }
    let k = widget_scale(placement, win);
    let p = painter(ui, placement.opacity);
    let font = card_font(20.0 * k);
    let galleys: Vec<_> = items.iter().map(|(_, _, v)| p.layout_no_wrap(v.to_string(), font.clone(), Color32::WHITE)).collect();
    let line = galleys.iter().map(|g| g.size().y).fold(20.0 * k, f32::max);
    let width: f32 = galleys.iter().map(|g| (20.0 + 4.0 + 12.0) * k + g.size().x.min(36.0 * k)).sum();
    let size = vec2(width + 16.0 * k, line + 16.0 * k);
    let rect = place(ui, key, label, placement, win, size, f.edit);
    p.rect_filled(rect, 8.0 * k, Color32::from_black_alpha(0xAA));
    let mut x = rect.left() + 8.0 * k;
    for ((name, glyph, _), galley) in items.iter().zip(galleys) {
        let icon = Rect::from_min_size(pos2(x, rect.center().y - 10.0 * k), vec2(20.0, 20.0) * k);
        match images.hdt_embedded(name) {
            Some(t) => {
                p.image(t, icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                p.text(icon.center(), Align2::CENTER_CENTER, *glyph, FontId::proportional(16.0 * k), Color32::WHITE);
            }
        }
        x = icon.right() + 4.0 * k;
        let w = galley.size().x.min(36.0 * k);
        outlined_galley(&p, pos2(x, rect.center().y - galley.size().y / 2.0), galley);
        x += w + 12.0 * k;
    }
}

/// HDT's board attack: its round badge (6.95% of the window's height) with the attack
/// on it (2.04% tall, 0.38% down from the middle).
#[allow(clippy::too_many_arguments)]
fn attack_panel(ui: &mut Ui, f: &Frame, images: &Images, key: &str, label: &str, placement: &mut Placement, attack: i64, win: Vec2) {
    let k = placement.scale.clamp(0.3, 3.0);
    let side = win.y * 0.0695 * k;
    let rect = place(ui, key, label, placement, win, vec2(side, side), f.edit);
    let p = painter(ui, placement.opacity);
    match images.hdt_embedded("images/board_damage.png") {
        Some(t) => {
            p.image(t, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.circle_filled(rect.center(), side / 2.0, Color32::from_rgb(120, 30, 20));
            p.circle_stroke(rect.center(), side / 2.0, Stroke::new(2.0 * k, Color32::from_rgb(200, 160, 80)));
        }
    }
    outlined_glyphs_centered(&p, rect.center() + vec2(0.0, win.y * 0.0038 * k), &attack.to_string(), card_font(win.y * 0.0204 * k * 1.3), Color32::WHITE);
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

/// HDT's Bob's Buddy panel at the top of the game: the chances to win, tie and lose
/// the combat (and of the losing hero dying), the average damage, and a mark when
/// the boards have effects that aren't simulated. While shopping, the last combat's.
fn bobs_buddy_panel(ui: &mut Ui, f: &Frame, odds: Option<(&crate::bobs_buddy::Outcome, bool)>, placement: &mut Placement, always_damage: bool, win: Vec2) {
    let k = widget_scale(placement, win);
    let size = vec2(330.0, 58.0) * k;
    let rect = place(ui, "bobs_buddy", "Bob's Buddy", placement, win, size, f.edit);
    let Some((o, now)) = odds else { return };
    let mut p = painter(ui, placement.opacity);
    if !now {
        p.multiply_opacity(0.75);
    }
    let hovered = f.cursor.is_some_and(|c| rect.expand(4.0).contains(c));
    p.rect_filled(rect, 8.0 * k, Color32::from_rgba_unmultiplied(18, 20, 26, 225));
    p.rect_stroke(rect, 8.0 * k, Stroke::new(1.5 * k, Color32::from_rgb(196, 152, 60)), StrokeKind::Inside);
    let pct = |v: f32| format!("{:.0}%", 100.0 * v);
    let cols = [
        ("WIN", o.win, o.win_lethal, Color32::from_rgb(110, 205, 90)),
        ("TIE", o.tie, 0.0, Color32::from_gray(200)),
        ("LOSS", o.loss, o.loss_lethal, Color32::from_rgb(230, 95, 85)),
    ];
    let w = rect.width() / 3.0;
    for (i, (label, share, lethal, color)) in cols.into_iter().enumerate() {
        let x = rect.left() + w * (i as f32 + 0.5);
        p.text(pos2(x, rect.top() + 12.0 * k), Align2::CENTER_CENTER, label, FontId::proportional(10.5 * k), Color32::from_gray(170));
        outlined_text_font(&p, pos2(x, rect.top() + 30.0 * k), Align2::CENTER_CENTER, &pct(share), card_font(19.0 * k), color);
        if lethal > 0.0 {
            p.text(pos2(x, rect.top() + 47.0 * k), Align2::CENTER_CENTER, format!("{} lethal", pct(lethal)), FontId::proportional(9.5 * k), color);
        }
    }
    let caption = if now { "Bob's Buddy" } else { "Last combat" };
    p.text(rect.left_top() + vec2(8.0, 4.0) * k, Align2::LEFT_TOP, caption, FontId::proportional(9.0 * k), Color32::from_rgb(196, 152, 60));
    if !o.unsupported.is_empty() {
        p.text(rect.right_top() + vec2(-8.0, 4.0) * k, Align2::RIGHT_TOP, "⚠", FontId::proportional(11.0 * k), Color32::from_rgb(240, 190, 70));
    }
    // Below: the average damage, and what isn't simulated.
    if always_damage || hovered {
        let mut lines = vec![format!("Average damage: dealt {:.1} · taken {:.1}", o.damage_dealt, o.damage_taken)];
        if hovered && !o.unsupported.is_empty() {
            lines.push(format!("Not simulated: {}", o.unsupported.join(", ")));
        }
        let text = lines.join("\n");
        let galley = p.layout(text, FontId::proportional(11.0 * k), Color32::from_gray(220), rect.width() - 16.0 * k);
        let r = Rect::from_min_size(pos2(rect.left(), rect.bottom() + 3.0 * k), vec2(rect.width(), galley.size().y + 10.0 * k));
        p.rect_filled(r, 6.0 * k, Color32::from_rgba_unmultiplied(18, 20, 26, 215));
        p.galley(r.min + vec2(8.0, 5.0) * k, galley, Color32::from_gray(220));
    }
}

/// HDT's mulligan guide, from your own games with the deck: over each card while you
/// choose, then over the hand you'll start with, the card's rank among the deck's, your
/// win rate with it in your opening hand, and how often you keep it. Placed as HDT
/// places its own: a row 1020 wide (at 1080 high) centered on the cards.
fn mulligan_guide(ui: &Ui, guide: &crate::mulligan::Guide, hand: &[String], win: Vec2) {
    let s = win.y / 1080.0;
    let p = painter(ui, 1.0);
    let gold = Color32::from_rgb(196, 152, 60);
    let bg = Color32::from_rgba_unmultiplied(18, 20, 26, 230);
    let pct = |v: f64| format!("{:.0}%", 100.0 * v);
    let center = win.x / 2.0 + 3.0 * s;

    // What it's worked out from, under the cards (where HDT puts its message).
    let caption = match guide.win_rate() {
        Some(rate) => trf("Mulligan guide · {} games with this deck · {} won", &[&guide.games, &pct(rate)]),
        None => tr("Mulligan guide · no games with this deck yet").to_string(),
    };
    let size = chip_size(&p, &caption, 13.0 * s);
    chip(&p, pos2(center + 369.0 * s - size.x / 2.0, 1067.0 * s - size.y), &caption, 13.0 * s, gold, bg);
    if guide.games == 0 {
        return;
    }

    let base = guide.win_rate().unwrap_or(0.5);
    let ranked = guide.ranked();
    let n = hand.len() as f32;
    let box_size = vec2(204.0, 60.0) * s;
    // Smaller type for a phrase too long for its place (some languages' words are).
    let fit = |text: &str, size: f32, width: f32| {
        let w = p.layout_no_wrap(text.to_string(), FontId::proportional(size), Color32::WHITE).size().x;
        FontId::proportional(if w > width { size * width / w } else { size })
    };
    for (i, card) in hand.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
        let x = center + (-510.0 + 1020.0 * (i as f32 + 0.5) / n) * s;
        let r = Rect::from_center_size(pos2(x, 285.0 * s + box_size.y / 2.0), box_size);
        p.rect_filled(r, 8.0 * s, bg);
        p.rect_stroke(r, 8.0 * s, Stroke::new(1.5 * s, gold), StrokeKind::Inside);
        let stats = guide.cards.get(card).copied().unwrap_or_default();
        let rank = ranked.iter().position(|c| c == card).map(|i| format!("#{}", i + 1));
        let win_rate = stats.win_rate();
        // Better or worse than the deck does overall, by more than a little.
        let color = match win_rate.map(|w| w - base) {
            Some(d) if d > 0.03 => GOOD,
            Some(d) if d < -0.03 => ERROR,
            _ => Color32::WHITE,
        };
        let cols = [
            (tr("Rank"), rank.unwrap_or_else(|| "–".into()), gold, -66.0),
            (tr("Wins"), win_rate.map_or_else(|| "–".into(), pct), color, 0.0),
            (tr("Kept"), stats.keep_rate().map_or_else(|| "–".into(), pct), Color32::from_gray(225), 66.0),
        ];
        for (label, value, color, dx) in cols {
            let cx = r.center().x + dx * s;
            p.text(pos2(cx, r.top() + 11.0 * s), Align2::CENTER_CENTER, label, fit(label, 10.0 * s, 64.0 * s), Color32::from_gray(165));
            outlined_text_font(&p, pos2(cx, r.top() + 30.0 * s), Align2::CENTER_CENTER, &value, card_font(18.0 * s), color);
        }
        let games = if stats.games == 0 { tr("Not seen yet").to_string() } else { trf("{} games", &[&stats.games]) };
        let font = fit(&games, 9.5 * s, box_size.x - 12.0 * s);
        p.text(pos2(r.center().x, r.top() + 49.0 * s), Align2::CENTER_CENTER, games, font, Color32::from_gray(165));
    }
}

/// Every tribe minions in the Battlegrounds pool can have.
pub fn bg_all_tribes(db: &CardDb) -> Vec<String> {
    let mut all: Vec<String> = db
        .battlegrounds_minions_any()
        .flat_map(|c| c.races.iter().cloned())
        .filter(|r| r != "ALL" && r != "INVALID")
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    all.sort();
    all
}

/// HDT's Battlegrounds session recap: the lobby's tribes and those left out, then the
/// session's latest games (hero and place, a crown for a win; the final board on hover).
fn bg_session_panel(ui: &mut Ui, f: &Frame, images: &Images, placement: &mut Placement, (tribes_on, banned_on, games_on): (bool, bool, bool), win: Vec2) {
    let k = widget_scale(placement, win);
    let w = 270.0 * k;
    let lobby: Vec<String> = f.view.bg_tribes.clone().filter(|_| f.view.in_game).or_else(|| f.session.last().map(|g| g.bg_tribes.clone())).unwrap_or_default();
    let banned: Vec<String> = if lobby.is_empty() { Vec::new() } else { bg_all_tribes(f.db).into_iter().filter(|t| !lobby.contains(t)).collect() };
    let games: Vec<&crate::store::GameRecord> = f.session.iter().rev().take(10).collect();
    let (title_h, row_h, label_h, emblem) = (30.0 * k, 26.0 * k, 20.0 * k, 34.0 * k);
    let mut h = title_h + 8.0 * k;
    let show_tribes = tribes_on && !lobby.is_empty();
    let show_banned = banned_on && !banned.is_empty();
    if show_tribes {
        h += label_h + emblem + 6.0 * k;
    }
    if show_banned {
        h += label_h + emblem + 6.0 * k;
    }
    if games_on {
        h += label_h + games.len().max(1) as f32 * row_h + 4.0 * k;
    }
    let rect = place(ui, "bg_session", "Session", placement, win, vec2(w, h), f.edit);
    let p = painter(ui, placement.opacity);
    p.rect_filled(rect, 8.0 * k, Color32::from_rgba_unmultiplied(20, 22, 28, 225));
    p.rect_stroke(rect, 8.0 * k, Stroke::new(1.0, Color32::from_rgb(120, 100, 60)), StrokeKind::Inside);
    let placed: Vec<u32> = f.session.iter().filter_map(|g| g.placement).collect();
    let average = if placed.is_empty() { String::new() } else { format!(" · avg {:.1}", placed.iter().sum::<u32>() as f32 / placed.len() as f32) };
    let title = format!("Session · {} games{average}", f.session.len());
    outlined_text_font(&p, pos2(rect.left() + 10.0 * k, rect.top() + title_h / 2.0 + 2.0 * k), Align2::LEFT_CENTER, &title, card_font(15.0 * k), Color32::WHITE);
    let mut y = rect.top() + title_h + 4.0 * k;
    let label = |p: &Painter, y: f32, text: &str| {
        p.text(pos2(rect.left() + 10.0 * k, y + label_h / 2.0), Align2::LEFT_CENTER, text, FontId::proportional(12.0 * k), Color32::from_gray(170));
    };
    let emblems = |p: &Painter, y: f32, tribes: &[String], out: bool| {
        for (i, t) in tribes.iter().enumerate() {
            let r = Rect::from_min_size(pos2(rect.left() + 10.0 * k + i as f32 * (emblem + 6.0 * k), y), vec2(emblem, emblem));
            let tint = if out { Color32::from_gray(110) } else { Color32::WHITE };
            match tribe_picture(t).and_then(|file| images.user_picture(file)) {
                Some(tex) => {
                    p.image(tex, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                }
                None => {
                    p.circle_filled(r.center(), emblem / 2.0, Color32::from_rgb(40, 66, 116));
                    let short: String = type_title(t).chars().take(2).collect();
                    p.text(r.center(), Align2::CENTER_CENTER, short, FontId::proportional(13.0 * k), tint);
                }
            }
            if out {
                let s = Stroke::new(2.5 * k, Color32::from_rgb(210, 60, 50));
                p.line_segment([r.left_top() + vec2(4.0, 4.0) * k, r.right_bottom() - vec2(4.0, 4.0) * k], s);
            }
            if f.cursor.is_some_and(|c| r.contains(c)) {
                p.text(r.center_bottom() + vec2(0.0, 2.0 * k), Align2::CENTER_TOP, type_title(t), FontId::proportional(11.0 * k), Color32::WHITE);
            }
        }
    };
    if show_tribes {
        label(&p, y, "In this lobby");
        emblems(&p, y + label_h, &lobby, false);
        y += label_h + emblem + 6.0 * k;
    }
    if show_banned {
        label(&p, y, "Left out");
        emblems(&p, y + label_h, &banned, true);
        y += label_h + emblem + 6.0 * k;
    }
    if !games_on {
        return;
    }
    label(&p, y, "Latest games");
    y += label_h;
    if games.is_empty() {
        p.text(pos2(rect.left() + 10.0 * k, y + row_h / 2.0), Align2::LEFT_CENTER, "No games yet", FontId::proportional(12.0 * k), Color32::from_gray(150));
    }
    let mut board: Option<(Rect, &crate::store::GameRecord)> = None;
    for g in games {
        let r = Rect::from_min_size(pos2(rect.left() + 4.0 * k, y), vec2(w - 8.0 * k, row_h));
        let hovered = f.cursor.is_some_and(|c| r.contains(c));
        if hovered {
            p.rect_filled(r, 4.0 * k, Color32::from_white_alpha(18));
            board = Some((r, g));
        }
        let place_n = g.placement.unwrap_or(0);
        let won = if g.duos { place_n <= 2 } else { place_n <= 4 };
        if place_n == 1 {
            p.text(pos2(r.left() + 8.0 * k, r.center().y), Align2::LEFT_CENTER, "♛", FontId::proportional(15.0 * k), Color32::from_rgb(240, 200, 70));
        }
        let hero = f.db.name(&g.player_hero);
        p.text(pos2(r.left() + 28.0 * k, r.center().y), Align2::LEFT_CENTER, hero, FontId::proportional(13.0 * k), Color32::WHITE);
        let color = if place_n == 0 { Color32::from_gray(150) } else if won { Color32::from_rgb(110, 200, 90) } else { Color32::from_rgb(220, 90, 80) };
        let text = if place_n == 0 { "–".to_string() } else { format!("#{place_n}") };
        p.text(pos2(r.right() - 8.0 * k, r.center().y), Align2::RIGHT_CENTER, text, ui_semibold(14.0 * k), color);
        y += row_h;
    }
    // The final board of the game under the mouse, beside the panel.
    if let Some((row, g)) = board {
        let (mw, mh) = (64.0 * k, 75.0 * k);
        let n = g.bg_board.len().max(1) as f32;
        let size = vec2(n * (mw + 2.0 * k) + 14.0 * k, mh + 30.0 * k);
        let left = if rect.left() - size.x - 6.0 * k >= 0.0 { rect.left() - size.x - 6.0 * k } else { rect.right() + 6.0 * k };
        let top = (row.center().y - size.y / 2.0).clamp(0.0, (win.y - size.y).max(0.0));
        let r = Rect::from_min_size(pos2(left, top), size);
        let p = pop_painter(ui, "bg_final_board", &g.start, row.left_center());
        p.rect_filled(r, 8.0 * k, Color32::from_rgba_unmultiplied(20, 22, 28, 240));
        p.text(r.left_top() + vec2(8.0, 6.0) * k, Align2::LEFT_TOP, "Final board", FontId::proportional(12.0 * k), Color32::from_gray(190));
        if g.bg_board.is_empty() {
            p.text(r.center() + vec2(0.0, 8.0 * k), Align2::CENTER_CENTER, "No minions", FontId::proportional(12.0 * k), Color32::from_gray(150));
        }
        for (i, id) in g.bg_board.iter().enumerate() {
            if let Some(card) = f.db.get(id) {
                let m = Rect::from_min_size(pos2(r.left() + 7.0 * k + i as f32 * (mw + 2.0 * k), r.top() + 24.0 * k), vec2(mw, mh));
                game_minion(&p, images, m, card, card.tech_level.unwrap_or(1), mw / 180.0);
            }
        }
    } else {
        pop_reset(ui, "bg_final_board");
    }
}

/// What the Battlegrounds tier panel has open: one tier's minions as card bars, or the
/// minion book.
#[derive(Clone, Copy, PartialEq)]
enum TierList {
    One(u32),
    Book,
}

/// A tier's minions: a tribe label, then that tribe's minions as card bars.
type TierLines = Vec<(Option<String>, Option<Row>)>;

/// The game's tier shields, from HDT's program.
const TIER_PICTURES: [&str; 7] = [
    "resources/tier-1.png",
    "resources/tier-2.png",
    "resources/tier-3.png",
    "resources/tier-4.png",
    "resources/tier-5.png",
    "resources/tier-6.png",
    "resources/tier-7.png",
];

/// The Battlegrounds tier panel: your tavern tier and the turn, the book button and
/// tier buttons up to the lobby's highest tier. Hovering a tier lists its minions as
/// HDT's card bars, grouped by tribe; hovering the book opens the minion book, like the
/// game's. Either stays open while the cursor is on it, and hovering a minion there
/// shows its card.
fn battlegrounds_panel(ui: &mut Ui, f: &Frame, images: &Images, style: &RowStyle, placement: &mut Placement, win: Vec2) -> Option<Hover> {
    let k = widget_scale(placement, win);
    let button = 34.0 * k;
    let gap = 4.0 * k;
    // The game's book button is 81 x 52.
    let book = vec2(button * 81.0 / 52.0, button);
    let max_tier = if f.view.bg_max_tier > 0 { f.view.bg_max_tier.min(7) as u32 } else { 7 };
    let size = vec2(book.x + gap + max_tier as f32 * (button + gap) - gap, 30.0 * k + button);
    let rect = place(ui, "battlegrounds", "Battlegrounds", placement, win, size, f.edit);
    let p = painter(ui, placement.opacity);
    let header = if f.view.in_game { format!("Tavern tier {} · Turn {}", f.view.bg_tier.max(1), f.view.bg_turn.max(1)) } else { "Battlegrounds".to_string() };
    outlined_text_font(&p, rect.left_top(), Align2::LEFT_TOP, &header, card_font(18.0 * k), Color32::WHITE);
    let over = |r: Rect| f.cursor.is_some_and(|c| r.contains(c));
    // What was open last frame, and the area that keeps it open.
    let id = egui::Id::unique("bg_tier_list");
    let book_state = egui::Id::unique("bg_book_state");
    let last: Option<(TierList, Rect)> = ui.ctx().data(|d| d.get_temp(id));
    let row_top = rect.top() + 30.0 * k;
    let book_rect = Rect::from_min_size(pos2(rect.left(), row_top), book);
    let mut open = over(book_rect).then_some((TierList::Book, book_rect));
    let mut buttons = Vec::new();
    for tier in 1..=max_tier {
        let r = Rect::from_min_size(pos2(book_rect.right() + gap + (tier - 1) as f32 * (button + gap), row_top), vec2(button, button));
        if over(r) {
            open = Some((TierList::One(tier), r));
        }
        buttons.push((tier, r));
    }
    if open.is_none() {
        open = last.filter(|(_, keep)| over(*keep)).map(|(list, _)| {
            let anchor = match list {
                TierList::Book => book_rect,
                TierList::One(tier) => buttons.iter().find(|(t, _)| *t == tier).map_or(book_rect, |(_, r)| *r),
            };
            (list, anchor)
        });
    }
    let book_open = open.is_some_and(|(list, _)| list == TierList::Book);
    // The game's own book button when it's been saved from the screen, else a drawn one.
    match images.user_picture("bg_book.png") {
        Some(t) => {
            if book_open {
                p.rect_filled(book_rect.expand(2.0 * k), book_rect.height() * 0.42, Color32::from_rgba_unmultiplied(240, 195, 72, 120));
            }
            p.image(t, book_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => book_button(&p, book_rect, k, book_open),
    }
    for &(tier, r) in &buttons {
        let current = i64::from(tier) == f.view.bg_tier;
        let lit = open.is_some_and(|(list, _)| list == TierList::One(tier));
        // HDT's dark count-box grey, the current tier in gold.
        let fill = if current { Color32::from_rgb(150, 110, 30) } else { Color32::from_rgba_unmultiplied(0x23, 0x27, 0x2A, 0xE6) };
        p.rect_filled(r, 6.0 * k, fill);
        let rim = if lit { Color32::from_rgb(240, 195, 72) } else { Color32::from_rgb(0x14, 0x16, 0x17) };
        p.rect_stroke(r, 6.0 * k, Stroke::new(2.0 * k, rim), StrokeKind::Inside);
        outlined_glyphs_centered(&p, r.center(), &tier.to_string(), card_font(18.0 * k), Color32::from_rgb(240, 195, 72));
    }
    let Some((list, anchor)) = open else {
        ui.ctx().data_mut(|d| {
            d.remove::<(TierList, Rect)>(id);
            d.remove::<BookState>(book_state);
        });
        return None;
    };
    let (keep, hover) = match list {
        TierList::Book => minion_book(ui, f, images, rect, book_rect, max_tier, book_state, win),
        TierList::One(tier) => {
            ui.ctx().data_mut(|d| d.remove::<BookState>(book_state));
            tier_bars(ui, f, images, style, placement, rect, anchor, tier, k, win)
        }
    };
    ui.ctx().data_mut(|d| d.insert_temp(id, (list, keep)));
    hover
}

/// One tier's minions as card bars below its button, squeezed to fit the screen's
/// height; the area that keeps it open, and the card hovered.
#[allow(clippy::too_many_arguments)]
fn tier_bars(ui: &Ui, f: &Frame, images: &Images, style: &RowStyle, placement: &Placement, panel: Rect, anchor: Rect, tier: u32, k: f32, win: Vec2) -> (Rect, Option<Hover>) {
    let s = placement.scale.clamp(0.3, 3.0);
    let top = panel.bottom() + 6.0 * k;
    let lines = tier_lines(f, tier);
    let (width, bar, label_h) = (BAR_W * s, BAR_PITCH * s, 20.0 * k);
    let full = lines_height(&lines, bar, label_h).max(1.0);
    let fit = ((win.y - top - 4.0) / full).clamp(0.3, 1.0);
    let column = Rect::from_min_size(pos2(anchor.left().min(win.x - width - 4.0), top), vec2(width, full * fit));
    let p = ui.painter();
    p.rect_filled(column.expand(4.0), 6.0, Color32::from_black_alpha(200));
    let hover = draw_tier_lines(p, images, style, f, column, &lines, bar * fit, label_h * fit, k * fit.max(0.7))
        .map(|card_id| Hover { card_id, near: column, left: column.center().x > win.x / 2.0, related: false });
    let keep = column.union(Rect::from_min_max(anchor.left_top(), pos2(anchor.right(), top))).expand(6.0 * k);
    (keep, hover)
}

/// A tier's minions in the pool, a label for each tribe (the tier where the cost would be).
fn tier_lines(f: &Frame, tier: u32) -> TierLines {
    // Each minion under a tribe of it that's in the lobby, tribes in order.
    let lobby = f.view.bg_tribes.as_deref();
    let mut minions: Vec<(String, &crate::cards::Card)> = f
        .db
        .battlegrounds_minions(tier, f.view.bg_duos, lobby)
        .into_iter()
        .map(|m| {
            let race = m.races.iter().find(|r| lobby.is_none_or(|t| t.contains(r) || *r == "ALL")).or(m.races.first());
            (race.map(|r| class_name(r)).unwrap_or_else(|| "No tribe".into()), m)
        })
        .collect();
    minions.sort_by(|a, b| (b.0 == "No tribe").cmp(&(a.0 == "No tribe")).then_with(|| a.0.cmp(&b.0)).then_with(|| a.1.name.cmp(&b.1.name)));
    let mut lines: TierLines = Vec::new();
    let mut last_tribe = None;
    for (tribe, m) in minions {
        if last_tribe.as_ref() != Some(&tribe) {
            lines.push((Some(tribe.clone()), None));
            last_tribe = Some(tribe);
        }
        lines.push((None, Some(Row { cost: tier as i32, ..crate::tracker::make_row(f.db, &m.id, 1) })));
    }
    lines
}

fn lines_height(lines: &TierLines, bar: f32, label_h: f32) -> f32 {
    lines.iter().map(|(label, _)| if label.is_some() { label_h } else { bar }).sum()
}

/// Draws a tier's lines down `column`; the card under the cursor, if any.
#[allow(clippy::too_many_arguments)]
fn draw_tier_lines(p: &Painter, images: &Images, style: &RowStyle, f: &Frame, column: Rect, lines: &TierLines, bar: f32, label_h: f32, k: f32) -> Option<String> {
    let mut y = column.top();
    let mut hovered_card = None;
    for (label, row) in lines {
        if let Some(label) = label {
            outlined_text_font(p, pos2(column.center().x, y + label_h / 2.0), Align2::CENTER_CENTER, label, card_font(14.0 * k), Color32::WHITE);
            y += label_h;
        }
        if let Some(row) = row {
            let rr = Rect::from_min_size(pos2(column.left(), y), vec2(column.width(), bar));
            let hovered = f.cursor.is_some_and(|c| rr.contains(c));
            card_row(p, images, rr, row, style, hovered);
            if hovered {
                hovered_card = Some(row.card_id.clone());
            }
            y += bar;
        }
    }
    hovered_card
}

/// What the minion book shows: one tier or all, one type or all, and how far the
/// middle is scrolled.
type BookState = (Option<u32>, Option<String>, f32);

/// The game's own pictures of a type's emblem, when they've been saved from the
/// screen (see `minion_book`): the tribes, the "All" group, Neutral, and all types.
fn tribe_picture(key: &str) -> Option<&'static str> {
    Some(match key {
        "TYPES_ALL" => "bg_tribe_TYPES_ALL.png",
        "ALL" => "bg_tribe_ALL.png",
        "NEUTRAL" => "bg_tribe_NEUTRAL.png",
        "ABERRATION" => "bg_tribe_ABERRATION.png",
        "BEAST" => "bg_tribe_BEAST.png",
        "DEMON" => "bg_tribe_DEMON.png",
        "DRAGON" => "bg_tribe_DRAGON.png",
        "ELEMENTAL" => "bg_tribe_ELEMENTAL.png",
        "MECHANICAL" => "bg_tribe_MECHANICAL.png",
        "MURLOC" => "bg_tribe_MURLOC.png",
        "NAGA" => "bg_tribe_NAGA.png",
        "PIRATE" => "bg_tribe_PIRATE.png",
        "QUILBOAR" => "bg_tribe_QUILBOAR.png",
        "UNDEAD" => "bg_tribe_UNDEAD.png",
        _ => return None,
    })
}

/// A type's section title, as the game writes it.
fn type_title(key: &str) -> String {
    match key {
        "ALL" => "All".into(),
        "NEUTRAL" => "Neutral".into(),
        "ABERRATION" => "Aberrations".into(),
        "BEAST" => "Beasts".into(),
        "DEMON" => "Demons".into(),
        "DRAGON" => "Dragons".into(),
        "ELEMENTAL" => "Elementals".into(),
        "MECHANICAL" => "Mechs".into(),
        "MURLOC" => "Murlocs".into(),
        "PIRATE" => "Pirates".into(),
        "NAGA" | "QUILBOAR" | "UNDEAD" => class_name(key),
        r => class_name(r),
    }
}

/// The minion book, exactly where and as the game shows its own: tier shields down
/// the left (hover one to pick that tier, the crown for all), the minions in the
/// middle as the game draws them, grouped by type, and the types down the right (hover
/// one for only that type); the middle scrolls by running the cursor along the groove
/// on its right. Positions are the game's, measured on a 2560 x 1440 screen and scaled
/// with the window like the game's own. The frame, the type emblems and the crown
/// shield are the game's pictures when they've been saved from the screen into the
/// data folder's "pictures" (bg_book_frame.png and the rest; they stay on this PC),
/// else drawn. Returns the area that keeps it open, and the minion hovered.
#[allow(clippy::too_many_arguments)]
fn minion_book(ui: &Ui, f: &Frame, images: &Images, _panel: Rect, book: Rect, max_tier: u32, state: egui::Id, win: Vec2) -> (Rect, Option<Hover>) {
    let u = win.y / 1440.0;
    let g = |x: f32, y: f32| pos2(win.x / 2.0 + (x - 1280.0) * u, y * u);
    let gr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(g(x0, y0), g(x1, y1));
    let over = |r: Rect| f.cursor.is_some_and(|c| r.contains(c));
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let (mut tier, mut tribe, mut scroll): BookState = ui.ctx().data(|m| m.get_temp(state)).unwrap_or((None, None, 0.0));
    let p = ui.painter();
    let hdt = |name: &'static str, r: Rect, tint: Color32| images.hdt_embedded(name).map(|t| p.image(t, r, full, tint)).is_some();
    let mine = |name: &'static str, r: Rect, tint: Color32| images.user_picture(name).map(|t| p.image(t, r, full, tint)).is_some();

    // The pool, and the lobby's types: the tribes, then "All" and Neutral, as the game lists them.
    let minions: Vec<(u32, &crate::cards::Card)> =
        (1..=max_tier).flat_map(|t| f.db.battlegrounds_minions(t, f.view.bg_duos, f.view.bg_tribes.as_deref()).into_iter().map(move |c| (t, c))).collect();
    let lobby = f.view.bg_tribes.as_deref();
    let groups = |c: &crate::cards::Card| -> Vec<String> {
        if c.races.iter().any(|r| r == "ALL") {
            vec!["ALL".into()]
        } else if c.races.is_empty() {
            vec!["NEUTRAL".into()]
        } else {
            c.races.iter().filter(|r| lobby.is_none_or(|t| t.contains(r))).cloned().collect()
        }
    };
    let mut tribes: Vec<String> = match lobby {
        Some(t) => t.to_vec(),
        None => minions.iter().flat_map(|(_, c)| c.races.iter().filter(|r| *r != "ALL").cloned()).collect(),
    };
    tribes.sort_by_key(|r| type_title(r));
    tribes.dedup();
    let mut kinds = tribes.clone();
    kinds.extend(["ALL".to_string(), "NEUTRAL".to_string()]);

    // The frame.
    let frame = gr(290.0, 30.0, 2230.0, 1335.0);
    if !mine("bg_book_frame.png", frame, Color32::WHITE) {
        let wood = gr(300.0, 161.0, 2217.0, 1311.0);
        p.rect_filled(wood.expand(3.0 * u), 16.0 * u, Color32::from_black_alpha(200));
        gradient_rounded_rect(p, wood, 14.0 * u, |pos| mix_rgb([128, 88, 50], [74, 47, 25], (pos.y - wood.top()) / wood.height()));
        for side in [gr(362.0, 215.0, 668.0, 1245.0), gr(1857.0, 215.0, 2165.0, 1245.0)] {
            p.rect_filled(side, 14.0 * u, Color32::from_rgb(36, 23, 14));
        }
        let middle = gr(733.0, 239.0, 1741.0, 1246.0);
        p.rect_filled(middle, 24.0 * u, Color32::from_rgb(66, 40, 92));
        p.rect_filled(gr(1790.0, 265.0, 1828.0, 1250.0), 8.0 * u, Color32::from_rgb(24, 15, 10));
        let slate = |r: Rect, text: &str| {
            p.rect_filled(r, r.height() * 0.4, Color32::from_rgb(54, 50, 94));
            outlined_text_font(p, r.center(), Align2::CENTER_CENTER, text, card_font(30.0 * u), Color32::from_rgb(240, 230, 210));
        };
        slate(gr(395.0, 205.0, 660.0, 255.0), "Tiers");
        slate(gr(1885.0, 205.0, 2150.0, 255.0), "Types");
        let title = gr(905.0, 142.0, 1585.0, 220.0);
        p.rect_filled(title, 10.0 * u, Color32::from_rgb(210, 194, 150));
        p.text(title.center(), Align2::CENTER_CENTER, "Minions", card_font(40.0 * u), Color32::from_rgb(52, 34, 20));
    }

    // Tiers: the crown for all, then each tier's shield, two to a row.
    let shields: Vec<Option<u32>> = std::iter::once(None).chain((1..=max_tier).map(Some)).collect();
    for (i, t) in shields.iter().enumerate() {
        let c = g(446.0 + 152.0 * (i % 2) as f32, 365.0 + 155.0 * (i / 2) as f32);
        let r = Rect::from_center_size(c, vec2(103.0, 111.0) * u);
        if over(r) && tier != *t {
            tier = *t;
            scroll = 0.0;
        }
        let drawn = match t {
            Some(n) => hdt(TIER_PICTURES[*n as usize - 1], r, Color32::WHITE),
            None => mine("bg_tier_all.png", Rect::from_center_size(c, vec2(106.0, 114.0) * u), Color32::WHITE),
        };
        if !drawn {
            p.rect_filled(r.shrink(10.0 * u), 12.0 * u, Color32::from_rgb(150, 30, 120));
            let label = t.map_or_else(|| "All".to_string(), |n| n.to_string());
            outlined_glyphs_centered(p, c, &label, card_font(32.0 * u), Color32::from_rgb(240, 195, 72));
        }
        // The one shown glows gold, your tavern tier white.
        let glow = Rect::from_center_size(c, vec2(113.0, 121.0) * u);
        if tier == *t {
            hdt("resources/tier-glow.png", glow, Color32::WHITE);
        } else if t.is_some_and(|n| i64::from(n) == f.view.bg_tier) && !mine("bg_tier_glow_white.png", glow, Color32::WHITE) {
            hdt("resources/tier-glow.png", glow, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
        }
    }

    // Types: all types, the lobby's tribes, "All", Neutral.
    let types: Vec<Option<String>> = std::iter::once(None).chain(kinds.iter().cloned().map(Some)).collect();
    for (i, t) in types.iter().enumerate() {
        let c = g(1940.0 + 137.0 * (i % 2) as f32, 367.0 + 133.3 * (i / 2) as f32);
        let r = Rect::from_center_size(c, Vec2::splat(120.0 * u));
        if over(r.shrink(4.0 * u)) && tribe != *t {
            tribe = t.clone();
            scroll = 0.0;
        }
        let key = t.as_deref().unwrap_or("TYPES_ALL");
        if !tribe_picture(key).is_some_and(|pic| mine(pic, r, Color32::WHITE)) {
            // Not saved from the game yet: a minion of that type as an engraving, in the
            // emblems' metal ring.
            let radius = 54.0 * u;
            let face = minions.iter().filter(|(_, m)| t.as_ref().is_none_or(|t| groups(m).contains(t))).min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
            match face.and_then(|(_, m)| images.emblem_standin(&m.id)) {
                Some(tex) => {
                    p.image(tex, Rect::from_center_size(c, Vec2::splat(radius * 2.0)), full, Color32::WHITE);
                }
                None => {
                    p.circle_filled(c, radius, Color32::from_rgb(30, 42, 74));
                }
            }
            p.circle_stroke(c, radius, Stroke::new(8.0 * u, Color32::from_rgb(150, 146, 138)));
            p.circle_stroke(c, radius - 5.0 * u, Stroke::new(2.0 * u, Color32::from_black_alpha(160)));
        }
        // The chosen one: the game's glow round it (saved with the frame), or a drawn ring.
        if tribe == *t && !mine("bg_tribe_glow.png", Rect::from_center_size(c, Vec2::splat(160.0 * u)), Color32::WHITE) {
            p.circle_stroke(c, 59.0 * u, Stroke::new(5.0 * u, Color32::from_rgb(255, 176, 74)));
            p.circle_stroke(c, 64.0 * u, Stroke::new(5.0 * u, Color32::from_rgba_unmultiplied(255, 190, 110, 90)));
        }
    }

    // The middle: the chosen minions by type (one type picked brings the "All" type's
    // minions along), lowest tier first, four to a row.
    let sections: Vec<(String, Vec<(u32, &crate::cards::Card)>)> = kinds
        .iter()
        .filter(|k| tribe.as_ref().is_none_or(|t| t == *k))
        .map(|k| {
            let picked = |m: &crate::cards::Card| {
                let gs = groups(m);
                gs.contains(k) || (tribe.is_some() && *k != "NEUTRAL" && *k != "ALL" && gs == ["ALL"])
            };
            let mut ms: Vec<(u32, &crate::cards::Card)> = minions.iter().filter(|(t, m)| tier.is_none_or(|x| x == *t) && picked(m)).copied().collect();
            ms.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
            (k.clone(), ms)
        })
        .filter(|(_, ms)| !ms.is_empty())
        .collect();
    let area = gr(733.0, 239.0, 1741.0, 1246.0);
    // In the game's units: a section is its header (150) and its rows (350 each).
    let content: f32 = sections.iter().map(|(_, ms)| 150.0 + ms.len().div_ceil(4) as f32 * 350.0).sum::<f32>() + 40.0;
    let max_scroll = (content - (1246.0 - 239.0)).max(0.0);
    // The groove: the cursor's height along it is how far down the middle is.
    let groove = gr(1782.0, 265.0, 1836.0, 1250.0);
    if max_scroll > 0.0 {
        if over(groove.expand2(vec2(16.0 * u, 0.0))) {
            let at = f.cursor.map_or(0.0, |c| (c.y - g(0.0, 325.0).y) / (g(0.0, 1190.0).y - g(0.0, 325.0).y));
            scroll = at.clamp(0.0, 1.0) * max_scroll;
        }
        scroll = scroll.clamp(0.0, max_scroll);
        let thumb = g(1810.0, 325.0 + (1190.0 - 325.0) * scroll / max_scroll);
        // The game's own diamond when it's been saved, else a drawn one.
        if !mine("bg_book_thumb.png", Rect::from_center_size(thumb, vec2(36.0, 88.0) * u), Color32::WHITE) {
            let (w, h) = (14.0 * u, 40.0 * u);
            let diamond = vec![thumb + vec2(0.0, -h), thumb + vec2(w, 0.0), thumb + vec2(0.0, h), thumb + vec2(-w, 0.0)];
            p.add(egui::Shape::convex_polygon(diamond, Color32::from_rgb(214, 170, 64), Stroke::new(1.5 * u, Color32::from_rgb(96, 64, 22))));
            let shine = vec![thumb + vec2(0.0, -h * 0.85), thumb + vec2(w * 0.45, 0.0), thumb + vec2(0.0, h * 0.85)];
            p.add(egui::Shape::convex_polygon(shine, Color32::from_rgb(246, 218, 130), Stroke::NONE));
        }
    } else {
        scroll = 0.0;
    }
    let clipped = p.with_clip_rect(area);
    let mut top = 300.0 - scroll;
    let mut hovered = None;
    for (kind, ms) in &sections {
        // The header: the game's gold outline (or a drawn one) with the type's name.
        let plate = gr(890.0, top, 1600.0, top + 110.0);
        if plate.intersects(area) {
            let drawn = images.user_picture("bg_book_header.png").map(|t| clipped.image(t, plate, full, Color32::WHITE)).is_some();
            if !drawn {
                let inner = gr(1000.0, top + 22.0, 1490.0, top + 86.0);
                clipped.rect_stroke(inner, 22.0 * u, Stroke::new(4.0 * u, Color32::from_rgb(170, 140, 90)), StrokeKind::Inside);
            }
            let text = clipped.layout_no_wrap(type_title(kind), card_font(40.0 * u), Color32::from_rgb(205, 150, 222));
            let at = g(1245.0, top + 52.0) - text.size() / 2.0;
            clipped.galley(at + vec2(0.0, 2.0 * u), clipped.layout_no_wrap(type_title(kind), card_font(40.0 * u), Color32::from_black_alpha(120)), Color32::WHITE);
            clipped.galley(at, text, Color32::WHITE);
        }
        for (i, (t, m)) in ms.iter().enumerate() {
            let (col, row) = ((i % 4) as f32, (i / 4) as f32);
            let r = gr(718.0 + 245.0 * col, top + 126.0 + 350.0 * row, 1018.0 + 245.0 * col, top + 476.0 + 350.0 * row);
            if !r.intersects(area) {
                continue;
            }
            game_minion(&clipped, images, r, m, *t, u);
            let oval = Rect::from_min_max(r.min + vec2(57.0, 36.0) * u, r.min + vec2(245.0, 297.0) * u);
            if over(oval) && over(area) {
                hovered = Some((m.id.clone(), oval));
            }
        }
        top += 150.0 + ms.len().div_ceil(4) as f32 * 350.0;
    }
    ui.ctx().data_mut(|m| m.insert_temp(state, (tier, tribe, scroll)));
    let keep = gr(300.0, 40.0, 2217.0, 1323.0).union(Rect::from_min_max(book.left_top(), pos2(book.right(), g(0.0, 170.0).y))).expand(6.0);
    let hover = hovered.map(|(card_id, r)| Hover { card_id, near: r, left: r.center().x > win.x / 2.0, related: false });
    (keep, hover)
}

/// A Battlegrounds minion as the game draws it, from HDT's pieces of it (all 300 x 350,
/// stacked in `r`): the portrait in the oval frame with the attack and health gems,
/// the taunt shield behind, a mark for its kind of effect, the legendary dragon, the
/// divine shield and reborn glows, and its tier's shield on top.
fn game_minion(p: &Painter, images: &Images, r: Rect, card: &crate::cards::Card, tier: u32, u: f32) {
    let at = |x: f32, y: f32| pos2(r.left() + x / 300.0 * r.width(), r.top() + y / 350.0 * r.height());
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let layer = |name: &'static str| images.hdt_embedded(name).map(|t| p.image(t, r, full, Color32::WHITE)).is_some();
    let has = |m: &str| card.mechanics.iter().any(|x| x == m);
    if has("TAUNT") {
        layer("resources/minion/taunt.png");
    }
    // The art fills the frame's oval opening (x 68-235, y 51-274).
    let (centre, radii) = (at(151.5, 162.5), vec2(84.0 / 300.0 * r.width(), 112.0 / 350.0 * r.height()));
    match images.portrait(&card.id) {
        Some(t) => textured_ellipse(p, t, centre, radii, Rect::from_min_max(pos2(0.24, 0.09), pos2(0.79, 0.83))),
        None => {
            p.add(egui::Shape::ellipse_filled(centre, radii, ROW_BG));
        }
    }
    if !layer("resources/minion/border.png") {
        p.add(egui::Shape::ellipse_stroke(centre, radii, Stroke::new(6.0 * u, Color32::from_rgb(120, 118, 112))));
        p.circle_filled(at(90.0, 242.0), 20.0 / 300.0 * r.width(), Color32::from_rgb(200, 150, 30));
        p.circle_filled(at(207.5, 251.0), 18.0 / 300.0 * r.width(), Color32::from_rgb(190, 40, 30));
    }
    // One mark for the kind of effect, as the game shows under the portrait.
    let mark = if has("DEATHRATTLE") {
        Some("resources/minion/deathrattle.png")
    } else if has("BACON_RALLY") {
        Some("resources/minion/rally.png")
    } else if has("VENOMOUS") {
        Some("resources/minion/venomous.png")
    } else if has("POISONOUS") {
        Some("resources/minion/poisonous.png")
    } else if ["TRIGGER_VISUAL", "END_OF_TURN_TRIGGER", "AVENGE", "START_OF_COMBAT"].iter().any(|m| has(m)) {
        Some("resources/minion/trigger.png")
    } else {
        None
    };
    if let Some(mark) = mark {
        layer(mark);
    }
    if card.elite {
        layer("resources/minion/legendary.png");
    }
    if has("DIVINE_SHIELD") {
        layer("resources/minion/divine-shield.png");
    }
    if has("REBORN") {
        layer("resources/minion/reborn.png");
    }
    let font = card_font(0.105 * r.height());
    outlined_glyphs_centered(p, at(90.0, 242.0), &card.attack.unwrap_or(0).to_string(), font.clone(), Color32::WHITE);
    outlined_glyphs_centered(p, at(207.5, 251.0), &card.health.unwrap_or(0).to_string(), font, Color32::WHITE);
    // The tier's shield, sitting on the top of the frame.
    let badge = Rect::from_center_size(at(150.0, 40.0), vec2(0.24 * r.width(), 0.24 * r.width() * 111.0 / 103.0));
    if let Some(t) = images.hdt_embedded(TIER_PICTURES[(tier.clamp(1, 7) - 1) as usize]) {
        p.image(t, badge, full, Color32::WHITE);
    } else {
        outlined_glyphs_centered(p, badge.center(), &tier.to_string(), card_font(badge.height() * 0.6), Color32::from_rgb(240, 195, 72));
    }
}

/// A picture in an ellipse: `uv` of the texture stretched over the ellipse's box.
fn textured_ellipse(p: &Painter, texture: egui::TextureId, centre: Pos2, radii: Vec2, uv: Rect) {
    let mut mesh = egui::epaint::Mesh::with_texture(texture);
    mesh.vertices.push(egui::epaint::Vertex { pos: centre, uv: uv.center(), color: Color32::WHITE });
    const STEPS: u32 = 48;
    for i in 0..=STEPS {
        let (sin, cos) = (i as f32 / STEPS as f32 * std::f32::consts::TAU).sin_cos();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: centre + vec2(cos * radii.x, sin * radii.y),
            uv: uv.center() + vec2(cos * uv.width() / 2.0, sin * uv.height() / 2.0),
            color: Color32::WHITE,
        });
    }
    for i in 1..=STEPS {
        mesh.add_triangle(0, i, i + 1);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// `a` to `b`, `t` of the way (0-1).
fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let c = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8;
    Color32::from_rgb(c(0), c(1), c(2))
}

/// The book button drawn, for when the game's own hasn't been saved: an open book in a
/// metal frame, in the style of the game's.
fn book_button(p: &Painter, r: Rect, k: f32, lit: bool) {
    // The rim: brushed metal, light along the top, dark along the bottom; warmer when open.
    let (light, dark) = if lit { ([240, 226, 186], [150, 128, 86]) } else { ([206, 202, 194], [92, 90, 86]) };
    let round = r.height() * 0.34;
    p.rect_filled(r.expand(1.0 * k), round + 1.0 * k, Color32::from_black_alpha(170));
    gradient_rounded_rect(p, r, round, |pos| mix_rgb(light, dark, (pos.y - r.top()) / r.height()));
    let inner = r.shrink(3.5 * k);
    let inner_round = (round - 3.5 * k).max(2.0 * k);
    p.rect_filled(inner, inner_round, Color32::from_rgb(20, 20, 22));
    p.rect_stroke(inner, inner_round, Stroke::new(1.0 * k, Color32::from_black_alpha(220)), StrokeKind::Outside);
    // The open book: a dark cover under two pages that rise away from the spine.
    let c = inner.center() + vec2(0.0, 1.0 * k);
    let (w, h) = (inner.height() * 0.62, inner.height() * 0.66);
    let page = |side: f32, drop: f32, grow: f32| {
        vec![
            pos2(c.x + side * (w + grow), c.y - h / 2.0 + drop),
            pos2(c.x + side * 0.8 * k, c.y - h / 2.0 + 3.0 * k + drop),
            pos2(c.x + side * 0.8 * k, c.y + h / 2.0 + drop),
            pos2(c.x + side * (w + grow), c.y + h / 2.0 - 3.0 * k + drop),
        ]
    };
    let cover = Color32::from_rgb(78, 78, 80);
    let paper = if lit { Color32::from_rgb(236, 230, 214) } else { Color32::from_rgb(214, 214, 210) };
    for side in [-1.0, 1.0] {
        p.add(egui::Shape::convex_polygon(page(side, 2.2 * k, 1.2 * k), cover, Stroke::NONE));
        p.add(egui::Shape::convex_polygon(page(side, 0.0, 0.0), paper, Stroke::new(0.8 * k, Color32::from_rgb(70, 70, 72))));
        // Lines of text, following the page's slope.
        for i in 1..=3 {
            let y = c.y - h / 2.0 + 1.5 * k + i as f32 * h * 0.2;
            let near = pos2(c.x + side * 2.5 * k, y + 2.5 * k);
            let far = pos2(c.x + side * (w - 2.5 * k), y + 0.3 * k);
            p.line_segment([near, far], Stroke::new(0.9 * k, Color32::from_black_alpha(90)));
        }
    }
    // The spine's shadow.
    p.line_segment([pos2(c.x, c.y - h / 2.0 + 3.0 * k), pos2(c.x, c.y + h / 2.0)], Stroke::new(1.2 * k, Color32::from_rgb(90, 90, 92)));
}

/// Battlegrounds, as HDT does: hovering an opponent's portrait in the leaderboard (8
/// squares down the left of the board, from 15% of the height, each 69%/8 tall) shows
/// their board when you last fought them, and how long ago that was.
fn bg_opponent_board(ui: &Ui, f: &Frame, images: &Images, win: Vec2) -> Option<Hover> {
    // Fetch the minions' art as soon as a board is remembered, so it's there on the
    // first hover (each call after the first is a lookup).
    for m in f.view.bg_players.iter().filter_map(|p| p.board.as_ref()).flat_map(|(b, _)| &b.minions) {
        images.portrait(&m.card_id);
    }
    let cursor = f.cursor?;
    let h = win.y;
    let tile = 0.69 * h / 8.0;
    let left = win.x / 2.0 - 0.5 * h * 4.0 / 3.0;
    let top = 0.15 * h;
    if cursor.x < left || cursor.x > left + tile || cursor.y < top || cursor.y >= top + 8.0 * tile {
        return None;
    }
    let place = ((cursor.y - top) / tile) as i64 + 1;
    let player = f.view.bg_players.iter().find(|p| p.place == place && !p.you)?;
    let k = h / 1080.0;
    let p = ui.painter();
    let title = match &player.board {
        Some((_, 0)) => format!("{} · tier {} · fought this turn", player.name, player.tier),
        Some((_, 1)) => format!("{} · tier {} · fought 1 turn ago", player.name, player.tier),
        Some((_, n)) => format!("{} · tier {} · fought {n} turns ago", player.name, player.tier),
        None => format!("{} · tier {} · not fought yet", player.name, player.tier),
    };
    let minions = player.board.as_ref().map(|(b, _)| b.minions.as_slice()).unwrap_or_default();
    let size = 0.075 * h;
    let gap = 16.0 * k;
    let title_galley = p.layout_no_wrap(title, card_font(16.0 * k), Color32::WHITE);
    let width = (minions.len() as f32 * (size + gap) - gap).max(title_galley.size().x) + 24.0 * k;
    let height = 12.0 * k + title_galley.size().y + if minions.is_empty() { 8.0 * k } else { 10.0 * k + size + 14.0 * k };
    let y = (top + (place - 1) as f32 * tile + tile / 2.0 - height / 2.0).clamp(4.0, win.y - height - 4.0);
    let panel = Rect::from_min_size(pos2(left + tile + 10.0 * k, y), vec2(width, height));
    p.rect_filled(panel, 8.0 * k, Color32::from_rgba_unmultiplied(0x23, 0x27, 0x2A, 0xEE));
    p.rect_stroke(panel, 8.0 * k, Stroke::new(2.0 * k, Color32::from_rgb(0x14, 0x16, 0x17)), StrokeKind::Inside);
    outlined_galley(p, panel.min + vec2(12.0 * k, 8.0 * k), title_galley.clone());
    let mut hover = None;
    let row_top = panel.top() + 8.0 * k + title_galley.size().y + 10.0 * k;
    for (i, m) in minions.iter().enumerate() {
        let r = Rect::from_min_size(pos2(panel.left() + 12.0 * k + i as f32 * (size + gap), row_top), vec2(size, size));
        bg_minion(p, images, r, m, k);
        if r.contains(cursor) {
            hover = Some(Hover { card_id: m.card_id.clone(), near: panel, left: false, related: false });
        }
    }
    hover
}

/// One remembered Battlegrounds minion: its art in a circle (a gold rim if golden, a
/// grey frame for taunt, a golden glow for divine shield), attack and health below,
/// and small marks for reborn, venomous and windfury.
fn bg_minion(p: &Painter, images: &Images, r: Rect, m: &crate::game::BgMinion, k: f32) {
    let c = r.center();
    let radius = r.width() / 2.0;
    if m.taunt {
        p.rect_filled(r.expand(3.0 * k), 6.0 * k, Color32::from_rgb(110, 110, 115));
    }
    match images.portrait(&m.card_id) {
        Some(t) => {
            p.add(egui::epaint::RectShape::filled(r, radius, Color32::WHITE).with_texture(t, portrait_uv()));
        }
        None => {
            p.circle_filled(c, radius, ROW_BG);
        }
    }
    let rim = if m.golden { Color32::from_rgb(235, 190, 60) } else { Color32::from_rgb(70, 70, 75) };
    p.circle_stroke(c, radius, Stroke::new(3.0 * k, rim));
    if m.divine_shield {
        p.circle_filled(c, radius, Color32::from_rgba_unmultiplied(255, 220, 90, 60));
        p.circle_stroke(c, radius + 2.0 * k, Stroke::new(2.0 * k, Color32::from_rgb(255, 225, 120)));
    }
    if m.reborn {
        p.circle_stroke(c, radius - 4.0 * k, Stroke::new(2.0 * k, Color32::from_rgba_unmultiplied(140, 220, 255, 200)));
    }
    let badge = 12.0 * k;
    let stat = |at: Pos2, fill: Color32, value: i64| {
        p.circle_filled(at, badge, fill);
        p.circle_stroke(at, badge, Stroke::new(1.5 * k, Color32::BLACK));
        outlined_glyphs_centered(p, at, &value.to_string(), card_font(15.0 * k), Color32::WHITE);
    };
    stat(pos2(r.left() + badge * 0.9, r.bottom() - badge * 0.3), Color32::from_rgb(200, 150, 30), m.attack);
    stat(pos2(r.right() - badge * 0.9, r.bottom() - badge * 0.3), Color32::from_rgb(190, 40, 30), m.health);
    let mut marks = Vec::new();
    if m.venomous {
        marks.push(("V", Color32::from_rgb(90, 200, 90)));
    }
    if m.windfury {
        marks.push(("W", Color32::from_rgb(150, 210, 255)));
    }
    for (i, (mark, color)) in marks.into_iter().enumerate() {
        outlined_glyphs_centered(p, pos2(r.left() + 6.0 * k + i as f32 * 12.0 * k, r.top() + 6.0 * k), mark, card_font(13.0 * k), color);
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

/// Related cards go three down, then another column.
const RELATED_ROWS: usize = 3;

/// The hovered card's picture beside its list, and, like HDT, its related cards in a
/// panel on the far side of it; the two pop out of the list together.
fn card_image(ui: &Ui, images: &Images, f: &Frame, hover: &Hover, related: &[&Card], win: Vec2, base: f32) {
    let Some((texture, px)) = images.render(&hover.card_id, f.locale) else { return };
    let size = px * (0.85 * base * 256.0 / px.x.max(1.0));
    let small = vec2(size.x * 0.6, size.x * 0.6 * 1.52); // card pictures are 256x388
    let (pad, gap, title_h) = (8.0 * base, 4.0 * base, 28.0 * base);
    let (rows, cols) = (related.len().min(RELATED_ROWS), related.len().div_ceil(RELATED_ROWS));
    let panel = match related.len() {
        0 => Vec2::ZERO,
        _ => vec2(
            cols as f32 * small.x + (cols - 1) as f32 * gap + 2.0 * pad,
            title_h + rows as f32 * small.y + (rows - 1) as f32 * gap + 2.0 * pad,
        ),
    };
    let spacing = if related.is_empty() { 0.0 } else { 6.0 * base };
    let width = size.x + spacing + panel.x;
    let x = if hover.left { hover.near.left() - 6.0 - width } else { hover.near.right() + 6.0 };
    let x = x.clamp(0.0, (win.x - width).max(0.0));
    let y = (f.cursor.map_or(hover.near.top(), |c| c.y) - size.y / 2.0).clamp(0.0, (win.y - size.y).max(0.0));
    let rect = Rect::from_min_size(pos2(if hover.left { x + width - size.x } else { x }, y), size);
    // It pops out of the side facing the list it came from.
    let anchor = if hover.left { rect.right_center() } else { rect.left_center() };
    let p = pop_painter(ui, "card", &hover.card_id, anchor);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(texture, rect, whole, Color32::WHITE);
    // Boxes under the picture stack down from here (or go above it near the bottom).
    let mut under = rect.bottom();
    let mut over = rect.top();
    // HDT's flavor text: under the picture, or over it near the bottom of the window.
    let flavor = f.db.get(&hover.card_id).and_then(|c| c.flavor.as_deref()).filter(|t| f.flavor_text && !t.is_empty());
    if let Some(text) = flavor {
        let text = crate::secrets::plain_text(text);
        let text = text.chars().next().map_or(String::new(), |c| c.to_uppercase().chain(text.chars().skip(1)).collect());
        let pad = 8.0 * base;
        let galley = p.layout(text, FontId::new(12.0 * base, egui::FontFamily::Proportional), Color32::from_gray(225), rect.width() - 2.0 * pad);
        let h = galley.size().y + 2.0 * pad;
        let top = if under + h <= win.y {
            under += h;
            under - h
        } else {
            over -= h;
            over
        };
        let r = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), h));
        p.rect_filled(r.shrink2(vec2(6.0 * base, 0.0)), 6.0 * base, Color32::from_rgba_unmultiplied(20, 18, 16, 230));
        p.galley(r.min + vec2(pad, pad), galley, Color32::from_gray(225));
    }
    // The Outfinder: the pool a Discover or random effect draws from, in brief.
    let pool = f.outfinder.and_then(|percent| {
        let card = f.db.get(&hover.card_id)?;
        let filter = crate::pools::random_effect(card)?;
        let pool = crate::pools::pool(f.db, &filter, f.my_class, f.standard);
        (!pool.is_empty()).then(|| (crate::pools::summary(&pool), percent))
    });
    if let Some((sum, percent)) = pool {
        let share = |n: usize| if percent { format!("{:.0}%", 100.0 * n as f32 / sum.size.max(1) as f32) } else { n.to_string() };
        let pad = 8.0 * base;
        let line = 16.0 * base;
        let lines = 2 + sum.keywords.len().div_ceil(2);
        let h = pad * 2.0 + line * lines as f32 + 34.0 * base;
        let top = if under + h <= win.y { under } else { (over - h).max(0.0) };
        let r = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), h));
        p.rect_filled(r, 6.0 * base, Color32::from_rgba_unmultiplied(16, 20, 30, 240));
        p.rect_stroke(r, 6.0 * base, Stroke::new(1.0, Color32::from_rgb(90, 140, 200)), StrokeKind::Inside);
        let mut y = r.top() + pad;
        let text = |p: &Painter, y: f32, x: f32, s: String, c: Color32| {
            p.text(pos2(x, y), Align2::LEFT_TOP, s, FontId::proportional(12.0 * base), c);
        };
        text(&p, y, r.left() + pad, format!("Pool: {} cards", sum.size), Color32::WHITE);
        y += line;
        let kinds: Vec<String> = sum.types.iter().map(|(t, n)| format!("{} {}", crate::cards::class_name(t), share(*n))).collect();
        text(&p, y, r.left() + pad, kinds.join(" · "), Color32::from_gray(200));
        y += line + 2.0 * base;
        // Costs 0 to 7+ as small bars.
        let most = sum.costs.iter().copied().max().unwrap_or(1).max(1);
        let bw = (r.width() - 2.0 * pad) / 8.0;
        for (i, n) in sum.costs.iter().enumerate() {
            let x = r.left() + pad + i as f32 * bw;
            let bh = 20.0 * base * *n as f32 / most as f32;
            p.rect_filled(Rect::from_min_max(pos2(x + 2.0, y + 20.0 * base - bh), pos2(x + bw - 2.0, y + 20.0 * base)), 1.0, Color32::from_rgb(90, 140, 200));
            let label = if i == 7 { "7+".to_string() } else { i.to_string() };
            p.text(pos2(x + bw / 2.0, y + 22.0 * base), Align2::CENTER_TOP, label, FontId::proportional(9.0 * base), Color32::from_gray(170));
        }
        y += 34.0 * base;
        for (i, (k, n)) in sum.keywords.iter().enumerate() {
            let x = r.left() + pad + (i % 2) as f32 * (r.width() - 2.0 * pad) / 2.0;
            let name = crate::cards::class_name(k);
            text(&p, y + (i / 2) as f32 * line, x, format!("{name} {}", share(*n)), Color32::from_gray(215));
        }
    }
    if related.is_empty() {
        return;
    }
    let left = if hover.left { x } else { rect.right() + spacing };
    let top = (rect.center().y - panel.y / 2.0).clamp(0.0, (win.y - panel.y).max(0.0));
    let r = Rect::from_min_size(pos2(left, top), panel);
    let round = 8.0 * base;
    p.rect_filled(r, round, Color32::from_rgba_unmultiplied(48, 46, 44, 240));
    let title = Rect::from_min_size(r.min, vec2(r.width(), title_h));
    let corner = round as u8;
    p.rect_filled(title, egui::CornerRadius { nw: corner, ne: corner, sw: 0, se: 0 }, Color32::from_rgb(24, 24, 27));
    outlined_text_font(&p, title.center(), Align2::CENTER_CENTER, super::i18n::tr("Related Cards"), card_font(14.0 * base), Color32::WHITE);
    for (i, card) in related.iter().enumerate() {
        let (col, row) = (i / RELATED_ROWS, i % RELATED_ROWS);
        let cell = Rect::from_min_size(
            pos2(r.left() + pad + col as f32 * (small.x + gap), title.bottom() + pad + row as f32 * (small.y + gap)),
            small,
        );
        match images.render(&card.id, f.locale) {
            Some((t, _)) => {
                p.image(t, cell, whole, Color32::WHITE);
            }
            None => {
                p.rect_filled(cell.shrink(small.x * 0.08), 6.0 * base, ROW_BG);
                let name = p.layout(card.name.clone(), FontId::proportional(12.0 * base), MUTED, small.x * 0.8);
                p.galley(cell.center() - name.size() / 2.0, name, MUTED);
            }
        }
    }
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
