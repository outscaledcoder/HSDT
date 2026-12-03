//! The app's windows. The root window is the overlay: transparent, click-through and
//! always on top, laid exactly over Hearthstone's game area (and shrunk to a pixel
//! when there's nothing to show). The main window and the note prompt are separate
//! windows next to it.

mod decks;
pub(crate) mod i18n;
mod images;
mod main_window;
mod overlay;
mod palette;
mod widgets;

use i18n::tr;
use crate::deckstring;
use crate::platform::{self, HsWindow, TrayEvent};
use crate::settings::{HotkeyAction, Settings};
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
    /// The tray icon's thread, and what its menu asks for.
    tray: u32,
    tray_events: Receiver<TrayEvent>,
    /// What each registered hotkey does, in order.
    hotkey_actions: Vec<HotkeyAction>,
    /// The deck "no deck mode" (the hotkey) left, to go back to.
    last_deck: Option<u64>,
    /// Where the main window was, to bring it back there from the tray.
    main_rect: Option<egui::Rect>,
    /// Start minimized: minimize the main window once it's up.
    minimize_main: bool,
    /// The Arena rewards being filled in.
    reward: Option<crate::store::ArenaReward>,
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
        // HDT's daily backup, made before anything is changed.
        let backup_error = crate::backup::daily(&watcher::now_string()).err();
        let mut shared = Shared::new(settings.clone(), Store::load());
        shared.notes.extend(backup_error);
        restore_deck(&mut shared, deck_code);
        if settings.start_hearthstone && platform::find_hearthstone().is_none() {
            platform::open("battlenet://WTCG");
        }
        i18n::set_language(if settings.window_language.is_empty() { &settings.language } else { &settings.window_language });
        let (tray_tx, tray_events) = mpsc::channel();
        let tray_ctx = cc.egui_ctx.clone();
        let tray = platform::spawn_tray("HS Tracker", [tr("Show"), tr("Start Hearthstone"), tr("Exit")], move |e| {
            let _ = tray_tx.send(e);
            tray_ctx.request_repaint();
        });
        let to_tray = settings.start_minimized && settings.minimize_to_tray;
        let minimize_main = settings.start_minimized && !to_tray;
        let shared = Arc::new(Mutex::new(shared));

        let ctx = cc.egui_ctx.clone();
        let repaint = move || ctx.request_repaint();
        watcher::load_cards(shared.clone(), false, repaint.clone());
        if settings.check_updates {
            let ctx = cc.egui_ctx.clone();
            crate::update::check(&settings.update_repo, move || ctx.request_repaint());
        }
        watcher::spawn(shared.clone(), opts, repaint);
        watcher::fill_mulligans(shared.clone());

        let mut app = App {
            shared,
            images: Images::new(&cc.egui_ctx),
            hs: None,
            hs_checked: None,
            hs_seen: false,
            placed: None,
            passthrough: true,
            editing: false,
            show_main: !to_tray,
            main: MainState::default(),
            hotkeys: None,
            note: String::new(),
            saved: settings,
            battery: None,
            battery_checked: None,
            tray,
            tray_events,
            hotkey_actions: Vec::new(),
            last_deck: None,
            main_rect: None,
            minimize_main,
            reward: None,
        };
        app.register_hotkeys(&cc.egui_ctx);
        app
    }

    fn register_hotkeys(&mut self, ctx: &egui::Context) {
        if let Some(old) = self.hotkeys.take() {
            platform::stop_hotkeys(old.thread);
        }
        let list = self.shared.lock().unwrap().settings.hotkey_list.clone();
        self.hotkey_actions = list.iter().map(|b| b.action).collect();
        let names: Vec<String> = list.into_iter().map(|b| b.keys).collect();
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
            if let Some(&action) = self.hotkey_actions.get(i) {
                self.hotkey(ctx, action);
            }
        }
        for event in self.tray_events.try_iter().collect::<Vec<_>>() {
            match event {
                TrayEvent::Show => self.show_window(ctx),
                TrayEvent::StartHearthstone => platform::open("battlenet://WTCG"),
                TrayEvent::Exit => ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close),
            }
        }
    }

    /// Brings the main window back (from the tray, or minimized).
    fn show_window(&mut self, ctx: &egui::Context) {
        self.show_main = true;
        let id = ViewportId::from_hash_of("main");
        ctx.send_viewport_cmd_to(id, ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(id, ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
    }

    /// What one of HDT's hotkey actions does.
    fn hotkey(&mut self, ctx: &egui::Context, action: HotkeyAction) {
        use HotkeyAction as A;
        let mut show = false;
        {
            let mut s = self.shared.lock().unwrap();
            let set = &mut s.settings;
            match action {
                A::ToggleOverlay => set.overlay = !set.overlay,
                A::EditOverlay => self.editing = !self.editing,
                A::ToggleCardMarks => set.opponent_hand = !set.opponent_hand,
                A::ToggleSecrets => set.secrets.show = !set.secrets.show,
                A::ToggleTimers => set.timers.show = !set.timers.show,
                A::ToggleAttack => set.show_attack = !set.show_attack,
                A::ToggleEffects => set.show_active_effects = !set.show_active_effects,
                A::ToggleCounters => {
                    let on = !(set.player_counters.show || set.opponent_counters.show);
                    set.player_counters.show = on;
                    set.opponent_counters.show = on;
                }
                A::ToggleRelated => {
                    let on = !(set.related_cards || set.opponent_related_cards);
                    set.related_cards = on;
                    set.opponent_related_cards = on;
                }
                A::ToggleMyGames => set.show_my_games = !set.show_my_games,
                A::ToggleNoDeck => match s.deck.as_ref().and_then(|d| d.store_id) {
                    Some(id) => {
                        self.last_deck = Some(id);
                        s.clear_deck();
                    }
                    None => {
                        if let Some(id) = self.last_deck.filter(|id| s.store.deck(*id).is_some()) {
                            s.use_deck(id);
                        }
                    }
                },
                A::ReloadDeck => {
                    if let Some(id) = s.deck.as_ref().and_then(|d| d.store_id) {
                        s.use_deck(id);
                    }
                }
                A::NoteDialog => s.note_prompt = s.store.games.iter().max_by_key(|g| g.id).map(|g| g.id),
                A::StartHearthstone => platform::open("battlenet://WTCG"),
                A::GameScreenshot => {
                    let (text, good) = match game_screenshot() {
                        Ok(path) => (i18n::trf("Saved to {}", &[&path]), true),
                        Err(e) => (e, false),
                    };
                    s.toasts.push(watcher::Toast { text, good, at: Instant::now() });
                }
                A::CloseTracker => ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close),
                A::ShowWindow | A::EditActiveDeck | A::ImportFromWeb | A::ImportFromClipboard | A::DeckScreenshot | A::ShowStats => {
                    self.main.hotkey(action, &s, ctx);
                    show = true;
                }
            }
        }
        if show {
            self.show_window(ctx);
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
                Request::ReloadData => {
                    // A backup was put back: read the decks, games and settings again.
                    let mut s = self.shared.lock().unwrap();
                    s.store = Store::load();
                    s.settings = Settings::load();
                    self.saved = s.settings.clone();
                    let active = s.settings.active_deck;
                    match active {
                        Some(id) => s.use_deck(id),
                        None => s.clear_deck(),
                    }
                    drop(s);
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
        let mut builder = ViewportBuilder::default()
            .with_title("HS Tracker")
            .with_decorations(false)
            .with_inner_size([1200.0, 700.0])
            .with_min_inner_size([1100.0, 600.0])
            .with_icon(Arc::new(egui::IconData { rgba: platform::app_icon(64), width: 64, height: 64 }));
        // Back from the tray: where it was when it went there (only on the first frame,
        // so the window isn't moved or sized after that).
        if let Some(r) = self.main_rect.take() {
            builder = builder.with_position(r.min).with_inner_size(r.size());
        }
        let (close_to_tray, minimize_to_tray) = {
            let s = self.shared.lock().unwrap();
            (s.settings.close_to_tray, s.settings.minimize_to_tray)
        };
        let mut hide = false;
        let mut rect = None;
        let minimize = std::mem::take(&mut self.minimize_main);
        let shared = self.shared.clone();
        let env = main_window::Env {
            images: &self.images,
            editing: self.editing,
            hearthstone_running: self.hs.is_some(),
        };
        let main = &mut self.main;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("main"), builder, |ui, _| {
            // Closing the main window closes the app (the overlay goes with it), or, as
            // HDT can, puts it in the tray.
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                if close_to_tray {
                    ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
                    hide = true;
                } else {
                    ui.ctx().send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                }
            }
            if minimize_to_tray && ui.ctx().input(|i| i.viewport().minimized == Some(true)) {
                hide = true;
            }
            if minimize {
                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            if hide {
                rect = ui.ctx().input(|i| i.viewport().inner_rect).filter(|r| r.width() > 200.0 && r.height() > 200.0);
            }
            let mut s = shared.lock().unwrap();
            // HS_TRACKER_THEME=dark shows the dark theme, for checking it from a script.
            let dark = s.settings.dark_theme || std::env::var("HS_TRACKER_THEME").is_ok_and(|t| t == "dark");
            palette::set(dark, &s.settings.accent, s.settings.square_class_icons);
            // A page to open at start, for checking the window from a script.
            if let Some(view) = std::env::var("HS_TRACKER_VIEW").ok().filter(|_| !main.view_opened && !s.store.decks.is_empty()) {
                main.open_view(&view, &s);
            }
            main_window::show(ui, main, &mut s, &env);
        });
        if hide {
            self.main_rect = rect;
            self.show_main = false;
        }
    }

    /// HDT's deck windows (your list, theirs, the turn timers) and its capturable
    /// overlay, each a window of its own; closing one turns it off.
    fn deck_windows(&mut self, ctx: &egui::Context, frame: &overlay::Frame, settings: &Settings) {
        let foreground = self.hs.is_some_and(|hs| hs.foreground);
        let level = if settings.windows_topmost && (!settings.windows_topmost_if_hs || foreground) {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        let bg = hex_color(&settings.window_background).unwrap_or(egui::Color32::from_gray(30));
        let style = widgets::RowStyle {
            theme: settings.theme,
            show_chance: false,
            highlight_hand: settings.highlight_in_hand,
            highlight_drawn: settings.highlight_last_drawn,
            highlight_discarded: settings.highlight_discarded,
            rarity_mana: settings.rarity_mana,
            mana_crystal: settings.mana_crystal,
        };
        let view = frame.view;
        let mut closed: Vec<&str> = Vec::new();
        // The lists: your deck (with what's known on top and what you created), theirs
        // (with what they created and what's known to be in their deck).
        let merged = |parts: &[&[tracker::Row]]| -> Vec<tracker::Row> {
            let mut all: Vec<tracker::Row> = parts.iter().flat_map(|p| p.iter().cloned()).collect();
            all.sort_by(|a, b| (a.unknown, a.cost, &a.name).cmp(&(b.unknown, b.cost, &b.name)));
            all
        };
        let lists = [
            ("player", tr("Your deck"), settings.player_window, &view.player, merged(&[&view.player.rows, &view.player.created_rows])),
            ("opponent", tr("Opponent"), settings.opponent_window, &view.opponent, merged(&[&view.opponent.rows, &view.opponent.created_rows, &view.opponent.known_in_deck])),
        ];
        for (key, title, on, panel, rows) in lists {
            if !on {
                continue;
            }
            let builder = ViewportBuilder::default()
                .with_title(format!("HS Tracker · {title}"))
                .with_inner_size([widgets::BAR_W + 20.0, 640.0])
                .with_min_inner_size([widgets::BAR_W + 20.0, 120.0])
                .with_window_level(level)
                .with_icon(Arc::new(egui::IconData { rgba: platform::app_icon(32), width: 32, height: 32 }));
            let images = &self.images;
            let locale = frame.locale;
            ctx.show_viewport_immediate(ViewportId::from_hash_of(("deck-window", key)), builder, |ui, _| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    closed.push(key);
                }
                egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(8)).show(ui, |ui| {
                    if !panel.title.is_empty() {
                        ui.label(egui::RichText::new(&panel.title).color(egui::Color32::WHITE).font(widgets::ui_semibold(15.0)));
                    }
                    if let Some((hand, deck)) = panel.counts {
                        ui.label(egui::RichText::new(i18n::trf("Hand: {}   Deck: {}", &[&hand, &deck])).color(egui::Color32::from_gray(200)));
                    }
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for row in &rows {
                            decks::bar(ui, images, row, &style, locale, true);
                        }
                    });
                });
            });
        }
        if settings.timer_window {
            let builder = ViewportBuilder::default()
                .with_title(format!("HS Tracker · {}", tr("Turn timers")))
                .with_inner_size([230.0, 110.0])
                .with_window_level(level)
                .with_icon(Arc::new(egui::IconData { rgba: platform::app_icon(32), width: 32, height: 32 }));
            let alert = settings.timer_alert_seconds;
            ctx.show_viewport_immediate(ViewportId::from_hash_of("timer-window"), builder, |ui, _| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    closed.push("timer");
                }
                egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(10)).show(ui, |ui| {
                    let clock = |secs: f64| format!("{:02}:{:02}", (secs.max(0.0) as u64) / 60, (secs.max(0.0) as u64) % 60);
                    match &view.timers {
                        Some(t) => {
                            let left = 75.0 - t.turn;
                            let color = if alert > 0 && left <= f64::from(alert) { egui::Color32::from_rgb(230, 80, 70) } else { egui::Color32::WHITE };
                            ui.label(egui::RichText::new(clock(left)).font(widgets::ui_semibold(28.0)).color(color));
                            ui.label(egui::RichText::new(i18n::trf("You {}   Opponent {}", &[&clock(t.yours), &clock(t.theirs)])).color(egui::Color32::from_gray(200)));
                        }
                        None => {
                            ui.label(egui::RichText::new(tr("No game going on.")).color(egui::Color32::from_gray(170)));
                        }
                    }
                });
            });
        }
        if settings.bg_session_window {
            let builder = ViewportBuilder::default()
                .with_title(format!("HS Tracker · {}", tr("Battlegrounds session")))
                .with_inner_size([300.0, 420.0])
                .with_window_level(level)
                .with_icon(Arc::new(egui::IconData { rgba: platform::app_icon(32), width: 32, height: 32 }));
            let session = frame.session;
            let db = frame.db;
            ctx.show_viewport_immediate(ViewportId::from_hash_of("session-window"), builder, |ui, _| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    closed.push("session");
                }
                egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(10)).show(ui, |ui| {
                    let white = egui::Color32::WHITE;
                    let placed: Vec<u32> = session.iter().filter_map(|g| g.placement).collect();
                    ui.label(egui::RichText::new(i18n::trf("Session: {} games", &[&session.len()])).font(widgets::ui_semibold(16.0)).color(white));
                    if !placed.is_empty() {
                        let avg = placed.iter().sum::<u32>() as f32 / placed.len() as f32;
                        ui.label(egui::RichText::new(i18n::trf("Average place: {}", &[&format!("{avg:.1}")])).color(egui::Color32::from_gray(200)));
                    }
                    if let Some(last) = session.last().filter(|g| !g.bg_tribes.is_empty()) {
                        let all = overlay::bg_all_tribes(db);
                        let names = |v: Vec<&String>| v.into_iter().map(|t| crate::cards::class_name(t)).collect::<Vec<_>>().join(", ");
                        ui.label(egui::RichText::new(i18n::trf("In the lobby: {}", &[&names(last.bg_tribes.iter().collect())])).color(egui::Color32::from_gray(200)));
                        ui.label(egui::RichText::new(i18n::trf("Left out: {}", &[&names(all.iter().filter(|t| !last.bg_tribes.contains(t)).collect())])).color(egui::Color32::from_gray(160)));
                    }
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for g in session.iter().rev() {
                            let place = g.placement.unwrap_or(0);
                            let won = if g.duos { place <= 2 } else { place <= 4 };
                            ui.horizontal(|ui| {
                                let color = if won { egui::Color32::from_rgb(110, 200, 90) } else { egui::Color32::from_rgb(220, 90, 80) };
                                ui.label(egui::RichText::new(format!("#{place}")).color(color).font(widgets::ui_semibold(14.0)));
                                ui.label(egui::RichText::new(db.name(&g.player_hero)).color(white));
                            })
                            .response
                            .on_hover_text(g.bg_board.iter().map(|id| db.name(id).to_string()).collect::<Vec<_>>().join("\n"));
                        }
                    });
                });
            });
        }
        if settings.capture_overlay {
            let ppp = ctx.pixels_per_point();
            let size = self.hs.map_or(vec2(1280.0, 720.0), |hs| vec2(hs.width as f32, hs.height as f32) / ppp);
            let key = hex_color(&settings.capture_background).unwrap_or(egui::Color32::GREEN);
            let masked = settings.capture_mask && !foreground;
            let builder = ViewportBuilder::default()
                .with_title("HS Tracker capture")
                .with_inner_size(size)
                .with_icon(Arc::new(egui::IconData { rgba: platform::app_icon(32), width: 32, height: 32 }));
            let images = &self.images;
            let mut set = settings.clone();
            ctx.show_viewport_immediate(ViewportId::from_hash_of("capture-window"), builder, |ui, _| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    closed.push("capture");
                }
                egui::CentralPanel::default().frame(egui::Frame::new().fill(key)).show(ui, |ui| {
                    if !masked && (view.in_game || frame.edit) {
                        // As on the game, without the mouse: no pictures pop up on it.
                        let shown = overlay::Frame { cursor: None, edit: false, ..*frame };
                        overlay::draw(ui, &mut set, images, &shown);
                    }
                });
            });
        }
        if !closed.is_empty() {
            let mut s = self.shared.lock().unwrap();
            for key in closed {
                match key {
                    "player" => s.settings.player_window = false,
                    "opponent" => s.settings.opponent_window = false,
                    "timer" => s.settings.timer_window = false,
                    "session" => s.settings.bg_session_window = false,
                    _ => s.settings.capture_overlay = false,
                }
            }
        }
    }

    /// HDT's Arena reward dialog: what the run that just ended gave.
    fn arena_reward_window(&mut self, ctx: &egui::Context) {
        let Some(key) = self.shared.lock().unwrap().arena_reward_prompt.clone() else {
            self.reward = None;
            return;
        };
        let reward = self.reward.get_or_insert_with(|| {
            let s = self.shared.lock().unwrap();
            s.store.arena_reward(&key).cloned().unwrap_or(crate::store::ArenaReward { run: key.clone(), ..Default::default() })
        });
        let run = {
            let s = self.shared.lock().unwrap();
            crate::store::arena_runs(s.store.games.iter()).iter().find(|r| r.key() == key).map(|r| (r.class.clone(), r.wins, r.losses))
        };
        let builder = ViewportBuilder::default().with_title(tr("Arena rewards")).with_inner_size([360.0, 250.0]).with_always_on_top().with_resizable(false);
        let shared = self.shared.clone();
        let mut done = false;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("arena-reward"), builder, |ui, _| {
            done = ui.ctx().input(|i| i.viewport().close_requested());
            egui::CentralPanel::default().show(ui, |ui| {
                if let Some((class, w, l)) = &run {
                    ui.label(i18n::trf("Your {} run: {}–{}. What did it give?", &[&crate::cards::class_name(class), w, l]));
                }
                egui::Grid::new("reward").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                    ui.label(tr("Gold"));
                    ui.add(egui::DragValue::new(&mut reward.gold).range(0..=2000));
                    ui.end_row();
                    ui.label(tr("Dust"));
                    ui.add(egui::DragValue::new(&mut reward.dust).range(0..=2000));
                    ui.end_row();
                    ui.label(tr("Packs"));
                    ui.add(egui::DragValue::new(&mut reward.packs).range(0..=10));
                    ui.end_row();
                    ui.label(tr("Cards"));
                    ui.add(TextEdit::singleline(&mut reward.cards).desired_width(220.0));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("Save")).clicked() {
                        let mut s = shared.lock().unwrap();
                        s.store.arena_rewards.retain(|r| r.run != reward.run);
                        s.store.arena_rewards.push(reward.clone());
                        if let Err(e) = s.store.save_arena_rewards() {
                            s.notes.push(e);
                        }
                        done = true;
                    }
                    if ui.button(tr("Skip")).clicked() {
                        done = true;
                    }
                });
            });
        });
        if done {
            self.shared.lock().unwrap().arena_reward_prompt = None;
            self.reward = None;
        }
    }

    /// Asks for a note on the game that just ended.
    fn note_window(&mut self, ctx: &egui::Context) {
        let (prompt, wait) = {
            let s = self.shared.lock().unwrap();
            (s.note_prompt, s.settings.note_after_menu && s.scene == "GAMEPLAY")
        };
        let Some(game_id) = prompt.filter(|_| !wait) else { return };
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
        let (view, mut settings, db, scene, toast, record, spectating, session, my_class, standard, bobs_buddy, mulligan) = {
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
            let game = if left_game && !s.settings.keep_decks_visible { &fresh } else { &s.game };
            let view = tracker::overlay(game, &s.db, s.deck.as_ref(), s.usable_opponent_deck(), opts, Some(now));
            let keep = Duration::from_secs(u64::from(s.settings.toast_seconds.max(1)));
            s.toasts.retain(|t| t.at.elapsed() < keep);
            // The overlay fades a message out over its sixth second: shift its age so the
            // fade comes at the end of the time chosen.
            let shift = keep.as_secs_f32() - 6.0;
            let toast = s.toasts.last().map(|t| (t.text.clone(), t.good, t.at.elapsed().as_secs_f32() - shift));
            let record = s.deck.as_ref().and_then(|d| d.store_id).map(|id| s.store.deck_record(id));
            let session: Vec<crate::store::GameRecord> =
                crate::store::bg_session(&s.store.games, &watcher::now_string(), &s.settings.bg_session_since).into_iter().cloned().collect();
            // Your class and format, for the Outfinder's pools: the game's, else the deck's.
            let deck_code = s.deck.as_ref().map(|d| &d.deck);
            let my_class = s
                .game
                .local_player
                .and_then(|p| s.game.hero_card(p))
                .and_then(|h| s.db.get(h)?.card_class.clone())
                .or_else(|| deck_code.map(|d| s.db.deck_class(d)))
                .unwrap_or_default();
            let standard = match s.game.format_type.as_deref() {
                Some(f) => f == "FT_STANDARD",
                None => deck_code.is_some_and(|d| d.format == 2),
            };
            // Bob's Buddy: this game's latest combat, and whether it's the one going on.
            let bobs_buddy = s.bobs_buddy.as_ref().filter(|(g, _, _)| *g == s.game.generation).map(|(_, turn, o)| (o.clone(), s.game.turn == *turn));
            // The mulligan guide: your games with the deck, while you mulligan.
            let mulligan = s
                .deck
                .as_ref()
                .and_then(|d| d.store_id)
                .filter(|_| s.settings.mulligan_guide && !view.mulligan.is_empty())
                .map(|id| crate::mulligan::Guide::from_games(crate::mulligan::deck_games(&s.store.games, id)));
            (view, s.settings.clone(), s.db.clone(), s.scene.clone(), toast, record, s.game.spectating, session, my_class, standard, bobs_buddy, mulligan)
        };
        // HDT shows its minion browser and the session recap in the Battlegrounds lobby.
        let bg_lobby = scene == "BACON" && !view.in_game;
        let lobby_overlay = bg_lobby && ((settings.bg_session_recap && settings.bg_session_between_games) || settings.bg_book_between_games);

        let visible = settings.overlay
            && self.hs.is_some_and(|hs| {
                !hs.minimized
                    && (self.editing || !settings.hide_in_background || hs.foreground)
                    && (self.editing || !settings.hide_in_menus || view.in_game || scene == "GAMEPLAY" || lobby_overlay)
                    && (self.editing || !settings.hide_in_spectator || !spectating)
            });
        self.place_overlay(&ctx, visible);

        let locale = settings.language.clone();
        let frame = overlay::Frame {
            view: &view,
            db: &db,
            locale: &locale,
            toast: toast.as_ref().map(|(t, g, a)| (t.as_str(), *g, *a)),
            battery: self.battery,
            edit: self.editing,
            cursor: self.cursor(&ctx),
            record,
            flavor_text: settings.show_flavor_text,
            bg_lobby,
            session: &session,
            my_class: &my_class,
            standard,
            outfinder: settings.outfinder.then_some(settings.outfinder_percent),
            bobs_buddy: bobs_buddy.as_ref().map(|(o, now)| (o, *now)),
            mulligan: mulligan.as_ref(),
        };
        if visible {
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
                t.bg_session = settings.bg_session;
                t.bobs_buddy_panel = settings.bobs_buddy_panel;
                t.battery = settings.battery;
            }
        }

        self.main_window(&ctx);
        self.note_window(&ctx);
        self.arena_reward_window(&ctx);
        self.deck_windows(&ctx, &frame, &settings);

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
        platform::stop_tray(self.tray);
        let _ = self.shared.lock().unwrap().settings.save();
    }
}

/// "#RRGGBB" as a colour.
fn hex_color(text: &str) -> Option<egui::Color32> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(egui::Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?))
}

/// HDT's "Game Screenshot": Hearthstone's window saved as a picture.
fn game_screenshot() -> Result<String, String> {
    let hs = platform::find_hearthstone().ok_or_else(|| tr("Hearthstone isn't running.").to_string())?;
    let rgba = platform::capture_screen(hs.x, hs.y, hs.width, hs.height).ok_or_else(|| tr("Couldn't capture Hearthstone's window.").to_string())?;
    let file = decks::pictures_dir().join(format!("Hearthstone {}.png", watcher::now_string().replace(':', "-")));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    image::save_buffer(&file, &rgba, hs.width as u32, hs.height as u32, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
    Ok(file.display().to_string())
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
