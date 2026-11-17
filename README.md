# hs-tracker

A Hearthstone deck tracker overlay written in Rust, in the spirit of Hearthstone Deck
Tracker. Like HDT, it works by reading the game's log files. It never touches the game's
memory.

Two small always-on-top panels:

- **Your deck** (right): what's left in your deck. Cards you've drawn are greyed out,
  cards shuffled in during the game are listed under "Created", and hovering a card
  shows the chance of drawing it next.
- **Opponent** (left): the cards they've played or revealed from their deck, plus
  generated cards they've played, with their hand and deck counts.

## Using it

```
cargo run --release
```

- **First start:** turns on the `Power` and `Decks` logs in
  `%LOCALAPPDATA%\Blizzard\Hearthstone\log.config` (it only adds missing sections and
  keeps a `log.config.bak`). If Hearthstone was open, restart it once.
- **Your deck:** picked up from `Decks.log` when you press Play. You can also paste a
  deck code with ⚙ → *Import deck code*. The deck is remembered between runs. Without a
  deck list, your panel shows the cards you've drawn so far.
- **Moving the panels:** drag them by their header. Positions are remembered.
- Hearthstone has to run in its normal (borderless) fullscreen or windowed mode for the
  overlay to show on top of it.

Options:

| Option | What it does |
| --- | --- |
| `--deck <CODE>` | Track this deck code |
| `--hs-dir <DIR>` | Hearthstone install folder, if it isn't found automatically |
| `--power-log <FILE>` | Follow a specific `Power.log` |
| `--replay <FILE>` | Print what the tracker sees in a log, then exit (use a debug build: release builds have no console) |

Data lives in `%LOCALAPPDATA%\hs-tracker`: the card database from
[HearthstoneJSON](https://hearthstonejson.com) (refreshed daily), cached card art, and
`deck.txt`.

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
| `logs.rs` | Finds `<Hearthstone>\Logs\Hearthstone_<timestamp>\` (a new folder per launch), tails `Power.log` and `Decks.log`, edits `log.config` |
| `power.rs` | Turns `GameState.*` log lines into events. The duplicate `PowerTaskList.*` lines are skipped |
| `game.rs` | Rebuilds every entity and its tags from those events |
| `tracker.rs` | Works out what each panel lists |
| `watcher.rs` | Background thread that follows the logs and updates the shared state |
| `ui.rs`, `tiles.rs` | The egui overlay, and card art downloads with a disk cache |
| `cards.rs`, `deckstring.rs` | Card database, and deck code decoding |

Two rules carry most of the tracking:

- **Which player is you:** the first card revealed (`SHOW_ENTITY`) while in hand.
  Only your own mulligan hand and draws are revealed in hand; the opponent's cards are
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

`cargo test` covers the parser, the game state, deck codes and the log tailer.

## Not done yet

- Battlegrounds and Mercenaries are ignored. Arena and Twist should work, but haven't
  been tried.
- The `Decks.log` parsing follows the documented format, but hasn't been checked
  against a real file from this client yet. If your deck isn't picked up after
  restarting Hearthstone, import it with ⚙ instead.
- Card names are English (`LOCALE` in `cards.rs`).
- No click-through mode, opponent hand tracking (e.g. which turn each card was drawn),
  or stats.
