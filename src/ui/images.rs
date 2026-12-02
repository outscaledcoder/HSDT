//! Card images, downloaded once and cached on disk: the art strip ("tile") drawn in
//! each card bar, and the full card ("render") shown when hovering one.

use crate::cards::{self, data_dir};
use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

const WORKERS: usize = 4;

enum Slot {
    Loading,
    Ready(TextureHandle),
    Missing,
}

struct Job {
    key: String,
    url: String,
    file: PathBuf,
}

pub struct Images {
    slots: Mutex<HashMap<String, Slot>>,
    queue: Sender<Job>,
    ctx: egui::Context,
    /// HDT's theme pictures, by path under its Images\Themes folder.
    hdt: Mutex<HashMap<&'static str, Option<TextureHandle>>>,
}

/// HDT's theme folder in the user's own HDT install, if there is one. The Framed
/// bars and the counter box are drawn from its pictures, so they look exactly like
/// HDT's; none of them are copied into this project.
fn hdt_themes_dir() -> Option<&'static PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("HearthstoneDeckTracker");
        let themes = |app: PathBuf| Some(app.join("Images").join("Themes")).filter(|d| d.join("Bars").is_dir());
        // Squirrel installs: "current", or else the newest "app-x.y.z".
        themes(root.join("current")).or_else(|| {
            let mut apps: Vec<PathBuf> = std::fs::read_dir(&root)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("app-")))
                .collect();
            apps.sort();
            apps.into_iter().rev().find_map(themes)
        })
    })
    .as_ref()
}

impl Images {
    pub fn new(ctx: &egui::Context) -> Arc<Self> {
        let (queue, rx) = mpsc::channel::<Job>();
        let this = Arc::new(Images {
            slots: Mutex::new(HashMap::new()),
            queue,
            ctx: ctx.clone(),
            hdt: Mutex::new(HashMap::new()),
        });
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..WORKERS {
            let (rx, ctx, images) = (rx.clone(), ctx.clone(), Arc::downgrade(&this));
            thread::spawn(move || {
                loop {
                    let Ok(job) = rx.lock().unwrap().recv() else { return };
                    let slot = match load(&job) {
                        Some(image) => Slot::Ready(ctx.load_texture(job.key.clone(), image, TextureOptions::LINEAR)),
                        None => Slot::Missing,
                    };
                    let Some(images) = images.upgrade() else { return };
                    images.slots.lock().unwrap().insert(job.key, slot);
                    ctx.request_repaint();
                }
            });
        }
        preload_hdt_embedded();
        this
    }

    /// The art strip for a card bar, if it's loaded (starts loading it otherwise).
    pub fn tile(&self, card_id: &str) -> Option<TextureId> {
        if !safe_id(card_id) {
            return None;
        }
        self.get(
            format!("tile/{card_id}"),
            || cards::tile_url(card_id),
            || data_dir().join("tiles").join(format!("{card_id}.png")),
        )
        .map(|(id, _)| id)
    }

    /// The card's art as a square (HearthstoneJSON's 256x256 portrait, which HDT shows
    /// in its counters and active effects). Taken from HDT's own cache when it has it.
    pub fn portrait(&self, card_id: &str) -> Option<TextureId> {
        if !safe_id(card_id) {
            return None;
        }
        self.get(
            format!("portrait/{card_id}"),
            || format!("https://art.hearthstonejson.com/v1/256x/{card_id}.jpg"),
            || {
                let file = format!("{card_id}.jpg");
                let hdt = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("HearthstoneDeckTracker").join("Images").join("CardPortraits").join(&file));
                hdt.filter(|p| p.exists()).unwrap_or_else(|| data_dir().join("portraits").join(file))
            },
        )
        .map(|(id, _)| id)
    }

    /// A picture saved in the data folder's "pictures" (the user's own, like the game's
    /// book button taken from their screen), if it's there.
    pub fn user_picture(&self, file: &'static str) -> Option<TextureId> {
        self.get(format!("user/{file}"), String::new, || data_dir().join("pictures").join(file)).map(|(id, _)| id)
    }

    /// A card's art as a pale engraving on a dark blue disc, the look of the game's type
    /// emblems: stands in for an emblem whose picture hasn't been saved from the game.
    pub fn emblem_standin(&self, card_id: &str) -> Option<TextureId> {
        if !safe_id(card_id) {
            return None;
        }
        self.get(
            format!("standin/{card_id}"),
            || format!("https://art.hearthstonejson.com/v1/256x/{card_id}.jpg"),
            || {
                let file = format!("{card_id}.jpg");
                let hdt = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("HearthstoneDeckTracker").join("Images").join("CardPortraits").join(&file));
                hdt.filter(|p| p.exists()).unwrap_or_else(|| data_dir().join("portraits").join(file))
            },
        )
        .map(|(id, _)| id)
    }

    /// The full card picture and its size in pixels.
    pub fn render(&self, card_id: &str, locale: &str) -> Option<(TextureId, Vec2)> {
        if !safe_id(card_id) || !safe_id(locale) {
            return None;
        }
        self.get(
            format!("render/{locale}/{card_id}"),
            || cards::render_url(card_id, locale),
            || data_dir().join("renders").join(locale).join(format!("{card_id}.png")),
        )
    }

    /// One of the pictures built into HDT's program (`name` as HDT stores it, e.g.
    /// "images/card-marker.png"), if HDT is installed and they've been read (they're
    /// read in the background at startup).
    pub fn hdt_embedded(&self, name: &'static str) -> Option<TextureId> {
        let bytes = hdt_embedded_pictures().get()?.get(name);
        let mut cache = self.hdt.lock().unwrap();
        cache
            .entry(name)
            .or_insert_with(|| {
                let img = image::load_from_memory_with_format(bytes?, image::ImageFormat::Png).ok()?.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                let image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                Some(self.ctx.load_texture(format!("hdt/{name}"), image, TextureOptions::LINEAR))
            })
            .as_ref()
            .map(TextureHandle::id)
    }

    /// One of HDT's theme pictures (`path` under Images\Themes, e.g. "Bars/dark/frame.png"),
    /// if HDT is installed. Read once, the first time it's asked for.
    pub fn hdt(&self, path: &'static str) -> Option<TextureId> {
        let mut cache = self.hdt.lock().unwrap();
        cache
            .entry(path)
            .or_insert_with(|| {
                let bytes = std::fs::read(hdt_themes_dir()?.join(path)).ok()?;
                let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                let image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                Some(self.ctx.load_texture(format!("hdt/{path}"), image, TextureOptions::LINEAR))
            })
            .as_ref()
            .map(TextureHandle::id)
    }

    fn get(&self, key: String, url: impl FnOnce() -> String, file: impl FnOnce() -> PathBuf) -> Option<(TextureId, Vec2)> {
        let mut slots = self.slots.lock().unwrap();
        match slots.get(&key) {
            Some(Slot::Ready(t)) => Some((t.id(), t.size_vec2())),
            Some(Slot::Loading | Slot::Missing) => None,
            None => {
                slots.insert(key.clone(), Slot::Loading);
                let _ = self.queue.send(Job { key, url: url(), file: file() });
                None
            }
        }
    }
}

/// The pictures built into HDT's program that the overlay uses (the hand markers'
/// badge and icons, the widgets' icons). Filled in the background by `preload_hdt_embedded`.
fn hdt_embedded_pictures() -> &'static std::sync::OnceLock<HashMap<String, Vec<u8>>> {
    static PICTURES: std::sync::OnceLock<HashMap<String, Vec<u8>>> = std::sync::OnceLock::new();
    &PICTURES
}

/// Reads HDT's built-in pictures from its program file in the user's install, in the
/// background. WPF keeps them in a .NET resources block inside the .exe; only the
/// pictures the overlay uses are kept, and nothing is copied into this project.
pub fn preload_hdt_embedded() {
    thread::spawn(|| {
        let pictures = hdt_themes_dir()
            .and_then(|themes| themes.parent()?.parent().map(|app| app.join("HearthstoneDeckTracker.exe")))
            .and_then(|exe| std::fs::read(exe).ok())
            .map(|data| {
                // The hand markers' badge and icons, the icons of the widgets by the heroes,
                // and for the minion book the game's minion frame pieces and tier shields.
                let wanted = |name: &str| {
                    name.starts_with("images/card-icon-")
                        || name.starts_with("resources/minion/")
                        || name.starts_with("resources/tier-")
                        || name.starts_with("resources/classicons/round/")
                        || name.starts_with("resources/classicons/square/")
                        || name.starts_with("resources/classicons/general/baselight/")
                        || name.starts_with("resources/classicons/general/basedark/")
                        || name == "resources/hearthstone-icon.png"
                        || ["images/card-marker.png", "images/health.png", "images/mana.png", "images/board_damage.png", "images/corpses.png", "images/coin-cost.png", "resources/bgs_crown_lg.png"]
                            .contains(&name)
                };
                let starts = data.windows(4).enumerate().filter(|(_, w)| *w == [0xCE, 0xCA, 0xEF, 0xBE]).map(|(i, _)| i);
                starts.filter_map(|at| dotnet_resources(&data, at, &wanted)).flatten().collect()
            })
            .unwrap_or_default();
        let _ = hdt_embedded_pictures().set(pictures);
    });
}

/// The entries of a .NET resources block (the format `System.Resources.ResourceWriter`
/// writes) starting at `start`, keeping the named ones whose value is a byte array or
/// stream. None if it isn't one.
fn dotnet_resources(data: &[u8], start: usize, wanted: &dyn Fn(&str) -> bool) -> Option<Vec<(String, Vec<u8>)>> {
    let int = |p: usize| Some(i32::from_le_bytes(data.get(p..p + 4)?.try_into().ok()?));
    let size = |p: usize| int(p).and_then(|v| usize::try_from(v).ok());
    // A 7-bit encoded length, as .NET's BinaryReader writes them.
    let length = |mut p: usize| -> Option<(usize, usize)> {
        let mut value = 0usize;
        for shift in (0..35).step_by(7) {
            let byte = *data.get(p)?;
            p += 1;
            value |= usize::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some((value, p));
            }
        }
        None
    };
    if int(start)? as u32 != 0xBEEF_CACE {
        return None;
    }
    // Resource manager header (magic, version, size of the rest of it), then the reader's.
    let mut p = start + 12 + size(start + 8)?;
    let (count, types) = (size(p + 4)?, size(p + 8)?);
    if count > 100_000 || types > 1_000 {
        return None;
    }
    p += 12;
    for _ in 0..types {
        let (len, after) = length(p)?;
        p = after + len;
    }
    // Padded to 8 bytes, then the names' hashes and positions, then where the data starts.
    p += (8 - (p - start) % 8) % 8;
    p += 4 * count;
    let positions: Vec<usize> = (0..count).map(|i| size(p + 4 * i)).collect::<Option<_>>()?;
    p += 4 * count;
    let data_start = start + size(p)?;
    let names = p + 4;
    let mut out = Vec::new();
    for at in positions {
        let (len, q) = length(names + at)?;
        let units: Vec<u16> = data.get(q..q + len)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let name = String::from_utf16_lossy(&units);
        if !wanted(&name) {
            continue;
        }
        let (kind, d) = length(data_start + size(q + len)?)?;
        // 0x20: byte array, 0x21: stream; both a length and the bytes.
        if kind == 0x20 || kind == 0x21 {
            let n = size(d)?;
            out.push((name, data.get(d + 4..d + 4 + n)?.to_vec()));
        }
    }
    Some(out)
}

/// Card IDs and locales become file names, so only allow what real ones contain.
fn safe_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn load(job: &Job) -> Option<ColorImage> {
    let bytes = match std::fs::read(&job.file) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = cards::http_get(&job.url).ok()?;
            let _ = crate::store::write_atomic(&job.file, &bytes);
            bytes
        }
    };
    let jpeg = job.key.starts_with("portrait/") || job.key.starts_with("standin/");
    let format = if jpeg { image::ImageFormat::Jpeg } else { image::ImageFormat::Png };
    let Ok(img) = image::load_from_memory_with_format(&bytes, format) else {
        let _ = std::fs::remove_file(&job.file); // don't keep a broken download around
        return None;
    };
    let mut img = img.to_rgba8();
    if job.key.starts_with("tile/") {
        clear_tile_padding(&mut img);
    }
    if job.key.starts_with("standin/") {
        img = engraving(&img);
    }
    let size = [img.width() as usize, img.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

/// The middle of a card's art (where its portrait is) as a round, two-tone picture like
/// the game's type emblems: mostly the emblems' blue, darker towards the rim, with only
/// the art's brightest parts in pale blue-white.
fn engraving(art: &image::RgbaImage) -> image::RgbaImage {
    const SIZE: u32 = 128;
    let (w, h) = art.dimensions();
    let (x0, y0, side) = ((w as f32 * 0.18) as u32, (h as f32 * 0.126) as u32, (w as f32 * 0.666) as u32);
    let face = image::imageops::crop_imm(art, x0, y0, side.min(w - x0), side.min(h - y0)).to_image();
    let face = image::imageops::resize(&face, SIZE, SIZE, image::imageops::FilterType::Triangle);
    let luma: Vec<f32> = face.pixels().map(|p| 0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])).collect();
    let mut sorted = luma.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |q: f32| sorted[((sorted.len() - 1) as f32 * q) as usize];
    let (lo, hi) = (at(0.55), at(0.97).max(at(0.55) + 1.0));
    let (dark, pale) = ([40.0, 66.0, 116.0], [178.0, 212.0, 244.0]);
    let mut out = image::RgbaImage::new(SIZE, SIZE);
    let r = SIZE as f32 / 2.0;
    for (i, px) in out.pixels_mut().enumerate() {
        let (x, y) = ((i as u32 % SIZE) as f32 + 0.5, (i as u32 / SIZE) as f32 + 0.5);
        let d = ((x - r).powi(2) + (y - r).powi(2)).sqrt();
        let shade = (1.0 - (d / r).powi(2) * 0.45).clamp(0.0, 1.0);
        let t = ((luma[i] - lo) / (hi - lo)).clamp(0.0, 1.0).powf(1.1);
        let c = |k: usize| (dark[k] * shade + (pale[k] - dark[k] * shade) * t).clamp(0.0, 255.0) as u8;
        let edge = (r - d).clamp(0.0, 1.0);
        *px = image::Rgba([c(0), c(1), c(2), (edge * 255.0) as u8]);
    }
    out
}

/// Many HearthstoneJSON tiles (about half, mostly newer cards) are padded with solid
/// white where the card's art didn't reach: a block or a 1-pixel seam in the left part
/// (Titanic Thrasher's runs to x=84 of 256), sometimes with stray art left of it. Under
/// the bar's fade that showed as a grey band. So everything up to the last white column
/// in the left half becomes transparent, and the art fades in after it.
fn clear_tile_padding(img: &mut image::RgbaImage) {
    const RAMP: u32 = 24;
    let (w, h) = img.dimensions();
    let white = |x: u32| (0..h).filter(|&y| img.get_pixel(x, y).0[..3].iter().all(|&c| c >= 250)).count() as u32 * 20 >= h * 19;
    let Some(last) = (0..w / 2).rev().find(|&x| white(x)) else { return };
    for x in 0..w.min(last + 1 + RAMP) {
        let alpha = if x <= last { 0 } else { ((x - last) * 255 / (RAMP + 1)) as u8 };
        for y in 0..h {
            let a = &mut img.get_pixel_mut(x, y).0[3];
            *a = (*a).min(alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clear_tile_padding, dotnet_resources};
    use image::{Rgba, RgbaImage};

    /// A .NET resources block as ResourceWriter lays it out, with `entries` as streams.
    fn resources(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = Vec::new();
        let i32le = |b: &mut Vec<u8>, v: i32| b.extend_from_slice(&v.to_le_bytes());
        i32le(&mut b, 0xBEEF_CACEu32 as i32);
        i32le(&mut b, 1);
        let reader = b"\x05Reader\x03Set";
        i32le(&mut b, reader.len() as i32);
        b.extend_from_slice(reader);
        i32le(&mut b, 2);
        i32le(&mut b, entries.len() as i32);
        i32le(&mut b, 1);
        b.push(4);
        b.extend_from_slice(b"Type");
        while b.len() % 8 != 0 {
            b.push(b'P');
        }
        let mut names = Vec::new();
        let mut values = Vec::new();
        let mut positions = Vec::new();
        for (name, bytes) in entries {
            positions.push(names.len() as i32);
            let utf16: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            names.push(utf16.len() as u8);
            names.extend_from_slice(&utf16);
            names.extend_from_slice(&(values.len() as i32).to_le_bytes());
            values.push(0x21);
            values.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
            values.extend_from_slice(bytes);
        }
        for _ in entries {
            i32le(&mut b, 0); // hashes, unused here
        }
        for pos in positions {
            i32le(&mut b, pos);
        }
        let data_start = b.len() + 4 + names.len();
        i32le(&mut b, data_start as i32);
        b.extend_from_slice(&names);
        b.extend_from_slice(&values);
        b
    }

    #[test]
    fn reads_pictures_from_dotnet_resources() {
        let mut exe = b"MZ some program bytes".to_vec();
        let at = exe.len();
        exe.extend(resources(&[("images/card-marker.png", b"marker"), ("styles/x.baml", b"no"), ("images/card-icon-coin.png", b"coin")]));
        let wanted = |n: &str| n.starts_with("images/");
        let found = dotnet_resources(&exe, at, &wanted).expect("parses");
        assert_eq!(found, vec![("images/card-marker.png".to_string(), b"marker".to_vec()), ("images/card-icon-coin.png".to_string(), b"coin".to_vec())]);
        // Anywhere else is not a resources block.
        assert!(dotnet_resources(&exe, 0, &wanted).is_none());
    }

    fn tile(white: std::ops::Range<u32>) -> RgbaImage {
        RgbaImage::from_fn(256, 59, |x, _| if white.contains(&x) { Rgba([255, 255, 255, 255]) } else { Rgba([90, 40, 160, 255]) })
    }

    #[test]
    fn white_padding_is_cleared_and_the_art_fades_in() {
        // Like Titanic Thrasher: stray art, a white block, then the art.
        let mut img = tile(22..85);
        clear_tile_padding(&mut img);
        let alpha = |x| img.get_pixel(x, 30).0[3];
        assert_eq!(alpha(0), 0, "stray art left of the padding goes too");
        assert_eq!(alpha(84), 0);
        assert!(alpha(85) > 0 && alpha(85) < 30, "then fades in");
        assert_eq!(alpha(120), 255);
        assert_eq!(img.get_pixel(120, 30).0, [90, 40, 160, 255], "the art itself is untouched");
    }

    #[test]
    fn tiles_without_padding_are_left_alone() {
        let mut img = tile(0..0);
        let before = img.clone();
        clear_tile_padding(&mut img);
        assert_eq!(img, before);
        // White only at the right end (cut off when drawn) doesn't count either.
        let mut img = tile(253..256);
        clear_tile_padding(&mut img);
        assert_eq!(img.get_pixel(10, 30).0[3], 255);
    }
}
