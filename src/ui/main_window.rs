//! The main window, laid out and styled like HDT's (MahApps' light theme with the Blue
//! accent, as HDT ships): its own title bar, HDT's menu, the deck picker, "My games"
//! and the selected deck's list; Settings, Stats and the rest slide in over it as
//! HDT's flyouts do. HDT's features this tracker doesn't have keep their place, marked
//! as not available.

use super::decks::{self, Editor};
use super::palette as pal;
use super::i18n::{tr, trf};
use super::images::Images;
use super::widgets::{self, RowStyle, clock, ui_light, ui_semibold};
use crate::cards::{CardDb, class_name};
use crate::deckstring;
use crate::platform;
use crate::settings::{CardTheme, DeckDate, HotkeyAction, HotkeyBinding, HsAction, LANGUAGES, PasteImport, Placement, Settings, WrongDeck};
use crate::store::{GameRecord, GameResult, StoredDeck};
use crate::tracker::Row;
use crate::watcher::{DbState, Shared};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, Rect, ResizeDirection, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    ViewportCommand, pos2, vec2,
};
use std::collections::{BTreeMap, HashMap};

// ---- HDT's look ---------------------------------------------------------------


/// Class colours that read on white.
fn class_color(class: &str) -> Color32 {
    pal::readable(class_color_light(class))
}

fn class_color_light(class: &str) -> Color32 {
    match class {
        "DEATHKNIGHT" => Color32::from_rgb(150, 25, 45),
        "DEMONHUNTER" => Color32::from_rgb(120, 40, 150),
        "DRUID" => Color32::from_rgb(190, 90, 0),
        "HUNTER" => Color32::from_rgb(70, 125, 35),
        "MAGE" => Color32::from_rgb(20, 125, 170),
        "PALADIN" => Color32::from_rgb(185, 70, 125),
        "PRIEST" => Color32::from_rgb(90, 90, 90),
        "ROGUE" => Color32::from_rgb(140, 125, 0),
        "SHAMAN" => Color32::from_rgb(0, 95, 190),
        "WARLOCK" => Color32::from_rgb(90, 75, 185),
        "WARRIOR" => Color32::from_rgb(135, 90, 45),
        _ => pal::muted(),
    }
}

const CLASSES: [&str; 11] = ["DEATHKNIGHT", "DEMONHUNTER", "DRUID", "HUNTER", "MAGE", "PALADIN", "PRIEST", "ROGUE", "SHAMAN", "WARLOCK", "WARRIOR"];

/// HDT's round class pictures (from its program).
fn class_icon(class: &str) -> Option<&'static str> {
    if pal::square_icons() {
        return square_class_icon(class);
    }
    Some(match class {
        "DEATHKNIGHT" => "resources/classicons/round/deathknight.png",
        "DEMONHUNTER" => "resources/classicons/round/demonhunter.png",
        "DRUID" => "resources/classicons/round/druid.png",
        "HUNTER" => "resources/classicons/round/hunter.png",
        "MAGE" => "resources/classicons/round/mage.png",
        "PALADIN" => "resources/classicons/round/paladin.png",
        "PRIEST" => "resources/classicons/round/priest.png",
        "ROGUE" => "resources/classicons/round/rogue.png",
        "SHAMAN" => "resources/classicons/round/shaman.png",
        "WARLOCK" => "resources/classicons/round/warlock.png",
        "WARRIOR" => "resources/classicons/round/warrior.png",
        "NEUTRAL" => "resources/classicons/round/neutral.png",
        _ => return None,
    })
}

/// HDT's square class pictures.
fn square_class_icon(class: &str) -> Option<&'static str> {
    Some(match class {
        "DEATHKNIGHT" => "resources/classicons/square/deathknight.png",
        "DEMONHUNTER" => "resources/classicons/square/demonhunter.png",
        "DRUID" => "resources/classicons/square/druid.png",
        "HUNTER" => "resources/classicons/square/hunter.png",
        "MAGE" => "resources/classicons/square/mage.png",
        "PALADIN" => "resources/classicons/square/paladin.png",
        "PRIEST" => "resources/classicons/square/priest.png",
        "ROGUE" => "resources/classicons/square/rogue.png",
        "SHAMAN" => "resources/classicons/square/shaman.png",
        "WARLOCK" => "resources/classicons/square/warlock.png",
        "WARRIOR" => "resources/classicons/square/warrior.png",
        "NEUTRAL" => "resources/classicons/square/neutral.png",
        _ => return None,
    })
}

/// The window's style: white, black text, square grey buttons, blue selection; Segoe
/// UI, buttons in semibold capitals.
fn apply_style(ui: &mut Ui) {
    let mut style = (**ui.style()).clone();
    style.visuals = if pal::dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
    let v = &mut style.visuals;
    v.panel_fill = pal::bg();
    v.window_fill = pal::bg();
    v.extreme_bg_color = pal::bg();
    v.faint_bg_color = pal::faint();
    v.hyperlink_color = pal::highlight();
    v.selection.bg_fill = pal::accent();
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.window_stroke = Stroke::new(1.0, pal::line());
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_shadow = egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(40) };
    v.popup_shadow = v.window_shadow;
    let w = &mut v.widgets;
    for (wv, weak, fill, stroke) in [
        (&mut w.noninteractive, pal::bg(), pal::bg(), pal::line()),
        (&mut w.inactive, pal::button(), pal::bg(), pal::line()),
        (&mut w.hovered, pal::button_hover(), pal::bg(), Color32::from_gray(0x99)),
        (&mut w.active, if pal::dark() { Color32::from_gray(0x60) } else { Color32::from_gray(0xC0) }, pal::bg(), Color32::from_gray(0x80)),
        (&mut w.open, pal::button_hover(), pal::bg(), Color32::from_gray(0x99)),
    ] {
        wv.corner_radius = CornerRadius::ZERO;
        wv.weak_bg_fill = weak;
        wv.bg_fill = fill;
        wv.bg_stroke = Stroke::new(1.0, stroke);
        wv.fg_stroke = Stroke::new(1.0, pal::text());
        wv.expansion = 0.0;
    }
    style.spacing.item_spacing = vec2(6.0, 5.0);
    style.spacing.button_padding = vec2(10.0, 4.0);
    style.spacing.interact_size.y = 24.0;
    use egui::TextStyle;
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Button, ui_semibold(12.0));
    style.text_styles.insert(TextStyle::Heading, ui_light(24.0));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    ui.set_style(style);
}

// ---- state ----------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    All,
    Ranked,
    Casual,
    Practice,
    Friendly,
    Arena,
    Brawl,
    Battlegrounds,
}

impl Mode {
    const ALL: [Mode; 8] =
        [Mode::All, Mode::Ranked, Mode::Casual, Mode::Practice, Mode::Friendly, Mode::Arena, Mode::Brawl, Mode::Battlegrounds];
    fn label(self) -> &'static str {
        match self {
            Mode::All => tr("All modes"),
            Mode::Ranked => tr("Ranked"),
            Mode::Casual => tr("Casual"),
            Mode::Practice => tr("vs AI"),
            Mode::Friendly => tr("Friendly"),
            Mode::Arena => tr("Arena"),
            Mode::Brawl => tr("Brawl"),
            Mode::Battlegrounds => tr("Battlegrounds"),
        }
    }
    fn matches(self, game_type: &str) -> bool {
        match self {
            Mode::All => true,
            Mode::Ranked => game_type == "GT_RANKED",
            Mode::Casual => game_type == "GT_CASUAL",
            Mode::Practice => game_type == "GT_VS_AI",
            Mode::Friendly => game_type == "GT_VS_FRIEND",
            Mode::Arena => game_type.contains("ARENA"),
            Mode::Brawl => game_type.contains("BRAWL"),
            Mode::Battlegrounds => game_type.contains("BATTLEGROUNDS"),
        }
    }
}

pub fn mode_name(game_type: &str) -> &'static str {
    Mode::ALL[1..].iter().find(|m| m.matches(game_type)).map_or(tr("Other"), |m| m.label())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Period {
    All,
    Today,
    Week,
    Month,
    Year,
}

impl Period {
    const ALL: [Period; 5] = [Period::All, Period::Today, Period::Week, Period::Month, Period::Year];
    fn label(self) -> &'static str {
        match self {
            Period::All => tr("All time"),
            Period::Today => tr("Today"),
            Period::Week => tr("Last 7 days"),
            Period::Month => tr("Last 30 days"),
            Period::Year => tr("Last 365 days"),
        }
    }
    fn days(self) -> Option<i64> {
        match self {
            Period::All => None,
            Period::Today => Some(0),
            Period::Week => Some(6),
            Period::Month => Some(29),
            Period::Year => Some(364),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    All,
    Standard,
    Wild,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    All,
    Wins,
    Losses,
}

/// HDT's deck types, the row above the class buttons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeckType {
    All,
    Standard,
    Wild,
    Twist,
    Arena,
    Dungeon,
    Brawl,
}

impl DeckType {
    const ALL: [DeckType; 7] = [DeckType::All, DeckType::Standard, DeckType::Wild, DeckType::Twist, DeckType::Arena, DeckType::Dungeon, DeckType::Brawl];
    fn label(self) -> &'static str {
        match self {
            DeckType::All => tr("All"),
            DeckType::Standard => tr("Standard"),
            DeckType::Wild => tr("Wild"),
            DeckType::Twist => tr("Twist"),
            DeckType::Arena => tr("Arena"),
            DeckType::Dungeon => tr("Dungeon"),
            DeckType::Brawl => tr("Brawl"),
        }
    }
    /// A deck's type from its code's format (decks here are Constructed ones).
    fn holds(self, format: u32) -> bool {
        match self {
            DeckType::All => true,
            DeckType::Standard => format == 2,
            DeckType::Wild => format == 1 || format == 3,
            DeckType::Twist => format == 4,
            DeckType::Arena | DeckType::Dungeon | DeckType::Brawl => false,
        }
    }
}

/// What slides in over the main view (HDT's flyouts).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flyout {
    Settings,
    Stats,
    Help,
    Import,
    /// An HDT feature this tracker doesn't have: its name and why.
    Missing(&'static str, &'static str),
    /// Something to say about a menu item: its name and the message.
    Info(&'static str, &'static str),
    /// The deck editor (NEW, EDIT DECK, CLONE, FROM LAST GAME).
    Editor,
    /// A deck's versions.
    History(u64),
    /// A deck drawn as a picture.
    Screenshot(u64),
    /// FROM WEB.
    Web,
}

/// The pages of HDT's Settings tree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    HsAccount,
    HsCollection,
    HsReplays,
    OvGeneral,
    OvMulligan,
    OvOutfinder,
    OvCounters,
    OvRelated,
    OvWindows,
    OvPlayer,
    OvOpponent,
    OvBattlegrounds,
    OvArena,
    OvMercenaries,
    TrMainWindow,
    TrStats,
    TrImporting,
    TrNotifications,
    TrPlugins,
    TrHotkeys,
    TrBackups,
    TrAppearance,
    TrSystem,
    CcCapture,
    CcTwitch,
}

/// The tree: (group, [(page, name)]), as HDT lists it.
fn settings_tree() -> [(&'static str, Vec<(Page, &'static str)>); 4] {
    [
        ("HSReplay.net", vec![(Page::HsAccount, tr("My Account")), (Page::HsCollection, tr("Collection")), (Page::HsReplays, tr("Replays"))]),
        (
            tr("Overlay"),
            vec![
                (Page::OvGeneral, tr("General")),
                (Page::OvMulligan, tr("Mulligan")),
                (Page::OvOutfinder, tr("The OutFinder")),
                (Page::OvCounters, tr("Counters")),
                (Page::OvRelated, tr("Related Cards")),
                (Page::OvWindows, tr("Windows")),
                (Page::OvPlayer, tr("Player")),
                (Page::OvOpponent, tr("Opponent")),
                (Page::OvBattlegrounds, tr("Battlegrounds")),
                (Page::OvArena, tr("Arena")),
                (Page::OvMercenaries, tr("Mercenaries")),
            ],
        ),
        (
            tr("Tracker"),
            vec![
                (Page::TrMainWindow, tr("Main Window")),
                (Page::TrStats, tr("Stats")),
                (Page::TrImporting, tr("Importing")),
                (Page::TrNotifications, tr("Notifications")),
                (Page::TrPlugins, tr("Plugins")),
                (Page::TrHotkeys, tr("Hotkeys")),
                (Page::TrBackups, tr("Backups")),
                (Page::TrAppearance, tr("Appearance")),
                (Page::TrSystem, tr("System")),
            ],
        ),
        (tr("Content Creation"), vec![(Page::CcCapture, tr("Overlay Capturing")), (Page::CcTwitch, tr("Twitch Extension"))]),
    ]
}

/// Things the main window asks the app to do.
pub enum Request {
    ToggleEdit,
    ReloadCards,
    ApplyHotkeys,
    /// A backup was restored: read the data files again.
    ReloadData,
}

pub struct MainState {
    flyout: Option<Flyout>,
    page: Page,
    settings_search: String,
    stats_games: bool,
    deck_type: DeckType,
    /// None: all classes.
    class_filter: Option<&'static str>,
    show_archived: bool,
    search_open: bool,
    deck_search: String,
    selected_deck: Option<u64>,
    import_text: String,
    import_msg: Option<(String, bool)>,
    rename: Option<(u64, String)>,
    confirm_delete: Option<u64>,
    confirm_delete_game: Option<u64>,
    mode: Mode,
    period: Period,
    format: Format,
    outcome: Outcome,
    deck_filter: Option<u64>,
    search: String,
    selected_game: Option<u64>,
    game_log: Option<(u64, Vec<String>)>,
    opponent_text: String,
    opponent_error: Option<String>,
    hdt_msg: Option<String>,
    autostart_msg: Option<String>,
    pub hotkey_msg: Option<String>,
    pub requests: Vec<Request>,
    editor: Option<Editor>,
    notes_edit: Option<(u64, String)>,
    tags_edit: Option<(u64, String)>,
    history_sel: usize,
    shot: decks::Shot,
    web: decks::WebImport,
    new_tag: String,
    pub view_opened: bool,
    backup_msg: Option<(String, bool)>,
}

impl Default for MainState {
    fn default() -> Self {
        MainState {
            flyout: None,
            page: Page::OvGeneral,
            settings_search: String::new(),
            stats_games: false,
            deck_type: DeckType::All,
            class_filter: None,
            show_archived: false,
            search_open: false,
            deck_search: String::new(),
            selected_deck: None,
            import_text: String::new(),
            import_msg: None,
            rename: None,
            confirm_delete: None,
            confirm_delete_game: None,
            mode: Mode::All,
            period: Period::All,
            format: Format::All,
            outcome: Outcome::All,
            deck_filter: None,
            search: String::new(),
            selected_game: None,
            game_log: None,
            opponent_text: String::new(),
            opponent_error: None,
            hdt_msg: None,
            autostart_msg: None,
            hotkey_msg: None,
            requests: Vec::new(),
            editor: None,
            notes_edit: None,
            tags_edit: None,
            history_sel: usize::MAX,
            shot: decks::Shot::default(),
            web: decks::WebImport::default(),
            new_tag: String::new(),
            view_opened: false,
            backup_msg: None,
        }
    }
}

impl MainState {
    /// HDT's hotkey actions that open something in this window.
    pub fn hotkey(&mut self, action: HotkeyAction, s: &Shared, ctx: &egui::Context) {
        let active = s.deck.as_ref().and_then(|d| d.store_id).and_then(|id| s.store.deck(id));
        match action {
            HotkeyAction::EditActiveDeck => {
                if let Some(d) = active {
                    self.editor = Editor::edit(d);
                    self.flyout = self.editor.is_some().then_some(Flyout::Editor);
                }
            }
            HotkeyAction::ImportFromWeb => {
                self.web = decks::WebImport::default();
                self.flyout = Some(Flyout::Web);
            }
            HotkeyAction::ImportFromClipboard => {
                let url = platform::clipboard_text().unwrap_or_default();
                self.web = decks::WebImport::default();
                if !url.trim().is_empty() {
                    self.web.start(ctx, url.trim(), None);
                }
                self.flyout = Some(Flyout::Web);
            }
            HotkeyAction::DeckScreenshot => {
                if let Some(d) = active {
                    self.shot = decks::Shot::default();
                    self.flyout = Some(Flyout::Screenshot(d.id));
                }
            }
            HotkeyAction::ShowStats => {
                self.stats_games = false;
                self.flyout = Some(Flyout::Stats);
            }
            _ => {}
        }
    }

    /// Opens a page by name (`HS_TRACKER_VIEW`, for checking the window from a script):
    /// "new:MAGE", "edit", "clone", "history", "screenshot", "web", "settings:<n>" (the
    /// n-th page of the tree) or "stats". The deck ones use the active deck, else the
    /// first one.
    pub fn open_view(&mut self, view: &str, s: &Shared) {
        self.view_opened = true;
        let deck = s.deck.as_ref().and_then(|d| d.store_id).and_then(|id| s.store.deck(id)).or(s.store.decks.first());
        let (what, arg) = view.split_once(':').unwrap_or((view, ""));
        self.selected_deck = deck.map(|d| d.id);
        self.flyout = match (what, deck) {
            ("new", _) => {
                self.editor = Some(Editor::new_deck(if arg.is_empty() { "MAGE" } else { arg }));
                Some(Flyout::Editor)
            }
            ("edit", Some(d)) => {
                self.editor = Editor::edit(d);
                Some(Flyout::Editor)
            }
            ("clone", Some(d)) => {
                self.editor = Editor::clone_of(d);
                Some(Flyout::Editor)
            }
            ("history", Some(d)) => Some(Flyout::History(d.id)),
            ("screenshot", Some(d)) => Some(Flyout::Screenshot(d.id)),
            ("web", _) => Some(Flyout::Web),
            ("stats", _) => Some(Flyout::Stats),
            ("settings", _) => {
                let pages: Vec<Page> = settings_tree().into_iter().flat_map(|(_, p)| p.into_iter().map(|(page, _)| page)).collect();
                self.page = arg.parse::<usize>().ok().and_then(|i| pages.get(i).copied()).unwrap_or(self.page);
                Some(Flyout::Settings)
            }
            _ => None,
        };
    }
}

pub struct Env<'a> {
    pub images: &'a Images,
    pub editing: bool,
    pub hearthstone_running: bool,
}

// ---- the window -------------------------------------------------------------------

pub fn show(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    apply_style(ui);
    let compact = s.settings.compact_decks;
    ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("compact-decks"), compact));
    let window = ui.max_rect();
    egui::Panel::top("hdt_title").exact_size(30.0).frame(egui::Frame::NONE).show(ui, |ui| title_bar(ui, st));
    egui::Panel::top("hdt_menu")
        .frame(egui::Frame::new().fill(pal::bg()).inner_margin(Margin::symmetric(2, 1)).stroke(Stroke::new(1.0, pal::line())))
        .show(ui, |ui| menu_bar(ui, st, s));
    if let Some(news) = news(s, env) {
        egui::Panel::top("hdt_news")
            .frame(egui::Frame::new().fill(pal::faint()).inner_margin(Margin::symmetric(8, 4)))
            .show(ui, |ui| {
                ui.label(news);
            });
    }
    match st.flyout {
        Some(f) => {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(pal::bg()).inner_margin(Margin::same(10))).show(ui, |ui| flyout(ui, st, s, env, f));
        }
        None => {
            let side = egui::Frame::new().fill(pal::bg()).inner_margin(Margin::same(5));
            egui::Panel::right("hdt_deck").exact_size(236.0 + 10.0).resizable(false).frame(side).show(ui, |ui| deck_panel(ui, st, s, env));
            if s.settings.show_my_games {
                egui::Panel::right("hdt_games").exact_size(380.0 + 10.0).resizable(false).frame(side).show(ui, |ui| my_games(ui, st, s, env));
            }
            egui::CentralPanel::default().frame(side).show(ui, |ui| deck_picker(ui, st, s, env));
        }
    }
    paste_import(ui, st, s);
    delete_prompt(ui, st, s);
    rename_prompt(ui, st, s);
    decks::notes_prompt(ui, &mut st.notes_edit, s);
    decks::tags_prompt(ui, &mut st.tags_edit, s);
    resize_edges(ui, window);
    // MahApps' 1-pixel accent border round the window.
    ui.painter().rect_stroke(window, 0.0, Stroke::new(1.0, pal::accent()), StrokeKind::Inside);
}

/// HDT: a deck code pasted into the window (not into a text box) is imported, or
/// opened in the deck editor.
fn paste_import(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    if ui.memory(|m| m.focused().is_some()) || matches!(st.flyout, Some(Flyout::Editor | Flyout::Import | Flyout::Web)) {
        return;
    }
    let pasted = ui.input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None }));
    let Some(Ok((name, code, deck))) = pasted.map(|t| deckstring::parse_pasted(&t)) else { return };
    let name = name.unwrap_or_else(|| tr("Imported deck").into());
    match s.settings.paste_import {
        PasteImport::Save => {
            let id = s.import_deck(name, code, &deck, None, "pasted");
            st.selected_deck = Some(id);
            if s.settings.tag_on_import {
                st.tags_edit = Some((id, String::new()));
            }
        }
        PasteImport::Edit => {
            let stored = StoredDeck { name, class: s.db.deck_class(&deck), code, ..StoredDeck::default() };
            st.editor = Editor::imported(&stored);
            st.flyout = st.editor.is_some().then_some(Flyout::Editor);
        }
    }
}

/// The window's own title bar: accent blue, the name in capitals, HDT's window commands
/// (settings, discord, help), then minimize, maximize and close. Dragging it moves the
/// window, double-clicking maximizes.
fn title_bar(ui: &mut Ui, st: &mut MainState) {
    let rect = ui.max_rect();
    let bar = ui.interact(rect, ui.scope_id().with("title-drag"), Sense::click_and_drag());
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, pal::accent());
    // The icon's place: a small card in white.
    let icon = Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), vec2(14.0, 18.0));
    p.rect_stroke(icon, 2.0, Stroke::new(1.6, Color32::from_white_alpha(200)), StrokeKind::Inside);
    p.line_segment([icon.left_center() + vec2(3.0, -2.0), icon.right_center() + vec2(-3.0, -2.0)], Stroke::new(1.4, Color32::from_white_alpha(200)));
    p.line_segment([icon.left_center() + vec2(3.0, 2.0), icon.right_center() + vec2(-3.0, 2.0)], Stroke::new(1.4, Color32::from_white_alpha(200)));
    p.text(pos2(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, "HS TRACKER", FontId::proportional(16.0), Color32::WHITE);
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let mut x = rect.right();
    let mut button = |ui: &mut Ui, width: f32, id: &str, close: bool| {
        x -= width;
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
        let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
        if resp.hovered() {
            p.rect_filled(r, 0.0, if close { Color32::from_rgb(0xE8, 0x11, 0x23) } else { Color32::from_white_alpha(45) });
        }
        (r, resp)
    };
    let white = Stroke::new(1.0, Color32::WHITE);
    let (r, close) = button(ui, 46.0, "close", true);
    let c = r.center();
    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], white);
    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], white);
    let (r, max) = button(ui, 46.0, "max", false);
    let c = r.center();
    if maximized {
        p.rect_stroke(Rect::from_center_size(c + vec2(-1.5, 1.5), vec2(8.0, 8.0)), 0.0, white, StrokeKind::Inside);
        p.line_segment([c + vec2(-3.5, -4.5), c + vec2(4.5, -4.5)], white);
        p.line_segment([c + vec2(4.5, -4.5), c + vec2(4.5, 3.5)], white);
    } else {
        p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 0.0, white, StrokeKind::Inside);
    }
    let (r, min) = button(ui, 46.0, "min", false);
    p.line_segment([r.center() + vec2(-5.0, 0.0), r.center() + vec2(5.0, 0.0)], white);
    // HDT's window commands: an icon and a lower-case word each.
    let mut command = |ui: &mut Ui, glyph: &str, label: &str, id: &str| {
        let text = p.layout_no_wrap(label.to_string(), FontId::proportional(13.0), Color32::WHITE);
        let width = 16.0 + 4.0 + text.size().x + 16.0;
        let (r, resp) = button(ui, width, id, false);
        p.text(pos2(r.left() + 8.0 + 8.0, r.center().y), Align2::CENTER_CENTER, glyph, FontId::proportional(14.0), Color32::WHITE);
        p.galley(pos2(r.left() + 8.0 + 16.0 + 4.0, r.center().y - text.size().y / 2.0), text, Color32::WHITE);
        resp
    };
    let help = command(ui, "?", tr("help"), "help");
    let discord = command(ui, "💬", "discord", "discord");
    let settings = command(ui, "⚙", tr("settings"), "settings");
    if close.clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
    if max.clicked() || (bar.double_clicked() && !close.hovered()) {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
    if min.clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    if settings.clicked() {
        st.flyout = if st.flyout == Some(Flyout::Settings) { None } else { Some(Flyout::Settings) };
    }
    if discord.clicked() {
        st.flyout = Some(Flyout::Missing("Discord", tr("HDT links to its community's Discord server; this tracker has none.")));
    }
    if help.clicked() {
        st.flyout = if st.flyout == Some(Flyout::Help) { None } else { Some(Flyout::Help) };
    }
    if bar.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Resizing the window from its edges and corners (it has no Windows frame).
fn resize_edges(ui: &mut Ui, window: Rect) {
    if ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let (e, c) = (4.0, 10.0);
    let zones = [
        (Rect::from_min_max(window.left_top(), pos2(window.right(), window.top() + e)), ResizeDirection::North, CursorIcon::ResizeNorth),
        (Rect::from_min_max(pos2(window.left(), window.bottom() - e), window.right_bottom()), ResizeDirection::South, CursorIcon::ResizeSouth),
        (Rect::from_min_max(window.left_top(), pos2(window.left() + e, window.bottom())), ResizeDirection::West, CursorIcon::ResizeWest),
        (Rect::from_min_max(pos2(window.right() - e, window.top()), window.right_bottom()), ResizeDirection::East, CursorIcon::ResizeEast),
        (Rect::from_min_size(window.left_top(), vec2(c, c)), ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest),
        (Rect::from_min_size(pos2(window.right() - c, window.top()), vec2(c, c)), ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast),
        (Rect::from_min_size(pos2(window.left(), window.bottom() - c), vec2(c, c)), ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest),
        (Rect::from_min_size(window.right_bottom() - vec2(c, c), vec2(c, c)), ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast),
    ];
    for (i, (zone, direction, icon)) in zones.into_iter().enumerate() {
        let resp = ui.interact(zone, ui.scope_id().with(("resize", i)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(icon);
        }
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

/// HDT's news bar's place: what needs saying about the tracker itself.
fn news(s: &Shared, env: &Env) -> Option<RichText> {
    if let Some(note) = s.notes.first() {
        return Some(RichText::new(note).color(pal::warn()));
    }
    if let (crate::update::State::Available(release), true) = (crate::update::state(), s.settings.show_news) {
        return Some(RichText::new(trf("Version {} is available: Settings › System.", &[&release.version])).color(pal::highlight()));
    }
    if let DbState::Failed(e) = &s.db_state {
        return Some(RichText::new(e).color(pal::error()));
    }
    (s.log_file.is_none() && s.searched_for_logs && env.hearthstone_running)
        .then(|| RichText::new(tr("Hearthstone's logs weren't found (start with --hs-dir)")).color(pal::error()))
}

/// A menu entry for something this tracker doesn't do: shown, greyed, saying so.
fn missing_item(ui: &mut Ui, label: &str) {
    ui.add_enabled(false, egui::Button::new(label.to_uppercase()).frame(false)).on_disabled_hover_text(tr("Not available in this tracker."));
}

fn item(ui: &mut Ui, label: &str) -> bool {
    let clicked = ui.add(egui::Button::new(label.to_uppercase()).frame(false)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// HDT's menu: NEW, DECK, IMPORT, EXPORT, STATS, HSREPLAY, REPLAYS, PLUGINS.
fn menu_bar(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    let deck = st.selected_deck.and_then(|id| s.store.deck(id)).cloned();
    egui::MenuBar::new().ui(ui, |ui| {
        ui.style_mut().text_styles.insert(egui::TextStyle::Button, FontId::proportional(13.0));
        ui.menu_button(tr("NEW"), |ui| {
            for class in CLASSES {
                if item(ui, &class_name(class)) {
                    st.editor = Some(Editor::new_deck(class));
                    st.flyout = Some(Flyout::Editor);
                }
            }
        });
        ui.menu_button(tr("DECK"), |ui| {
            let Some(d) = &deck else {
                ui.label(RichText::new(tr("Select a deck first.")).color(pal::muted()));
                return;
            };
            if item(ui, tr("Edit deck")) {
                st.editor = Editor::edit(d);
                st.flyout = st.editor.is_some().then_some(Flyout::Editor);
            }
            if item(ui, tr("Edit name")) {
                st.rename = Some((d.id, d.name.clone()));
            }
            if item(ui, tr("Edit notes")) {
                st.notes_edit = Some((d.id, d.notes.clone()));
            }
            if item(ui, tr("Edit tags")) {
                st.tags_edit = Some((d.id, String::new()));
            }
            ui.menu_button(tr("Quick set tag").to_uppercase(), |ui| decks::quick_tags(ui, d.id, s));
            let arena = d.kind == "arena";
            if item(ui, if arena { tr("Move to Constructed") } else { tr("Move to arena") }) {
                if let Some(d) = s.store.deck_mut(d.id) {
                    d.kind = if arena { String::new() } else { "arena".into() };
                    let _ = s.store.save_decks();
                }
            }
            if item(ui, tr("Version history")) {
                st.history_sel = usize::MAX;
                st.flyout = Some(Flyout::History(d.id));
            }
            missing_item(ui, tr("Show missing cards"));
            if d.url.is_empty() {
                missing_item(ui, tr("Update (web)"));
                missing_item(ui, tr("Open website"));
            } else {
                if item(ui, tr("Update (web)")) {
                    st.web.start(ui.ctx(), &d.url, Some(d.id));
                    st.flyout = Some(Flyout::Web);
                }
                if item(ui, tr("Open website")) {
                    platform::open(&d.url);
                }
            }
            if item(ui, if d.archived { tr("Unarchive") } else { tr("Archive") }) {
                if let Some(d) = s.store.deck_mut(d.id) {
                    d.archived = !d.archived;
                    let _ = s.store.save_decks();
                }
            }
            if item(ui, tr("Delete")) {
                st.confirm_delete = Some(d.id);
            }
            if item(ui, tr("Clone")) {
                st.editor = Editor::clone_of(d);
                st.flyout = st.editor.is_some().then_some(Flyout::Editor);
            }
        });
        ui.menu_button(tr("IMPORT"), |ui| {
            if item(ui, tr("From deck code")) {
                st.flyout = Some(Flyout::Import);
            }
            if item(ui, tr("From Constructed")) {
                st.flyout = Some(Flyout::Info(
                    tr("From Constructed"),
                    tr("Your decks are added by themselves: when Hearthstone shows your collection, and when you queue with one (Settings › Tracker › Importing)."),
                ));
            }
            if item(ui, tr("From Tavern Brawl")) {
                st.flyout = Some(Flyout::Info(
                    tr("From Tavern Brawl"),
                    tr("A Tavern Brawl deck is added when you queue with it, and goes under BRAWL once it's only been played there."),
                ));
            }
            ui.menu_button(tr("OTHER"), |ui| {
                if item(ui, tr("From clipboard")) {
                    st.flyout = Some(Flyout::Import);
                }
                if item(ui, tr("From last game")) {
                    let last = s.store.games.iter().filter(|g| !g.player_cards.is_empty()).max_by(|a, b| a.start.cmp(&b.start));
                    match last {
                        Some(g) => {
                            st.editor = Some(Editor::from_cards(&s.db, &g.player_cards, &g.player_class));
                            st.flyout = Some(Flyout::Editor);
                        }
                        None => {
                            st.flyout = Some(Flyout::Info(tr("From last game"), tr("No game with the cards you played has been recorded yet.")));
                        }
                    }
                }
            });
            if item(ui, tr("From web")) {
                st.web = decks::WebImport::default();
                st.flyout = Some(Flyout::Web);
            }
        });
        ui.menu_button(tr("EXPORT"), |ui| {
            let Some(d) = &deck else {
                ui.label(RichText::new(tr("Select a deck first.")).color(pal::muted()));
                return;
            };
            if item(ui, tr("To Hearthstone")) {
                ui.ctx().copy_text(format!("### {}\n{}\n", d.name, d.code));
            }
            if item(ui, tr("Copy names to clipboard")) {
                if let Ok(code) = deckstring::decode(&d.code) {
                    let names: Vec<String> = code
                        .cards
                        .iter()
                        .filter_map(|&(dbf, n)| s.db.by_dbf(dbf).map(|c| if n > 1 { format!("{n} {}", c.name) } else { c.name.clone() }))
                        .collect();
                    ui.ctx().copy_text(names.join("\n"));
                }
            }
            if item(ui, tr("Screenshot")) {
                st.shot = decks::Shot::default();
                st.flyout = Some(Flyout::Screenshot(d.id));
            }
        });
        ui.menu_button(tr("STATS"), |ui| {
            if item(ui, tr("Arena")) {
                st.mode = Mode::Arena;
                st.stats_games = false;
                st.flyout = Some(Flyout::Stats);
            }
            if item(ui, tr("Constructed")) {
                st.mode = Mode::All;
                st.stats_games = false;
                st.flyout = Some(Flyout::Stats);
            }
        });
        ui.menu_button("HSREPLAY", |ui| {
            for label in [tr("Login"), tr("Meta"), tr("Decks"), tr("My Replays")] {
                missing_item(ui, label);
            }
        })
        .response
        .on_hover_text(tr("HSReplay.net's services need its account and API, which this tracker doesn't use."));
        ui.menu_button(tr("REPLAYS"), |ui| {
            if item(ui, tr("Latest replays")) || item(ui, tr("Select from stats")) {
                st.stats_games = true;
                st.flyout = Some(Flyout::Stats);
            }
            missing_item(ui, tr("Load from file"));
        });
        ui.menu_button(tr("PLUGINS"), |ui| {
            missing_item(ui, tr("Empty..."));
        });
    });
}

// ---- the deck picker ------------------------------------------------------------

/// The deck picker, as HDT lays it out: deck types with the sort and search buttons,
/// the class buttons, the decks, then the active deck and "no-deck mode".
fn deck_picker(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    let active = s.deck.as_ref().and_then(|d| d.store_id);
    if st.search_open {
        let resp = ui.add(TextEdit::singleline(&mut st.deck_search).hint_text(tr("Search...")).desired_width(f32::INFINITY));
        resp.request_focus();
    }
    // Deck types (a row of equal cells), then sort and search in 40 x 40 boxes.
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let boxes = 2.0 * (40.0 + 2.0);
    let types = Rect::from_min_max(row.min, pos2(row.right() - boxes, row.bottom()));
    ui.painter().rect_stroke(types, 0.0, Stroke::new(1.0, pal::line()), StrokeKind::Inside);
    let cell = types.width() / DeckType::ALL.len() as f32;
    for (i, t) in DeckType::ALL.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(types.left() + i as f32 * cell, types.top()), vec2(cell, types.height())).shrink(1.0);
        let resp = ui.interact(r, ui.scope_id().with(("deck-type", i)), Sense::click());
        let on = st.deck_type == t;
        if on {
            ui.painter().rect_filled(r, 0.0, pal::accent());
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, pal::accent_soft());
        }
        // Smaller letters when the cells are narrow, so each word fits its cell.
        let label = t.label().to_uppercase();
        let size = (r.width() / (label.chars().count() as f32 * 0.68)).clamp(7.0, 12.0);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, ui_semibold(size), if on { Color32::WHITE } else { pal::text() });
        if resp.clicked() {
            st.deck_type = t;
        }
    }
    for (i, (glyph, tip)) in [("⇅", tr("Sort and filter")), ("🔍", tr("Search"))].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(row.right() - boxes + 2.0 + i as f32 * 42.0, row.top()), vec2(40.0, 40.0));
        let resp = ui.interact(r, ui.scope_id().with(("picker-box", i)), Sense::click()).on_hover_text(tip);
        ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, pal::text()), StrokeKind::Inside);
        if resp.hovered() {
            ui.painter().rect_filled(r.shrink(1.0), 0.0, pal::accent_soft());
        }
        let shown = if i == 1 && st.search_open { "✕" } else { glyph };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, shown, FontId::proportional(18.0), pal::text());
        if i == 0 {
            egui::Popup::menu(&resp)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| decks::sort_filter(ui, s, &mut st.new_tag));
        } else if resp.clicked() {
            st.search_open = !st.search_open;
            st.deck_search.clear();
        }
    }
    ui.add_space(2.0);
    // The class buttons: all, each class, archived.
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    ui.painter().rect_stroke(row, 0.0, Stroke::new(1.0, pal::line()), StrokeKind::Inside);
    let mut x = row.left() + 1.0;
    let items: Vec<(Option<&'static str>, bool)> =
        std::iter::once((None, false)).chain(CLASSES.iter().map(|c| (Some(*c), false))).chain(std::iter::once((None, true))).collect();
    // 38 x 38 each, smaller when they wouldn't all fit.
    let size = ((row.width() - 2.0) / items.len() as f32).min(38.0);
    for (i, (class, archived)) in items.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, row.center().y - size / 2.0), vec2(size, size));
        x += size;
        let resp = ui.interact(r, ui.scope_id().with(("class", i)), Sense::click()).on_hover_text(match (class, archived) {
            (Some(c), _) => class_name(c),
            (None, false) => tr("All").into(),
            (None, true) => tr("Archived").into(),
        });
        let on = if archived { st.show_archived } else { st.class_filter == class };
        if on {
            ui.painter().rect_filled(r, 0.0, pal::accent());
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, pal::accent_soft());
        }
        let icon = r.shrink(1.0);
        let picture = match (class, archived) {
            (Some(c), _) => class_icon(c),
            (None, false) if pal::dark() => Some("resources/classicons/general/basedark/all.png"),
            (None, true) if pal::dark() => Some("resources/classicons/general/basedark/archived.png"),
            (None, false) => Some("resources/classicons/general/baselight/all.png"),
            (None, true) => Some("resources/classicons/general/baselight/archived.png"),
        };
        match picture.and_then(|p| env.images.hdt_embedded(p)) {
            Some(t) => {
                ui.painter().image(t, icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                let label = class.map_or_else(|| if archived { "▣".to_string() } else { tr("ALL").to_string() }, |c| class_name(c).chars().take(2).collect());
                ui.painter().text(icon.center(), Align2::CENTER_CENTER, label, ui_semibold(11.0), pal::text());
            }
        }
        if resp.clicked() {
            if archived {
                st.show_archived = !st.show_archived;
            } else {
                st.class_filter = class;
            }
        }
    }
    ui.add_space(2.0);

    // The decks, then the active deck and no-deck mode at the bottom.
    let bottom = 30.0;
    let search = st.deck_search.to_lowercase();
    let mut last_played: HashMap<u64, &str> = HashMap::new();
    for g in &s.store.games {
        if let Some(id) = g.deck_id {
            let e = last_played.entry(id).or_insert(g.start.as_str());
            if g.start.as_str() > *e {
                *e = g.start.as_str();
            }
        }
    }
    let mut decks: Vec<&StoredDeck> = s
        .store
        .decks
        .iter()
        .filter(|d| d.archived == st.show_archived)
        .filter(|d| st.class_filter.is_none_or(|c| c == d.class))
        .filter(|d| match st.deck_type {
            DeckType::All => true,
            DeckType::Arena => d.kind == "arena",
            DeckType::Brawl => d.kind == "brawl",
            DeckType::Dungeon => d.kind == "dungeon",
            t => d.kind.is_empty() && deckstring::decode(&d.code).is_ok_and(|c| t.holds(c.format)),
        })
        .filter(|d| decks::tags_match(d, &s.settings))
        .filter(|d| search.is_empty() || d.name.to_lowercase().contains(&search) || class_name(&d.class).to_lowercase().contains(&search))
        .collect();
    decks::sort_decks(&mut decks, s, &last_played);
    let list_h = (ui.available_height() - bottom - 4.0).max(60.0);
    let mut chosen = None;
    let mut used = None;
    let mut archive = None;
    let mut shot = None;
    let mut edit = None;
    ScrollArea::vertical().id_salt("decks").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
        if decks.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(tr("No decks here. They're added when Hearthstone shows your collection or you queue; or IMPORT › FROM DECK CODE.")).color(pal::muted()));
            });
        }
        for d in &decks {
            let (w, l) = s.store.deck_record(d.id);
            let date = match s.settings.deck_date {
                DeckDate::None => "",
                DeckDate::LastPlayed => last_played.get(&d.id).copied().unwrap_or(&d.created),
                DeckDate::LastEdited => if d.edited.is_empty() { &d.created } else { &d.edited },
            };
            let (row, use_clicked) = deck_row(ui, env, d, st.selected_deck == Some(d.id), active == Some(d.id), (w, l), date, s.settings.deck_caps);
            if row.clicked() {
                chosen = Some(d.id);
                if s.settings.auto_use_deck {
                    used = Some(d.id);
                }
            }
            if use_clicked {
                used = Some(d.id);
            }
            row.context_menu(|ui| {
                if item(ui, tr("Use")) {
                    used = Some(d.id);
                }
                if item(ui, tr("Export")) {
                    ui.ctx().copy_text(format!("### {}\n{}\n", d.name, d.code));
                }
                if item(ui, tr("Screenshot")) {
                    shot = Some(d.id);
                }
                if item(ui, tr("Edit deck")) {
                    edit = Some(d.id);
                }
                if item(ui, tr("Edit name")) {
                    st.rename = Some((d.id, d.name.clone()));
                }
                if item(ui, tr("Notes")) {
                    st.notes_edit = Some((d.id, d.notes.clone()));
                }
                if item(ui, tr("Tags")) {
                    st.tags_edit = Some((d.id, String::new()));
                }
                if item(ui, if d.archived { tr("Unarchive") } else { tr("Archive") }) {
                    archive = Some(d.id);
                }
                if item(ui, tr("Delete")) {
                    st.confirm_delete = Some(d.id);
                }
            });
        }
    });
    if let Some(id) = chosen {
        st.selected_deck = Some(id);
    }
    if let Some(id) = used {
        st.selected_deck = Some(id);
        s.use_deck(id);
    }
    if let Some(d) = archive.and_then(|id| s.store.deck_mut(id)) {
        d.archived = !d.archived;
        let _ = s.store.save_decks();
    }
    if let Some(id) = shot {
        st.shot = decks::Shot::default();
        st.flyout = Some(Flyout::Screenshot(id));
    }
    if let Some(d) = edit.and_then(|id| s.store.deck(id)) {
        st.editor = Editor::edit(d);
        st.flyout = st.editor.is_some().then_some(Flyout::Editor);
    }
    // Active deck: name and record; no-deck mode.
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let width = ui.available_width() - 140.0;
        let (r, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, pal::text()), StrokeKind::Inside);
        let label = ui.painter().layout_no_wrap(tr("Active deck:").to_uppercase(), ui_semibold(14.0), pal::text());
        let lw = label.size().x;
        ui.painter().galley(pos2(r.left() + 6.0, r.center().y - label.size().y / 2.0), label, pal::text());
        let (name, stats) = match s.deck.as_ref() {
            Some(d) => {
                let (w, l) = d.store_id.map(|id| s.store.deck_record(id)).unwrap_or((0, 0));
                (d.name.clone(), stats_string(w, l))
            }
            None => (tr("None").to_uppercase(), String::new()),
        };
        let stats = ui.painter().layout_no_wrap(stats, FontId::proportional(14.0), pal::muted());
        let room = r.width() - 6.0 - lw - 8.0 - stats.size().x - 12.0;
        let shown = elide(ui.painter(), &name, FontId::proportional(14.0), room);
        ui.painter().text(pos2(r.left() + 6.0 + lw + 8.0, r.center().y), Align2::LEFT_CENTER, shown, FontId::proportional(14.0), pal::text());
        ui.painter().galley(pos2(r.right() - 6.0 - stats.size().x, r.center().y - stats.size().y / 2.0), stats, pal::muted());
        let no_deck = s.deck.is_none();
        let (r, resp) = ui.allocate_exact_size(vec2(130.0, 26.0), Sense::click());
        ui.painter().rect_filled(r, 0.0, if no_deck { pal::accent() } else if resp.hovered() { pal::accent_soft() } else { pal::bg() });
        ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, pal::text()), StrokeKind::Inside);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("No-deck mode").to_uppercase(), ui_semibold(14.0), if no_deck { Color32::WHITE } else { pal::text() });
        if resp.clicked() && !no_deck {
            s.clear_deck();
        }
    });
}

/// `text` cut short with "…" so it fits in `room` points.
fn elide(p: &egui::Painter, text: &str, font: FontId, room: f32) -> String {
    let fits = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), pal::text()).size().x <= room;
    if fits(text) {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.pop().is_some() {
        let t = format!("{}…", chars.iter().collect::<String>().trim_end());
        if fits(&t) {
            return t;
        }
    }
    String::new()
}

/// HDT's record line: "5-3 (63%)".
fn stats_string(w: u32, l: u32) -> String {
    if w + l == 0 { "0-0".to_string() } else { format!("{w}-{l} ({:.0}%)", 100.0 * w as f32 / (w + l) as f32) }
}

/// One deck in HDT's "Layout1": the class picture, the name (bold for the deck in use)
/// over its record, "USE" and the date it was last played at the right, a line below.
#[allow(clippy::too_many_arguments)]
fn deck_row(ui: &mut Ui, env: &Env, d: &StoredDeck, selected: bool, active: bool, record: (u32, u32), date: &str, caps: bool) -> (egui::Response, bool) {
    // HDT's Layout 2: one line each.
    let compact = ui.ctx().data(|m| m.get_temp::<bool>(egui::Id::unique("compact-decks"))).unwrap_or(false);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if compact { 32.0 } else { 50.0 }), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(r, 0.0, pal::accent());
    } else if resp.hovered() {
        p.rect_filled(r, 0.0, pal::accent_soft());
    }
    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, pal::line()));
    let (fg, gray) = if selected { (Color32::WHITE, Color32::from_white_alpha(220)) } else { (pal::text(), pal::muted()) };
    let side = if compact { 28.0 } else { 46.0 };
    let icon = Rect::from_min_size(pos2(r.left() + 5.0, r.top() + 2.0), vec2(side, side));
    match class_icon(&d.class).and_then(|p| env.images.hdt_embedded(p)) {
        Some(t) => {
            p.image(t, icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.circle_filled(icon.center(), side / 2.0 - 1.0, class_color(&d.class));
        }
    }
    let shown = if caps { d.name.to_uppercase() } else { d.name.clone() };
    if compact {
        let use_rect = Rect::from_min_max(pos2(r.right() - 60.0, r.top()), r.right_bottom());
        let use_resp = ui.interact(use_rect, ui.scope_id().with(("use", d.id)), Sense::click());
        let use_label = if active { tr("Active") } else { tr("Use") }.to_uppercase();
        let use_font = if use_resp.hovered() { widgets::bold_font(12.0) } else { FontId::proportional(12.0) };
        p.text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, use_label, use_font, gray);
        let (w, l) = record;
        let stats = p.layout_no_wrap(stats_string(w, l), FontId::proportional(12.0), gray);
        let stats_x = r.right() - 64.0 - stats.size().x;
        p.galley(pos2(stats_x, r.center().y - stats.size().y / 2.0), stats, gray);
        let left = icon.right() + 8.0;
        let font = if active { widgets::bold_font(14.0) } else { FontId::proportional(14.0) };
        let name = elide(p, &shown, font.clone(), (stats_x - 8.0 - left).max(30.0));
        p.text(pos2(left, r.center().y), Align2::LEFT_CENTER, name, font, fg);
        return (resp, use_resp.clicked());
    }
    // "USE" (bold under the cursor) and the date, on the right.
    let use_rect = Rect::from_min_max(pos2(r.right() - 75.0, r.top()), pos2(r.right(), r.center().y + 6.0));
    let use_resp = ui.interact(use_rect, ui.scope_id().with(("use", d.id)), Sense::click());
    let use_label = if active { tr("Active") } else { tr("Use") }.to_uppercase();
    let use_font = if use_resp.hovered() { widgets::bold_font(13.0) } else { FontId::proportional(13.0) };
    p.text(pos2(r.right() - 10.0, r.top() + 17.0), Align2::RIGHT_CENTER, use_label, use_font, gray);
    p.text(pos2(r.right() - 10.0, r.bottom() - 10.0), Align2::RIGHT_CENTER, date.get(..10).unwrap_or(date), FontId::proportional(11.0), gray);
    // The name over the record.
    let left = icon.right() + 10.0;
    let name_font = if active { widgets::bold_font(17.0) } else { FontId::proportional(17.0) };
    let name = p.layout(shown, name_font, fg, (r.right() - 90.0 - left).max(40.0));
    p.galley(pos2(left, r.top() + 5.0), name, fg);
    let (w, l) = record;
    p.text(pos2(left, r.top() + 34.0), Align2::LEFT_CENTER, stats_string(w, l), FontId::proportional(14.0), gray);
    (resp, use_resp.clicked())
}

// ---- my games and the deck's list --------------------------------------------------

/// A MahApps group box: the title in capitals on an accent strip, the content inside a
/// 1-pixel accent border.
fn group_box<R>(ui: &mut Ui, title: &str, right: Option<&str>, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, pal::accent()))
        .show(ui, |ui| {
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            ui.painter().rect_filled(head, 0.0, pal::accent());
            ui.painter().text(pos2(head.left() + 6.0, head.center().y), Align2::LEFT_CENTER, title.to_uppercase(), ui_semibold(13.0), Color32::WHITE);
            if let Some(right) = right {
                ui.painter().text(pos2(head.right() - 6.0, head.center().y), Align2::RIGHT_CENTER, right, FontId::proportional(13.0), Color32::from_white_alpha(180));
            }
            egui::Frame::new().inner_margin(Margin::same(6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            })
            .inner
        })
        .inner
}

/// The middle column: HSReplay.net's statistics for the deck (not available here), and
/// "My games": the record with the deck and its latest games.
fn my_games(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    let _ = env;
    group_box(ui, tr("Global statistics - HSReplay.net"), None, |ui| {
        ui.label(RichText::new(tr("Select a deck with HSReplay.net icon to see global data here!")).color(pal::muted()));
        ui.label(RichText::new(tr("Not available in this tracker: HSReplay.net's deck statistics need its API. The mulligan guide uses your own games instead.")).color(pal::warn()).small());
    });
    ui.add_space(5.0);
    let id = st.selected_deck.or_else(|| s.deck.as_ref().and_then(|d| d.store_id));
    group_box(ui, tr("My games"), Some("⚙"), |ui| {
        let Some(id) = id.filter(|id| s.store.deck(*id).is_some()) else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| ui.label(RichText::new(tr("Select a deck to see your recent games!")).color(pal::muted())));
            ui.add_space(20.0);
            return;
        };
        let games: Vec<&GameRecord> = s.store.games.iter().filter(|g| g.deck_id == Some(id)).collect();
        if games.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| ui.label(RichText::new(tr("Play some games!")).color(pal::muted())));
            ui.add_space(20.0);
            return;
        }
        let (w, l) = games.iter().fold((0, 0), |(w, l), g| match g.result {
            GameResult::Win => (w + 1, l),
            GameResult::Loss => (w, l + 1),
            _ => (w, l),
        });
        // The record as a ring, wins in green, losses in red, the win rate inside.
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(110.0, 110.0), Sense::hover());
            let c = r.center();
            let total = (w + l).max(1) as f32;
            let steps = 64;
            for i in 0..steps {
                let (a0, a1) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
                let color = if a0 < w as f32 / total { pal::good() } else { pal::error() };
                let at = |t: f32| {
                    let ang = -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::TAU;
                    c + vec2(ang.cos(), ang.sin()) * 46.0
                };
                ui.painter().line_segment([at(a0), at(a1)], Stroke::new(14.0, color));
            }
            ui.painter().text(c - vec2(0.0, 8.0), Align2::CENTER_CENTER, tr("Winrate"), FontId::proportional(11.0), pal::muted());
            let rate = if w + l > 0 { format!("{:.0}%", 100.0 * w as f32 / (w + l) as f32) } else { "–".into() };
            ui.painter().text(c + vec2(0.0, 8.0), Align2::CENTER_CENTER, rate, ui_semibold(16.0), pal::text());
            ui.vertical(|ui| {
                ui.add_space(30.0);
                ui.label(RichText::new(format!("{} {w}", tr("Wins:"))).color(pal::good()));
                ui.label(RichText::new(format!("{} {l}", tr("Losses:"))).color(pal::error()));
            });
        });
        mulligan_table(ui, &s.db, &games);
        ui.separator();
        ScrollArea::vertical().id_salt("my_games").show(ui, |ui| {
            for g in games.iter().rev().take(50) {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    match class_icon(&g.opponent_class).and_then(|p| env.images.hdt_embedded(p)) {
                        Some(t) => {
                            ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        None => {
                            ui.painter().circle_filled(r.center(), 10.0, class_color(&g.opponent_class));
                        }
                    }
                    ui.label(result_text(g));
                    let name = g.opponent_name.split('#').next().unwrap_or("");
                    ui.label(RichText::new(format!("{} {}", tr("vs."), if name.is_empty() { class_name(&g.opponent_class) } else { name.to_string() })).color(class_color(&g.opponent_class)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(g.start.get(..10).unwrap_or(&g.start)).color(pal::muted()).small());
                    });
                });
            }
        });
    });
}

/// The deck's mulligan guide, from your games with it: each card's rank, how often you
/// keep it, and your win rate with it in your opening hand.
fn mulligan_table(ui: &mut Ui, db: &CardDb, games: &[&GameRecord]) {
    let guide = crate::mulligan::Guide::from_games(games.iter().copied());
    egui::CollapsingHeader::new(trf("Mulligan guide ({} games)", &[&guide.games])).id_salt("mulligan_guide").show(ui, |ui| {
        if guide.games == 0 {
            ui.label(RichText::new(tr("No opening hands recorded with this deck yet.")).color(pal::muted()));
            return;
        }
        let base = guide.win_rate().unwrap_or(0.5);
        let pct = |v: Option<f64>| v.map_or_else(|| "–".to_string(), |v| format!("{:.0}%", 100.0 * v));
        // Ranked cards first, then those only ever sent back.
        let ranked = guide.ranked();
        let mut rest: Vec<&str> = guide.cards.keys().map(String::as_str).filter(|c| !ranked.contains(c)).collect();
        rest.sort_by_key(|c| db.name(c).to_string());
        egui::Grid::new("mulligan_grid").striped(true).spacing(vec2(14.0, 3.0)).show(ui, |ui| {
            for head in [tr("Rank"), tr("Card"), tr("Win rate"), tr("Kept"), tr("Games")] {
                ui.label(RichText::new(head).color(pal::muted()).small());
            }
            ui.end_row();
            let rows = ranked.iter().enumerate().map(|(i, c)| (Some(i + 1), *c)).chain(rest.iter().map(|c| (None, *c)));
            for (rank, card) in rows {
                let stats = guide.cards[card];
                ui.label(rank.map_or_else(|| "–".to_string(), |r| format!("#{r}")));
                ui.label(db.name(card));
                let color = match stats.win_rate().map(|w| w - base) {
                    Some(d) if d > 0.03 => pal::good(),
                    Some(d) if d < -0.03 => pal::error(),
                    _ => pal::text(),
                };
                ui.label(RichText::new(pct(stats.win_rate())).color(color));
                ui.label(format!("{} ({}/{})", pct(stats.keep_rate()), stats.kept, stats.offered));
                ui.label(stats.games.to_string());
                ui.end_row();
            }
        });
        ui.label(RichText::new(trf("Win rate: in games with the card in your opening hand. Your win rate with the deck: {}.", &[&pct(guide.win_rate())])).color(pal::muted()).small());
    });
}

/// The right column: START HEARTHSTONE while it isn't running, the deck's cards as the
/// overlay's bars, and the mana curve at the bottom.
fn deck_panel(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    if !env.hearthstone_running {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
        ui.painter().rect_filled(r, 0.0, if resp.hovered() { pal::highlight() } else { pal::accent() });
        let icon = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 6.0), vec2(34.0, 34.0));
        if let Some(t) = env.images.hdt_embedded("resources/hearthstone-icon.png") {
            ui.painter().image(t, icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        ui.painter().text(pos2(icon.right() + 8.0, r.center().y), Align2::LEFT_CENTER, tr("Start Hearthstone").to_uppercase(), FontId::proportional(14.0), Color32::WHITE);
        if resp.clicked() {
            platform::open("battlenet://WTCG");
        }
        ui.add_space(5.0);
    }
    let id = st.selected_deck.or_else(|| s.deck.as_ref().and_then(|d| d.store_id));
    let Some(deck) = id.and_then(|id| s.store.deck(id)).cloned() else {
        return;
    };
    let Ok(code) = deckstring::decode(&deck.code) else {
        ui.label(RichText::new(tr("This deck's code can't be read.")).color(pal::error()));
        return;
    };
    let mut rows: Vec<Row> = code.cards.iter().filter_map(|&(dbf, n)| deck_row_of(&s.db, dbf, n)).collect();
    rows.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
    let style = RowStyle {
        theme: s.settings.theme,
        show_chance: false,
        highlight_hand: false,
        highlight_drawn: false,
        highlight_discarded: false,
        rarity_mana: s.settings.rarity_mana,
        mana_crystal: s.settings.mana_crystal,
    };
    let curve_h = if s.settings.show_mana_curve { 150.0 + 5.0 } else { 0.0 };
    ScrollArea::vertical().id_salt("deck_cards").max_height(ui.available_height() - curve_h).auto_shrink([false, false]).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            let (locale, tooltips) = (s.settings.language.clone(), s.settings.window_card_tooltips);
            let draw = |ui: &mut Ui, rows: &[Row]| {
                for row in rows {
                    decks::bar(ui, env.images, row, &style, &locale, tooltips);
                }
            };
            draw(ui, &rows);
            let nothing_drawn = std::collections::HashMap::new();
            for (label, rows) in crate::tracker::sideboards(&s.db, &code, &nothing_drawn, &nothing_drawn) {
                ui.add_space(4.0);
                ui.label(RichText::new(label).color(pal::muted()));
                draw(ui, &rows);
            }
        });
    });
    if s.settings.show_mana_curve {
        ui.add_space(5.0);
        mana_curve(ui, &rows);
    }
}

fn deck_row_of(db: &CardDb, dbf: u32, count: u32) -> Option<Row> {
    let c = db.by_dbf(dbf)?;
    Some(Row {
        card_id: c.id.clone(),
        name: c.name.clone(),
        cost: c.cost,
        rarity: c.rarity(),
        count,
        dimmed: false,
        draw_chance: None,
        unknown: false,
        in_hand: 0,
        last_drawn: false,
        discarded: 0,
        created: false,
    })
}

/// Asks before deleting the deck the DECK menu was used on.
fn delete_prompt(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    let Some(id) = st.confirm_delete else { return };
    let Some(name) = s.store.deck(id).map(|d| d.name.clone()) else {
        st.confirm_delete = None;
        return;
    };
    let modal = egui::Modal::new(egui::Id::unique("delete-deck")).show(ui.ctx(), |ui| {
        ui.label(RichText::new(tr("Delete deck")).font(ui_light(22.0)));
        if s.settings.keep_stats_when_deleting {
            ui.label(trf("Delete \"{}\"? Its games stay in your history.", &[&name]));
        } else {
            ui.label(trf("Delete \"{}\" and its games?", &[&name]));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Delete").to_uppercase()).clicked() {
                let tracking = s.deck.as_ref().and_then(|d| d.store_id) == Some(id);
                if !s.settings.keep_stats_when_deleting {
                    let games: Vec<u64> = s.store.games.iter().filter(|g| g.deck_id == Some(id)).map(|g| g.id).collect();
                    for g in games {
                        s.store.delete_game(g);
                    }
                    let _ = s.store.save_games();
                }
                s.store.delete_deck(id);
                let _ = s.store.save_decks();
                if tracking {
                    s.clear_deck();
                }
                if st.selected_deck == Some(id) {
                    st.selected_deck = None;
                }
                st.confirm_delete = None;
            }
            if ui.button(tr("Cancel").to_uppercase()).clicked() {
                st.confirm_delete = None;
            }
        });
    });
    if modal.should_close() {
        st.confirm_delete = None;
    }
}

/// HDT's "Edit name" dialog.
fn rename_prompt(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    let Some((id, mut text)) = st.rename.take() else { return };
    let mut keep = true;
    let modal = egui::Modal::new(egui::Id::unique("rename-deck")).show(ui.ctx(), |ui| {
        ui.label(RichText::new(tr("Edit name")).font(ui_light(22.0)));
        let resp = ui.add(TextEdit::singleline(&mut text).desired_width(300.0));
        resp.request_focus();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(tr("Save").to_uppercase()).clicked() || enter {
                let name = text.trim().to_string();
                if let Some(d) = s.store.deck_mut(id).filter(|_| !name.is_empty()) {
                    d.name = name.clone();
                    if let Some(active) = s.deck.as_mut().filter(|a| a.store_id == Some(id)) {
                        active.name = name;
                    }
                    let _ = s.store.save_decks();
                }
                keep = false;
            }
            if ui.button(tr("Cancel").to_uppercase()).clicked() {
                keep = false;
            }
        });
    });
    if keep && !modal.should_close() {
        st.rename = Some((id, text));
    }
}

// ---- flyouts ------------------------------------------------------------------------

/// HDT's backups: one made on the first start of each day (the last seven kept), and
/// any made by hand; each can be put back.
fn backups(ui: &mut Ui, st: &mut MainState) {
    ui.label(RichText::new(tr("A backup of your decks, games and settings is made on the first start of each day; the last 7 are kept.")).color(pal::muted()));
    ui.horizontal(|ui| {
        if ui.button(tr("Make a backup now").to_uppercase()).clicked() {
            st.backup_msg = Some(match crate::backup::create(false, &crate::watcher::now_string()) {
                Ok(_) => (tr("Backed up.").into(), true),
                Err(e) => (e, false),
            });
        }
        if ui.button(tr("Open the backup folder").to_uppercase()).clicked() {
            let dir = crate::backup::dir();
            let _ = std::fs::create_dir_all(&dir);
            platform::open(&dir.display().to_string());
        }
    });
    if let Some((msg, ok)) = &st.backup_msg {
        ui.label(RichText::new(msg).color(if *ok { pal::good() } else { pal::error() }));
    }
    ui.add_space(6.0);
    let list = crate::backup::list();
    if list.is_empty() {
        ui.label(RichText::new(tr("No backups yet.")).color(pal::muted()));
    }
    let mut restore = None;
    let mut delete = None;
    egui::Grid::new("backups").num_columns(4).spacing(vec2(14.0, 4.0)).striped(true).show(ui, |ui| {
        for b in &list {
            ui.label(&b.made);
            ui.label(RichText::new(if b.daily { tr("daily") } else { tr("by hand") }).color(pal::muted()));
            ui.label(RichText::new(format!("{} KB", b.bytes.div_ceil(1024))).color(pal::muted()));
            ui.horizontal(|ui| {
                if ui.button(tr("Restore").to_uppercase()).on_hover_text(tr("Your current data is backed up first")).clicked() {
                    restore = Some(b.name.clone());
                }
                if ui.button(tr("Delete").to_uppercase()).clicked() {
                    delete = Some(b.name.clone());
                }
            });
            ui.end_row();
        }
    });
    if let Some(name) = restore {
        st.backup_msg = Some(match crate::backup::restore(&name, &crate::watcher::now_string()) {
            Ok(()) => {
                st.requests.push(Request::ReloadData);
                (tr("Restored.").into(), true)
            }
            Err(e) => (e, false),
        });
    }
    if let Some(name) = delete {
        if let Err(e) = crate::backup::delete(&name) {
            st.backup_msg = Some((e, false));
        }
    }
}

/// HDT's names for its hotkey actions.
fn hotkey_label(a: HotkeyAction) -> &'static str {
    match a {
        HotkeyAction::ToggleOverlay => tr("Toggle overlay"),
        HotkeyAction::EditOverlay => tr("Move overlay things"),
        HotkeyAction::ShowWindow => tr("Show main window"),
        HotkeyAction::ToggleCardMarks => tr("Toggle overlay: card marks"),
        HotkeyAction::ToggleSecrets => tr("Toggle overlay: secrets"),
        HotkeyAction::ToggleTimers => tr("Toggle overlay: timers"),
        HotkeyAction::ToggleAttack => tr("Toggle overlay: attack icons"),
        HotkeyAction::ToggleEffects => tr("Toggle overlay: active effects"),
        HotkeyAction::ToggleCounters => tr("Toggle overlay: counters"),
        HotkeyAction::ToggleRelated => tr("Toggle overlay: related cards"),
        HotkeyAction::ToggleMyGames => tr("Toggle My Games panel"),
        HotkeyAction::ToggleNoDeck => tr("Toggle no-deck mode"),
        HotkeyAction::EditActiveDeck => tr("Edit active deck"),
        HotkeyAction::ImportFromWeb => tr("Import from web"),
        HotkeyAction::ImportFromClipboard => tr("Import from web: clipboard"),
        HotkeyAction::DeckScreenshot => tr("Deck screenshot"),
        HotkeyAction::GameScreenshot => tr("Game screenshot"),
        HotkeyAction::NoteDialog => tr("Note dialog"),
        HotkeyAction::StartHearthstone => tr("Start Hearthstone"),
        HotkeyAction::ShowStats => tr("Show stats"),
        HotkeyAction::ReloadDeck => tr("Reload deck"),
        HotkeyAction::CloseTracker => tr("Close the tracker"),
    }
}

/// A MahApps flyout's header: the round back button and the title.
fn flyout(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env, f: Flyout) {
    let title = match f {
        Flyout::Settings => tr("Settings"),
        Flyout::Stats => tr("Stats"),
        Flyout::Help => tr("Help"),
        Flyout::Import => tr("Deck Importing"),
        Flyout::Missing(name, _) | Flyout::Info(name, _) => name,
        Flyout::Editor => match st.editor.as_ref().and_then(|e| e.deck_id) {
            Some(_) => tr("Edit deck"),
            None => tr("New deck"),
        },
        Flyout::History(_) => tr("Version history"),
        Flyout::Screenshot(_) => tr("Screenshot"),
        Flyout::Web => tr("Import from web"),
    };
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
        let c = r.center();
        ui.painter().circle_stroke(c, 17.0, Stroke::new(2.0, if resp.hovered() { pal::accent() } else { pal::text() }));
        let arrow = Stroke::new(2.0, if resp.hovered() { pal::accent() } else { pal::text() });
        ui.painter().line_segment([c + vec2(-8.0, 0.0), c + vec2(8.0, 0.0)], arrow);
        ui.painter().line_segment([c + vec2(-8.0, 0.0), c + vec2(-2.0, -6.0)], arrow);
        ui.painter().line_segment([c + vec2(-8.0, 0.0), c + vec2(-2.0, 6.0)], arrow);
        if resp.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            st.flyout = None;
        }
        ui.add_space(6.0);
        ui.label(RichText::new(title).font(ui_light(28.0)).color(pal::text()));
    });
    ui.add_space(8.0);
    match f {
        Flyout::Settings => settings(ui, st, s, env),
        Flyout::Stats => {
            ui.horizontal(|ui| {
                for (games, label) in [(false, tr("Overview")), (true, tr("Games"))] {
                    let on = st.stats_games == games;
                    let text = RichText::new(label.to_uppercase()).font(ui_semibold(14.0)).color(if on { pal::accent() } else { pal::muted() });
                    if ui.add(egui::Button::new(text).frame(false)).clicked() {
                        st.stats_games = games;
                    }
                }
            });
            ui.separator();
            if st.stats_games {
                history(ui, st, s);
            } else {
                stats(ui, st, s);
            }
        }
        Flyout::Help => help(ui),
        Flyout::Import => import(ui, st, s),
        Flyout::Missing(_, why) => missing(ui, why),
        Flyout::Info(_, text) => {
            ui.label(RichText::new(text).color(pal::text()));
        }
        Flyout::Editor => {
            let Some(ed) = st.editor.as_mut() else {
                st.flyout = None;
                return;
            };
            match decks::editor(ui, ed, s, env.images) {
                Some(Ok(id)) => {
                    st.selected_deck = Some(id);
                    st.editor = None;
                    st.flyout = None;
                }
                Some(Err(())) => {
                    st.editor = None;
                    st.flyout = None;
                }
                None => {}
            }
        }
        Flyout::History(id) => decks::history(ui, id, &mut st.history_sel, s, env.images),
        Flyout::Screenshot(id) => decks::screenshot(ui, id, &mut st.shot, s, env.images),
        Flyout::Web => {
            if let Some(id) = decks::web_import(ui, &mut st.web, s) {
                st.selected_deck = Some(id);
                if s.settings.tag_on_import && st.web.update.is_none() {
                    st.tags_edit = Some((id, String::new()));
                }
            }
        }
    }
}

/// The page for an HDT feature this tracker doesn't have.
fn missing(ui: &mut Ui, why: &str) {
    ui.label(RichText::new(tr("Not available in this tracker.")).font(ui_semibold(15.0)).color(pal::warn()));
    ui.label(RichText::new(why).color(pal::muted()));
}

fn help(ui: &mut Ui) {
    ui.label(RichText::new(trf("This is version {}.", &[&env!("CARGO_PKG_VERSION")])).color(pal::muted()));
    ui.add_space(6.0);
    ui.label(tr("The overlay follows Hearthstone by itself. Its parts can be moved and resized: Settings › Overlay › General › Unlock overlay, or the hotkey."));
    ui.label(tr("Decks are added when Hearthstone shows your collection, and picked when you queue with one; IMPORT › FROM DECK CODE adds one by hand."));
    ui.label(tr("Games are recorded when they end: STATS shows them."));
    ui.add_space(6.0);
    if ui.button(tr("Open data folder").to_uppercase()).clicked() {
        platform::open(&crate::cards::data_dir().display().to_string());
    }
}

fn import(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    ui.label(tr("Paste a deck code, or Hearthstone's whole export:"));
    ui.add(TextEdit::multiline(&mut st.import_text).desired_rows(6).desired_width(f32::INFINITY).hint_text(tr("AAECA… or Hearthstone's whole export")));
    if ui.button(tr("Import").to_uppercase()).clicked() {
        match deckstring::parse_pasted(&st.import_text) {
            Ok((name, code, deck)) => {
                let id = s.import_deck(name.unwrap_or_else(|| tr("Imported deck").into()), code, &deck, None, "pasted");
                st.selected_deck = Some(id);
                if s.settings.tag_on_import {
                    st.tags_edit = Some((id, String::new()));
                }
                st.import_text.clear();
                st.import_msg = Some((tr("Imported.").into(), true));
                st.flyout = None;
            }
            Err(e) => st.import_msg = Some((e, false)),
        }
    }
    if let Some((msg, ok)) = &st.import_msg {
        ui.label(RichText::new(msg).color(if *ok { pal::good() } else { pal::error() }));
    }
}

// ---- shared bits ----------------------------------------------------------------------

/// Pasting the opponent's deck code (e.g. a friend's, or a tournament list) so the
/// overlay can show what's left of it.
fn opponent_link(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    let linked = s.opponent_deck.as_ref().map(|l| (l.name.clone().unwrap_or_else(|| "their deck".into()), l.deck.total_cards()));
    match linked {
        Some((name, cards)) => {
            ui.horizontal(|ui| {
                ui.label(trf("Linked \"{}\" ({} cards) for this game.", &[&name, &cards]));
                if ui.button(tr("Unlink").to_uppercase()).clicked() {
                    s.opponent_deck = None;
                }
            });
            if s.opponent_deck.is_some() && s.usable_opponent_deck().is_none() {
                ui.label(
                    RichText::new(tr("Not shown in this game: linked decks are for Friendly games unless you allow them everywhere in Settings."))
                        .color(pal::warn()),
                );
            }
        }
        None => {
            ui.label(RichText::new(tr("Paste their deck code to see what's left of it. It's unlinked when the game ends.")).color(pal::muted()));
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut st.opponent_text).hint_text(tr("AAECA…")).desired_width(320.0));
                if ui.button(tr("Link").to_uppercase()).clicked() {
                    match deckstring::parse_pasted(&st.opponent_text) {
                        Ok((name, _, deck)) => {
                            s.opponent_deck = Some(crate::watcher::LinkedDeck { name, deck });
                            st.opponent_text.clear();
                            st.opponent_error = None;
                        }
                        Err(e) => st.opponent_error = Some(e),
                    }
                }
            });
            if let Some(e) = &st.opponent_error {
                ui.label(RichText::new(e).color(pal::error()));
            }
        }
    }
}

fn result_text(g: &GameRecord) -> RichText {
    if let Some(p) = g.placement {
        let color = if p <= 4 { pal::good() } else { pal::error() };
        return RichText::new(format!("#{p}")).color(color);
    }
    match g.result {
        GameResult::Win => RichText::new(tr("Win")).color(pal::good()),
        GameResult::Loss => RichText::new(tr("Loss")).color(pal::error()),
        GameResult::Tie => RichText::new(tr("Tie")),
        GameResult::Unknown => RichText::new(tr("?")).color(pal::muted()),
    }
}

// ---- stats and history ------------------------------------------------------------

/// HDT's mana curve under the deck: a column for each cost (7+ last), the count over it.
fn mana_curve(ui: &mut Ui, rows: &[Row]) {
    let mut buckets = [0u32; 8];
    for r in rows {
        buckets[r.cost.clamp(0, 7) as usize] += r.count;
    }
    let max = buckets.iter().copied().max().unwrap_or(1).max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
    let p = ui.painter();
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, pal::line()), StrokeKind::Inside);
    let bar_w = rect.width() / 8.0;
    for (i, &n) in buckets.iter().enumerate() {
        let h = (rect.height() - 44.0) * n as f32 / max;
        let x = rect.left() + i as f32 * bar_w;
        let bar = Rect::from_min_max(pos2(x + 5.0, rect.bottom() - 20.0 - h), pos2(x + bar_w - 5.0, rect.bottom() - 20.0));
        p.rect_filled(bar, 0.0, pal::accent());
        p.text(pos2(bar.center().x, bar.top() - 2.0), Align2::CENTER_BOTTOM, n.to_string(), FontId::proportional(12.0), pal::text());
        let label = if i == 7 { "7+".to_string() } else { i.to_string() };
        p.text(pos2(bar.center().x, rect.bottom() - 3.0), Align2::CENTER_BOTTOM, label, ui_semibold(12.0), pal::muted());
    }
}

/// Wins and losses by opponent class.
fn record_table(ui: &mut Ui, games: &[&GameRecord], id: &str) {
    let mut by_class: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for g in games {
        let e = by_class.entry(g.opponent_class.as_str()).or_default();
        match g.result {
            GameResult::Win => e.0 += 1,
            GameResult::Loss => e.1 += 1,
            _ => {}
        }
    }
    let total = by_class.values().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    egui::Grid::new(id).striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
        ui.label(RichText::new(tr("vs")).strong());
        ui.label(RichText::new(tr("W–L")).strong());
        ui.label(RichText::new(tr("Win rate")).strong());
        ui.end_row();
        for (class, (w, l)) in by_class.iter().map(|(c, r)| (*c, *r)).chain(std::iter::once(("TOTAL", total))) {
            let label = if class == "TOTAL" { tr("All").to_string() } else { class_name(class) };
            ui.label(RichText::new(label).color(class_color(class)));
            ui.label(format!("{w}–{l}"));
            win_rate_bar(ui, w, l);
            ui.end_row();
        }
    });
}

fn win_rate_bar(ui: &mut Ui, wins: u32, losses: u32) {
    let (rect, _) = ui.allocate_exact_size(vec2(120.0, 14.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, Color32::from_gray(0xE6));
    let total = wins + losses;
    if total == 0 {
        return;
    }
    let rate = wins as f32 / total as f32;
    let mut fill = rect;
    fill.set_width(rect.width() * rate);
    p.rect_filled(fill, 0.0, if rate >= 0.5 { pal::good() } else { pal::error() });
    p.text(rect.center(), egui::Align2::CENTER_CENTER, format!("{:.0}%", rate * 100.0), egui::FontId::proportional(11.0), pal::text());
}

// ---- history and stats ------------------------------------------------------

fn day_number(date: &str) -> Option<i64> {
    let y: i64 = date.get(0..4)?.parse().ok()?;
    let m: i64 = date.get(5..7)?.parse().ok()?;
    let d: i64 = date.get(8..10)?.parse().ok()?;
    // Days since 1970-01-01 (Howard Hinnant's days_from_civil).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

fn today() -> i64 {
    let t = platform::local_time();
    day_number(&format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)).unwrap_or(0)
}

fn filters(ui: &mut Ui, st: &mut MainState, s: &Shared, with_outcome: bool) {
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("mode").selected_text(st.mode.label()).show_ui(ui, |ui| {
            for m in Mode::ALL {
                ui.selectable_value(&mut st.mode, m, m.label());
            }
        });
        egui::ComboBox::from_id_salt("period").selected_text(st.period.label()).show_ui(ui, |ui| {
            for p in Period::ALL {
                ui.selectable_value(&mut st.period, p, p.label());
            }
        });
        let format_label = match st.format {
            Format::All => tr("Any format"),
            Format::Standard => tr("Standard"),
            Format::Wild => tr("Wild"),
        };
        egui::ComboBox::from_id_salt("format").selected_text(format_label).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.format, Format::All, tr("Any format"));
            ui.selectable_value(&mut st.format, Format::Standard, tr("Standard"));
            ui.selectable_value(&mut st.format, Format::Wild, tr("Wild"));
        });
        let deck_label = st.deck_filter.and_then(|id| s.store.deck(id)).map_or(tr("Any deck").to_string(), |d| d.name.clone());
        egui::ComboBox::from_id_salt("deck").selected_text(deck_label).width(180.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.deck_filter, None, tr("Any deck"));
            for d in s.store.decks.iter().filter(|d| !d.archived) {
                ui.selectable_value(&mut st.deck_filter, Some(d.id), &d.name);
            }
        });
        if with_outcome {
            let label = match st.outcome {
                Outcome::All => tr("Wins and losses"),
                Outcome::Wins => tr("Wins"),
                Outcome::Losses => tr("Losses"),
            };
            egui::ComboBox::from_id_salt("outcome").selected_text(label).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.outcome, Outcome::All, tr("Wins and losses"));
                ui.selectable_value(&mut st.outcome, Outcome::Wins, tr("Wins"));
                ui.selectable_value(&mut st.outcome, Outcome::Losses, tr("Losses"));
            });
            ui.add(TextEdit::singleline(&mut st.search).hint_text(tr("Opponent or note")).desired_width(140.0));
        }
    });
}

fn filtered<'a>(st: &MainState, s: &'a Shared, with_outcome: bool) -> Vec<&'a GameRecord> {
    let today = today();
    let search = st.search.to_lowercase();
    s.store
        .games
        .iter()
        .filter(|g| st.mode.matches(&g.game_type))
        .filter(|g| match st.format {
            Format::All => true,
            Format::Standard => g.format == "FT_STANDARD",
            Format::Wild => g.format == "FT_WILD",
        })
        .filter(|g| st.deck_filter.is_none() || g.deck_id == st.deck_filter)
        .filter(|g| match st.period.days() {
            None => true,
            Some(days) => day_number(&g.start).is_some_and(|d| today - d <= days),
        })
        .filter(|g| {
            !with_outcome
                || match st.outcome {
                    Outcome::All => true,
                    Outcome::Wins => g.result == GameResult::Win,
                    Outcome::Losses => g.result == GameResult::Loss,
                }
        })
        .filter(|g| {
            !with_outcome
                || search.is_empty()
                || g.opponent_name.to_lowercase().contains(&search)
                || g.note.to_lowercase().contains(&search)
                || class_name(&g.opponent_class).to_lowercase().contains(&search)
        })
        .collect()
}

fn history(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    filters(ui, st, s, true);
    let games: Vec<GameRecord> = filtered(st, s, true).into_iter().rev().cloned().collect();
    let (w, l) = games.iter().fold((0, 0), |(w, l), g| match g.result {
        GameResult::Win => (w + 1, l),
        GameResult::Loss => (w, l + 1),
        _ => (w, l),
    });
    ui.label(RichText::new(trf("{} games · {}–{}", &[&games.len(), &w, &l])).color(pal::muted()));
    ui.separator();

    let selected_height = if st.selected_game.is_some() { 260.0 } else { 0.0 };
    ScrollArea::vertical().id_salt("history_table").max_height(ui.available_height() - selected_height).show(ui, |ui| {
        egui::Grid::new("history").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
            for h in ["Date", "Mode", "Deck", "Opponent", "Result", "Turns", "Length", "Coin", "Note"] {
                ui.label(RichText::new(tr(h)).strong());
            }
            ui.end_row();
            for g in &games {
                let selected = st.selected_game == Some(g.id);
                if ui.selectable_label(selected, g.start.get(..16).unwrap_or(&g.start)).clicked() {
                    st.selected_game = if selected { None } else { Some(g.id) };
                    st.game_log = None;
                }
                ui.label(mode_name(&g.game_type));
                ui.label(if g.deck_name.is_empty() { class_name(&g.player_class) } else { g.deck_name.clone() });
                let name = g.opponent_name.split('#').next().unwrap_or("");
                ui.label(RichText::new(format!("{} {name}", class_name(&g.opponent_class))).color(class_color(&g.opponent_class)));
                ui.label(result_text(g));
                ui.label(g.turns.to_string());
                ui.label(clock(f64::from(g.duration_secs)));
                ui.label(match g.went_first {
                    Some(true) => "first",
                    Some(false) => "coin",
                    None => "",
                });
                ui.label(g.note.lines().next().unwrap_or(""));
                ui.end_row();
            }
        });
    });

    let Some(id) = st.selected_game else { return };
    ui.separator();
    let Some(game) = s.store.games.iter().find(|g| g.id == id).cloned() else {
        st.selected_game = None;
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} vs {} · {}", game.start, game.opponent_name, mode_name(&game.game_type))).strong());
        if !game.replay.is_empty() && ui.button(tr("Show game log").to_uppercase()).clicked() {
            st.game_log = Some((id, match crate::store::load_replay(&game.replay) {
                Ok(text) => crate::replay::play_by_play(&text, &s.db),
                Err(e) => vec![trf("Couldn't open the game log: {}", &[&e])],
            }));
        }
        if st.confirm_delete_game == Some(id) {
            if ui.button(RichText::new(tr("Really delete?")).color(pal::error())).clicked() {
                s.store.delete_game(id);
                let _ = s.store.save_games();
                st.selected_game = None;
                st.confirm_delete_game = None;
            }
        } else if ui.button(tr("Delete game").to_uppercase()).clicked() {
            st.confirm_delete_game = Some(id);
        }
    });
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.label(tr("Note"));
        if let Some(g) = s.store.game_mut(id) {
            let resp = ui.add(TextEdit::multiline(&mut g.note).desired_rows(4).desired_width(f32::INFINITY));
            if resp.lost_focus() {
                let _ = s.store.save_games();
            }
        }
        let ui = &mut cols[1];
        if let Some((_, lines)) = st.game_log.as_ref().filter(|(gid, _)| *gid == id) {
            ScrollArea::vertical().id_salt("game_log").max_height(200.0).show(ui, |ui| {
                for line in lines {
                    ui.label(line);
                }
            });
        } else {
            ui.label(tr("Cards they showed"));
            let mut counts: BTreeMap<String, u32> = BTreeMap::new();
            for c in &game.opponent_cards {
                *counts.entry(s.db.name(c).to_string()).or_default() += 1;
            }
            ScrollArea::vertical().id_salt("opp_cards").max_height(200.0).show(ui, |ui| {
                for (name, n) in counts {
                    ui.label(if n > 1 { format!("{name} ×{n}") } else { name });
                }
            });
        }
    });
}

fn stats(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    filters(ui, st, s, false);
    ui.separator();
    let mut edit_rewards = None;
    let games = filtered(st, s, false);
    if games.is_empty() {
        ui.label(tr("No games match."));
        return;
    }
    ScrollArea::vertical().show(ui, |ui| {
        let bg: Vec<&&GameRecord> = games.iter().filter(|g| g.is_battlegrounds()).collect();
        let constructed: Vec<&GameRecord> = games.iter().copied().filter(|g| !g.is_battlegrounds()).collect();
        if !constructed.is_empty() {
            let (w, l) = constructed.iter().fold((0, 0), |(w, l), g| match g.result {
                GameResult::Win => (w + 1, l),
                GameResult::Loss => (w, l + 1),
                _ => (w, l),
            });
            ui.heading(trf("{} games · {}–{}", &[&constructed.len(), &w, &l]));
            win_rate_bar(ui, w, l);
            ui.add_space(6.0);
            for (label, first) in [(tr("Going first"), true), (tr("With the Coin"), false)] {
                let (w, l) = constructed.iter().filter(|g| g.went_first == Some(first)).fold((0, 0), |(w, l), g| match g.result {
                    GameResult::Win => (w + 1, l),
                    GameResult::Loss => (w, l + 1),
                    _ => (w, l),
                });
                ui.horizontal(|ui| {
                    ui.label(format!("{label}: {w}–{l}"));
                    win_rate_bar(ui, w, l);
                });
            }
            ui.add_space(10.0);
            ui.label(RichText::new(tr("By opponent class")).strong());
            record_table(ui, &constructed, "stats_vs");
            ui.add_space(10.0);
            ui.label(RichText::new(tr("By deck")).strong());
            let mut by_deck: BTreeMap<String, (u32, u32)> = BTreeMap::new();
            for g in &constructed {
                let name = if g.deck_name.is_empty() { trf("({} without a list)", &[&class_name(&g.player_class)]) } else { g.deck_name.clone() };
                let e = by_deck.entry(name).or_default();
                match g.result {
                    GameResult::Win => e.0 += 1,
                    GameResult::Loss => e.1 += 1,
                    _ => {}
                }
            }
            egui::Grid::new("by_deck").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
                for (name, (w, l)) in by_deck {
                    ui.label(name);
                    ui.label(format!("{w}–{l}"));
                    win_rate_bar(ui, w, l);
                    ui.end_row();
                }
            });
        }
        let runs = crate::store::arena_runs(games.iter().copied());
        if !runs.is_empty() {
            ui.add_space(10.0);
            edit_rewards = arena_stats(ui, &runs, &s.store.arena_rewards);
        }
        if !bg.is_empty() {
            ui.add_space(10.0);
            ui.heading(trf("Battlegrounds: {} games", &[&bg.len()]));
            let places: Vec<u32> = bg.iter().filter_map(|g| g.placement).collect();
            if !places.is_empty() {
                let avg = places.iter().sum::<u32>() as f32 / places.len() as f32;
                let top4 = places.iter().filter(|&&p| p <= 4).count();
                ui.label(trf("Average place {} · top 4 in {} of {}", &[&format!("{avg:.2}"), &top4, &places.len()]));
                let mut counts = [0u32; 8];
                for p in places {
                    counts[(p.clamp(1, 8) - 1) as usize] += 1;
                }
                egui::Grid::new("places").spacing(vec2(14.0, 4.0)).show(ui, |ui| {
                    for (i, n) in counts.iter().enumerate() {
                        ui.label(format!("#{}", i + 1));
                        ui.label(n.to_string());
                        ui.end_row();
                    }
                });
            }
        }
    });    if let Some(run) = edit_rewards {
        s.arena_reward_prompt = Some(run);
    }
}

/// HDT's Arena stats: runs, wins per run (spread from 0 to 12), each class, and what
/// the runs gave. Returns a run whose rewards are to be edited.
fn arena_stats(ui: &mut Ui, runs: &[crate::store::ArenaRun], rewards: &[crate::store::ArenaReward]) -> Option<String> {
    let finished: Vec<_> = runs.iter().filter(|r| r.finished()).collect();
    ui.heading(trf("Arena: {} runs", &[&runs.len()]));
    if !finished.is_empty() {
        let avg = finished.iter().map(|r| r.wins).sum::<u32>() as f32 / finished.len() as f32;
        let best = finished.iter().map(|r| r.wins).max().unwrap_or(0);
        ui.label(trf("{} wins per finished run · best {}", &[&format!("{avg:.1}"), &best]));
    }
    ui.label(RichText::new(tr("Runs are worked out from your Arena games: same class until 3 losses or 12 wins.")).color(pal::muted()));
    let reward_of = |r: &crate::store::ArenaRun| rewards.iter().find(|x| x.run == r.key());
    ui.horizontal_top(|ui| {
        // Wins per finished run, 0 to 12.
        ui.vertical(|ui| {
            ui.label(RichText::new(tr("Wins per run").to_uppercase()).font(ui_semibold(12.0)).color(pal::muted()));
            let counts: Vec<usize> = (0..=12).map(|w| finished.iter().filter(|r| r.wins == w).count()).collect();
            let most = counts.iter().copied().max().unwrap_or(0).max(1);
            let (r, _) = ui.allocate_exact_size(vec2(13.0 * 22.0, 110.0), Sense::hover());
            for (w, n) in counts.iter().enumerate() {
                let x = r.left() + w as f32 * 22.0;
                let h = 80.0 * *n as f32 / most as f32;
                let bar = Rect::from_min_max(pos2(x + 3.0, r.bottom() - 18.0 - h), pos2(x + 19.0, r.bottom() - 18.0));
                ui.painter().rect_filled(bar, 0.0, pal::accent());
                ui.painter().text(pos2(x + 11.0, r.bottom() - 9.0), Align2::CENTER_CENTER, w.to_string(), FontId::proportional(11.0), pal::muted());
                if *n > 0 {
                    ui.painter().text(pos2(x + 11.0, bar.top() - 7.0), Align2::CENTER_CENTER, n.to_string(), FontId::proportional(10.0), pal::text());
                }
            }
        });
        ui.add_space(20.0);
        // Each class.
        ui.vertical(|ui| {
            ui.label(RichText::new(tr("Classes").to_uppercase()).font(ui_semibold(12.0)).color(pal::muted()));
            egui::Grid::new("arena_classes").spacing(vec2(12.0, 2.0)).show(ui, |ui| {
                let mut classes: Vec<&str> = finished.iter().map(|r| r.class.as_str()).collect();
                classes.sort();
                classes.dedup();
                for c in classes {
                    let mine: Vec<_> = finished.iter().filter(|r| r.class == c).collect();
                    let avg = mine.iter().map(|r| r.wins).sum::<u32>() as f32 / mine.len() as f32;
                    ui.label(RichText::new(class_name(c)).color(class_color(c)));
                    ui.label(trf("{} runs", &[&mine.len()]));
                    ui.label(trf("{} avg", &[&format!("{avg:.1}")]));
                    ui.label(trf("best {}", &[&mine.iter().map(|r| r.wins).max().unwrap_or(0)]));
                    ui.end_row();
                }
            });
        });
        ui.add_space(20.0);
        // What they gave.
        let given: Vec<_> = finished.iter().filter_map(|r| reward_of(r)).collect();
        if !given.is_empty() {
            ui.vertical(|ui| {
                ui.label(RichText::new(tr("Rewards").to_uppercase()).font(ui_semibold(12.0)).color(pal::muted()));
                let n = given.len() as f32;
                let (gold, dust, packs) = given.iter().fold((0, 0, 0), |(g, d, p), r| (g + r.gold, d + r.dust, p + r.packs));
                ui.label(trf("Gold: {} ({} a run)", &[&gold, &format!("{:.0}", gold as f32 / n)]));
                ui.label(trf("Dust: {} ({} a run)", &[&dust, &format!("{:.0}", dust as f32 / n)]));
                ui.label(trf("Packs: {} ({} a run)", &[&packs, &format!("{:.1}", packs as f32 / n)]));
            });
        }
    });
    let mut edit = None;
    egui::Grid::new("arena_runs").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
        for h in ["Started", "Class", "Record", "Rewards", ""] {
            ui.label(RichText::new(tr(h)).strong());
        }
        ui.end_row();
        for run in runs.iter().rev().take(30) {
            let started = run.games.first().map_or("", |g| g.start.get(..10).unwrap_or(&g.start));
            ui.label(started);
            ui.label(RichText::new(class_name(&run.class)).color(class_color(&run.class)));
            ui.label(format!("{}–{}", run.wins, run.losses));
            match reward_of(run) {
                Some(r) => {
                    let mut parts = Vec::new();
                    if r.gold > 0 {
                        parts.push(trf("{} gold", &[&r.gold]));
                    }
                    if r.dust > 0 {
                        parts.push(trf("{} dust", &[&r.dust]));
                    }
                    if r.packs > 0 {
                        parts.push(trf("{} packs", &[&r.packs]));
                    }
                    if !r.cards.is_empty() {
                        parts.push(r.cards.clone());
                    }
                    ui.label(parts.join(", "));
                }
                None => {
                    ui.label(RichText::new("–").color(pal::muted()));
                }
            }
            if run.finished() {
                if ui.small_button(tr("Rewards…")).clicked() {
                    edit = Some(run.key().to_string());
                }
            } else {
                ui.label(RichText::new(tr("in progress")).color(pal::muted()));
            }
            ui.end_row();
        }
    });
    edit
}

// ---- settings ----------------------------------------------------------------

/// Where the updater is, and the button to install a newer version.
fn update_status(ui: &mut Ui) {
    use crate::update::State;
    match crate::update::state() {
        State::Idle => {}
        State::Checking => {
            ui.label(tr("Looking for a new version…"));
        }
        State::UpToDate => {
            ui.label(RichText::new(tr("You have the latest version.")).color(pal::good()));
        }
        State::Installing => {
            ui.label(tr("Installing…"));
        }
        State::Failed(e) => {
            ui.label(RichText::new(trf("Couldn't update: {}", &[&e])).color(pal::error()));
        }
        State::Available(release) => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(trf("Version {} is available.", &[&release.version])).color(pal::good()).strong());
                if ui.button(tr("Install and restart").to_uppercase()).clicked() && crate::update::install(&release).is_ok() {
                    ui.ctx().send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
                }
            });
            if !release.notes.trim().is_empty() {
                ui.label(RichText::new(release.notes.trim()).color(pal::muted()));
            }
        }
    }
}

fn placement_row(ui: &mut Ui, label: &str, p: &mut Placement) {
    ui.checkbox(&mut p.show, label);
    ui.add(egui::Slider::new(&mut p.scale, 0.5..=2.0).text("size"));
    ui.add(egui::Slider::new(&mut p.opacity, 0.2..=1.0).text("opacity"));
    ui.end_row();
}

// ---- settings -------------------------------------------------------------------------

/// HDT's Settings: the search box and "Show Advanced" over the tree on the left (its
/// groups open), the chosen page on the right.
fn settings(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    let tree = settings_tree();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(200.0);
            ui.add(TextEdit::singleline(&mut st.settings_search).hint_text(tr("Search…")).desired_width(200.0));
            ui.add_enabled(false, egui::Checkbox::new(&mut false, tr("Show Advanced")))
                .on_disabled_hover_text(tr("Every setting here is always shown."));
            ui.add_space(4.0);
            let query = st.settings_search.to_lowercase();
            ScrollArea::vertical().id_salt("settings_tree").show(ui, |ui| {
                for (group, pages) in &tree {
                    let shown: Vec<&(Page, &str)> = pages.iter().filter(|(_, name)| query.is_empty() || name.to_lowercase().contains(&query) || group.to_lowercase().contains(&query)).collect();
                    if shown.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(*group).font(ui_semibold(14.0)).color(pal::text()));
                    for (page, name) in shown {
                        // A tree item: the accent behind the chosen one, white on it.
                        let on = st.page == *page;
                        let (r, resp) = ui.allocate_exact_size(vec2(200.0, 24.0), Sense::click());
                        if on {
                            ui.painter().rect_filled(r, 0.0, pal::accent());
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 0.0, pal::accent_soft());
                        }
                        ui.painter().text(pos2(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, *name, FontId::proportional(13.0), if on { Color32::WHITE } else { pal::text() });
                        if resp.clicked() {
                            st.page = *page;
                        }
                    }
                }
                if tree.iter().all(|(g, pages)| pages.iter().all(|(_, n)| !(query.is_empty() || n.to_lowercase().contains(&query) || g.to_lowercase().contains(&query)))) {
                    ui.label(RichText::new(tr("No settings match your search.")).color(pal::muted()));
                }
            });
        });
        ui.separator();
        ui.vertical(|ui| {
            let name = tree.iter().flat_map(|(_, p)| p.iter()).find(|(p, _)| *p == st.page).map_or("", |(_, n)| *n);
            ui.label(RichText::new(name).font(ui_light(22.0)).color(pal::text()));
            ui.add_space(4.0);
            ScrollArea::vertical().id_salt("settings_page").auto_shrink([false, false]).show(ui, |ui| page(ui, st, s, env));
        });
    });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text.to_uppercase()).font(ui_semibold(13.0)).color(pal::highlight()));
}

fn page(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    match st.page {
        Page::HsAccount => missing(ui, tr("Signing in to HSReplay.net (uploading replays, syncing your collection) needs its account and API, which this tracker doesn't use.")),
        Page::HsCollection => missing(ui, tr("Collection syncing needs HSReplay.net and reading the game's memory.")),
        Page::HsReplays => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.save_replays, tr("Keep each game's log (for the game log view)"));
            ui.label(RichText::new(tr("Replays stay on this PC: STATS › Games › Show game log. Uploading them to HSReplay.net isn't available.")).color(pal::muted()));
        }
        Page::OvGeneral => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.overlay, tr("Show the overlay on Hearthstone"));
            ui.checkbox(&mut set.hide_in_background, tr("Hide it when Hearthstone isn't the active window"));
            ui.checkbox(&mut set.hide_in_menus, tr("Hide it outside of games"));
            ui.checkbox(&mut set.hide_in_spectator, tr("Hide it while spectating"));
            ui.horizontal(|ui| {
                let label = if env.editing { tr("Lock overlay") } else { tr("Unlock overlay") };
                if ui.button(label.to_uppercase()).clicked() {
                    st.requests.push(Request::ToggleEdit);
                }
                ui.label(RichText::new(tr("Unlocked, its parts can be dragged where you want them.")).color(pal::muted()));
            });
            heading(ui, tr("Card bars"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(match set.theme {
                        CardTheme::Framed => tr("Framed (HDT)"),
                        CardTheme::Dark => tr("Dark"),
                        CardTheme::Classic => tr("Classic"),
                        CardTheme::Minimal => tr("Minimal"),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut set.theme, CardTheme::Framed, tr("Framed (HDT)"));
                        ui.selectable_value(&mut set.theme, CardTheme::Dark, tr("Dark"));
                        ui.selectable_value(&mut set.theme, CardTheme::Classic, tr("Classic"));
                        ui.selectable_value(&mut set.theme, CardTheme::Minimal, tr("Minimal"));
                    });
                ui.checkbox(&mut set.card_animations, tr("Card animations"));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut set.mana_crystal, tr("Mana crystal instead of HDT's cost box"));
                ui.add_enabled_ui(set.mana_crystal, |ui| ui.checkbox(&mut set.rarity_mana, tr("coloured by rarity")));
            });
            ui.checkbox(&mut set.card_images, tr("Show the card on hover"));
            ui.add_enabled_ui(set.card_images, |ui| ui.checkbox(&mut set.show_flavor_text, tr("…with its flavor text")));
            let mut lists = set.player_deck.show || set.opponent_deck.show;
            if ui.checkbox(&mut lists, tr("Show the deck lists")).changed() {
                set.player_deck.show = lists;
                set.opponent_deck.show = lists;
            }
            ui.checkbox(&mut set.timers.show, tr("Turn timers"));
            ui.checkbox(&mut set.keep_decks_visible, tr("Keep showing the last game's lists until the next one"));
            ui.checkbox(&mut set.result_toast, tr("Game result message"));
            ui.horizontal(|ui| {
                if ui.button(tr("Copy HDT's overlay settings").to_uppercase()).on_hover_text(tr("Where HDT's deck lists sit, their size, and what they show")).clicked() {
                    crate::hdt_import::copy_overlay_settings(set);
                }
                ui.label(RichText::new(tr("Framed bars use your HDT's own pictures when it's installed.")).color(pal::muted()));
            });
        }
        Page::OvMulligan => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.mulligan_guide, tr("Show the mulligan guide over the cards during the mulligan"));
            ui.label(RichText::new(tr("Worked out from your own games with the deck being tracked: each card's rank, your win rate with it in your opening hand (kept, or drawn in the mulligan) and how often you keep it. HDT's guide shows HSReplay.net's statistics instead, which need its API.")).color(pal::muted()));
        }
        Page::OvOutfinder => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.outfinder, tr("Show the pool of a Discover or random effect by the card's picture"));
            ui.add_enabled_ui(set.outfinder, |ui| ui.checkbox(&mut set.outfinder_percent, tr("Shares as percentages (else counts)")));
            ui.label(RichText::new(tr("The pool is worked out from the card's text and the card data: its size, card types, costs and keywords. HDT adds HSReplay.net's card traits (removal, card draw…), which aren't available. Works with English card data.")).color(pal::muted()));
        }
        Page::OvCounters => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.show_fatigue, tr("Fatigue"));
            ui.checkbox(&mut set.show_max_resources, tr("Max mana, health and hand size when changed"));
            ui.checkbox(&mut set.show_active_effects, tr("Active effects (hover for the card behind each)"));
            ui.checkbox(&mut set.show_attack, tr("Board attack"));
            ui.checkbox(&mut set.board_entry_order, tr("Board entry order (the order minions came into play)"));
            ui.label(RichText::new(tr("Counters show when your deck (or theirs) has a card that uses them; in Battlegrounds, HDT's Battlegrounds counters.")).color(pal::muted()));
        }
        Page::OvRelated => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.related_cards, tr("Show related cards on your deck list"));
            ui.checkbox(&mut set.opponent_related_cards, tr("Show related cards on the opponent's list"));
            ui.label(RichText::new(tr("Hovering a card shows the cards it makes or names beside its picture. They're worked out from the card data: its tokens, its Choose One options and the cards its text names. HDT's hand-made lists, such as what a Discover can offer, aren't available.")).color(pal::muted()));
        }
        Page::OvWindows => {
            let set = &mut s.settings;
            let (player_scale, opponent_scale) = (set.player_deck.scale, set.opponent_deck.scale);
            egui::Grid::new("placements").num_columns(3).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                placement_row(ui, tr("Your deck"), &mut set.player_deck);
                placement_row(ui, tr("Opponent"), &mut set.opponent_deck);
                placement_row(ui, tr("Secrets"), &mut set.secrets);
                placement_row(ui, tr("Turn timers"), &mut set.timers);
                placement_row(ui, tr("Your counters"), &mut set.player_counters);
                placement_row(ui, tr("Opponent counters"), &mut set.opponent_counters);
                placement_row(ui, tr("Your effects"), &mut set.player_effects);
                placement_row(ui, tr("Opponent effects"), &mut set.opponent_effects);
                placement_row(ui, tr("Your max resources"), &mut set.player_resources);
                placement_row(ui, tr("Opponent max resources"), &mut set.opponent_resources);
                placement_row(ui, tr("Your attack"), &mut set.player_attack);
                placement_row(ui, tr("Opponent attack"), &mut set.opponent_attack);
                placement_row(ui, tr("Battlegrounds"), &mut set.battlegrounds);
                placement_row(ui, tr("Session recap"), &mut set.bg_session);
                placement_row(ui, "Bob's Buddy", &mut set.bobs_buddy_panel);
                placement_row(ui, tr("Battery"), &mut set.battery);
            });
            // HDT's "same scaling": the two deck lists change size together.
            if set.same_scaling {
                if set.player_deck.scale != player_scale {
                    set.opponent_deck.scale = set.player_deck.scale;
                } else if set.opponent_deck.scale != opponent_scale {
                    set.player_deck.scale = set.opponent_deck.scale;
                }
            }
            ui.checkbox(&mut set.same_scaling, tr("Both deck lists the same size"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut set.center_player_deck, tr("Centre your list vertically"));
                ui.checkbox(&mut set.center_opponent_deck, tr("Centre the opponent's list vertically"));
            });
            heading(ui, tr("Deck windows"));
            ui.label(RichText::new(tr("Your list, the opponent's and the turn timers can each have a window of their own, outside the game.")).color(pal::muted()));
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut set.player_window, tr("Your deck"));
                ui.checkbox(&mut set.opponent_window, tr("Opponent"));
                ui.checkbox(&mut set.timer_window, tr("Turn timers"));
            });
            ui.checkbox(&mut set.windows_topmost, tr("Keep them on top"));
            ui.add_enabled_ui(set.windows_topmost, |ui| ui.checkbox(&mut set.windows_topmost_if_hs, tr("…only while Hearthstone is in front")));
            ui.horizontal(|ui| {
                ui.label(tr("Background"));
                ui.add(TextEdit::singleline(&mut set.window_background).desired_width(90.0).hint_text("#1E1E1E"));
            });
            if ui.button(tr("Reset positions").to_uppercase()).clicked() {
                let d = Settings::default();
                set.player_deck = d.player_deck;
                set.opponent_deck = d.opponent_deck;
                set.secrets = d.secrets;
                set.timers = d.timers;
                set.player_counters = d.player_counters;
                set.opponent_counters = d.opponent_counters;
                set.player_effects = d.player_effects;
                set.opponent_effects = d.opponent_effects;
                set.player_resources = d.player_resources;
                set.opponent_resources = d.opponent_resources;
                set.player_attack = d.player_attack;
                set.opponent_attack = d.opponent_attack;
                set.battlegrounds = d.battlegrounds;
                set.bg_session = d.bg_session;
                set.bobs_buddy_panel = d.bobs_buddy_panel;
                set.battery = d.battery;
            }
        }
        Page::OvPlayer => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.deck_title, tr("Deck name"));
            ui.checkbox(&mut set.deck_record, tr("Record with the deck"));
            ui.checkbox(&mut set.remove_drawn_cards, tr("Remove drawn cards (instead of greying them)"));
            ui.checkbox(&mut set.highlight_in_hand, tr("Highlight cards in your hand"));
            ui.checkbox(&mut set.highlight_last_drawn, tr("Mark the card you drew last"));
            ui.checkbox(&mut set.highlight_discarded, tr("Tint cards you discarded"));
            ui.checkbox(&mut set.draw_chances, tr("Draw chance on hover"));
            ui.checkbox(&mut set.draw_chance_box, tr("Draw chances box (yours)"));
            ui.checkbox(&mut set.deck_positions, tr("Cards known to be on top or at the bottom (Dredge)"));
            ui.checkbox(&mut set.sideboards, tr("E.T.C. and Zilliax sideboards"));
            ui.checkbox(&mut set.player_created, tr("Cards you created"));
            ui.checkbox(&mut set.highlight_synergies, tr("Highlight synergies: hovering a card outlines the cards it works with"));
        }
        Page::OvOpponent => {
            {
                let set = &mut s.settings;
                ui.checkbox(&mut set.opponent_hand, tr("Their hand: turn drawn and marks"));
                ui.add_enabled_ui(set.opponent_hand, |ui| {
                    ui.checkbox(&mut set.opponent_hand_on_cards, tr("…on their cards (not in this panel)"));
                });
                ui.checkbox(&mut set.opponent_created, tr("Cards they created"));
                ui.checkbox(&mut set.opponent_known_in_deck, tr("Cards known to be in their deck"));
                ui.checkbox(&mut set.opponent_draw_chance_box, tr("Draw chances box (theirs)"));
                ui.checkbox(&mut set.remove_eliminated_secrets, tr("Remove ruled-out secrets (instead of crossing out)"));
                ui.checkbox(&mut set.link_opponent_any_mode, tr("Use a linked deck outside Friendly games too"));
            }
            heading(ui, tr("Opponent's deck"));
            opponent_link(ui, st, s);
        }
        Page::OvBattlegrounds => {
            let set = &mut s.settings;
            ui.checkbox(&mut set.battlegrounds.show, tr("Tavern tier panel, its tier lists and the minion book"));
            ui.checkbox(&mut set.bg_book_between_games, tr("…in the Battlegrounds lobby too, between games"));
            heading(ui, "Bob's Buddy");
            ui.checkbox(&mut set.bobs_buddy, tr("Simulate each combat: the chances to win, tie and lose"));
            ui.add_enabled_ui(set.bobs_buddy, |ui| {
                ui.checkbox(&mut set.bobs_buddy_in_combat, tr("Show during combat"));
                ui.checkbox(&mut set.bobs_buddy_in_shop, tr("Show the last combat's while shopping"));
                ui.checkbox(&mut set.bobs_buddy_damage, tr("Always show the average damage (else on hover)"));
            });
            ui.label(RichText::new(tr("Simulated: attack order, Taunt, Divine Shield, Poisonous, Venomous, Windfury, Reborn and Deathrattles that summon minions. Other effects in combat are played as stats and keywords, and named under ⚠ (hover the panel).")).color(pal::muted()));
            heading(ui, tr("Session recap"));
            ui.checkbox(&mut set.bg_session_recap, tr("Show the session recap"));
            ui.add_enabled_ui(set.bg_session_recap, |ui| {
                ui.checkbox(&mut set.bg_session_between_games, tr("…in the Battlegrounds lobby too, between games"));
                ui.checkbox(&mut set.bg_session_tribes, tr("The lobby's tribes"));
                ui.checkbox(&mut set.bg_session_banned, tr("The tribes left out"));
                ui.checkbox(&mut set.bg_session_games, tr("The latest games (hover one for its final board)"));
            });
            ui.checkbox(&mut set.bg_session_window, tr("The session in a window of its own"));
            ui.horizontal(|ui| {
                if ui.button(tr("Start a new session").to_uppercase()).clicked() {
                    set.bg_session_since = crate::watcher::now_string();
                }
                ui.label(RichText::new(tr("A session is the latest games with less than two hours between them.")).color(pal::muted()));
            });
            ui.label(RichText::new(tr("Hovering an opponent in the leaderboard shows their last board; the Battlegrounds counters show by your hero.")).color(pal::muted()));
            ui.label(RichText::new(tr("Not available: HSReplay.net's hero, quest, trinket and composition statistics, Tier 7, and the rating (the game keeps it in its memory).")).color(pal::warn()));
        }
        Page::OvArena => missing(ui, tr("HDT's Arena helper (Arenasmith) reads the draft from the game's memory and uses HSReplay.net's premium data. Arena games and runs are still recorded.")),
        Page::OvMercenaries => missing(ui, tr("Mercenaries is retired, and its overlay read the game's memory.")),
        Page::TrMainWindow => {
            {
                let set = &mut s.settings;
                ui.checkbox(&mut set.show_my_games, tr("Show \"My games\""));
                ui.checkbox(&mut set.show_mana_curve, tr("Show the mana curve"));
                ui.checkbox(&mut set.show_news, tr("Show the news bar"));
                ui.checkbox(&mut set.deck_caps, tr("Deck names in capitals"));
                ui.horizontal(|ui| {
                    ui.label(tr("Date on decks"));
                    let label = |d: DeckDate| match d {
                        DeckDate::None => tr("None"),
                        DeckDate::LastPlayed => tr("Last played"),
                        DeckDate::LastEdited => tr("Last edited"),
                    };
                    egui::ComboBox::from_id_salt("deck-date").selected_text(label(set.deck_date)).show_ui(ui, |ui| {
                        for d in [DeckDate::None, DeckDate::LastPlayed, DeckDate::LastEdited] {
                            ui.selectable_value(&mut set.deck_date, d, label(d));
                        }
                    });
                });
                ui.checkbox(&mut set.auto_select_deck, tr("Pick the deck I queue with"));
                ui.checkbox(&mut set.auto_use_deck, tr("Use a deck as soon as it's clicked in the list"));
                ui.checkbox(&mut set.close_to_tray, tr("Close to the tray"));
                ui.checkbox(&mut set.minimize_to_tray, tr("Minimize to the tray"));
            }
            heading(ui, tr("Status"));
            egui::Grid::new("status").num_columns(2).spacing(vec2(16.0, 6.0)).show(ui, |ui| {
                ui.label(tr("Hearthstone"));
                ui.label(if env.hearthstone_running { RichText::new(tr("running")).color(pal::good()) } else { RichText::new(tr("not running")) });
                ui.end_row();
                ui.label(tr("Logs"));
                match &s.log_file {
                    Some(p) => ui.label(p.display().to_string()),
                    None if s.searched_for_logs => ui.label(RichText::new(tr("Hearthstone's logs weren't found (start with --hs-dir)")).color(pal::error())),
                    None => ui.label(tr("looking…")),
                };
                ui.end_row();
                ui.label(tr("Card data"));
                match &s.db_state {
                    DbState::Loading => ui.label(tr("loading…")),
                    DbState::Ready => ui.label(trf("ready ({})", &[&s.settings.language])),
                    DbState::Failed(e) => ui.label(RichText::new(e).color(pal::error())),
                };
                ui.end_row();
                if !s.scene.is_empty() {
                    ui.label(tr("Screen"));
                    ui.label(s.scene.to_lowercase());
                    ui.end_row();
                }
            });
            for note in &s.notes {
                ui.label(RichText::new(note).color(pal::warn()));
            }
        }
        Page::TrStats => {
            let set = &mut s.settings;
            heading(ui, tr("Record"));
            ui.horizontal_wrapped(|ui| {
                let r = &mut set.record;
                ui.checkbox(&mut r.ranked, tr("Ranked"));
                ui.checkbox(&mut r.casual, tr("Casual"));
                ui.checkbox(&mut r.friendly, tr("Friendly"));
                ui.checkbox(&mut r.practice, tr("vs AI"));
                ui.checkbox(&mut r.arena, tr("Arena"));
                ui.checkbox(&mut r.brawl, tr("Brawl"));
                ui.checkbox(&mut r.battlegrounds, tr("Battlegrounds"));
                ui.checkbox(&mut r.other, tr("Other"));
            });
            ui.checkbox(&mut set.discard_zero_turn_games, tr("Skip games that end before turn 1"));
            ui.checkbox(&mut set.keep_stats_when_deleting, tr("Keep a deck's games when deleting it"));
            ui.horizontal(|ui| {
                ui.label(tr("A game played with a deck of another class"));
                let label = |w: WrongDeck| match w {
                    WrongDeck::KeepWithoutDeck => tr("is kept, without the deck"),
                    WrongDeck::Discard => tr("isn't recorded"),
                };
                egui::ComboBox::from_id_salt("wrong-deck").selected_text(label(set.wrong_deck_games)).show_ui(ui, |ui| {
                    for w in [WrongDeck::KeepWithoutDeck, WrongDeck::Discard] {
                        ui.selectable_value(&mut set.wrong_deck_games, w, label(w));
                    }
                });
            });
            ui.checkbox(&mut set.save_replays, tr("Keep each game's log (for the game log view)"));
        }
        Page::TrImporting => {
            ui.checkbox(&mut s.settings.auto_import_decks, tr("Add all my decks when Hearthstone shows them"));
            ui.checkbox(&mut s.settings.auto_update_decks, tr("Update my decks when Hearthstone changes them"));
            ui.horizontal(|ui| {
                ui.label(tr("A deck code pasted into this window"));
                let set = &mut s.settings;
                let label = |p: PasteImport| match p {
                    PasteImport::Save => tr("is added"),
                    PasteImport::Edit => tr("opens in the deck editor"),
                };
                egui::ComboBox::from_id_salt("paste-import").selected_text(label(set.paste_import)).show_ui(ui, |ui| {
                    for p in [PasteImport::Save, PasteImport::Edit] {
                        ui.selectable_value(&mut set.paste_import, p, label(p));
                    }
                });
            });
            ui.checkbox(&mut s.settings.tag_on_import, tr("Ask for tags when I import a deck"));
            heading(ui, "Hearthstone Deck Tracker");
            let hdt = crate::hdt_import::hdt_data_dir();
            if ui.add_enabled(hdt.is_some(), egui::Button::new(tr("Import from Hearthstone Deck Tracker").to_uppercase())).clicked() {
                st.hdt_msg = Some(match crate::hdt_import::import(s) {
                    Ok(sum) => trf(
                        "Imported {} decks and {} games{}.",
                        &[
                            &sum.decks,
                            &sum.games,
                            &if sum.skipped > 0 { trf(" ({} games were already here)", &[&sum.skipped]) } else { String::new() },
                        ],
                    ),
                    Err(e) => e,
                });
            }
            if let Some(msg) = &st.hdt_msg {
                ui.label(msg);
            }
        }
        Page::TrNotifications => {
            let set = &mut s.settings;
            ui.horizontal(|ui| {
                ui.label(tr("When your turn starts"));
                let label = |a: HsAction| match a {
                    HsAction::None => tr("Nothing"),
                    HsAction::Flash => tr("Flash Hearthstone in the taskbar"),
                    HsAction::Popup => tr("Bring Hearthstone to the front"),
                };
                egui::ComboBox::from_id_salt("turn-start").selected_text(label(set.turn_start)).show_ui(ui, |ui| {
                    for a in [HsAction::None, HsAction::Flash, HsAction::Popup] {
                        ui.selectable_value(&mut set.turn_start, a, label(a));
                    }
                });
            });
            ui.checkbox(&mut set.result_toast, tr("Game result message"));
            ui.horizontal(|ui| {
                ui.label(tr("Messages stay up for"));
                ui.add(egui::DragValue::new(&mut set.toast_seconds).range(1..=30));
                ui.label(tr("s"));
            });
            ui.checkbox(&mut set.note_after_game, tr("Ask for a note after each game"));
            ui.add_enabled_ui(set.note_after_game, |ui| ui.checkbox(&mut set.note_after_menu, tr("…once back in the menus")));
            ui.checkbox(&mut set.arena_reward_dialog, tr("Ask what an Arena run gave when it ends"));
            ui.label(RichText::new(tr("Friendly challenges: HDT sees them in the game's memory, which this tracker doesn't read.")).color(pal::muted()));
            ui.horizontal(|ui| {
                ui.label(tr("Turn timer goes red with"));
                ui.add(egui::DragValue::new(&mut set.timer_alert_seconds).range(0..=75));
                ui.label(tr("s left"));
            });
        }
        Page::TrPlugins => missing(ui, tr("HDT's plugins are .NET programs written for HDT; this tracker can't load them.")),
        Page::TrHotkeys => {
            let set = &mut s.settings;
            let mut remove = None;
            egui::Grid::new("hotkeys").num_columns(3).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                ui.label(RichText::new(tr("Keys")).color(pal::muted()));
                ui.label(RichText::new(tr("Action")).color(pal::muted()));
                ui.end_row();
                for (i, b) in set.hotkey_list.iter_mut().enumerate() {
                    ui.add_sized([160.0, 24.0], TextEdit::singleline(&mut b.keys).hint_text("Ctrl+Shift+O"));
                    egui::ComboBox::from_id_salt(("hotkey-action", i)).selected_text(hotkey_label(b.action)).width(260.0).height(420.0).show_ui(ui, |ui| {
                        for a in HotkeyAction::ALL {
                            ui.selectable_value(&mut b.action, a, hotkey_label(a));
                        }
                    });
                    if ui.small_button("✕").on_hover_text(tr("Delete")).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                set.hotkey_list.remove(i);
            }
            if ui.button(tr("Add a hotkey").to_uppercase()).clicked() {
                set.hotkey_list.push(HotkeyBinding { keys: String::new(), action: HotkeyAction::ShowWindow });
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Apply hotkeys").to_uppercase()).clicked() {
                    st.requests.push(Request::ApplyHotkeys);
                }
                if let Some(msg) = &st.hotkey_msg {
                    ui.label(msg);
                }
            });
        }
        Page::TrBackups => backups(ui, st),
        Page::TrAppearance => {
            let set = &mut s.settings;
            ui.horizontal(|ui| {
                ui.label(tr("Window language"));
                let same = tr("Same as the cards");
                let current = super::i18n::LANGUAGES.iter().find(|(c, _)| *c == set.window_language).map_or(same, |(_, n)| n);
                egui::ComboBox::from_id_salt("window-lang").selected_text(current).show_ui(ui, |ui| {
                    ui.selectable_value(&mut set.window_language, String::new(), same);
                    for (code, name) in super::i18n::LANGUAGES {
                        ui.selectable_value(&mut set.window_language, code.to_string(), *name);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(tr("Card language"));
                let current = LANGUAGES.iter().find(|(c, _)| *c == set.language).map_or(set.language.as_str(), |(_, n)| n);
                let before = set.language.clone();
                egui::ComboBox::from_id_salt("lang").selected_text(current).show_ui(ui, |ui| {
                    for (code, name) in LANGUAGES {
                        ui.selectable_value(&mut set.language, code.to_string(), *name);
                    }
                });
                if set.language != before {
                    st.requests.push(Request::ReloadCards);
                }
                if ui.button(tr("Refresh card data").to_uppercase()).clicked() {
                    st.requests.push(Request::ReloadCards);
                }
            });
            ui.checkbox(&mut set.window_card_tooltips, tr("Card pictures on hover in this window"));
            heading(ui, tr("Theme"));
            ui.horizontal(|ui| {
                ui.label(tr("Theme"));
                egui::ComboBox::from_id_salt("theme-dark").selected_text(if set.dark_theme { tr("Dark") } else { tr("Light") }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut set.dark_theme, false, tr("Light"));
                    ui.selectable_value(&mut set.dark_theme, true, tr("Dark"));
                });
                ui.label(tr("Accent"));
                let current = pal::ACCENTS.iter().find(|(n, _)| *n == set.accent).map_or("Blue", |(n, _)| n);
                egui::ComboBox::from_id_salt("accent").selected_text(tr(current)).height(400.0).show_ui(ui, |ui| {
                    for (name, rgb) in pal::ACCENTS {
                        let swatch = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            ui.painter().rect_filled(r, 2.0, swatch);
                            ui.selectable_value(&mut set.accent, name.to_string(), tr(name));
                        });
                    }
                });
            });
            ui.checkbox(&mut set.square_class_icons, tr("Square class pictures"));
            ui.checkbox(&mut set.compact_decks, tr("Compact deck list (one line per deck)"));
        }
        Page::TrSystem => {
            let mut autostart = platform::starts_with_windows();
            if ui.checkbox(&mut autostart, tr("Start with Windows")).changed() {
                st.autostart_msg = platform::set_start_with_windows(autostart).err();
            }
            if let Some(msg) = &st.autostart_msg {
                ui.label(RichText::new(msg).color(pal::error()));
            }
            ui.checkbox(&mut s.settings.start_minimized, tr("Start minimized"));
            ui.checkbox(&mut s.settings.minimize_to_tray, tr("Minimize to the tray"));
            ui.checkbox(&mut s.settings.close_to_tray, tr("Close to the tray"));
            ui.checkbox(&mut s.settings.close_with_hearthstone, tr("Close when Hearthstone closes"));
            ui.checkbox(&mut s.settings.start_hearthstone, tr("Start Hearthstone with the tracker"));
            heading(ui, tr("Folders"));
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Data folder").to_uppercase()).clicked() {
                    platform::open(&crate::cards::data_dir().display().to_string());
                }
                let logs = s.log_file.as_ref().and_then(|p| p.parent()).map(|p| p.to_path_buf());
                let game = logs.as_ref().and_then(|p| p.parent()).and_then(|p| p.parent()).map(|p| p.to_path_buf());
                if ui.add_enabled(game.is_some(), egui::Button::new(tr("Hearthstone's folder").to_uppercase())).clicked() {
                    if let Some(p) = &game {
                        platform::open(&p.display().to_string());
                    }
                }
                if ui.add_enabled(logs.is_some(), egui::Button::new(tr("Log folder").to_uppercase())).clicked() {
                    if let Some(p) = &logs {
                        platform::open(&p.display().to_string());
                    }
                }
                if ui.button(tr("Pictures").to_uppercase()).clicked() {
                    let dir = decks::pictures_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    platform::open(&dir.display().to_string());
                }
            });
            heading(ui, tr("Updates"));
            let set = &mut s.settings;
            ui.horizontal(|ui| {
                ui.label(tr("GitHub repository"));
                ui.add(egui::TextEdit::singleline(&mut set.update_repo).hint_text(tr("owner/name")).desired_width(220.0));
                if ui.add_enabled(!set.update_repo.trim().is_empty(), egui::Button::new(tr("Check now").to_uppercase())).clicked() {
                    let ctx = ui.ctx().clone();
                    crate::update::check(&set.update_repo, move || ctx.request_repaint());
                }
            });
            ui.checkbox(&mut set.check_updates, tr("Look for a new version at each start"));
            ui.label(RichText::new(trf("This is version {}.", &[&env!("CARGO_PKG_VERSION")])).color(pal::muted()));
            update_status(ui);
        }
        Page::CcCapture => {
            let set = &mut s.settings;
            ui.label(RichText::new(tr("The overlay drawn in a window of its own, the size of Hearthstone's, for streaming software to capture (with a colour key on its background).")).color(pal::muted()));
            ui.checkbox(&mut set.capture_overlay, tr("Show the capturable overlay"));
            ui.horizontal(|ui| {
                ui.label(tr("Background"));
                ui.add(TextEdit::singleline(&mut set.capture_background).desired_width(90.0).hint_text("#00FF00"));
                for (name, hex) in [(tr("Green"), "#00FF00"), (tr("Magenta"), "#FF00FF"), (tr("Black"), "#000000")] {
                    if ui.small_button(name).clicked() {
                        set.capture_background = hex.into();
                    }
                }
            });
            ui.checkbox(&mut set.capture_mask, tr("Show nothing on it while Hearthstone isn't in front"));
        }
        Page::CcTwitch => missing(ui, tr("HDT's Twitch extension goes through HSReplay.net and Twitch.")),
    }
}
