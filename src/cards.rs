//! Card database, downloaded from HearthstoneJSON and cached on disk.

use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

const LOCALE: &str = "enUS";
/// Re-download after this long so new expansions and patches get picked up.
const MAX_CACHE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Deserialize)]
pub struct Card {
    pub id: String,
    #[serde(rename = "dbfId", default)]
    pub dbf_id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cost: i32,
    #[serde(default)]
    pub rarity: Option<String>,
    #[serde(rename = "cardClass", default)]
    pub card_class: Option<String>,
}

impl Card {
    pub fn is_legendary(&self) -> bool {
        self.rarity.as_deref() == Some("LEGENDARY")
    }
}

#[derive(Default)]
pub struct CardDb {
    by_id: HashMap<String, Card>,
    by_dbf: HashMap<u32, String>,
}

impl CardDb {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let cards: Vec<Card> =
            serde_json::from_slice(bytes).map_err(|e| format!("bad card data: {e}"))?;
        let mut db = CardDb::default();
        for card in cards {
            if card.dbf_id != 0 {
                db.by_dbf.insert(card.dbf_id, card.id.clone());
            }
            db.by_id.insert(card.id.clone(), card);
        }
        Ok(db)
    }

    /// Loads the cached card data, downloading it if it is missing, stale, or `refresh` is set.
    /// Falls back to a stale cache when the download fails.
    pub fn load(refresh: bool) -> Result<Self, String> {
        let path = data_dir().join(format!("cards.{LOCALE}.json"));
        let age = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        let fresh = matches!(age, Some(a) if a < MAX_CACHE_AGE);

        if fresh && !refresh {
            if let Ok(db) = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| Self::from_json(&b)) {
                return Ok(db);
            }
        }
        match download() {
            Ok(bytes) => {
                let db = Self::from_json(&bytes)?;
                let _ = std::fs::create_dir_all(data_dir());
                let tmp = path.with_extension("json.tmp");
                if std::fs::write(&tmp, &bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, &path);
                }
                Ok(db)
            }
            Err(download_err) => std::fs::read(&path)
                .map_err(|_| download_err.clone())
                .and_then(|b| Self::from_json(&b))
                .map_err(|_| download_err),
        }
    }

    pub fn get(&self, card_id: &str) -> Option<&Card> {
        self.by_id.get(card_id)
    }

    pub fn by_dbf(&self, dbf_id: u32) -> Option<&Card> {
        self.by_id.get(self.by_dbf.get(&dbf_id)?)
    }
}

fn download() -> Result<Vec<u8>, String> {
    let url = format!("https://api.hearthstonejson.com/v1/latest/{LOCALE}/cards.json");
    http_get(&url).map_err(|e| format!("couldn't download card data: {e}"))
}

static AGENT: LazyLock<Result<ureq::Agent, String>> = LazyLock::new(|| {
    let tls = native_tls::TlsConnector::new().map_err(|e| format!("TLS setup failed: {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout(Duration::from_secs(90))
        .user_agent(concat!("hs-tracker/", env!("CARGO_PKG_VERSION")))
        .build())
});

pub fn http_get(url: &str) -> Result<Vec<u8>, String> {
    let agent = AGENT.as_ref().map_err(Clone::clone)?;
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(64 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// `%LOCALAPPDATA%\hs-tracker` on Windows.
pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("hs-tracker")
}

pub fn tile_url(card_id: &str) -> String {
    format!("https://art.hearthstonejson.com/v1/tiles/{card_id}.png")
}
