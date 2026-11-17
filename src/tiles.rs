//! Card tile art (the strip of art in each card row), downloaded once and cached on disk.

use crate::cards;
use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions};
use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

const WORKERS: usize = 4;

enum Tile {
    Loading,
    Ready(TextureHandle),
    Missing,
}

pub struct Tiles {
    tiles: Mutex<HashMap<String, Tile>>,
    queue: Sender<String>,
}

impl Tiles {
    pub fn new(ctx: &egui::Context) -> Arc<Self> {
        let (queue, rx) = mpsc::channel::<String>();
        let this = Arc::new(Tiles { tiles: Mutex::new(HashMap::new()), queue });
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..WORKERS {
            let (rx, ctx, tiles) = (rx.clone(), ctx.clone(), Arc::downgrade(&this));
            thread::spawn(move || {
                loop {
                    let Ok(card_id) = rx.lock().unwrap().recv() else { return };
                    let tile = match load(&card_id) {
                        Some(image) => Tile::Ready(ctx.load_texture(
                            format!("tile/{card_id}"),
                            image,
                            TextureOptions::LINEAR,
                        )),
                        None => Tile::Missing,
                    };
                    let Some(tiles) = tiles.upgrade() else { return };
                    tiles.tiles.lock().unwrap().insert(card_id, tile);
                    ctx.request_repaint();
                }
            });
        }
        this
    }

    /// The tile if it's loaded; otherwise starts loading it and returns `None`.
    pub fn get(&self, card_id: &str) -> Option<TextureId> {
        let mut tiles = self.tiles.lock().unwrap();
        match tiles.get(card_id) {
            Some(Tile::Ready(texture)) => Some(texture.id()),
            Some(Tile::Loading | Tile::Missing) => None,
            None => {
                tiles.insert(card_id.to_string(), Tile::Loading);
                let _ = self.queue.send(card_id.to_string());
                None
            }
        }
    }
}

fn load(card_id: &str) -> Option<ColorImage> {
    // Card IDs become file names, so only allow what real IDs contain.
    if card_id.is_empty() || !card_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let dir = cards::data_dir().join("tiles");
    let path = dir.join(format!("{card_id}.png"));
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = cards::http_get(&cards::tile_url(card_id)).ok()?;
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&path, &bytes);
            bytes
        }
    };
    let Ok(img) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) else {
        let _ = std::fs::remove_file(&path); // don't keep a broken download around
        return None;
    };
    let img = img.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}
