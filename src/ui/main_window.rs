//! The main window: home, decks, game history, stats and settings.

use super::images::Images;
use super::widgets::{self, BAR_PITCH, BAR_W, RowStyle, class_color, clock};
use crate::cards::{CardDb, class_name};
use crate::deckstring;
use crate::platform;
use crate::settings::{CardTheme, LANGUAGES, Placement, Settings};
use crate::store::{GameRecord, GameResult};
use crate::tracker::Row;
use crate::watcher::{DbState, Shared};
use eframe::egui::{self, Color32, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Decks,
    History,
    Stats,
    Settings,
}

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
            Mode::All => "All modes",
            Mode::Ranked => "Ranked",
            Mode::Casual => "Casual",
            Mode::Practice => "vs AI",
            Mode::Friendly => "Friendly",
            Mode::Arena => "Arena",
            Mode::Brawl => "Brawl",
            Mode::Battlegrounds => "Battlegrounds",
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
    Mode::ALL[1..].iter().find(|m| m.matches(game_type)).map_or("Other", |m| m.label())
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
            Period::All => "All time",
            Period::Today => "Today",
            Period::Week => "Last 7 days",
            Period::Month => "Last 30 days",
            Period::Year => "Last 365 days",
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

/// Things the main window asks the app to do.
pub enum Request {
    ToggleEdit,
    ReloadCards,
    ApplyHotkeys,
}

pub struct MainState {
    tab: Tab,
    deck_search: String,
    show_archived: bool,
    selected_deck: Option<u64>,
    import_text: String,
    import_msg: Option<(String, bool)>,
    rename: Option<(u64, String)>,
    confirm_delete: Option<u64>,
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
}

impl Default for MainState {
    fn default() -> Self {
        MainState {
            tab: Tab::Home,
            deck_search: String::new(),
            show_archived: false,
            selected_deck: None,
            import_text: String::new(),
            import_msg: None,
            rename: None,
            confirm_delete: None,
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
        }
    }
}

pub struct Env<'a> {
    pub images: &'a Images,
    pub editing: bool,
    pub hearthstone_running: bool,
}

pub fn show(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    egui::Panel::top("tabs").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (tab, label) in [
                (Tab::Home, "Home"),
                (Tab::Decks, "Decks"),
                (Tab::History, "History"),
                (Tab::Stats, "Stats"),
                (Tab::Settings, "Settings"),
            ] {
                ui.selectable_value(&mut st.tab, tab, RichText::new(label).size(15.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if env.editing { "Done editing overlay" } else { "Edit overlay" };
                if ui.button(label).clicked() {
                    st.requests.push(Request::ToggleEdit);
                }
            });
        });
        ui.add_space(4.0);
    });
    egui::CentralPanel::default().show(ui, |ui| match st.tab {
        Tab::Home => home(ui, st, s, env),
        Tab::Decks => decks(ui, st, s, env),
        Tab::History => history(ui, st, s),
        Tab::Stats => stats(ui, st, s),
        Tab::Settings => settings(ui, st, s),
    });
}

// ---- home --------------------------------------------------------------------

fn home(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Status");
        egui::Grid::new("status").num_columns(2).spacing(vec2(16.0, 6.0)).show(ui, |ui| {
            ui.label("Hearthstone");
            ui.horizontal(|ui| {
                if env.hearthstone_running {
                    ui.label(RichText::new("running").color(widgets::GOOD));
                } else {
                    ui.label("not running");
                    if ui.button("Start Hearthstone").clicked() {
                        platform::open("battlenet://WTCG");
                    }
                }
            });
            ui.end_row();
            ui.label("Logs");
            match &s.log_file {
                Some(p) => ui.label(p.display().to_string()),
                None if s.searched_for_logs => ui.label(RichText::new("Hearthstone's logs weren't found (start with --hs-dir)").color(widgets::ERROR)),
                None => ui.label("looking…"),
            };
            ui.end_row();
            ui.label("Card data");
            match &s.db_state {
                DbState::Loading => ui.label("loading…"),
                DbState::Ready => ui.label(format!("ready ({})", s.settings.language)),
                DbState::Failed(e) => ui.label(RichText::new(e).color(widgets::ERROR)),
            };
            ui.end_row();
            if !s.scene.is_empty() {
                ui.label("Screen");
                ui.label(s.scene.to_lowercase());
                ui.end_row();
            }
        });
        for note in &s.notes {
            ui.label(RichText::new(note).color(widgets::WARN));
        }

        ui.add_space(12.0);
        ui.heading("Overlay");
        ui.horizontal(|ui| {
            ui.checkbox(&mut s.settings.overlay, "Show the overlay on Hearthstone");
            let label = if env.editing { "Done editing" } else { "Move things around…" };
            if ui.button(label).clicked() {
                st.requests.push(Request::ToggleEdit);
            }
        });
        ui.label(
            RichText::new(format!(
                "Hotkeys: {} shows/hides it, {} edits it, {} brings this window back.",
                s.settings.hotkeys.toggle_overlay, s.settings.hotkeys.edit_overlay, s.settings.hotkeys.show_window
            ))
            .color(widgets::MUTED),
        );

        ui.add_space(12.0);
        ui.heading("Now");
        let g = &s.game;
        if g.active && !g.complete {
            let opp = g.opponent_id();
            let who = opp
                .and_then(|o| g.player(o))
                .and_then(|p| p.name.clone())
                .map(|n| n.split('#').next().unwrap_or(&n).to_string())
                .unwrap_or_else(|| "someone".into());
            let class = opp.and_then(|o| g.hero_card(o)).and_then(|h| s.db.get(h)?.card_class.clone()).unwrap_or_default();
            ui.label(format!("Playing {} against {who} ({}), turn {}.", mode_name(g.game_type.as_deref().unwrap_or("")), class_name(&class), g.player_turns()));
        } else {
            ui.label("No game in progress.");
        }
        match &s.deck {
            Some(d) => {
                let record = d.store_id.map(|id| s.store.deck_record(id)).unwrap_or((0, 0));
                ui.horizontal(|ui| {
                    ui.label(format!("Tracking \"{}\" ({}–{}).", d.name, record.0, record.1));
                    if ui.link("Change").clicked() {
                        st.tab = Tab::Decks;
                    }
                });
            }
            None => {
                ui.horizontal(|ui| {
                    ui.label("No deck selected: it's picked up when you queue, or choose one.");
                    if ui.link("Decks").clicked() {
                        st.tab = Tab::Decks;
                    }
                });
            }
        }

        ui.add_space(12.0);
        ui.heading("Opponent's deck");
        opponent_link(ui, st, s);

        ui.add_space(12.0);
        ui.heading("Recent games");
        let recent: Vec<&GameRecord> = s.store.games.iter().rev().take(10).collect();
        if recent.is_empty() {
            ui.label("None yet. Games are added here when they end.");
        }
        egui::Grid::new("recent").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
            for g in recent {
                game_cells(ui, g, &s.db);
                ui.end_row();
            }
        });
    });
}

/// Pasting the opponent's deck code (e.g. a friend's, or a tournament list) so the
/// overlay can show what's left of it.
fn opponent_link(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    let linked = s.opponent_deck.as_ref().map(|l| (l.name.clone().unwrap_or_else(|| "their deck".into()), l.deck.total_cards()));
    match linked {
        Some((name, cards)) => {
            ui.horizontal(|ui| {
                ui.label(format!("Linked \"{name}\" ({cards} cards) for this game."));
                if ui.button("Unlink").clicked() {
                    s.opponent_deck = None;
                }
            });
            if s.opponent_deck.is_some() && s.usable_opponent_deck().is_none() {
                ui.label(
                    RichText::new("Not shown in this game: linked decks are for Friendly games unless you allow them everywhere in Settings.")
                        .color(widgets::WARN),
                );
            }
        }
        None => {
            ui.label(RichText::new("Paste their deck code to see what's left of it. It's unlinked when the game ends.").color(widgets::MUTED));
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut st.opponent_text).hint_text("AAECA…").desired_width(320.0));
                if ui.button("Link").clicked() {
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
                ui.label(RichText::new(e).color(widgets::ERROR));
            }
        }
    }
}

fn result_text(g: &GameRecord) -> RichText {
    if let Some(p) = g.placement {
        let color = if p <= 4 { widgets::GOOD } else { widgets::ERROR };
        return RichText::new(format!("#{p}")).color(color);
    }
    match g.result {
        GameResult::Win => RichText::new("Win").color(widgets::GOOD),
        GameResult::Loss => RichText::new("Loss").color(widgets::ERROR),
        GameResult::Tie => RichText::new("Tie"),
        GameResult::Unknown => RichText::new("?").color(widgets::MUTED),
    }
}

fn game_cells(ui: &mut Ui, g: &GameRecord, db: &CardDb) {
    ui.label(g.start.get(..16).unwrap_or(&g.start));
    ui.label(mode_name(&g.game_type));
    ui.label(if g.deck_name.is_empty() { class_name(&g.player_class) } else { g.deck_name.clone() });
    let opp = if g.is_battlegrounds() {
        db.get(&g.player_hero).map_or(String::new(), |c| c.name.clone())
    } else {
        let name = g.opponent_name.split('#').next().unwrap_or("");
        format!("{} {}", class_name(&g.opponent_class), if name.is_empty() { String::new() } else { format!("({name})") })
    };
    ui.label(RichText::new(opp).color(class_color(&g.opponent_class)));
    ui.label(result_text(g));
}

// ---- decks -------------------------------------------------------------------

fn decks(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env) {
    egui::Panel::left("deck_list").resizable(true).default_size(280.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut st.deck_search).hint_text("Search decks").desired_width(150.0));
            ui.checkbox(&mut st.show_archived, "Archived");
        });
        ui.separator();
        let search = st.deck_search.to_lowercase();
        let tracking = s.deck.as_ref().and_then(|d| d.store_id);
        let mut decks: Vec<_> = s
            .store
            .decks
            .iter()
            .filter(|d| st.show_archived || !d.archived)
            .filter(|d| search.is_empty() || d.name.to_lowercase().contains(&search) || class_name(&d.class).to_lowercase().contains(&search))
            .collect();
        decks.sort_by(|a, b| a.class.cmp(&b.class).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        ScrollArea::vertical().max_height(ui.available_height() - 150.0).show(ui, |ui| {
            if decks.is_empty() {
                ui.label(RichText::new("No decks yet. They're added when Hearthstone shows your collection or you queue, or paste a code below.").color(widgets::MUTED));
            }
            for d in decks {
                let (w, l) = s.store.deck_record(d.id);
                let mut text = RichText::new(format!("● {}", d.name)).color(class_color(&d.class));
                if tracking == Some(d.id) {
                    text = text.strong();
                }
                let selected = st.selected_deck == Some(d.id);
                ui.horizontal(|ui| {
                    if ui.selectable_label(selected, text).clicked() {
                        st.selected_deck = Some(d.id);
                        st.confirm_delete = None;
                    }
                    if w + l > 0 {
                        ui.label(RichText::new(format!("{w}–{l}")).color(widgets::MUTED));
                    }
                });
            }
        });
        ui.separator();
        ui.label("Import a deck code");
        ui.add(TextEdit::multiline(&mut st.import_text).desired_rows(3).desired_width(f32::INFINITY).hint_text("AAECA… or Hearthstone's whole export"));
        if ui.button("Import").clicked() {
            match deckstring::parse_pasted(&st.import_text) {
                Ok((name, code, deck)) => {
                    let id = s.import_deck(name.unwrap_or_else(|| "Imported deck".into()), code, &deck, None, "pasted");
                    st.selected_deck = Some(id);
                    st.import_text.clear();
                    st.import_msg = Some(("Imported.".into(), true));
                }
                Err(e) => st.import_msg = Some((e, false)),
            }
        }
        if let Some((msg, ok)) = &st.import_msg {
            ui.label(RichText::new(msg).color(if *ok { widgets::GOOD } else { widgets::ERROR }));
        }
    });

    egui::CentralPanel::default().show(ui, |ui| {
        let Some(id) = st.selected_deck.filter(|id| s.store.deck(*id).is_some()) else {
            ui.label("Pick a deck on the left.");
            return;
        };
        deck_details(ui, st, s, env, id);
    });
}

fn deck_details(ui: &mut Ui, st: &mut MainState, s: &mut Shared, env: &Env, id: u64) {
    let deck = s.store.deck(id).cloned().unwrap_or_default();
    let tracking = s.deck.as_ref().and_then(|d| d.store_id) == Some(id);
    ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal(|ui| {
            match &mut st.rename {
                Some((rid, text)) if *rid == id => {
                    ui.add(TextEdit::singleline(text).desired_width(260.0));
                    if ui.button("Save").clicked() {
                        let name = text.trim().to_string();
                        if let Some(d) = s.store.deck_mut(id).filter(|_| !name.is_empty()) {
                            d.name = name.clone();
                            if let Some(active) = s.deck.as_mut().filter(|a| a.store_id == Some(id)) {
                                active.name = name;
                            }
                            let _ = s.store.save_decks();
                        }
                        st.rename = None;
                    }
                }
                _ => {
                    ui.heading(RichText::new(&deck.name).color(class_color(&deck.class)));
                    if ui.small_button("Rename").clicked() {
                        st.rename = Some((id, deck.name.clone()));
                    }
                }
            }
        });
        ui.label(RichText::new(format!("{} · added {} · from {}", class_name(&deck.class), deck.created.get(..10).unwrap_or(""), deck.source)).color(widgets::MUTED));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if tracking {
                ui.label(RichText::new("Tracking this deck").color(widgets::GOOD));
                if ui.button("Stop").clicked() {
                    s.clear_deck();
                }
            } else if ui.button("Track this deck").clicked() {
                s.use_deck(id);
            }
            if ui.button("Copy deck code").clicked() {
                ui.ctx().copy_text(format!("### {}\n{}\n", deck.name, deck.code));
            }
            let archive_label = if deck.archived { "Unarchive" } else { "Archive" };
            if ui.button(archive_label).clicked() {
                if let Some(d) = s.store.deck_mut(id) {
                    d.archived = !d.archived;
                    let _ = s.store.save_decks();
                }
            }
            if st.confirm_delete == Some(id) {
                if ui.button(RichText::new("Really delete?").color(widgets::ERROR)).clicked() {
                    s.store.delete_deck(id);
                    let _ = s.store.save_decks();
                    if tracking {
                        s.clear_deck();
                    }
                    st.selected_deck = None;
                    st.confirm_delete = None;
                }
            } else if ui.button("Delete").clicked() {
                st.confirm_delete = Some(id);
            }
        });
        if !deck.versions.is_empty() {
            ui.label(RichText::new(format!("Changed {} time(s); games keep the list they were played with.", deck.versions.len())).color(widgets::MUTED));
        }
        ui.add_space(8.0);

        let Ok(code) = deckstring::decode(&deck.code) else {
            ui.label(RichText::new("This deck's code can't be read.").color(widgets::ERROR));
            return;
        };
        let mut rows: Vec<Row> = code
            .cards
            .iter()
            .filter_map(|&(dbf, n)| {
                let c = s.db.by_dbf(dbf)?;
                Some(Row {
                    card_id: c.id.clone(),
                    name: c.name.clone(),
                    cost: c.cost,
                    rarity: c.rarity(),
                    count: n,
                    dimmed: false,
                    draw_chance: None,
                    unknown: false,
                    in_hand: 0,
                    last_drawn: false,
                    discarded: 0,
                    created: false,
                })
            })
            .collect();
        rows.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));

        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            let style = RowStyle {
                theme: s.settings.theme,
                show_chance: false,
                highlight_hand: false,
                highlight_drawn: false,
                highlight_discarded: false,
                rarity_mana: s.settings.rarity_mana,
                mana_crystal: s.settings.mana_crystal,
            };
            let draw_rows = |ui: &mut Ui, rows: &[Row]| {
                for row in rows {
                    // HDT-sized bars, as on the overlay.
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(BAR_W), BAR_PITCH - 1.0), Sense::hover());
                    widgets::card_row(ui.painter(), env.images, rect, row, &style, false);
                }
            };
            draw_rows(ui, &rows);
            ui.label(RichText::new(format!("{} cards", code.total_cards())).color(widgets::MUTED));
            let nothing_drawn = std::collections::HashMap::new();
            for (label, rows) in crate::tracker::sideboards(&s.db, &code, &nothing_drawn, &nothing_drawn) {
                ui.add_space(6.0);
                ui.label(RichText::new(label).color(widgets::MUTED));
                draw_rows(ui, &rows);
            }

            let ui = &mut cols[1];
            ui.label(RichText::new("Mana curve").strong());
            mana_curve(ui, &rows);
            ui.add_space(10.0);
            ui.label(RichText::new("Record with this deck").strong());
            let games: Vec<&GameRecord> = s.store.games.iter().filter(|g| g.deck_id == Some(id)).collect();
            if games.is_empty() {
                ui.label(RichText::new("No games yet.").color(widgets::MUTED));
            } else {
                record_table(ui, &games, "deck_vs");
            }
        });
    });
}

fn mana_curve(ui: &mut Ui, rows: &[Row]) {
    let mut buckets = [0u32; 8];
    for r in rows {
        buckets[r.cost.clamp(0, 7) as usize] += r.count;
    }
    let max = buckets.iter().copied().max().unwrap_or(1).max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(240.0, 110.0), Sense::hover());
    let p = ui.painter();
    let bar_w = rect.width() / 8.0;
    for (i, &n) in buckets.iter().enumerate() {
        let h = (rect.height() - 34.0) * n as f32 / max;
        let x = rect.left() + i as f32 * bar_w;
        let bar = egui::Rect::from_min_max(egui::pos2(x + 4.0, rect.bottom() - 18.0 - h), egui::pos2(x + bar_w - 4.0, rect.bottom() - 18.0));
        p.rect_filled(bar, 2.0, widgets::GEM);
        p.text(egui::pos2(bar.center().x, bar.top() - 2.0), egui::Align2::CENTER_BOTTOM, n.to_string(), egui::FontId::proportional(11.0), Color32::WHITE);
        let label = if i == 7 { "7+".to_string() } else { i.to_string() };
        p.text(egui::pos2(bar.center().x, rect.bottom() - 2.0), egui::Align2::CENTER_BOTTOM, label, egui::FontId::proportional(11.0), widgets::MUTED);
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
        ui.label(RichText::new("vs").strong());
        ui.label(RichText::new("W–L").strong());
        ui.label(RichText::new("Win rate").strong());
        ui.end_row();
        for (class, (w, l)) in by_class.iter().map(|(c, r)| (*c, *r)).chain(std::iter::once(("TOTAL", total))) {
            let label = if class == "TOTAL" { "All".to_string() } else { class_name(class) };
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
    p.rect_filled(rect, 3.0, Color32::from_gray(45));
    let total = wins + losses;
    if total == 0 {
        return;
    }
    let rate = wins as f32 / total as f32;
    let mut fill = rect;
    fill.set_width(rect.width() * rate);
    p.rect_filled(fill, 3.0, if rate >= 0.5 { widgets::GOOD } else { widgets::ERROR });
    p.text(rect.center(), egui::Align2::CENTER_CENTER, format!("{:.0}%", rate * 100.0), egui::FontId::proportional(11.0), Color32::WHITE);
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
            Format::All => "Any format",
            Format::Standard => "Standard",
            Format::Wild => "Wild",
        };
        egui::ComboBox::from_id_salt("format").selected_text(format_label).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.format, Format::All, "Any format");
            ui.selectable_value(&mut st.format, Format::Standard, "Standard");
            ui.selectable_value(&mut st.format, Format::Wild, "Wild");
        });
        let deck_label = st.deck_filter.and_then(|id| s.store.deck(id)).map_or("Any deck".to_string(), |d| d.name.clone());
        egui::ComboBox::from_id_salt("deck").selected_text(deck_label).width(180.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut st.deck_filter, None, "Any deck");
            for d in s.store.decks.iter().filter(|d| !d.archived) {
                ui.selectable_value(&mut st.deck_filter, Some(d.id), &d.name);
            }
        });
        if with_outcome {
            let label = match st.outcome {
                Outcome::All => "Wins and losses",
                Outcome::Wins => "Wins",
                Outcome::Losses => "Losses",
            };
            egui::ComboBox::from_id_salt("outcome").selected_text(label).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.outcome, Outcome::All, "Wins and losses");
                ui.selectable_value(&mut st.outcome, Outcome::Wins, "Wins");
                ui.selectable_value(&mut st.outcome, Outcome::Losses, "Losses");
            });
            ui.add(TextEdit::singleline(&mut st.search).hint_text("Opponent or note").desired_width(140.0));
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
    ui.label(RichText::new(format!("{} games · {w}–{l}", games.len())).color(widgets::MUTED));
    ui.separator();

    let selected_height = if st.selected_game.is_some() { 260.0 } else { 0.0 };
    ScrollArea::vertical().id_salt("history_table").max_height(ui.available_height() - selected_height).show(ui, |ui| {
        egui::Grid::new("history").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
            for h in ["Date", "Mode", "Deck", "Opponent", "Result", "Turns", "Length", "Coin", "Note"] {
                ui.label(RichText::new(h).strong());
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
        if !game.replay.is_empty() && ui.button("Show game log").clicked() {
            st.game_log = Some((id, match crate::store::load_replay(&game.replay) {
                Ok(text) => crate::replay::play_by_play(&text, &s.db),
                Err(e) => vec![format!("Couldn't open the game log: {e}")],
            }));
        }
        if st.confirm_delete == Some(id) {
            if ui.button(RichText::new("Really delete?").color(widgets::ERROR)).clicked() {
                s.store.delete_game(id);
                let _ = s.store.save_games();
                st.selected_game = None;
                st.confirm_delete = None;
            }
        } else if ui.button("Delete game").clicked() {
            st.confirm_delete = Some(id);
        }
    });
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.label("Note");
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
            ui.label("Cards they showed");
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
    let games = filtered(st, s, false);
    if games.is_empty() {
        ui.label("No games match.");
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
            ui.heading(format!("{} games · {w}–{l}", constructed.len()));
            win_rate_bar(ui, w, l);
            ui.add_space(6.0);
            for (label, first) in [("Going first", true), ("With the Coin", false)] {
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
            ui.label(RichText::new("By opponent class").strong());
            record_table(ui, &constructed, "stats_vs");
            ui.add_space(10.0);
            ui.label(RichText::new("By deck").strong());
            let mut by_deck: BTreeMap<String, (u32, u32)> = BTreeMap::new();
            for g in &constructed {
                let name = if g.deck_name.is_empty() { format!("({} without a list)", class_name(&g.player_class)) } else { g.deck_name.clone() };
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
            arena_stats(ui, &runs);
        }
        if !bg.is_empty() {
            ui.add_space(10.0);
            ui.heading(format!("Battlegrounds: {} games", bg.len()));
            let places: Vec<u32> = bg.iter().filter_map(|g| g.placement).collect();
            if !places.is_empty() {
                let avg = places.iter().sum::<u32>() as f32 / places.len() as f32;
                let top4 = places.iter().filter(|&&p| p <= 4).count();
                ui.label(format!("Average place {avg:.2} · top 4 in {top4} of {}", places.len()));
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
    });
}

fn arena_stats(ui: &mut Ui, runs: &[crate::store::ArenaRun]) {
    let finished: Vec<_> = runs.iter().filter(|r| r.finished()).collect();
    ui.heading(format!("Arena: {} runs", runs.len()));
    if !finished.is_empty() {
        let avg = finished.iter().map(|r| r.wins).sum::<u32>() as f32 / finished.len() as f32;
        let best = finished.iter().map(|r| r.wins).max().unwrap_or(0);
        ui.label(format!("{avg:.1} wins per finished run · best {best}"));
    }
    ui.label(RichText::new("Runs are worked out from your Arena games: same class until 3 losses or 12 wins.").color(widgets::MUTED));
    egui::Grid::new("arena_runs").striped(true).spacing(vec2(14.0, 4.0)).show(ui, |ui| {
        for h in ["Started", "Class", "Record", ""] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        for run in runs.iter().rev().take(20) {
            let started = run.games.first().map_or("", |g| g.start.get(..10).unwrap_or(&g.start));
            ui.label(started);
            ui.label(RichText::new(class_name(&run.class)).color(class_color(&run.class)));
            ui.label(format!("{}–{}", run.wins, run.losses));
            ui.label(RichText::new(if run.finished() { "" } else { "in progress" }).color(widgets::MUTED));
            ui.end_row();
        }
    });
}

// ---- settings ----------------------------------------------------------------

fn placement_row(ui: &mut Ui, label: &str, p: &mut Placement) {
    ui.checkbox(&mut p.show, label);
    ui.add(egui::Slider::new(&mut p.scale, 0.5..=2.0).text("size"));
    ui.add(egui::Slider::new(&mut p.opacity, 0.2..=1.0).text("opacity"));
    ui.end_row();
}

fn settings(ui: &mut Ui, st: &mut MainState, s: &mut Shared) {
    ScrollArea::vertical().show(ui, |ui| {
        let set: &mut Settings = &mut s.settings;
        ui.heading("Overlay");
        ui.checkbox(&mut set.overlay, "Show the overlay on Hearthstone");
        ui.checkbox(&mut set.hide_in_background, "Hide it when Hearthstone isn't the active window");
        ui.checkbox(&mut set.hide_in_menus, "Hide it outside of games");
        ui.checkbox(&mut set.hide_in_spectator, "Hide it while spectating");
        ui.add_space(4.0);
        egui::Grid::new("placements").num_columns(3).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
            placement_row(ui, "Your deck", &mut set.player_deck);
            placement_row(ui, "Opponent", &mut set.opponent_deck);
            placement_row(ui, "Secrets", &mut set.secrets);
            placement_row(ui, "Turn timers", &mut set.timers);
            placement_row(ui, "Your counters", &mut set.player_counters);
            placement_row(ui, "Opponent counters", &mut set.opponent_counters);
            placement_row(ui, "Battlegrounds", &mut set.battlegrounds);
            placement_row(ui, "Battery", &mut set.battery);
        });
        ui.horizontal(|ui| {
            if ui.button("Move things around…").clicked() {
                st.requests.push(Request::ToggleEdit);
            }
            if ui.button("Reset positions").clicked() {
                let d = Settings::default();
                set.player_deck = d.player_deck;
                set.opponent_deck = d.opponent_deck;
                set.secrets = d.secrets;
                set.timers = d.timers;
                set.player_counters = d.player_counters;
                set.opponent_counters = d.opponent_counters;
                set.battlegrounds = d.battlegrounds;
                set.battery = d.battery;
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Card bars");
            egui::ComboBox::from_id_salt("theme")
                .selected_text(match set.theme {
                    CardTheme::Framed => "Framed (HDT)",
                    CardTheme::Dark => "Dark",
                    CardTheme::Classic => "Classic",
                    CardTheme::Minimal => "Minimal",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut set.theme, CardTheme::Framed, "Framed (HDT)");
                    ui.selectable_value(&mut set.theme, CardTheme::Dark, "Dark");
                    ui.selectable_value(&mut set.theme, CardTheme::Classic, "Classic");
                    ui.selectable_value(&mut set.theme, CardTheme::Minimal, "Minimal");
                });
            ui.checkbox(&mut set.card_animations, "Card animations");
            ui.checkbox(&mut set.draw_chance_box, "Draw chances box (yours)");
            ui.checkbox(&mut set.opponent_draw_chance_box, "(theirs)");
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut set.mana_crystal, "Mana crystal instead of HDT's cost box");
            ui.add_enabled_ui(set.mana_crystal, |ui| ui.checkbox(&mut set.rarity_mana, "coloured by rarity"));
        });
        ui.horizontal(|ui| {
            if ui.button("Copy HDT's overlay settings").on_hover_text("Where HDT's deck lists sit, their size, and what they show").clicked() {
                crate::hdt_import::copy_overlay_settings(set);
            }
            ui.label(RichText::new("Framed bars use your HDT's own pictures when it's installed.").color(widgets::MUTED));
        });
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.label(RichText::new("Your deck").strong());
            ui.checkbox(&mut set.deck_title, "Deck name");
            ui.checkbox(&mut set.deck_record, "Record with the deck");
            ui.checkbox(&mut set.remove_drawn_cards, "Remove drawn cards (instead of greying them)");
            ui.checkbox(&mut set.highlight_in_hand, "Highlight cards in your hand");
            ui.checkbox(&mut set.highlight_last_drawn, "Mark the card you drew last");
            ui.checkbox(&mut set.highlight_discarded, "Tint cards you discarded");
            ui.checkbox(&mut set.draw_chances, "Draw chance on hover");
            ui.checkbox(&mut set.card_images, "Show the card on hover");
            ui.checkbox(&mut set.deck_positions, "Cards known to be on top or at the bottom (Dredge)");
            ui.checkbox(&mut set.sideboards, "E.T.C. and Zilliax sideboards");
            let ui = &mut cols[1];
            ui.label(RichText::new("Opponent").strong());
            ui.checkbox(&mut set.opponent_hand, "Their hand: turn drawn and marks");
            ui.add_enabled_ui(set.opponent_hand, |ui| {
                ui.checkbox(&mut set.opponent_hand_on_cards, "…on their cards (not in this panel)");
            });
            ui.checkbox(&mut set.opponent_created, "Cards they created");
            ui.checkbox(&mut set.opponent_known_in_deck, "Cards known to be in their deck");
            ui.checkbox(&mut set.link_opponent_any_mode, "Use a linked deck outside Friendly games too");
            ui.checkbox(&mut set.remove_eliminated_secrets, "Remove ruled-out secrets (instead of crossing out)");
            ui.label(RichText::new("Both").strong());
            ui.checkbox(&mut set.show_attack, "Board attack");
            ui.checkbox(&mut set.show_fatigue, "Fatigue");
            ui.checkbox(&mut set.show_max_resources, "Max mana, health and hand size when changed");
            ui.checkbox(&mut set.show_active_effects, "Active effects (hover for the card behind each)");
            ui.checkbox(&mut set.result_toast, "Game result message");
            ui.checkbox(&mut set.flash_on_turn, "Flash the taskbar when your turn starts");
            ui.horizontal(|ui| {
                ui.label("Turn timer goes red with");
                ui.add(egui::DragValue::new(&mut set.timer_alert_seconds).range(0..=75));
                ui.label("s left");
            });
        });

        ui.add_space(12.0);
        ui.heading("Game history");
        ui.horizontal_wrapped(|ui| {
            ui.label("Record:");
            let r = &mut set.record;
            ui.checkbox(&mut r.ranked, "Ranked");
            ui.checkbox(&mut r.casual, "Casual");
            ui.checkbox(&mut r.friendly, "Friendly");
            ui.checkbox(&mut r.practice, "vs AI");
            ui.checkbox(&mut r.arena, "Arena");
            ui.checkbox(&mut r.brawl, "Brawl");
            ui.checkbox(&mut r.battlegrounds, "Battlegrounds");
            ui.checkbox(&mut r.other, "Other");
        });
        ui.checkbox(&mut set.discard_zero_turn_games, "Skip games that end before turn 1");
        ui.checkbox(&mut set.note_after_game, "Ask for a note after each game");
        ui.checkbox(&mut set.save_replays, "Keep each game's log (for the game log view)");
        ui.checkbox(&mut set.auto_import_decks, "Add all my decks when Hearthstone shows them");

        ui.add_space(12.0);
        ui.heading("App");
        ui.horizontal(|ui| {
            ui.label("Card language");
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
            if ui.button("Refresh card data").clicked() {
                st.requests.push(Request::ReloadCards);
            }
        });
        let mut autostart = platform::starts_with_windows();
        if ui.checkbox(&mut autostart, "Start with Windows").changed() {
            st.autostart_msg = platform::set_start_with_windows(autostart).err();
        }
        if let Some(msg) = &st.autostart_msg {
            ui.label(RichText::new(msg).color(widgets::ERROR));
        }
        ui.checkbox(&mut set.close_with_hearthstone, "Close when Hearthstone closes");

        ui.add_space(6.0);
        ui.label(RichText::new("Hotkeys").strong());
        egui::Grid::new("hotkeys").num_columns(2).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
            ui.label("Show or hide the overlay");
            ui.text_edit_singleline(&mut set.hotkeys.toggle_overlay);
            ui.end_row();
            ui.label("Move overlay things");
            ui.text_edit_singleline(&mut set.hotkeys.edit_overlay);
            ui.end_row();
            ui.label("Bring this window back");
            ui.text_edit_singleline(&mut set.hotkeys.show_window);
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("Apply hotkeys").clicked() {
                st.requests.push(Request::ApplyHotkeys);
            }
            if let Some(msg) = &st.hotkey_msg {
                ui.label(msg);
            }
        });

        ui.add_space(12.0);
        ui.heading("Data");
        ui.horizontal(|ui| {
            if ui.button("Open data folder").clicked() {
                platform::open(&crate::cards::data_dir().display().to_string());
            }
            let hdt = crate::hdt_import::hdt_data_dir();
            if ui.add_enabled(hdt.is_some(), egui::Button::new("Import from Hearthstone Deck Tracker")).clicked() {
                st.hdt_msg = Some(match crate::hdt_import::import(s) {
                    Ok(sum) => format!(
                        "Imported {} decks and {} games{}.",
                        sum.decks,
                        sum.games,
                        if sum.skipped > 0 { format!(" ({} games were already here)", sum.skipped) } else { String::new() }
                    ),
                    Err(e) => e,
                });
            }
        });
        if let Some(msg) = &st.hdt_msg {
            ui.label(msg);
        }
    });
}
