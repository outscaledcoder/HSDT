//! Hearthstone deck codes ("deckstrings").
//!
//! A deck code is base64 over a stream of unsigned LEB128 varints:
//! `0x00, version(1), format, [heroes], [cards x1], [cards x2], [(card, n)]`,
//! optionally followed by a sideboard section (E.T.C. band members, Zilliax modules).

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

const B64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeckCode {
    /// 1 = Wild, 2 = Standard, 3 = Classic, 4 = Twist.
    pub format: u32,
    pub heroes: Vec<u32>,
    /// `(dbfId, count)`.
    pub cards: Vec<(u32, u32)>,
    /// `(dbfId, count, owner dbfId)`. These are not shuffled into the deck.
    pub sideboards: Vec<(u32, u32, u32)>,
}

impl DeckCode {
    pub fn total_cards(&self) -> u32 {
        self.cards.iter().map(|&(_, n)| n).sum()
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn varint(&mut self) -> Result<u32, String> {
        let mut value: u64 = 0;
        let mut shift = 0;
        loop {
            let byte = *self.buf.get(self.pos).ok_or("deck code ended early")?;
            self.pos += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 35 {
                return Err("malformed number in deck code".into());
            }
        }
        u32::try_from(value).map_err(|_| "number too large in deck code".to_string())
    }

    fn is_done(&self) -> bool {
        self.pos >= self.buf.len()
    }
}

pub fn decode(code: &str) -> Result<DeckCode, String> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = B64
        .decode(code.as_bytes())
        .map_err(|e| format!("not a deck code: {e}"))?;
    let mut r = Reader { buf: &bytes, pos: 0 };

    if r.varint()? != 0 {
        return Err("not a deck code (bad header)".into());
    }
    let version = r.varint()?;
    if version != 1 {
        return Err(format!("unsupported deck code version {version}"));
    }
    let format = r.varint()?;

    let n = r.varint()?;
    let heroes = (0..n).map(|_| r.varint()).collect::<Result<Vec<_>, _>>()?;

    let mut cards = Vec::new();
    for copies in [1, 2] {
        let n = r.varint()?;
        for _ in 0..n {
            cards.push((r.varint()?, copies));
        }
    }
    let n = r.varint()?;
    for _ in 0..n {
        let id = r.varint()?;
        cards.push((id, r.varint()?));
    }

    // The sideboard section is optional, and the main deck is what we track,
    // so a malformed sideboard is ignored rather than failing the whole code.
    let sideboards = read_sideboards(&mut r).unwrap_or_default();

    Ok(DeckCode { format, heroes, cards, sideboards })
}

fn read_sideboards(r: &mut Reader) -> Result<Vec<(u32, u32, u32)>, String> {
    let mut out = Vec::new();
    if r.is_done() || r.varint()? != 1 {
        return Ok(out);
    }
    for copies in [1, 2] {
        let n = r.varint()?;
        for _ in 0..n {
            let id = r.varint()?;
            out.push((id, copies, r.varint()?));
        }
    }
    let n = r.varint()?;
    for _ in 0..n {
        let id = r.varint()?;
        let copies = r.varint()?;
        out.push((id, copies, r.varint()?));
    }
    Ok(out)
}

/// Only the tests use this for now (round-tripping), but exporting a deck would.
#[cfg_attr(not(test), allow(dead_code))]
pub fn encode(deck: &DeckCode) -> String {
    fn put(out: &mut Vec<u8>, mut v: u32) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }
    let mut out = vec![0];
    put(&mut out, 1);
    put(&mut out, deck.format);
    put(&mut out, deck.heroes.len() as u32);
    for &h in &deck.heroes {
        put(&mut out, h);
    }
    let group = |n: u32| {
        let mut ids: Vec<u32> = deck.cards.iter().filter(|c| c.1 == n).map(|c| c.0).collect();
        ids.sort_unstable();
        ids
    };
    for n in [1, 2] {
        let ids = group(n);
        put(&mut out, ids.len() as u32);
        for id in ids {
            put(&mut out, id);
        }
    }
    let mut many: Vec<_> = deck.cards.iter().filter(|c| c.1 > 2).collect();
    many.sort_unstable();
    put(&mut out, many.len() as u32);
    for &&(id, n) in &many {
        put(&mut out, id);
        put(&mut out, n);
    }
    if !deck.sideboards.is_empty() {
        put(&mut out, 1);
        for n in [1, 2] {
            let mut sb: Vec<_> = deck.sideboards.iter().filter(|s| s.1 == n).collect();
            sb.sort_unstable();
            put(&mut out, sb.len() as u32);
            for s in sb {
                put(&mut out, s.0);
                put(&mut out, s.2);
            }
        }
        let mut sb: Vec<_> = deck.sideboards.iter().filter(|s| s.1 > 2).collect();
        sb.sort_unstable();
        put(&mut out, sb.len() as u32);
        for s in sb {
            put(&mut out, s.0);
            put(&mut out, s.1);
            put(&mut out, s.2);
        }
    } else {
        put(&mut out, 0);
    }
    base64::engine::general_purpose::STANDARD.encode(out)
}

/// Accepts what people actually paste: either a bare code, or Hearthstone's
/// export text (`### Name`, `# comment` lines, the code, more comments).
/// Returns the deck name if the paste had one.
pub fn parse_pasted(text: &str) -> Result<(Option<String>, String, DeckCode), String> {
    let mut name = None;
    let mut first_err = None;
    for line in text.lines().map(str::trim) {
        if let Some(n) = line.strip_prefix("###") {
            name = Some(n.trim().to_string());
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        for token in line.split_whitespace() {
            match decode(token) {
                Ok(deck) => return Ok((name, token.to_string(), deck)),
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
    }
    Err(first_err.unwrap_or_else(|| "no deck code found".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_reference_deck() {
        // The example deck from the HearthSim deckstring documentation.
        let d = decode("AAECAR8GxwPJBLsFmQfZB/gIDI0B2AGoArUDhwSSBe0G6wfbCe0JgQr+DAA=").unwrap();
        assert_eq!(d.heroes, vec![31]);
        assert_eq!(d.total_cards(), 30);
        assert_eq!(d.cards.len(), 18);
    }

    #[test]
    fn round_trips_with_sideboards() {
        let deck = DeckCode {
            format: 2,
            heroes: vec![7],
            cards: vec![(1, 1), (5, 2), (9, 2), (300, 1), (70_000, 3)],
            sideboards: vec![(11, 1, 300), (12, 2, 300)],
        };
        let mut back = decode(&encode(&deck)).unwrap();
        back.cards.sort_unstable();
        back.sideboards.sort_unstable();
        assert_eq!(back, deck);
    }

    #[test]
    fn accepts_hearthstone_export_text() {
        let text = "### My Hunter\n# Class: Hunter\n# Format: Wild\n#\n\
                    AAECAR8GxwPJBLsFmQfZB/gIDI0B2AGoArUDhwSSBe0G6wfbCe0JgQr+DAA=\n\
                    #\n# To use this deck, copy it to your clipboard...";
        let (name, _, deck) = parse_pasted(text).unwrap();
        assert_eq!(name.as_deref(), Some("My Hunter"));
        assert_eq!(deck.total_cards(), 30);
    }

    #[test]
    fn missing_padding_is_fine() {
        assert!(decode("AAECAR8GxwPJBLsFmQfZB/gIDI0B2AGoArUDhwSSBe0G6wfbCe0JgQr+DAA").is_ok());
    }
}
