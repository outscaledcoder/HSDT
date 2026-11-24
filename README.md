# hs-tracker

A Hearthstone deck tracker written in Rust, with the features of Hearthstone Deck
Tracker (HDT). Like HDT, it works by reading the game's log files; it never touches the
game's memory. [docs/HDT-PARITY.md](docs/HDT-PARITY.md) lists every HDT feature and
where this tracker stands on it.

## What it shows

### On the game

A click-through overlay laid over the Hearthstone window, scaled with it, except the deck
lists: like HDT's, their card bars are 217 × 34 at 100% whatever the window's size (a
long list shrinks to fit). Every part can be dragged elsewhere, resized, faded or hidden.

- **Your deck:** what's left in it. Drawn cards are greyed out (or removed). Cards in
  your hand are outlined, the last card you drew is marked, and discarded cards are
  tinted red. Hovering a card shows the chance of drawing it next and a picture of it.
  Extra sections list cards known to be **on top or at the bottom** of your deck (from
  Dredge), cards **created** and shuffled in (including face-down ones), and **E.T.C. /
  Zilliax sideboards**. A bar at the bottom shows your hand and deck counts.
- **Opponent:** the cards they've played from their deck, cards they created, and cards
  known to be in their deck. **On each card in their hand**, HDT's marker (or the same in
  the panel, if you prefer): the turn it arrived, an icon if it's the Coin, a mulligan
  replacement or a kept card, a returned, created, forged one or one **drawn by** a card;
  and a picture of the card itself when it's known, else of the card that created or drew
  it, so you can tell what kind of card it is. Hover it to see that card. Paste their
  deck code to **link their deck** and see what's left of it.
- **Secrets:** the enemy's face-down secrets and what each can still be. Secrets are
  ruled out as you do things that would have set them off.
- **Next to each hero:** board attack, fatigue, counters the deck cares about (corpses,
  spells cast, Herald, spell schools, the next **Excavate** treasure, …), **max mana /
  max health / hand size** when a card changes them, and **active effects** ("costs (3)
  less", extra attack…). A counter shows the card that cares about it as a round icon;
  hovering it opens a panel of its cards (for Excavate, the treasures the next dig can
  give). Hover an effect to see the card behind it.
- **Turn timer** with each player's total time, turning red near the end of your turn.
- **Battlegrounds:** your tavern tier and turn, and the minions of each tier by tribe.
- A message with the result when a game ends, and optionally your battery level.

The default bar style, **Framed (HDT)**, is HDT's dark theme: if HDT is installed, the
bars, the hand/deck counter box, the draw-chance boxes and the hand markers are drawn
from **HDT's own pictures** in its install (the theme folders, and the pictures built
into HearthstoneDeckTracker.exe; read while running, never copied into this project),
laid out as HDT lays them out, in HDT's font (Chunkfive, bundled under the SIL Open Font
License, see `assets/fonts`). Created cards sit in the list with HDT's gift icon; new
cards grow in, changed counts flash, and cards that leave flash and fade out, as in HDT.
Without HDT, the tracker draws a copy of the same.
On first start it copies HDT's overlay settings (where the lists sit, their size, what
they show); Settings → *Copy HDT's overlay settings* does it again. A **mana crystal**
(optionally tinted by rarity) can replace HDT's cost box. The other bar styles are Dark,
Classic and Minimal. The deck's name can be shown above your list (Settings → *Deck name*).

### The tracker window

- **Home:** whether Hearthstone and its logs were found, the game in progress, the deck
  being tracked, linking the opponent's deck, recent games.
- **Decks:** every deck Hearthstone has shown, plus pasted ones. Search, rename,
  archive, delete, copy the deck code, track a deck. Each shows its list, mana curve
  and record against each class. Changed decks keep their earlier lists.
- **History:** every game, filtered by mode, time, format, deck, result or opponent.
  Add notes, delete games, or read a turn-by-turn log of a game.
- **Stats:** win rates overall, going first or with the Coin, by opponent class and by
  deck; Arena runs; Battlegrounds placements.
- **Settings:** everything above can be turned on or off. Also: which modes to record,
  card language (14 languages), start with Windows, close with Hearthstone, hotkeys, and
  importing your decks and games from HDT.

## Getting started

```
cargo run --release
```

Or build once with `cargo build --release` and run `target\release\hs-tracker.exe`.

- **First start:** the tracker turns on the `Power`, `Decks` and `LoadingScreen` logs in
  `%LOCALAPPDATA%\Blizzard\Hearthstone\log.config` (it only adds missing sections, and
  keeps the old file as `log.config.bak`). If Hearthstone was open, restart it once.
- **Your deck** is picked up when you press Play, and every deck is added when
  Hearthstone shows your collection. You can also paste a deck code on the Decks tab.
  Coming from HDT? Settings → Data → *Import from Hearthstone Deck Tracker*.
- **Moving things:** press **Ctrl+Shift+E** (or *Edit overlay* in the window), drag the
  outlined parts, and press it again when done. Size and opacity are in Settings.
- Hearthstone has to run in windowed or borderless fullscreen mode for the overlay to
  show on top of it.

| Hotkey | Does |
| --- | --- |
| Ctrl+Shift+O | Show or hide the overlay |
| Ctrl+Shift+E | Move overlay elements |
| Ctrl+Shift+H | Bring the tracker window back |

The hotkeys can be changed in Settings.

| Option | What it does |
| --- | --- |
| `--deck <CODE>` | Track this deck code |
| `--hs-dir <DIR>` | Hearthstone install folder, if it isn't found automatically |
| `--power-log <FILE>` | Follow a specific `Power.log` |
| `--replay <FILE>` | Print what the tracker sees in a log, then exit (use a debug build: release builds have no console) |

## Your data

Everything lives in `%LOCALAPPDATA%\hs-tracker`:

| File | Holds |
| --- | --- |
| `settings.json` | Your settings and where you put each overlay element |
| `decks.json`, `deleted_decks.json` | Your decks, and Hearthstone decks you deleted (so they aren't added back) |
| `games.json` | Your game history |
| `replays\` | Each game's log, gzipped, for the turn-by-turn view |
| `cards.<language>.json`, `tiles\`, `renders\` | Card data from [HearthstoneJSON](https://hearthstonejson.com) (refreshed daily), and the card pictures downloaded so far |

## Building on Windows with the GNU toolchain

`.cargo/config.toml` makes the `x86_64-pc-windows-gnu` toolchain work without installing
MinGW or Visual Studio. Modern Windows crates need a `dlltool` that the toolchain's
bundled MinGW can't supply, so the config uses LLVM's `dlltool` and `lld` instead, both
from rustup. One-time setup:

```powershell
rustup component add llvm-tools
$bin = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin"
New-Item -ItemType HardLink -Path "$bin\llvm-dlltool.exe" -Target "$bin\llvm-ar.exe"
```

The paths in `.cargo/config.toml` are for this machine. With the MSVC toolchain, or a
full MinGW on `PATH`, delete that file. For the same reason the project uses the OS's
TLS (`native-tls`) rather than rustls, which would need a C compiler.

## How it works

| File | Role |
| --- | --- |
| `logs.rs` | Finds `<Hearthstone>\Logs\Hearthstone_<timestamp>\` (a new folder per launch), tails the logs, edits `log.config`, reads decks from `Decks.log` |
| `power.rs` | Turns `GameState.*` lines from `Power.log` into events. The duplicate `PowerTaskList.*` lines are skipped |
| `game.rs` | Rebuilds every entity and its tags from those events, plus what the overlay needs on top: turns and clocks, plays, where hand cards came from, Dredge, the enemy's secrets |
| `tracker.rs` | Works out everything the overlay shows from the game, your deck and the card data |
| `secrets.rs`, `counters.rs` | The secrets helper and the counters |
| `record.rs`, `store.rs` | Turning a finished game into a history entry; saving decks, games and replays |
| `watcher.rs` | Background thread that follows the logs and updates the shared state |
| `cards.rs`, `deckstring.rs` | Card data, and deck codes |
| `settings.rs`, `platform.rs` | Settings; Windows-specific parts (the Hearthstone window, hotkeys, battery, start with Windows) |
| `hdt_import.rs`, `replay.rs` | Importing from HDT; `--replay` and the turn-by-turn game log |
| `ui/` | The overlay, the tracker window, card bars and card pictures (egui) |

What carries most of the tracking:

- **Which player is you:** the first card revealed (`SHOW_ENTITY`) while in hand. Only
  your own mulligan hand and draws are revealed in hand; the opponent's cards are
  revealed as they leave it.
- **Which cards were in a deck from the start:** cards created in a deck before the
  game's first `BLOCK_START`. Everything after that was generated during the game.
  - **Reconnects:** when Hearthstone puts you back into a game (the game entity is
    created with a turn number), it re-creates every card where it is now. Then any
    card without a creator tag counts, because generated cards (even The Coin) carry
    one.
  - **Replaced cards:** a deck card that gains a creator tag while still in the deck
    was replaced face down (e.g. The Fires of Zin-Azshari) and no longer counts as
    the original. The tracker can't tell which list entries those were, so it greys
    the list out when no originals are left, and otherwise says the counts may be
    too high.
- **The opponent's Coin** is created face down, with nothing to identify it. But it's
  the only card created straight into a hand before the mulligan: every other opening
  card is dealt from the deck.
- **Top and bottom of your deck:** Dredge copies the bottom three cards for its choice
  (the copies point back at the deck cards), then reveals the chosen card in place.
  That one is now on top; the others stay at the bottom. A shuffle forgets both.
- **Secrets** are ruled out only when we're sure: an action on our turn that would have
  set a secret off, with no secret going off during it. A full enemy board spares the
  secrets that summon something, since they had no room to.
- **Active effects** are the enchantments the game attaches to a player or their hero,
  so every card's effects show up without a list of them. Ones with no card text are
  the game's own bookkeeping and are left out.
- **Spectating** is announced on its own lines in `Power.log`. Spectated games aren't
  recorded.
- **The overlay window:** to let clicks through, winit makes the window "layered" but
  never sets that up, and Windows then stops showing new OpenGL frames. `platform.rs`
  sets it up the way GLFW does, every frame.

`cargo test` covers the parser, the game state (reconnects, mulligans, Dredge, the Coin,
discards, secrets), the overlay's lists, deck codes, the store and the log tailer.
`--replay` on a real `Power.log` is the quickest way to check a change against real
games.

## Limits

- **Not possible from the logs:** HDT's features that use HSReplay.net's data (the
  Mulligan Guide, deck prediction, Battlegrounds stats and comps, Tier 7), or read the
  game's memory (rank and MMR, collection, the Arena draft, the experience counter).
- **Not yet seen in a real log here:** spectator mode (matched on the lines Hearthstone
  is known to write). **Arena:** the draft isn't logged, so there's no deck list (the
  overlay shows what you've drawn), and runs are worked out from your games (same class
  until 3 losses or 12 wins).
- **Still to do:** Battlegrounds opponents' last-seen boards, HDT's Outfinder,
  related cards and synergy highlighting, auto-update, and translations of the window.
