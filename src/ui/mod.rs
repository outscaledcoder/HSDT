//! The app's windows. The root window is the overlay: transparent, click-through and
//! always on top, laid exactly over Hearthstone's game area (and shrunk to a pixel
//! when there's nothing to show). The main window and the note prompt are separate
//! windows next to it.

mod i18n;
mod images;
mod main_window;
mod overlay;
mod widgets;

use i18n::tr;
use crate::deckstring;
use crate::platform::{self, HsWindow};
use crate::settings::Settings;
use crate::store::Store;
use crate::tracker::{self, ViewOptions};
use crate::watcher::{self, Options, Shared, SharedState};
use eframe::egui::{self, Pos2, TextEdit, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2};
use images::Images;
use main_window::{MainState, Request};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The overlay window's title, which `platform` finds it by.
const OVERLAY_TITLE: &str = "HS Tracker overlay";

pub fn run(opts: Options, deck_code: Option<String>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(OVERLAY_TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_resizable(false)
            .with_position([0.0, 0.0])
            .with_inner_size([1.0, 1.0]),
        // The overlay follows Hearthstone; there's nothing about it to remember.
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "hs-tracker",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, opts, deck_code)))),
    )
}

struct Hotkeys {
    thread: u32,
    presses: Receiver<usize>,
}

struct App {
    shared: SharedState,
    images: Arc<Images>,
    hs: Option<HsWindow>,
    hs_checked: Option<Instant>,
    hs_seen: bool,
    /// Position and size last given to the overlay window, in points.
    placed: Option<(Pos2, Vec2)>,
    passthrough: bool,
    editing: bool,
    show_main: bool,
    main: MainState,
    hotkeys: Option<Hotkeys>,
    note: String,
    saved: Settings,
    battery: Option<(u8, bool)>,
    battery_checked: Option<Instant>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, opts: Options, deck_code: Option<String>) -> Self {
        cc.egui_ctx.add_font_provider(Arc::new(WindowsFallbackFonts::default()));
        widgets::load_card_font(&cc.egui_ctx);
        widgets::load_ui_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::Theme::Dark);

        let mut settings = Settings::load();
        // Once: take HDT's overlay settings, so the lists start out as they are in HDT.
        if settings.hdt_overlay_version < crate::hdt_import::OVERLAY_SETTINGS_VERSION && crate::hdt_import::copy_overlay_settings(&mut settings) {
            settings.hdt_overlay_version = crate::hdt_import::OVERLAY_SETTINGS_VERSION;
            let _ = settings.save();
        }
        let mut shared = Shared::new(settings.clone(), Store::load());
        restore_deck(&mut shared, deck_code);
        let shared = Arc::new(Mutex::new(shared));

        let ctx = cc.egui_ctx.clone();
        let repaint = move || ctx.request_repaint();
        watcher::load_cards(shared.clone(), false, repaint.clone());
        if settings.check_updates {
            let ctx = cc.egui_ctx.clone();
            crate::update::check(&settings.update_repo, move || ctx.request_repaint());
        }
        watcher::spawn(shared.clone(), opts, repaint);

        let mut app = App {
            shared,
            images: Images::new(&cc.egui_ctx),
            hs: None,
            hs_checked: None,
            hs_seen: false,
            placed: None,
            passthrough: true,
            editing: false,
            show_main: true,
            main: MainState::default(),
            hotkeys: None,
            note: String::new(),
            saved: settings,
            battery: None,
            battery_checked: None,
        };
        app.register_hotkeys(&cc.egui_ctx);
        app
    }

    fn register_hotkeys(&mut self, ctx: &egui::Context) {
        if let Some(old) = self.hotkeys.take() {
            platform::stop_hotkeys(old.thread);
        }
        let keys = self.shared.lock().unwrap().settings.hotkeys.clone();
        let names = [keys.toggle_overlay, keys.edit_overlay, keys.show_window];
        let mut parsed = Vec::new();
        let mut problems = Vec::new();
        for name in &names {
            match platform::parse_hotkey(name) {
                Some(k) => parsed.push(k),
                None => {
                    problems.push(i18n::trf("\"{}\" isn't a hotkey (try e.g. Ctrl+Shift+O)", &[&name]));
                    parsed.push((0, 0));
                }
            }
        }
        let (tx, presses) = mpsc::channel();
        let repaint = ctx.clone();
        let (thread, failed) = platform::spawn_hotkeys(parsed, move |i| {
            let _ = tx.send(i);
            repaint.request_repaint();
        });
        for i in failed {
            if platform::parse_hotkey(&names[i]).is_some() {
                problems.push(i18n::trf("{} is taken by another program", &[&names[i]]));
            }
        }
        self.main.hotkey_msg = Some(if problems.is_empty() { tr("Hotkeys are active.").into() } else { problems.join("; ") });
        self.hotkeys = Some(Hotkeys { thread, presses });
    }

    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        let presses: Vec<usize> = self.hotkeys.as_ref().map(|h| h.presses.try_iter().collect()).unwrap_or_default();
        for i in presses {
            match i {
                0 => {
                    let mut s = self.shared.lock().unwrap();
                    s.settings.overlay = !s.settings.overlay;
                }
                1 => self.editing = !self.editing,
                _ => {
                    self.show_main = true;
                    let id = ViewportId::from_hash_of("main");
                    ctx.send_viewport_cmd_to(id, ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
                }
            }
        }
    }

    fn check_hearthstone(&mut self, ctx: &egui::Context) {
        if self.hs_checked.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
            return;
        }
        self.hs_checked = Some(Instant::now());
        self.hs = platform::find_hearthstone();
        if self.hs.is_some() {
            self.hs_seen = true;
        } else if self.hs_seen {
            self.hs_seen = false;
            if self.shared.lock().unwrap().settings.close_with_hearthstone {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        }
        if self.battery_checked.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            self.battery_checked = Some(Instant::now());
            self.battery = platform::battery();
        }
    }

    /// Lays the overlay window over Hearthstone, or shrinks it away.
    fn place_overlay(&mut self, ctx: &egui::Context, visible: bool) {
        let ppp = ctx.pixels_per_point();
        let target = match self.hs.filter(|_| visible) {
            Some(hs) => (pos2(hs.x as f32, hs.y as f32) / ppp, vec2(hs.width as f32, hs.height as f32) / ppp),
            None => (pos2(0.0, 0.0), vec2(1.0, 1.0)),
        };
        let moved = self.placed.is_none_or(|(p, s)| (p - target.0).length() > 0.5 || (s - target.1).length() > 0.5);
        if moved {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(target.0));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(target.1));
            self.placed = Some(target);
        }
        let passthrough = !(self.editing && visible);
        if passthrough != self.passthrough {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(passthrough));
            self.passthrough = passthrough;
        }
        platform::keep_layered_window_live(OVERLAY_TITLE);
    }

    /// The cursor in overlay coordinates.
    fn cursor(&self, ctx: &egui::Context) -> Option<Pos2> {
        if self.editing {
            return ctx.pointer_hover_pos();
        }
        let hs = self.hs?;
        let (x, y) = platform::cursor_pos()?;
        let ppp = ctx.pixels_per_point();
        Some(pos2((x - hs.x) as f32 / ppp, (y - hs.y) as f32 / ppp))
    }

    fn handle_requests(&mut self, ctx: &egui::Context) {
        for request in std::mem::take(&mut self.main.requests) {
            match request {
                Request::ToggleEdit => self.editing = !self.editing,
                Request::ReloadCards => {
                    let repaint = ctx.clone();
                    let _ = self.shared.lock().unwrap().settings.save();
                    watcher::load_cards(self.shared.clone(), true, move || repaint.request_repaint());
                }
                Request::ApplyHotkeys => {
                    let _ = self.shared.lock().unwrap().settings.save();
                    self.register_hotkeys(ctx);
                }
            }
        }
    }

    fn main_window(&mut self, ctx: &egui::Context) {
        if !self.show_main {
            return;
        }
        // HDT's window draws its own title bar (MahApps), and so does this one.
        let builder = ViewportBuilder::default()
            .with_title("HS Tracker")
            .with_decorations(false)
            .with_inner_size([1200.0, 700.0])
            .with_min_inner_size([1100.0, 600.0]);
        let shared = self.shared.clone();
        let env = main_window::Env {
            images: &self.images,
            editing: self.editing,
            hearthstone_running: self.hs.is_some(),
        };
        let main = &mut self.main;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("main"), builder, |ui, _| {
            // Closing the main window closes the app (the overlay goes with it).
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                ui.ctx().send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
            let mut s = shared.lock().unwrap();
            main_window::show(ui, main, &mut s, &env);
        });
    }

    /// Asks for a note on the game that just ended.
    fn note_window(&mut self, ctx: &egui::Context) {
        let Some(game_id) = self.shared.lock().unwrap().note_prompt else { return };
        let builder = ViewportBuilder::default()
            .with_title(tr("Note for this game"))
            .with_inner_size([380.0, 170.0])
            .with_always_on_top()
            .with_resizable(false);
        let shared = self.shared.clone();
        let note = &mut self.note;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("note"), builder, |ui, _| {
            let mut done = ui.ctx().input(|i| i.viewport().close_requested());
            egui::CentralPanel::default().show(ui, |ui| {
                ui.label(tr("Anything to remember about that game?"));
                ui.add(TextEdit::multiline(note).desired_rows(3).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    if ui.button(tr("Save")).clicked() {
                        let mut s = shared.lock().unwrap();
                        if let Some(g) = s.store.game_mut(game_id) {
                            g.note = note.trim().to_string();
                        }
                        let _ = s.store.save_games();
                        done = true;
                    }
                    if ui.button(tr("Skip")).clicked() {
                        done = true;
                    }
                });
            });
            if done {
                shared.lock().unwrap().note_prompt = None;
                note.clear();
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        {
            let s = self.shared.lock().unwrap();
            let lang = if s.settings.window_language.is_empty() { &s.settings.language } else { &s.settings.window_language };
            i18n::set_language(lang);
        }
        self.handle_hotkeys(&ctx);
        self.check_hearthstone(&ctx);
        self.handle_requests(&ctx);

        // Work out what to draw while holding the lock briefly.
        let now = platform::local_time().seconds;
        let (view, mut settings, db, scene, toast, record, spectating) = {
            let mut s = self.shared.lock().unwrap();
            let opts = ViewOptions {
                remove_drawn: s.settings.remove_drawn_cards,
                opponent_created: s.settings.opponent_created,
                opponent_known_in_deck: s.settings.opponent_known_in_deck,
                deck_positions: s.settings.deck_positions,
                sideboards: s.settings.sideboards,
            };
            // Back in the menus after a game: show the deck fresh, not the last game.
            let left_game = s.game.complete && !s.scene.is_empty() && s.scene != "GAMEPLAY";
            let fresh = crate::game::Game::default();
            let game = if left_game { &fresh } else { &s.game };
            let view = tracker::overlay(game, &s.db, s.deck.as_ref(), s.usable_opponent_deck(), opts, Some(now));
            s.toasts.retain(|t| t.at.elapsed() < Duration::from_secs(6));
            let toast = s.toasts.last().map(|t| (t.text.clone(), t.good, t.at.elapsed().as_secs_f32()));
            let record = s.deck.as_ref().and_then(|d| d.store_id).map(|id| s.store.deck_record(id));
            (view, s.settings.clone(), s.db.clone(), s.scene.clone(), toast, record, s.game.spectating)
        };

        let visible = settings.overlay
            && self.hs.is_some_and(|hs| {
                !hs.minimized
                    && (self.editing || !settings.hide_in_background || hs.foreground)
                    && (self.editing || !settings.hide_in_menus || view.in_game || scene == "GAMEPLAY")
                    && (self.editing || !settings.hide_in_spectator || !spectating)
            });
        self.place_overlay(&ctx, visible);

        if visible {
            let frame = overlay::Frame {
                view: &view,
                db: &db,
                locale: &settings.language.clone(),
                toast: toast.as_ref().map(|(t, g, a)| (t.as_str(), *g, *a)),
                battery: self.battery,
                edit: self.editing,
                cursor: self.cursor(&ctx),
                record,
            };
            overlay::draw(ui, &mut settings, &self.images, &frame);
            if self.editing {
                // Keep the positions the user dragged things to.
                let mut s = self.shared.lock().unwrap();
                let t = &mut s.settings;
                t.player_deck = settings.player_deck;
                t.opponent_deck = settings.opponent_deck;
                t.secrets = settings.secrets;
                t.timers = settings.timers;
                t.player_counters = settings.player_counters;
                t.opponent_counters = settings.opponent_counters;
                t.battlegrounds = settings.battlegrounds;
                t.battery = settings.battery;
            }
        }

        self.main_window(&ctx);
        self.note_window(&ctx);

        // Save settings when they change (at most every second while dragging).
        let current = self.shared.lock().unwrap().settings.clone();
        if current != self.saved && !ctx.input(|i| i.pointer.any_down()) {
            if let Err(e) = current.save() {
                self.shared.lock().unwrap().notes.push(e);
            }
            self.saved = current;
        }

        // Timers, hover and Hearthstone's window need a steady refresh in game.
        let busy = visible && (view.in_game || self.editing);
        ctx.request_repaint_after(Duration::from_millis(if busy { 100 } else { 400 }));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(h) = self.hotkeys.take() {
            platform::stop_hotkeys(h.thread);
        }
        let _ = self.shared.lock().unwrap().settings.save();
    }
}

/// Picks the deck to track at startup: one from the command line, else the one
/// tracked last time (or from the deck.txt older versions kept).
fn restore_deck(s: &mut Shared, deck_code: Option<String>) {
    let pasted = deck_code.or_else(|| {
        let legacy = crate::cards::data_dir().join("deck.txt");
        let text = std::fs::read_to_string(&legacy).ok()?;
        let _ = std::fs::remove_file(legacy);
        Some(text)
    });
    if let Some(text) = pasted {
        match deckstring::parse_pasted(&text) {
            Ok((name, code, deck)) => {
                let id = s.import_deck(name.unwrap_or_else(|| tr("My deck").into()), code, &deck, None, "pasted");
                s.use_deck(id);
                return;
            }
            Err(e) => s.notes.push(i18n::trf("Couldn't read that deck code: {}", &[&e])),
        }
    }
    if let Some(id) = s.settings.active_deck {
        s.use_deck(id);
    }
}

/// egui's built-in fonts cover Latin, Greek and Cyrillic, but not the symbols the UI
/// uses (★ ⚙ ⚔ 🔋) or the Chinese, Japanese, Korean and Thai that opponent names and
/// translated card names need. Load a Windows font the first time such a character
/// shows up (the CJK ones are 10-20 MB each, so not up front).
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
            0x1F000..=0x1FAFF => "seguiemj.ttf",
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
            families: vec![egui::InsertFontFamily { family: request.family.clone(), priority: egui::FontPriority::Lowest }],
        })
    }
}
