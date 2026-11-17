//! The overlay: two borderless, transparent, always-on-top windows.
//! Your deck on the right, the opponent on the left. Drag them by the header.

use crate::deckstring;
use crate::tiles::Tiles;
use crate::tracker::{self, ActiveDeck, PanelView, Row};
use crate::watcher::{self, DbState, Options, Shared, SharedState};
use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke,
    TextEdit, Ui, UiBuilder, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const PANEL_W: f32 = 236.0;
const MARGIN: f32 = 8.0;
const ROW_H: f32 = 26.0;
const HEADER_H: f32 = 40.0;

/// Opaque: anything showing through hurts readability over a busy game board.
const PANEL_BG: Color32 = Color32::from_rgb(13, 15, 20);
const ROW_BG: Color32 = Color32::from_rgb(30, 33, 42);
const GEM: Color32 = Color32::from_rgb(28, 86, 172);
const GOLD: Color32 = Color32::from_rgb(255, 196, 64);
const MUTED: Color32 = Color32::from_gray(150);
const WARN: Color32 = Color32::from_rgb(255, 196, 92);
const ERROR: Color32 = Color32::from_rgb(255, 120, 110);

pub fn run(opts: Options, deck_code: Option<String>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("HS Tracker")
            .with_inner_size([PANEL_W, 160.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "hs-tracker",
        options,
        Box::new(move |cc| Ok(Box::new(TrackerApp::new(cc, opts, deck_code)))),
    )
}

struct TrackerApp {
    shared: SharedState,
    tiles: Arc<Tiles>,
    settings_open: bool,
    import_open: bool,
    import_text: String,
    import_error: Option<String>,
    show_opponent: bool,
    /// Windows get a default spot on first run; after that eframe/our storage remembers them.
    placed: bool,
    /// Where the opponent window opens. Fixed after startup so egui doesn't keep moving it.
    opp_start: Option<Pos2>,
    opp_now: Option<Pos2>,
}

impl TrackerApp {
    fn new(cc: &eframe::CreationContext<'_>, opts: Options, deck_code: Option<String>) -> Self {
        cc.egui_ctx.add_font_provider(Arc::new(WindowsFallbackFonts::default()));
        cc.egui_ctx.set_theme(egui::Theme::Dark);

        let get = |key: &str| cc.storage.and_then(|s| s.get_string(key));
        let mut shared = Shared::new();
        // A deck given on the command line replaces the remembered one.
        match deck_code.as_deref().map(deckstring::parse_pasted) {
            Some(Ok((name, code, deck))) => {
                let name = name.unwrap_or_else(|| "My deck".into());
                shared.set_deck(Some(ActiveDeck { name, code, deck }));
            }
            Some(Err(e)) => shared.notes.push(format!("--deck: {e}")),
            None => shared.deck = watcher::saved_deck(),
        }
        let shared = Arc::new(Mutex::new(shared));

        let ctx = cc.egui_ctx.clone();
        let repaint = move || ctx.request_repaint();
        watcher::load_cards(shared.clone(), false, repaint.clone());
        watcher::spawn(shared.clone(), opts, repaint);

        let opp_start = get("opp_pos").and_then(|s| {
            let (x, y) = s.split_once(',')?;
            Some(pos2(x.parse().ok()?, y.parse().ok()?))
        });
        TrackerApp {
            shared,
            tiles: Tiles::new(&cc.egui_ctx),
            settings_open: false,
            import_open: false,
            import_text: String::new(),
            import_error: None,
            show_opponent: get("show_opponent").is_none_or(|v| v == "true"),
            placed: get("placed").is_some(),
            opp_start,
            opp_now: None,
        }
    }

    fn place_windows_once(&mut self, ctx: &egui::Context) {
        if self.placed {
            return;
        }
        let Some(screen) = ctx.input(|i| i.viewport().monitor_size) else { return };
        self.placed = true;
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(screen.x - PANEL_W - 24.0, 90.0)));
        self.opp_start.get_or_insert(pos2(24.0, 90.0));
    }

    fn player_panel(&mut self, ui: &mut Ui, view: &PanelView, status: &[(String, Color32)]) {
        let header = header(ui, &view.title, &view.subtitle, 24.0);
        // Drawn over the header by hand: `ui.put` would move the layout cursor back up.
        let gear = Rect::from_min_size(pos2(header.right() - 22.0, header.top()), vec2(22.0, 22.0));
        let gear_resp = ui.interact(gear, ui.scope_id().with("settings"), Sense::click());
        let color = if gear_resp.hovered() || self.settings_open { Color32::WHITE } else { MUTED };
        ui.painter().text(gear.center(), Align2::CENTER_CENTER, "⚙", FontId::proportional(16.0), color);
        if gear_resp.clicked() {
            self.settings_open = !self.settings_open;
        }
        if self.settings_open {
            self.settings(ui);
        }
        if self.import_open {
            self.import_box(ui);
        }
        card_list(ui, &self.tiles, view);
        for (text, color) in status {
            ui.label(RichText::new(text).small().color(*color));
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Import deck code").clicked() {
                self.import_open = true;
                self.import_error = None;
            }
            if ui.button("Clear deck").clicked() {
                self.shared.lock().unwrap().set_deck(None);
            }
            ui.checkbox(&mut self.show_opponent, "Opponent panel");
            if ui.button("Refresh card data").clicked() {
                let ctx = ui.ctx().clone();
                watcher::load_cards(self.shared.clone(), true, move || ctx.request_repaint());
            }
            if ui.button("Quit").clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        });
        ui.separator();
    }

    fn import_box(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Paste a deck code (in Hearthstone: Copy Deck Code).").small());
        ui.add(
            TextEdit::multiline(&mut self.import_text)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text("AAECA…"),
        );
        ui.horizontal(|ui| {
            if ui.button("Use this deck").clicked() {
                match deckstring::parse_pasted(&self.import_text) {
                    Ok((name, code, deck)) => {
                        let name = name.unwrap_or_else(|| "My deck".into());
                        self.shared.lock().unwrap().set_deck(Some(ActiveDeck { name, code, deck }));
                        self.import_text.clear();
                        self.import_open = false;
                        self.settings_open = false;
                    }
                    Err(e) => self.import_error = Some(e),
                }
            }
            if ui.button("Cancel").clicked() {
                self.import_open = false;
            }
        });
        if let Some(e) = &self.import_error {
            ui.label(RichText::new(e).small().color(ERROR));
        }
    }
}

impl eframe::App for TrackerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.place_windows_once(&ctx);

        let (player, opponent, status) = {
            let s = self.shared.lock().unwrap();
            (
                tracker::player_view(&s.game, &s.db, s.deck.as_ref()),
                tracker::opponent_view(&s.game, &s.db),
                status_lines(&s),
            )
        };

        let height = panel(ui, |ui| self.player_panel(ui, &player, &status));
        fit_window(&ctx, height);

        if self.show_opponent {
            let mut builder = ViewportBuilder::default()
                .with_title("HS Tracker: Opponent")
                .with_inner_size([PANEL_W, 120.0])
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_resizable(false)
                .with_taskbar(false);
            if let Some(pos) = self.opp_start {
                builder = builder.with_position(pos);
            }
            let tiles = self.tiles.clone();
            ctx.show_viewport_immediate(ViewportId::from_hash_of("opponent"), builder, |ui, _| {
                let ctx = ui.ctx().clone();
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.show_opponent = false;
                }
                let height = panel(ui, |ui| {
                    header(ui, &opponent.title, &opponent.subtitle, 0.0);
                    card_list(ui, &tiles, &opponent);
                });
                fit_window(&ctx, height);
                if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                    self.opp_now = Some(r.min);
                }
            });
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Window layout only; the deck is saved by `Shared::set_deck` as soon as it changes.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("show_opponent", self.show_opponent.to_string());
        if self.placed {
            storage.set_string("placed", "true".into());
        }
        if let Some(p) = self.opp_now.or(self.opp_start) {
            storage.set_string("opp_pos", format!("{},{}", p.x, p.y));
        }
    }
}

fn status_lines(s: &Shared) -> Vec<(String, Color32)> {
    let mut out = Vec::new();
    match &s.db_state {
        DbState::Loading => out.push(("Loading card data…".to_string(), MUTED)),
        DbState::Failed(e) => out.push((e.clone(), ERROR)),
        DbState::Ready => {}
    }
    if s.searched_for_logs && s.log_file.is_none() {
        out.push((
            "Can't find Hearthstone. Start the tracker with --hs-dir \"<install folder>\".".into(),
            ERROR,
        ));
    } else if s.log_file.is_some() && !s.game.active {
        out.push(("Waiting for a game…".into(), MUTED));
    }
    for note in &s.notes {
        out.push((note.clone(), WARN));
    }
    out
}

/// Lays a panel out at the window's top-left with unlimited height, and returns how tall
/// it came out, so the window can be shrunk to fit and doesn't block clicks below it.
fn panel(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> f32 {
    let area = Rect::from_min_size(ui.max_rect().min, vec2(PANEL_W, 10_000.0));
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
        egui::Frame::NONE
            .fill(PANEL_BG)
            .corner_radius(8)
            .stroke(Stroke::new(1.0, Color32::from_white_alpha(20)))
            .inner_margin(MARGIN)
            .show(ui, |ui| {
                ui.set_width(PANEL_W - 2.0 * MARGIN - 2.0);
                ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                add(ui);
            })
            .response
            .rect
            .height()
    })
    .inner
}

fn fit_window(ctx: &egui::Context, height: f32) {
    let want = vec2(PANEL_W, height.ceil().max(40.0));
    let have = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
    if have.is_none_or(|h| (h - want).abs().max_elem() > 0.5) {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
    }
}

/// Title and subtitle. Doubles as the handle for dragging the window.
/// `reserve_right` keeps the text clear of a button drawn over the header's right end.
fn header(ui: &mut Ui, title: &str, subtitle: &str, reserve_right: f32) -> Rect {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::click_and_drag());
    let title_clip = Rect::from_min_max(rect.min, pos2(rect.right() - reserve_right, rect.bottom()));
    let p = ui.painter_at(title_clip);
    p.text(rect.left_top() + vec2(2.0, 2.0), Align2::LEFT_TOP, title, FontId::proportional(16.0), Color32::WHITE);
    p.text(rect.left_top() + vec2(2.0, 23.0), Align2::LEFT_TOP, subtitle, FontId::proportional(12.0), MUTED);
    if resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    rect
}

fn card_list(ui: &mut Ui, tiles: &Tiles, view: &PanelView) {
    let screen_h = ui.ctx().input(|i| i.viewport().monitor_size).map_or(900.0, |s| s.y);
    egui::ScrollArea::vertical()
        .max_height((screen_h * 0.8).max(200.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for row in &view.rows {
                card_row(ui, tiles, row);
            }
            if !view.created_rows.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new("Created").small().color(MUTED));
                for row in &view.created_rows {
                    card_row(ui, tiles, row);
                }
            }
        });
    if let Some(w) = &view.warning {
        ui.label(RichText::new(w).small().color(WARN));
    }
}

/// One card bar: cost gem, name, tile art fading in from the right, copy count.
fn card_row(ui: &mut Ui, tiles: &Tiles, row: &Row) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, ROW_BG);

    // Tiles are 256x59; drawn on the right and faded into the bar.
    if !row.card_id.is_empty() {
        let art_w = ROW_H * 256.0 / 59.0;
        let art = Rect::from_min_max(pos2(rect.right() - art_w, rect.top()), rect.max);
        if let Some(texture) = tiles.get(&row.card_id) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(texture, art, uv, Color32::WHITE);
        }
        let fade = Rect::from_min_max(art.min, pos2(art.left() + art_w * 0.65, art.bottom()));
        horizontal_gradient(&p, fade, ROW_BG, Color32::TRANSPARENT);
    }

    let gem = Rect::from_min_size(rect.min, vec2(ROW_H, ROW_H)).shrink(2.0);
    p.rect_filled(gem, 4.0, GEM);
    p.rect_stroke(gem, 4.0, Stroke::new(1.0, Color32::from_white_alpha(60)), egui::StrokeKind::Inside);
    let cost = if row.unknown { "?".to_string() } else { row.cost.to_string() };
    outlined_text(&p, gem.center(), Align2::CENTER_CENTER, &cost, 14.0, Color32::WHITE);

    let show_count = row.count > 1 || row.legendary;
    let right_edge = if show_count { rect.right() - 24.0 } else { rect.right() - 4.0 };
    let name_clip = Rect::from_min_max(pos2(gem.right() + 4.0, rect.top()), pos2(right_edge, rect.bottom()));
    let name_painter = ui.painter_at(name_clip);
    outlined_text(&name_painter, pos2(name_clip.left() + 2.0, rect.center().y), Align2::LEFT_CENTER, &row.name, 13.0, Color32::WHITE);

    if show_count {
        let count_box = Rect::from_min_size(pos2(rect.right() - 21.0, rect.top() + 3.0), vec2(18.0, ROW_H - 6.0));
        p.rect_filled(count_box, 3.0, Color32::from_black_alpha(210));
        let (label, color) = if row.count > 1 { (row.count.to_string(), GOLD) } else { ("★".to_string(), GOLD) };
        p.text(count_box.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), color);
    }

    if resp.hovered() {
        if let Some(chance) = row.draw_chance {
            let text = format!("{:.0}%", chance * 100.0);
            let pill = Rect::from_min_size(pos2(right_edge - 40.0, rect.top() + 4.0), vec2(38.0, ROW_H - 8.0));
            p.rect_filled(pill, 3.0, Color32::from_black_alpha(220));
            p.text(pill.center(), Align2::CENTER_CENTER, text, FontId::proportional(12.0), Color32::WHITE);
        }
    }

    if row.dimmed {
        p.rect_filled(rect, 3.0, Color32::from_black_alpha(165));
    }
}

fn outlined_text(p: &Painter, pos: Pos2, anchor: Align2, text: &str, size: f32, color: Color32) {
    let font = FontId::proportional(size);
    for offset in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0)] {
        p.text(pos + offset, anchor, text, font.clone(), Color32::from_black_alpha(200));
    }
    p.text(pos, anchor, text, font, color);
}

/// egui's built-in fonts cover Latin, Greek and Cyrillic, but not the symbols the UI uses
/// (★ ⚙) or the Chinese, Japanese, Korean and Thai that opponent names often need.
/// Load a Windows font the first time such a character shows up (the CJK ones are
/// 10-20 MB each, so not up front).
#[derive(Default)]
struct WindowsFallbackFonts {
    loaded: Mutex<HashSet<(&'static str, String)>>,
}

impl egui::FontProvider for WindowsFallbackFonts {
    fn font_for(&self, request: &egui::FallbackRequest<'_>) -> Option<egui::FontInsert> {
        let c = u32::from(request.cluster.chars().next()?);
        let file = match c {
            0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => "malgun.ttf",
            0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF => "msyh.ttc",
            0x0E00..=0x0E7F => "LeelawUI.ttf",
            0x2190..=0x2BFF => "seguisym.ttf",
            _ => "segoeui.ttf",
        };
        // Once a font is in a family's chain, asking again means it lacks the glyph.
        let key = (file, format!("{:?}", request.family));
        if !self.loaded.lock().ok()?.insert(key) {
            return None;
        }
        let fonts = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("Fonts");
        let bytes = std::fs::read(fonts.join(file)).ok()?;
        Some(egui::FontInsert {
            name: file.to_string(),
            data: egui::FontData::from_owned(bytes),
            families: vec![egui::InsertFontFamily {
                family: request.family.clone(),
                priority: egui::FontPriority::Lowest,
            }],
        })
    }
}

fn horizontal_gradient(p: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}
