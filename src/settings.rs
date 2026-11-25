//! User settings, saved as `settings.json` in the data folder.

use crate::cards::data_dir;
use eframe::egui::{Pos2, Vec2, pos2};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    Left,
    Right,
    /// Relative to the middle of the board. Hearthstone scales its board with the
    /// window height, so these stay next to the heroes on any aspect ratio.
    Center,
    /// As HDT places its counters and effects: the left edge at `x` across the 4:3
    /// middle of the window (where Hearthstone keeps the board), the top at `y` down.
    Board,
    /// The same, but `y` is how far the element's bottom edge is above the window's
    /// bottom (HDT's opponent counters and effects, which grow upwards).
    BoardBottom,
}

/// Left edge of `x` across the 4:3 middle of a window.
fn board_x(x: f32, win: Vec2) -> f32 {
    win.x / 2.0 + (x - 0.5) * win.y * 4.0 / 3.0
}

/// Where an overlay element sits on the Hearthstone window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placement {
    pub show: bool,
    pub anchor: Anchor,
    /// `Left`/`Right`: gap to that edge as a fraction of the window width.
    /// `Center`: horizontal offset of the element's middle from the window's middle,
    /// in window heights.
    pub x: f32,
    /// Top of the element as a fraction of the window height.
    pub y: f32,
    pub scale: f32,
    pub opacity: f32,
}

impl Default for Placement {
    fn default() -> Self {
        Placement::at(Anchor::Left, 0.0, 0.0)
    }
}

impl Placement {
    pub const fn at(anchor: Anchor, x: f32, y: f32) -> Self {
        Placement { show: true, anchor, x, y, scale: 1.0, opacity: 1.0 }
    }

    /// Top-left corner of an element of `size` in a window of `win` (both in points).
    pub fn top_left(&self, win: Vec2, size: Vec2) -> Pos2 {
        let x = match self.anchor {
            Anchor::Left => self.x * win.x,
            Anchor::Right => win.x - self.x * win.x - size.x,
            Anchor::Center => win.x / 2.0 + self.x * win.y - size.x / 2.0,
            Anchor::Board | Anchor::BoardBottom => board_x(self.x, win),
        };
        let y = match self.anchor {
            Anchor::BoardBottom => win.y - self.y * win.y - size.y,
            _ => self.y * win.y,
        };
        pos2(x, y)
    }

    /// The inverse of `top_left`, after the user drags an element to `p`.
    pub fn set_top_left(&mut self, p: Pos2, win: Vec2, size: Vec2) {
        if win.x <= 0.0 || win.y <= 0.0 {
            return;
        }
        self.x = match self.anchor {
            Anchor::Left => p.x / win.x,
            Anchor::Right => (win.x - p.x - size.x) / win.x,
            Anchor::Center => (p.x + size.x / 2.0 - win.x / 2.0) / win.y,
            Anchor::Board | Anchor::BoardBottom => (p.x - win.x / 2.0) / (win.y * 4.0 / 3.0) + 0.5,
        };
        self.y = match self.anchor {
            Anchor::BoardBottom => (win.y - p.y - size.y) / win.y,
            _ => p.y / win.y,
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardTheme {
    /// Flush, square-edged bars: cost box, bold serif names, framed counts, and the
    /// hand and deck counts in a bar under the list.
    Framed,
    /// Card art fading into a dark bar.
    Dark,
    /// Card art across the whole bar.
    Classic,
    /// Flat bars, no art.
    Minimal,
}

/// Which games to keep in the history, by mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordModes {
    pub ranked: bool,
    pub casual: bool,
    pub friendly: bool,
    pub practice: bool,
    pub arena: bool,
    pub brawl: bool,
    pub battlegrounds: bool,
    pub other: bool,
}

impl Default for RecordModes {
    fn default() -> Self {
        RecordModes {
            ranked: true,
            casual: true,
            friendly: true,
            practice: true,
            arena: true,
            brawl: true,
            battlegrounds: true,
            other: true,
        }
    }
}

impl RecordModes {
    pub fn allows(&self, game_type: &str) -> bool {
        match game_type {
            "GT_RANKED" => self.ranked,
            "GT_CASUAL" => self.casual,
            "GT_VS_FRIEND" => self.friendly,
            "GT_VS_AI" => self.practice,
            t if t.contains("ARENA") => self.arena,
            t if t.contains("BRAWL") => self.brawl,
            t if t.contains("BATTLEGROUNDS") => self.battlegrounds,
            _ => self.other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle_overlay: String,
    pub edit_overlay: String,
    pub show_window: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys {
            toggle_overlay: "Ctrl+Shift+O".into(),
            edit_overlay: "Ctrl+Shift+E".into(),
            show_window: "Ctrl+Shift+H".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // ---- overlay ----
    pub overlay: bool,
    pub hide_in_background: bool,
    pub hide_in_menus: bool,
    pub hide_in_spectator: bool,
    pub player_deck: Placement,
    pub opponent_deck: Placement,
    pub secrets: Placement,
    pub timers: Placement,
    pub player_counters: Placement,
    pub opponent_counters: Placement,
    /// HDT's other widgets by each hero: ongoing effects, changed max resources, and
    /// the board's attack.
    pub player_effects: Placement,
    pub opponent_effects: Placement,
    pub player_resources: Placement,
    pub opponent_resources: Placement,
    pub player_attack: Placement,
    pub opponent_attack: Placement,
    pub battlegrounds: Placement,
    pub battery: Placement,
    pub theme: CardTheme,
    /// Show each card's cost on a mana crystal instead of HDT's cost box.
    pub mana_crystal: bool,
    /// Tint that mana crystal by the card's rarity (common, rare, epic, legendary)
    /// instead of mana blue.
    pub rarity_mana: bool,
    /// HDT's card animations: new cards grow into the lists, changed counts flash.
    pub card_animations: bool,
    /// HDT's draw-chance boxes under your list and the opponent's (off in HDT too).
    pub draw_chance_box: bool,
    pub opponent_draw_chance_box: bool,
    /// The most of the window's height each list may take before its rows shrink
    /// (HDT: 88% and 72%).
    pub player_deck_height: f32,
    pub opponent_deck_height: f32,
    /// Which round of HDT's overlay settings has been copied (see `hdt_import`): each
    /// time the tracker learns more of them, they're copied once more.
    pub hdt_overlay_version: u32,
    pub remove_drawn_cards: bool,
    pub highlight_in_hand: bool,
    pub highlight_last_drawn: bool,
    pub highlight_discarded: bool,
    pub draw_chances: bool,
    pub card_images: bool,
    pub deck_title: bool,
    pub deck_record: bool,
    /// Cards known to be on top / at the bottom of your deck.
    pub deck_positions: bool,
    pub sideboards: bool,
    pub opponent_created: bool,
    pub opponent_hand: bool,
    /// Show those marks on their cards in the game (like HDT) rather than in the
    /// opponent panel.
    pub opponent_hand_on_cards: bool,
    pub opponent_known_in_deck: bool,
    /// Use a linked opponent deck outside Friendly games too.
    pub link_opponent_any_mode: bool,
    pub remove_eliminated_secrets: bool,
    pub show_attack: bool,
    /// HDT's board entry order: a number on each minion for the order it came into play.
    pub board_entry_order: bool,
    pub show_fatigue: bool,
    /// Max mana, max health and hand size, when a card has changed them.
    pub show_max_resources: bool,
    /// Ongoing effects on each player (enchantments on them or their hero).
    pub show_active_effects: bool,
    pub result_toast: bool,
    /// Turn timer turns red with this many seconds left. 0 = off.
    pub timer_alert_seconds: u32,
    pub flash_on_turn: bool,

    // ---- tracking ----
    pub record: RecordModes,
    pub discard_zero_turn_games: bool,
    pub note_after_game: bool,
    pub save_replays: bool,
    pub auto_import_decks: bool,

    // ---- app ----
    /// HearthstoneJSON locale for card names and images, e.g. "enUS", "deDE".
    pub language: String,
    /// The tracker window's language (a locale like "deDE"); empty to follow `language`.
    pub window_language: String,
    /// The GitHub repository ("owner/name") whose releases update the tracker; empty
    /// for none. The tracker's own repository by default.
    pub update_repo: String,
    /// Look for a newer release at each start.
    pub check_updates: bool,
    pub close_with_hearthstone: bool,
    pub hotkeys: Hotkeys,
    /// Id of the deck being tracked (see `store`).
    pub active_deck: Option<u64>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            overlay: true,
            hide_in_background: true,
            // As HDT: only over games, and only while Hearthstone is in front.
            hide_in_menus: true,
            hide_in_spectator: false,
            // HDT's defaults: yours with its right edge at 99.5% of the width, 2% down;
            // theirs 0.5% from the left, 12.5% down.
            player_deck: Placement::at(Anchor::Right, 0.005, 0.02),
            opponent_deck: Placement::at(Anchor::Left, 0.005, 0.125),
            // HDT's defaults for the rest of the overlay.
            secrets: Placement::at(Anchor::Left, 0.15, 0.05),
            timers: Placement::at(Anchor::Left, 0.72, 0.445),
            player_counters: Placement::at(Anchor::Board, 0.677, 0.684),
            opponent_counters: Placement::at(Anchor::BoardBottom, 0.677, 0.706),
            player_effects: Placement::at(Anchor::Board, 0.662, 0.716),
            opponent_effects: Placement::at(Anchor::BoardBottom, 0.662, 0.738),
            player_resources: Placement::at(Anchor::Board, 0.752, 0.956),
            opponent_resources: Placement::at(Anchor::Board, 0.722, 0.003),
            player_attack: Placement::at(Anchor::Board, 0.255, 0.6762),
            opponent_attack: Placement::at(Anchor::Board, 0.255, 0.2239),
            // At the top right, like HDT's Battlegrounds bar (no deck list there then).
            battlegrounds: Placement::at(Anchor::Right, 0.005, 0.01),
            battery: Placement { show: false, ..Placement::at(Anchor::Center, 0.0, 0.003) },
            theme: CardTheme::Framed,
            mana_crystal: false,
            rarity_mana: false,
            card_animations: true,
            draw_chance_box: false,
            opponent_draw_chance_box: false,
            player_deck_height: 0.88,
            opponent_deck_height: 0.72,
            hdt_overlay_version: 0,
            remove_drawn_cards: false,
            highlight_in_hand: true,
            highlight_last_drawn: true,
            highlight_discarded: true,
            draw_chances: true,
            card_images: true,
            deck_title: false,
            deck_record: true,
            deck_positions: true,
            sideboards: true,
            opponent_created: true,
            opponent_hand: true,
            opponent_hand_on_cards: true,
            opponent_known_in_deck: true,
            link_opponent_any_mode: false,
            remove_eliminated_secrets: false,
            show_attack: true,
            board_entry_order: false,
            show_fatigue: true,
            show_max_resources: true,
            show_active_effects: true,
            result_toast: true,
            timer_alert_seconds: 15,
            flash_on_turn: true,
            record: RecordModes::default(),
            discard_zero_turn_games: true,
            note_after_game: false,
            save_replays: true,
            auto_import_decks: true,
            language: "enUS".into(),
            window_language: String::new(),
            update_repo: "outscaledcoder/HSDT".into(),
            check_updates: true,
            close_with_hearthstone: false,
            hotkeys: Hotkeys::default(),
            active_deck: None,
        }
    }
}

/// Locales HearthstoneJSON publishes card data for.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("enUS", "English"),
    ("deDE", "Deutsch"),
    ("esES", "Español (EU)"),
    ("esMX", "Español (AL)"),
    ("frFR", "Français"),
    ("itIT", "Italiano"),
    ("jaJP", "日本語"),
    ("koKR", "한국어"),
    ("plPL", "Polski"),
    ("ptBR", "Português"),
    ("ruRU", "Русский"),
    ("thTH", "ไทย"),
    ("zhCN", "简体中文"),
    ("zhTW", "繁體中文"),
];

impl Settings {
    fn path() -> std::path::PathBuf {
        data_dir().join("settings.json")
    }

    pub fn load() -> Settings {
        std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(crate::store::strip_bom(&b)).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::store::write_atomic(&Self::path(), &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn placement_round_trips_through_dragging() {
        let win = vec2(2560.0, 1440.0);
        let size = vec2(236.0, 500.0);
        for anchor in [Anchor::Left, Anchor::Right, Anchor::Center] {
            let mut p = Placement::at(anchor, 0.1, 0.2);
            let at = pos2(700.0, 300.0);
            p.set_top_left(at, win, size);
            let back = p.top_left(win, size);
            assert!((back - at).length() < 0.01, "{anchor:?}: {back:?}");
        }
    }

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"overlay": false}"#).unwrap();
        assert!(!s.overlay);
        assert_eq!(s.language, "enUS");
    }
}
