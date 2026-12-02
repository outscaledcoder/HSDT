//! HDT's deck tools in the main window: the deck editor (NEW, EDIT DECK, CLONE, FROM
//! LAST GAME), notes and tags, the deck picker's sort and filter popup, the version
//! history, deck screenshots and importing a deck from a web page.

use super::i18n::{tr, trf};
use super::images::Images;
use super::palette as pal;
use super::widgets::{self, BAR_PITCH, BAR_W, PANEL_BG, RowStyle, ui_light, ui_semibold};
use crate::cards::{Card, CardDb, Rarity, class_name, default_hero_dbf};
use crate::deckstring::{self, DeckCode};
use crate::settings::{DeckSort, Settings};
use crate::store::{DeckVersion, GameResult, StoredDeck};
use crate::tracker::Row;
use crate::watcher::{Shared, now_string};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, vec2};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

// ---- shared bits -------------------------------------------------------------------

/// A card bar's row for a card and a count.
pub fn bar_row(card: &Card, count: u32, dimmed: bool) -> Row {
    Row {
        card_id: card.id.clone(),
        name: card.name.clone(),
        cost: card.cost,
        rarity: card.rarity(),
        count,
        dimmed,
        draw_chance: None,
        unknown: false,
        in_hand: 0,
        last_drawn: false,
        discarded: 0,
        created: false,
    }
}

pub fn bar_style(set: &Settings) -> RowStyle {
    RowStyle {
        theme: set.theme,
        show_chance: false,
        highlight_hand: false,
        highlight_drawn: false,
        highlight_discarded: false,
        rarity_mana: set.rarity_mana,
        mana_crystal: set.mana_crystal,
    }
}

/// One card bar, clickable; the card's picture on hover (HDT's card tooltips).
pub fn bar(ui: &mut Ui, images: &Images, row: &Row, style: &RowStyle, locale: &str, tooltip: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(BAR_W, BAR_PITCH - 1.0), Sense::click());
    widgets::card_row(ui.painter(), images, rect, row, style, resp.hovered());
    if tooltip {
        card_tooltip(resp, images, &row.card_id, locale)
    } else {
        resp
    }
}

/// The card's picture by the pointer while `resp` is hovered.
pub fn card_tooltip(resp: egui::Response, images: &Images, card_id: &str, locale: &str) -> egui::Response {
    match images.render(card_id, locale) {
        Some((texture, px)) => resp.on_hover_ui_at_pointer(|ui| {
            let size = px * (220.0 / px.x.max(1.0));
            ui.add(egui::Image::new(egui::load::SizedTexture::new(texture, size)));
        }),
        None => resp,
    }
}

/// A deck's cards as bars, cheapest first.
fn rows_of(db: &CardDb, cards: &[(u32, u32)]) -> Vec<Row> {
    let mut rows: Vec<Row> = cards.iter().filter_map(|&(dbf, n)| db.by_dbf(dbf).map(|c| bar_row(c, n, false))).collect();
    rows.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
    rows
}

// ---- the deck editor --------------------------------------------------------------

/// HDT's card type filter: every card, the class's, or neutral ones.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TypeFilter {
    All,
    Class,
    Neutral,
}

/// How the editor saves an existing deck.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SaveAs {
    /// Over the current list.
    Current,
    /// Keeping the current list as an older version.
    NewVersion,
    NewDeck,
}

pub struct Editor {
    /// The deck being edited; `None` for a new one.
    pub deck_id: Option<u64>,
    pub class: String,
    pub name: String,
    /// dbfId -> copies.
    pub cards: BTreeMap<u32, u32>,
    hero: u32,
    /// 1 Wild, 2 Standard, 3 Classic, 4 Twist; Standard or Wild is worked out on saving.
    format: u32,
    sideboards: Vec<(u32, u32, u32)>,
    kind: String,
    search: String,
    /// `Some(7)` is 7 and up.
    cost: Option<i32>,
    type_filter: TypeFilter,
    set: Option<String>,
    card_limits: bool,
    save_as: SaveAs,
    focus: bool,
}

impl Editor {
    fn blank(class: &str) -> Self {
        Editor {
            deck_id: None,
            class: class.to_string(),
            name: String::new(),
            cards: BTreeMap::new(),
            hero: default_hero_dbf(class).unwrap_or(0),
            format: 2,
            sideboards: Vec::new(),
            kind: String::new(),
            search: String::new(),
            cost: None,
            type_filter: TypeFilter::All,
            set: None,
            card_limits: true,
            save_as: SaveAs::NewVersion,
            focus: true,
        }
    }

    /// NEW › a class: an empty deck.
    pub fn new_deck(class: &str) -> Self {
        Editor { name: trf("New {} deck", &[&class_name(class)]), ..Editor::blank(class) }
    }

    /// EDIT DECK: the deck's list, saved over it (or as a new version, or a new deck).
    pub fn edit(deck: &StoredDeck) -> Option<Self> {
        let code = deckstring::decode(&deck.code).ok()?;
        let mut ed = Editor::blank(&deck.class);
        ed.deck_id = Some(deck.id);
        ed.name = deck.name.clone();
        ed.cards = code.cards.iter().copied().collect();
        ed.hero = code.heroes.first().copied().unwrap_or(ed.hero);
        ed.format = code.format;
        ed.sideboards = code.sideboards;
        ed.kind = deck.kind.clone();
        ed.card_limits = deck.kind != "arena";
        Some(ed)
    }

    /// CLONE: the same list as a new deck.
    pub fn clone_of(deck: &StoredDeck) -> Option<Self> {
        let mut ed = Editor::edit(deck)?;
        ed.deck_id = None;
        ed.name = trf("{} (copy)", &[&deck.name]);
        ed.save_as = SaveAs::NewDeck;
        Some(ed)
    }

    /// A deck pasted or imported, opened in the editor to be saved as a new deck.
    pub fn imported(deck: &StoredDeck) -> Option<Self> {
        let mut ed = Editor::edit(deck)?;
        ed.deck_id = None;
        ed.save_as = SaveAs::NewDeck;
        Some(ed)
    }

    /// HDT's "Import from last game": the cards you played from your deck, as a new deck
    /// of the class they're for.
    pub fn from_cards(db: &CardDb, card_ids: &[String], class: &str) -> Self {
        let mut ed = Editor::new_deck(class);
        for id in card_ids {
            if let Some(c) = db.get(id).filter(|c| c.collectible) {
                *ed.cards.entry(c.dbf_id).or_default() += 1;
            }
        }
        ed.name = trf("{} from the last game", &[&class_name(class)]);
        ed
    }

    fn count(&self) -> u32 {
        self.cards.values().sum()
    }

    /// 30 cards, or 40 with Prince Renathal.
    fn target(&self, db: &CardDb) -> u32 {
        let renathal = self.cards.keys().any(|&d| db.by_dbf(d).is_some_and(|c| c.name == "Prince Renathal"));
        if renathal { 40 } else { 30 }
    }

    fn max_copies(&self, card: &Card) -> u32 {
        match (self.card_limits, card.rarity()) {
            (false, _) => u32::MAX,
            (true, Rarity::Legendary) => 1,
            (true, _) => 2,
        }
    }

    /// Copies of a card in the deck, counting every printing of it (a Core reprint and
    /// the original are the same card).
    fn copies(&self, db: &CardDb, name: &str) -> u32 {
        self.cards.iter().filter(|(d, _)| db.by_dbf(**d).is_some_and(|c| c.name == name)).map(|(_, n)| n).sum()
    }

    fn add(&mut self, db: &CardDb, card: &Card) {
        if self.copies(db, &card.name) < self.max_copies(card) {
            *self.cards.entry(card.dbf_id).or_default() += 1;
        }
    }

    fn remove(&mut self, dbf: u32) {
        if let Some(n) = self.cards.get_mut(&dbf) {
            *n -= 1;
            if *n == 0 {
                self.cards.remove(&dbf);
            }
        }
    }
}

/// "TITANS" -> "Titans", "WHIZBANGS_WORKSHOP" -> "Whizbangs Workshop".
pub fn set_name(set: &str) -> String {
    set.split('_')
        .map(|w| {
            let lower = w.to_lowercase();
            let mut c = lower.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The cards the editor offers, cheapest first: the class's and neutral ones, Standard
/// unless Wild is included, one of each name (the Standard printing first).
fn pool<'a>(ed: &Editor, db: &'a CardDb, set: &Settings) -> Vec<&'a Card> {
    let query = ed.search.trim().to_lowercase();
    let neutral = |c: &Card| c.card_class.as_deref() == Some("NEUTRAL") && c.classes.is_empty();
    let mut cards: Vec<&Card> = db
        .deck_cards()
        .filter(|c| c.has_class(&ed.class) || neutral(c))
        .filter(|c| match ed.type_filter {
            TypeFilter::All => true,
            TypeFilter::Class => !neutral(c),
            TypeFilter::Neutral => neutral(c),
        })
        .filter(|c| set.editor_wild || ed.format == 1 || db.is_standard(c))
        .filter(|c| match ed.cost {
            None => true,
            Some(7) => c.cost >= 7,
            Some(n) => c.cost == n,
        })
        .filter(|c| ed.set.as_ref().is_none_or(|s| c.set.as_ref() == Some(s)))
        .filter(|c| {
            query.is_empty()
                || c.name.to_lowercase().contains(&query)
                || set.editor_full_text && c.text.as_deref().is_some_and(|t| crate::secrets::plain_text(t).contains(&query))
        })
        .collect();
    cards.sort_by(|a, b| (a.cost, &a.name, !db.is_standard(a), b.dbf_id).cmp(&(b.cost, &b.name, !db.is_standard(b), a.dbf_id)));
    cards.dedup_by(|a, b| a.name == b.name);
    cards
}

/// The sets the editor's set filter offers: those of the class's cards, by name.
fn pool_sets(ed: &Editor, db: &CardDb, set: &Settings) -> Vec<String> {
    let mut sets: Vec<String> = db
        .deck_cards()
        .filter(|c| c.has_class(&ed.class) || c.card_class.as_deref() == Some("NEUTRAL"))
        .filter(|c| set.editor_wild || ed.format == 1 || db.is_standard(c))
        .filter_map(|c| c.set.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    sets.sort_by_key(|s| set_name(s));
    sets
}

/// HDT's deck editor: the card list with its search on the left, the deck in the
/// middle, the filters, the name and SAVE on the right. Returns the deck's id once
/// saved, and `Err(())` when cancelled.
pub fn editor(ui: &mut Ui, ed: &mut Editor, s: &mut Shared, images: &Images) -> Option<Result<u64, ()>> {
    let locale = s.settings.language.clone();
    let style = bar_style(&s.settings);
    let mut result = None;
    let db = s.db.clone();
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        // The cards to pick from.
        ui.vertical(|ui| {
            ui.set_width(BAR_W + 20.0);
            let resp = ui.add(TextEdit::singleline(&mut ed.search).hint_text(tr("Search...")).desired_width(BAR_W + 14.0));
            if ed.focus {
                resp.request_focus();
                ed.focus = false;
            }
            let cards = pool(ed, &db, &s.settings);
            // Enter adds the first card found, as in HDT.
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(c) = cards.first() {
                    ed.add(&db, c);
                }
                resp.request_focus();
            }
            let mut add = None;
            ScrollArea::vertical().id_salt("editor-pool").max_height(height - 34.0).auto_shrink([false, false]).show_rows(
                ui,
                BAR_PITCH,
                cards.len(),
                |ui, range| {
                    for c in &cards[range] {
                        let row = bar_row(c, 1, ed.copies(&db, &c.name) >= ed.max_copies(c));
                        if bar(ui, images, &row, &style, &locale, true).clicked() {
                            add = Some(*c);
                        }
                    }
                },
            );
            if let Some(c) = add {
                ed.add(&db, c);
            }
        });
        ui.add_space(8.0);
        // The deck.
        ui.vertical(|ui| {
            ui.set_width(BAR_W + 20.0);
            let (count, target) = (ed.count(), ed.target(&db));
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Cards").to_uppercase()).font(ui_semibold(14.0)));
                ui.label(RichText::new(format!("{count} / {target}")).font(ui_semibold(14.0)).color(if count == target { pal::good() } else { pal::warn() }));
            });
            let cards: Vec<(u32, u32)> = ed.cards.iter().map(|(&d, &n)| (d, n)).collect();
            let rows = rows_of(&db, &cards);
            let mut remove = None;
            ScrollArea::vertical().id_salt("editor-deck").max_height(height - 34.0).auto_shrink([false, false]).show(ui, |ui| {
                if rows.is_empty() {
                    ui.add_space(20.0);
                    ui.label(RichText::new(tr("Click a card on the left to add it; click one here to take it out.")).color(pal::muted()));
                }
                for row in &rows {
                    if bar(ui, images, row, &style, &locale, true).clicked() {
                        remove = db.get(&row.card_id).map(|c| c.dbf_id);
                    }
                }
            });
            if let Some(dbf) = remove {
                ed.remove(dbf);
            }
        });
        ui.add_space(8.0);
        // Options, filters, name, save.
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().min(300.0));
            if ed.kind != "arena" {
                ui.checkbox(&mut ed.card_limits, tr("Constructed card limits (2 copies, 1 legendary)"));
            }
            ui.checkbox(&mut s.settings.editor_wild, tr("Include Wild cards"));
            ui.checkbox(&mut s.settings.editor_full_text, tr("Search card text"));
            ui.add_space(6.0);
            egui::Grid::new("editor-filters").num_columns(2).spacing(vec2(8.0, 5.0)).show(ui, |ui| {
                ui.label(tr("Cost"));
                let cost_label = |c: Option<i32>| match c {
                    None => tr("All").to_string(),
                    Some(7) => "7+".to_string(),
                    Some(n) => n.to_string(),
                };
                egui::ComboBox::from_id_salt("editor-cost").selected_text(cost_label(ed.cost)).width(180.0).show_ui(ui, |ui| {
                    for c in std::iter::once(None).chain((0..=7).map(Some)) {
                        ui.selectable_value(&mut ed.cost, c, cost_label(c));
                    }
                });
                ui.end_row();
                ui.label(tr("Type"));
                let type_label = |t: TypeFilter| match t {
                    TypeFilter::All => tr("All").to_string(),
                    TypeFilter::Class => class_name(&ed.class),
                    TypeFilter::Neutral => tr("Neutral").to_string(),
                };
                egui::ComboBox::from_id_salt("editor-type").selected_text(type_label(ed.type_filter)).width(180.0).show_ui(ui, |ui| {
                    for t in [TypeFilter::All, TypeFilter::Class, TypeFilter::Neutral] {
                        let label = type_label(t);
                        ui.selectable_value(&mut ed.type_filter, t, label);
                    }
                });
                ui.end_row();
                ui.label(tr("Set"));
                let sets = pool_sets(ed, &db, &s.settings);
                let shown = ed.set.as_deref().map_or_else(|| tr("All").to_string(), set_name);
                egui::ComboBox::from_id_salt("editor-set").selected_text(shown).width(180.0).height(400.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut ed.set, None, tr("All"));
                    for set in sets {
                        let label = set_name(&set);
                        ui.selectable_value(&mut ed.set, Some(set), label);
                    }
                });
                ui.end_row();
            });
            ui.add_space(10.0);
            ui.add(TextEdit::singleline(&mut ed.name).hint_text(tr("Deck name")).desired_width(f32::INFINITY));
            if ed.deck_id.is_some() {
                let label = |a: SaveAs| match a {
                    SaveAs::Current => tr("Save over the current list"),
                    SaveAs::NewVersion => tr("Save as a new version"),
                    SaveAs::NewDeck => tr("Save as a new deck"),
                };
                egui::ComboBox::from_id_salt("editor-save-as").selected_text(label(ed.save_as)).width(260.0).show_ui(ui, |ui| {
                    for a in [SaveAs::NewVersion, SaveAs::Current, SaveAs::NewDeck] {
                        ui.selectable_value(&mut ed.save_as, a, label(a));
                    }
                });
            }
            let name_taken = s.store.decks.iter().any(|d| d.name == ed.name.trim() && Some(d.id) != ed.deck_id);
            let unnamed = ed.name.trim().is_empty();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let save = egui::Button::new(RichText::new(tr("Save").to_uppercase()).color(Color32::WHITE)).fill(pal::accent());
                if ui.add_enabled(!unnamed, save).clicked() {
                    result = Some(Ok(save_editor(ed, s)));
                }
                if ui.button(tr("Cancel").to_uppercase()).clicked() {
                    result = Some(Err(()));
                }
            });
            if unnamed {
                ui.label(RichText::new(tr("The deck needs a name.")).color(pal::error()));
            }
            let (count, target) = (ed.count(), ed.target(&db));
            if count != target {
                ui.label(RichText::new(trf("The deck has {} cards; it needs {}.", &[&count, &target])).color(pal::warn()));
            }
            if name_taken {
                ui.label(RichText::new(tr("Another deck already has this name.")).color(pal::warn()));
            }
        });
    });
    result
}

/// Saves the editor's deck and returns its id.
fn save_editor(ed: &Editor, s: &mut Shared) -> u64 {
    let now = now_string();
    let cards: Vec<(u32, u32)> = ed.cards.iter().map(|(&d, &n)| (d, n)).filter(|&(_, n)| n > 0).collect();
    let standard = cards.iter().all(|&(d, _)| s.db.by_dbf(d).is_some_and(|c| s.db.is_standard(c)));
    let format = match ed.format {
        3 | 4 => ed.format,
        _ if standard => 2,
        _ => 1,
    };
    let code = deckstring::encode(&DeckCode { format, heroes: vec![ed.hero], cards, sideboards: ed.sideboards.clone() });
    let name = ed.name.trim().to_string();
    let id = match ed.deck_id.filter(|&id| ed.save_as != SaveAs::NewDeck && s.store.deck(id).is_some()) {
        Some(id) => {
            if let Some(d) = s.store.deck_mut(id) {
                if d.code != code {
                    if ed.save_as == SaveAs::NewVersion {
                        d.versions.push(DeckVersion { code: std::mem::take(&mut d.code), until: now.clone() });
                    }
                    d.code = code;
                }
                d.name = name;
                d.edited = now;
            }
            id
        }
        None => s.store.add_deck(StoredDeck { name, code, class: ed.class.clone(), source: "editor".into(), kind: ed.kind.clone(), ..StoredDeck::default() }, &now),
    };
    if let Err(e) = s.store.save_decks() {
        s.notes.push(e);
    }
    if s.deck.as_ref().and_then(|d| d.store_id) == Some(id) {
        s.use_deck(id);
    }
    id
}

// ---- notes and tags -----------------------------------------------------------------

/// HDT's deck notes, in a dialog.
pub fn notes_prompt(ui: &mut Ui, edit: &mut Option<(u64, String)>, s: &mut Shared) {
    let Some((id, mut text)) = edit.take() else { return };
    let Some(name) = s.store.deck(id).map(|d| d.name.clone()) else { return };
    let mut keep = true;
    let modal = egui::Modal::new(egui::Id::unique("deck-notes")).show(ui.ctx(), |ui| {
        ui.label(RichText::new(tr("Notes")).font(ui_light(22.0)));
        ui.label(RichText::new(name).color(pal::muted()));
        ui.add(TextEdit::multiline(&mut text).desired_rows(8).desired_width(420.0));
        ui.horizontal(|ui| {
            if ui.button(tr("Save").to_uppercase()).clicked() {
                if let Some(d) = s.store.deck_mut(id) {
                    d.notes = text.trim_end().to_string();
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
        *edit = Some((id, text));
    }
}

/// The tags a user can give decks ("All" isn't one: it means no filter).
fn deck_tags(set: &Settings) -> Vec<String> {
    set.tags.iter().filter(|t| *t != "All").cloned().collect()
}

/// Turns a tag on or off for a deck.
pub fn toggle_tag(s: &mut Shared, deck: u64, tag: &str) {
    if let Some(d) = s.store.deck_mut(deck) {
        if let Some(i) = d.tags.iter().position(|t| t == tag) {
            d.tags.remove(i);
        } else {
            d.tags.push(tag.to_string());
        }
        let _ = s.store.save_decks();
    }
}

/// QUICK SET TAG: each tag, ticked when the deck has it.
pub fn quick_tags(ui: &mut Ui, deck: u64, s: &mut Shared) {
    let has: Vec<String> = s.store.deck(deck).map(|d| d.tags.clone()).unwrap_or_default();
    for tag in deck_tags(&s.settings) {
        let mut on = has.contains(&tag);
        if ui.checkbox(&mut on, &tag).changed() {
            toggle_tag(s, deck, &tag);
        }
    }
}

/// HDT's "Edit tags": the deck's tags, and a new one.
pub fn tags_prompt(ui: &mut Ui, edit: &mut Option<(u64, String)>, s: &mut Shared) {
    let Some((id, mut new_tag)) = edit.take() else { return };
    let Some(name) = s.store.deck(id).map(|d| d.name.clone()) else { return };
    let mut keep = true;
    let modal = egui::Modal::new(egui::Id::unique("deck-tags")).show(ui.ctx(), |ui| {
        ui.label(RichText::new(tr("Edit tags")).font(ui_light(22.0)));
        ui.label(RichText::new(name).color(pal::muted()));
        quick_tags(ui, id, s);
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut new_tag).hint_text(tr("New tag")).desired_width(200.0));
            let tag = new_tag.trim().to_string();
            if ui.add_enabled(!tag.is_empty(), egui::Button::new(tr("Add").to_uppercase())).clicked() {
                if !s.settings.tags.contains(&tag) {
                    s.settings.tags.push(tag.clone());
                }
                if !s.store.deck(id).is_some_and(|d| d.tags.contains(&tag)) {
                    toggle_tag(s, id, &tag);
                }
                new_tag.clear();
            }
        });
        if ui.button(tr("Done").to_uppercase()).clicked() {
            keep = false;
        }
    });
    if keep && !modal.should_close() {
        *edit = Some((id, new_tag));
    }
}

// ---- sorting and filtering the deck picker ---------------------------------------------

fn sort_label(sort: DeckSort) -> &'static str {
    match sort {
        DeckSort::LastPlayed => tr("Last played"),
        DeckSort::LastPlayedNewFirst => tr("Last played (new first)"),
        DeckSort::LastEdited => tr("Last edited"),
        DeckSort::MostPlayed => tr("Most played"),
        DeckSort::Name => tr("Name"),
        DeckSort::WinRate => tr("Win rate"),
        DeckSort::Tag => tr("Tag"),
    }
}

/// HDT's sort and filter flyout, as a popup under the sort button: the sorting, and
/// the tags decks are filtered by (new ones added, any deleted or moved).
pub fn sort_filter(ui: &mut Ui, s: &mut Shared, new_tag: &mut String) {
    ui.set_min_width(260.0);
    ui.label(RichText::new(tr("Sort by").to_uppercase()).font(ui_semibold(12.0)).color(pal::muted()));
    egui::ComboBox::from_id_salt("deck-sort").selected_text(sort_label(s.settings.deck_sort)).width(240.0).show_ui(ui, |ui| {
        for sort in DeckSort::ALL {
            ui.selectable_value(&mut s.settings.deck_sort, sort, sort_label(sort));
        }
    });
    ui.checkbox(&mut s.settings.sort_by_class, tr("Sort by class"));
    ui.checkbox(&mut s.settings.favorites_first, tr("Favorites first"));
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Tags").to_uppercase()).font(ui_semibold(12.0)).color(pal::muted()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if s.settings.tag_filter_and { tr("All of them") } else { tr("Any of them") };
            if ui.button(label).on_hover_text(tr("Show decks with all the ticked tags, or with any of them")).clicked() {
                s.settings.tag_filter_and = !s.settings.tag_filter_and;
            }
        });
    });
    let tags = s.settings.tags.clone();
    let mut moved: Option<(usize, isize)> = None;
    let mut delete = None;
    for (i, tag) in tags.iter().enumerate() {
        ui.horizontal(|ui| {
            let all = tag == "All";
            let mut on = if all { s.settings.tag_filter.is_empty() } else { s.settings.tag_filter.contains(tag) };
            if ui.checkbox(&mut on, tag).changed() {
                if all {
                    s.settings.tag_filter.clear();
                } else if on {
                    s.settings.tag_filter.push(tag.clone());
                } else {
                    s.settings.tag_filter.retain(|t| t != tag);
                }
            }
            if !all {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tag != "Favorite" && ui.small_button("✕").on_hover_text(tr("Delete the tag")).clicked() {
                        delete = Some(tag.clone());
                    }
                    if ui.small_button("▼").clicked() {
                        moved = Some((i, 1));
                    }
                    if ui.small_button("▲").clicked() {
                        moved = Some((i, -1));
                    }
                });
            }
        });
    }
    if let Some((i, by)) = moved {
        let j = i as isize + by;
        // "All" stays first.
        if j >= 1 && (j as usize) < s.settings.tags.len() {
            s.settings.tags.swap(i, j as usize);
        }
    }
    if let Some(tag) = delete {
        s.settings.tags.retain(|t| *t != tag);
        s.settings.tag_filter.retain(|t| *t != tag);
        for d in &mut s.store.decks {
            d.tags.retain(|t| *t != tag);
        }
        let _ = s.store.save_decks();
    }
    ui.horizontal(|ui| {
        ui.add(TextEdit::singleline(new_tag).hint_text(tr("New tag")).desired_width(170.0));
        let tag = new_tag.trim().to_string();
        if ui.add_enabled(!tag.is_empty() && !s.settings.tags.contains(&tag), egui::Button::new(tr("Add").to_uppercase())).clicked() {
            s.settings.tags.push(tag);
            new_tag.clear();
        }
    });
}

/// Whether a deck passes the tag filter.
pub fn tags_match(d: &StoredDeck, set: &Settings) -> bool {
    let wanted: Vec<&String> = set.tag_filter.iter().filter(|t| *t != "All").collect();
    if wanted.is_empty() {
        return true;
    }
    if set.tag_filter_and { wanted.iter().all(|t| d.tags.contains(t)) } else { wanted.iter().any(|t| d.tags.contains(t)) }
}

/// Puts the deck picker's decks in the order chosen, as HDT does (favourites and class
/// first when asked, then the sorting, then the latest edited).
pub fn sort_decks(decks: &mut [&StoredDeck], s: &Shared, last_played: &HashMap<u64, &str>) {
    let mut games: HashMap<u64, (u32, u32, u32)> = HashMap::new();
    for g in &s.store.games {
        if let Some(id) = g.deck_id {
            let e = games.entry(id).or_default();
            e.0 += 1;
            match g.result {
                GameResult::Win => e.1 += 1,
                GameResult::Loss => e.2 += 1,
                _ => {}
            }
        }
    }
    let set = &s.settings;
    let edited = |d: &StoredDeck| if d.edited.is_empty() { d.created.clone() } else { d.edited.clone() };
    let played = |d: &StoredDeck| last_played.get(&d.id).copied().unwrap_or("").to_string();
    let rate = |d: &StoredDeck| {
        let (_, w, l) = games.get(&d.id).copied().unwrap_or_default();
        if w + l == 0 { -1.0 } else { w as f64 / (w + l) as f64 }
    };
    decks.sort_by(|a, b| {
        let fav = |d: &StoredDeck| set.favorites_first && d.tags.iter().any(|t| t == "Favorite");
        let mut o = fav(b).cmp(&fav(a));
        if set.sort_by_class {
            o = o.then_with(|| a.class.cmp(&b.class));
        }
        o = o.then_with(|| match set.deck_sort {
            DeckSort::LastPlayed => played(b).cmp(&played(a)).then_with(|| edited(b).cmp(&edited(a))),
            DeckSort::LastPlayedNewFirst => {
                let new = |d: &StoredDeck| played(d).is_empty();
                new(b).cmp(&new(a)).then_with(|| played(b).cmp(&played(a)))
            }
            DeckSort::LastEdited => edited(b).cmp(&edited(a)),
            DeckSort::MostPlayed => games.get(&b.id).map_or(0, |g| g.0).cmp(&games.get(&a.id).map_or(0, |g| g.0)),
            DeckSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            DeckSort::WinRate => rate(b).total_cmp(&rate(a)),
            DeckSort::Tag => a.tags.join(",").cmp(&b.tags.join(",")),
        });
        o.then_with(|| edited(b).cmp(&edited(a))).then_with(|| b.id.cmp(&a.id))
    });
}

// ---- version history ------------------------------------------------------------------

/// HDT's deck history: each version of the list, newest first, with what changed from
/// the one before; one can be made the current list again.
pub fn history(ui: &mut Ui, deck_id: u64, selected: &mut usize, s: &mut Shared, images: &Images) {
    let Some(deck) = s.store.deck(deck_id).cloned() else {
        ui.label(RichText::new(tr("Select a deck first.")).color(pal::muted()));
        return;
    };
    // Oldest first: each kept version, then the current list.
    let mut lists: Vec<(String, String)> = deck.versions.iter().map(|v| (v.code.clone(), trf("until {}", &[&v.until.get(..16).unwrap_or(&v.until)]))).collect();
    let edited = if deck.edited.is_empty() { tr("now").to_string() } else { trf("since {}", &[&deck.edited.get(..16).unwrap_or(&deck.edited)]) };
    lists.push((deck.code.clone(), edited));
    let decode = |code: &str| deckstring::decode(code).map(|c| c.cards).unwrap_or_default();
    let n = lists.len();
    *selected = (*selected).min(n - 1);
    ui.label(RichText::new(&deck.name).font(ui_semibold(16.0)));
    if n == 1 {
        ui.label(RichText::new(tr("This deck has one list so far: versions are kept each time it changes.")).color(pal::muted()));
    }
    let style = bar_style(&s.settings);
    let locale = s.settings.language.clone();
    let mut restore = None;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(300.0);
            ScrollArea::vertical().id_salt("versions").show(ui, |ui| {
                for i in (0..n).rev() {
                    let (code, when) = &lists[i];
                    let version = if i + 1 == n { tr("Current").to_string() } else { format!("v{}", i + 1) };
                    let changes = if i == 0 { String::new() } else { change_summary(&s.db, &decode(&lists[i - 1].0), &decode(code)) };
                    let on = *selected == i;
                    let (r, resp) = ui.allocate_exact_size(vec2(290.0, 44.0), Sense::click());
                    ui.painter().rect_filled(r, 0.0, if on { pal::accent() } else if resp.hovered() { pal::accent_soft() } else { pal::bg() });
                    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, pal::line()));
                    let fg = if on { Color32::WHITE } else { pal::text() };
                    ui.painter().text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, format!("{version}  ·  {when}"), FontId::proportional(13.0), fg);
                    ui.painter().text(r.left_top() + vec2(8.0, 25.0), Align2::LEFT_TOP, changes, FontId::proportional(11.0), if on { fg } else { pal::muted() });
                    if resp.clicked() {
                        *selected = i;
                    }
                }
            });
        });
        ui.add_space(10.0);
        ui.vertical(|ui| {
            let cards = decode(&lists[*selected].0);
            let older: HashMap<u32, u32> = if *selected == 0 { HashMap::new() } else { decode(&lists[*selected - 1].0).into_iter().collect() };
            ScrollArea::vertical().id_salt("version-cards").show(ui, |ui| {
                for row in rows_of(&s.db, &cards) {
                    ui.horizontal(|ui| {
                        bar(ui, images, &row, &style, &locale, true);
                        let dbf = s.db.get(&row.card_id).map_or(0, |c| c.dbf_id);
                        let before = older.get(&dbf).copied().unwrap_or(0);
                        if *selected > 0 && row.count != before {
                            let d = row.count as i64 - before as i64;
                            ui.label(RichText::new(format!("{d:+}")).color(if d > 0 { pal::good() } else { pal::error() }));
                        }
                    });
                }
                // What this version took out.
                if *selected > 0 {
                    let now: HashMap<u32, u32> = cards.iter().copied().collect();
                    for (dbf, n) in &older {
                        if !now.contains_key(dbf) {
                            if let Some(c) = s.db.by_dbf(*dbf) {
                                ui.horizontal(|ui| {
                                    bar(ui, images, &bar_row(c, *n, true), &style, &locale, true);
                                    ui.label(RichText::new(format!("-{n}")).color(pal::error()));
                                });
                            }
                        }
                    }
                }
            });
            if *selected + 1 < n && ui.button(tr("Use this list again").to_uppercase()).clicked() {
                restore = Some(lists[*selected].0.clone());
            }
        });
    });
    if let Some(code) = restore {
        let now = now_string();
        if let Some(d) = s.store.deck_mut(deck_id) {
            d.versions.push(DeckVersion { code: std::mem::replace(&mut d.code, code), until: now.clone() });
            d.edited = now;
        }
        let _ = s.store.save_decks();
        if s.deck.as_ref().and_then(|d| d.store_id) == Some(deck_id) {
            s.use_deck(deck_id);
        }
        *selected = usize::MAX;
    }
}

/// "+2 −1": the copies a version added and took out compared with the one before.
fn change_summary(db: &CardDb, before: &[(u32, u32)], after: &[(u32, u32)]) -> String {
    let b: HashMap<u32, u32> = before.iter().copied().collect();
    let a: HashMap<u32, u32> = after.iter().copied().collect();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    for dbf in b.keys().chain(a.keys()).collect::<HashSet<_>>() {
        let d = a.get(dbf).copied().unwrap_or(0) as i64 - b.get(dbf).copied().unwrap_or(0) as i64;
        let name = db.by_dbf(*dbf).map_or_else(|| dbf.to_string(), |c| c.name.clone());
        if d > 0 {
            added.push(format!("+{d} {name}"));
        } else if d < 0 {
            removed.push(format!("{d} {name}"));
        }
    }
    added.sort();
    removed.sort();
    let all: Vec<String> = added.into_iter().chain(removed).collect();
    if all.is_empty() { tr("no changes").to_string() } else { all.join(", ") }
}

// ---- deck screenshots ---------------------------------------------------------------------

/// HDT's deck screenshot: the deck drawn as the overlay draws it, saved as a picture or
/// copied.
#[derive(Default)]
pub struct Shot {
    status: Arc<Mutex<Option<(String, bool)>>>,
}

/// Where deck pictures are saved: Pictures\HS Tracker.
pub fn pictures_dir() -> std::path::PathBuf {
    std::env::var_os("USERPROFILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(crate::cards::data_dir)
        .join("Pictures")
        .join("HS Tracker")
}

pub fn screenshot(ui: &mut Ui, deck_id: u64, shot: &mut Shot, s: &mut Shared, images: &Images) {
    let Some(deck) = s.store.deck(deck_id).cloned() else {
        ui.label(RichText::new(tr("Select a deck first.")).color(pal::muted()));
        return;
    };
    let cards = deckstring::decode(&deck.code).map(|c| c.cards).unwrap_or_default();
    let rows = rows_of(&s.db, &cards);
    let style = bar_style(&s.settings);
    let mut action = None;
    ui.horizontal(|ui| {
        if ui.button(tr("Save as a picture").to_uppercase()).clicked() {
            action = Some(false);
        }
        if ui.button(tr("Copy to the clipboard").to_uppercase()).clicked() {
            action = Some(true);
        }
        if ui.button(tr("Open the pictures folder").to_uppercase()).clicked() {
            let dir = pictures_dir();
            let _ = std::fs::create_dir_all(&dir);
            crate::platform::open(&dir.display().to_string());
        }
        if let Some((msg, ok)) = shot.status.lock().unwrap().as_ref() {
            ui.label(RichText::new(msg).color(if *ok { pal::good() } else { pal::error() }));
        }
    });
    ui.add_space(8.0);
    // The picture: the name and class over the bars, in as many columns as it takes to
    // fit the window (only what's on screen can be captured).
    let pad = 8.0;
    let fits = ((ui.available_height() - 48.0 - 2.0 * pad) / BAR_PITCH).floor().max(4.0) as usize;
    let cols = rows.len().div_ceil(fits).max(1);
    let per = rows.len().div_ceil(cols).max(1);
    let size = vec2(cols as f32 * (BAR_W + pad) + pad, 48.0 + per as f32 * BAR_PITCH + pad);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(area, 0.0, PANEL_BG);
    p.text(area.left_top() + vec2(pad + 2.0, 8.0), Align2::LEFT_TOP, &deck.name, ui_semibold(18.0), Color32::WHITE);
    let count: u32 = cards.iter().map(|&(_, n)| n).sum();
    p.text(area.left_top() + vec2(pad + 2.0, 30.0), Align2::LEFT_TOP, format!("{} · {}", class_name(&deck.class), trf("{} cards", &[&count])), FontId::proportional(12.0), Color32::from_gray(170));
    for (i, row) in rows.iter().enumerate() {
        let (col, line) = (i / per, i % per);
        let r = Rect::from_min_size(area.left_top() + vec2(pad + col as f32 * (BAR_W + pad), 48.0 + line as f32 * BAR_PITCH), vec2(BAR_W, BAR_PITCH - 1.0));
        widgets::card_row(p, images, r, row, &style, false);
    }
    p.rect_stroke(area, 0.0, Stroke::new(1.0, pal::line()), StrokeKind::Outside);
    if let Some(copy) = action {
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let status = shot.status.clone();
        let file = pictures_dir().join(format!("{}.png", file_name(&deck.name)));
        ui.ctx().request_screenshot(move |image| {
            let part = image.region(&area, Some(ppp));
            let msg = if copy {
                ctx.copy_image(part);
                (tr("Copied to the clipboard.").to_string(), true)
            } else {
                match save_png(&part, &file) {
                    Ok(()) => (trf("Saved to {}", &[&file.display()]), true),
                    Err(e) => (e, false),
                }
            };
            *status.lock().unwrap() = Some(msg);
            ctx.request_repaint();
        });
    }
}

/// A deck name made safe for a file name.
fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let safe = safe.trim().trim_end_matches('.').to_string();
    if safe.is_empty() { "deck".into() } else { safe }
}

fn save_png(image: &egui::ColorImage, path: &std::path::Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let [w, h] = image.size;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    image::save_buffer(path, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8).map_err(|e| format!("couldn't save {}: {e}", path.display()))
}

// ---- importing from a web page ------------------------------------------------------------

/// FROM WEB: a deck page's address; its deck code is found in the page.
#[derive(Default)]
pub struct WebImport {
    pub url: String,
    job: Option<Arc<Mutex<Option<Result<(Option<String>, String), String>>>>>,
    /// The deck to update instead of adding a new one ("UPDATE (WEB)").
    pub update: Option<u64>,
    msg: Option<(String, bool)>,
}

impl WebImport {
    /// Starts fetching `url` (for the deck `update`, or a new deck).
    pub fn start(&mut self, ctx: &egui::Context, url: &str, update: Option<u64>) {
        self.url = url.to_string();
        self.update = update;
        self.msg = None;
        let job = Arc::new(Mutex::new(None));
        let (slot, url, ctx) = (job.clone(), url.trim().to_string(), ctx.clone());
        std::thread::spawn(move || {
            let result = fetch_deck(&url);
            *slot.lock().unwrap() = Some(result);
            ctx.request_repaint();
        });
        self.job = Some(job);
    }
}

static DECK_CODE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"AA[A-Za-z0-9+/]{12,}={0,2}").unwrap());
static TITLE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"(?is)<meta[^>]+property=["']og:title["'][^>]+content=["']([^"']+)["']|<title[^>]*>([^<]+)</title>"#).unwrap()
});

/// The deck on a web page: the first deck code in it that reads as a whole deck (or
/// any deck code), and the page's title as its name.
pub fn deck_from_page(html: &str) -> Option<(Option<String>, String)> {
    let text = html.replace("%2B", "+").replace("%2b", "+").replace("%2F", "/").replace("%2f", "/").replace("%3D", "=").replace("%3d", "=");
    let codes: Vec<(String, u32)> = DECK_CODE
        .find_iter(&text)
        .filter_map(|m| deckstring::decode(m.as_str()).ok().map(|d| (m.as_str().to_string(), d.total_cards())))
        .filter(|(_, n)| *n > 0)
        .collect();
    let code = codes.iter().find(|(_, n)| *n >= 30).or(codes.first())?.0.clone();
    let name = TITLE.captures(html).and_then(|c| c.get(1).or(c.get(2))).map(|m| split_title(&unescape(m.as_str().trim())));
    Some((name.filter(|n| !n.is_empty()), code))
}

/// A page title without the site's part: "Big Spell Mage - Decks - Site" -> "Big Spell Mage".
fn split_title(t: &str) -> String {
    let mut cut = t.len();
    for sep in [" - ", " | ", " – "] {
        if let Some(i) = t.find(sep) {
            cut = cut.min(i);
        }
    }
    t[..cut].trim().to_string()
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&#39;", "'").replace("&#x27;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ")
}

fn fetch_deck(url: &str) -> Result<(Option<String>, String), String> {
    // A deck code pasted in place of an address.
    if let Ok((name, code, _)) = deckstring::parse_pasted(url) {
        return Ok((name, code));
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(tr("That isn't a web address.").into());
    }
    let page = crate::cards::http_get(url).map_err(|e| trf("Couldn't open the page: {}", &[&e]))?;
    let html = String::from_utf8_lossy(&page);
    deck_from_page(&html).ok_or_else(|| tr("No deck code was found on that page.").into())
}

/// The FROM WEB flyout. Returns the deck's id once it's added or updated.
pub fn web_import(ui: &mut Ui, w: &mut WebImport, s: &mut Shared) -> Option<u64> {
    ui.label(tr("The address of a page with a deck on it (most deck sites show its deck code):"));
    let busy = w.job.is_some();
    ui.horizontal(|ui| {
        ui.add(TextEdit::singleline(&mut w.url).hint_text("https://…").desired_width(460.0));
        if ui.add_enabled(!busy && !w.url.trim().is_empty(), egui::Button::new(tr("Import").to_uppercase())).clicked() {
            let url = w.url.clone();
            let update = w.update;
            w.start(ui.ctx(), &url, update);
        }
        if busy {
            ui.spinner();
        }
    });
    let mut done = None;
    let finished = w.job.as_ref().and_then(|j| j.lock().unwrap().take());
    if let Some(result) = finished {
        w.job = None;
        match result {
            Ok((name, code)) => match deckstring::decode(&code) {
                Ok(deck) => {
                    let id = match w.update.filter(|id| s.store.deck(*id).is_some()) {
                        Some(id) => {
                            let now = now_string();
                            if let Some(d) = s.store.deck_mut(id) {
                                if d.code != code {
                                    d.versions.push(DeckVersion { code: std::mem::replace(&mut d.code, code), until: now.clone() });
                                    d.edited = now;
                                }
                            }
                            let _ = s.store.save_decks();
                            id
                        }
                        None => s.import_deck(name.unwrap_or_else(|| tr("Imported deck").into()), code, &deck, None, "web"),
                    };
                    if let Some(d) = s.store.deck_mut(id) {
                        d.url = w.url.trim().to_string();
                    }
                    let _ = s.store.save_decks();
                    if s.deck.as_ref().and_then(|d| d.store_id) == Some(id) {
                        s.use_deck(id);
                    }
                    w.msg = Some((tr("Imported.").into(), true));
                    done = Some(id);
                }
                Err(e) => w.msg = Some((e, false)),
            },
            Err(e) => w.msg = Some((e, false)),
        }
    }
    if let Some((msg, ok)) = &w.msg {
        ui.label(RichText::new(msg).color(if *ok { pal::good() } else { pal::error() }));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_deck_on_a_page() {
        let code = "AAECAR8GxwPJBLsFmQfZB/oKDMQB3gPLBIkGngbRBu8GgQeVCdAKrRDuEAA=";
        let html = format!(
            r#"<html><head><meta property="og:title" content="Face Hunter &amp; Friends - Decks - Some Site"><title>x</title></head>
               <body><a href="copy?code={}">Copy</a> AAECAZICAA== </body></html>"#,
            code.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D")
        );
        let (name, found) = deck_from_page(&html).unwrap();
        assert_eq!(found, code);
        assert_eq!(name.as_deref(), Some("Face Hunter & Friends"));
        assert!(deck_from_page("<title>Nothing here</title>").is_none());
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("Big: Spell/Mage?"), "Big_ Spell_Mage_");
        assert_eq!(file_name(" .. "), "deck");
    }
}
