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
  tinted red. Hovering a card shows the chance of drawing it next and a picture of it,
  with its **related cards** beside it (on the opponent's list too): the tokens and Choose
  One options it makes and the cards its text names, worked out from the card data.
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
- **Secrets:** HDT's list of card bars for what the enemy's face-down secrets can still
  be. Secrets are ruled out (darkened, or left out) as you do things that would have set
  them off.
- **By each hero, as in HDT** (same look, same places, scaled with the window):
  **counters** the deck cares about: all 66 of HDT's (corpses, spells cast, Herald,
  spell schools, the next **Excavate** treasure, C'Thun, Galakrond, Imbue, Pogo-Hopper,
  the Elemental streak, Libram discounts, cards drawn this turn, Dragons summoned,
  Anachronos, Animal Companion's upgrades, …) as pills with the card's art, named in the
  tracker's language, hovering one shows its cards; **active effects** ("costs (3) less", extra attack…) as framed squares with the
  card behind each; **max mana / max health / hand size** when a card changes them, with
  HDT's icons; the **board's attack**; and fatigue.
- **Mulligan guide**, from your own games with the deck (HDT's shows HSReplay.net's
  statistics): over each card while you mulligan, its rank among the deck's cards, your
  win rate with it in your opening hand and how often you keep it. The deck's page lists
  the same for every card. Games recorded before this version get theirs from their
  saved logs.
- **Board entry order** (off unless turned on, like HDT): a number on each minion and
  weapon for the order it came into play.
- **Turn timer** (HDT's): the time left in the turn and each player's total.
- **Battlegrounds:** your tavern tier and turn; hovering a tier lists its minions as card
  bars by tribe. The **book button** opens a minion book exactly where and as the game
  shows its own: tier shields on the left, the lobby's minions in the game's frames
  (attack, health, tier, effect marks) grouped by type, and the types on the right; hover
  a shield or a type to pick it, and run the cursor along the groove on the right to
  scroll. The minion frames and tier shields are HDT's pictures, read from its install.
  The book's frame, the type emblems and the button are the game's, saved from your
  screen into the tracker's data folder (`pictures\`), and drawn when they aren't there;
  emblems are saved per tribe, so a tribe not seen in the game's book yet is a minion
  picture in a ring. Hovering an opponent in the leaderboard shows **their board when you last
  fought them** (each minion's art, attack and health, golden, taunt, divine shield,
  reborn, venomous, windfury) and how many turns ago that was. By your hero, HDT's
  **Battlegrounds counters** instead of the usual ones: what a Blood Gem gives, the
  next Eternal Knight, Beetle and Ancestral Automaton, the Undead attack bonus, free
  refreshes, gold next turn, Tavern spell and Elemental buffs, the Deity's size and
  more, each once it matters.
- **Bob's Buddy** (Battlegrounds): as each combat starts, it's played out 2,000 times
  and the chances to win, tie and lose (and of either hero dying) show at the top of the
  game, with the average damage on hover; while shopping, the last combat's. Attack
  order, Taunt, Divine Shield, Poisonous, Venomous, Windfury, Mega-Windfury, Reborn,
  Deathrattles that summon minions, the Deity waking as Aberrations die (C'Thun, N'Zoth,
  Y'Shaarj), the Eternal Knights (with their Summoner and Tycoon), Plaguerunner, the
  Undead's Attack bonus for the game and Wildfire Elemental are simulated; other effects
  in combat are played as stats and keywords and named under ⚠ (effects only in the
  shop aren't). On 85 real combats the most likely outcome was right in 77.
- **Battlegrounds session recap:** the lobby's tribes and those left out, and the
  session's games (hero, place, a crown for a win; hover one for its final board). In
  games, in the lobby between games (with the minion book), or in a window of its own.
- **Synergies** (your list): hovering a card outlines the cards in your deck it works
  with, both ways: those its text names ("a Deathrattle minion that costs (3) or less",
  "your Dragons", "a Fire spell", "Overloaded", "after your hero attacks"), and those
  whose text names it (hover a Dragon for the cards that care about Dragons).
- **The Outfinder:** by a Discover or random card's picture, the pool it draws from: how
  many cards, their types, costs and keywords.
- The card's **flavor text** under its picture, if wanted.
- A message with the result when a game ends, and optionally your battery level.
- **HDT's deck windows:** your list, the opponent's and the turn timers can each have a
  window of their own (on top, or only while Hearthstone is in front; background colour
  of your choice), and the **capturable overlay** draws the whole overlay in a window the
  size of Hearthstone's on a colour key, for streaming software.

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

Laid out and styled like HDT's main window (MahApps' light or dark theme, with HDT's
accent colours, Segoe UI): its own title bar with **settings**, **discord** and **help**, HDT's menu
(NEW, DECK, IMPORT, EXPORT, STATS, HSREPLAY, REPLAYS, PLUGINS), then three columns:

- **The deck picker:** deck types (All, Standard, Wild, Twist, Arena, Dungeon, Brawl),
  HDT's sort and filter (last played, new first, last edited, most played, name, win
  rate, tag; by class; favourites first; tags with all/any) and search, the class
  buttons in HDT's round or square class pictures (and archived), your decks in HDT's
  rows or one line each, and the active deck with **no-deck mode** under them.
  Right-click a deck for its menu. Decks are every deck Hearthstone has shown, plus
  imported and built ones; changed decks keep their earlier lists.
- **My games:** the record with the deck as a ring and its latest games (HSReplay.net's
  global statistics box above it is kept as a placeholder).
- **The deck:** START HEARTHSTONE while it isn't running, the deck's cards as the
  overlay's bars, and the mana curve.

HDT's **deck editor** (NEW, EDIT DECK, CLONE, IMPORT › FROM LAST GAME): the cards to
pick from with a search (in card text too) and cost, type and set filters, Wild cards,
card limits, the deck with its count, and saving over the list, as a new version or as
a new deck. Decks get **notes** and **tags**, a **version history** (what each version
changed, and putting an old list back), a **screenshot** (saved as a picture or copied),
**import from any web page** that shows a deck code (and update from it), and moving to
Arena. Pasting a deck code into the window imports it.

As in HDT, **Settings** and **Stats** slide in over it. Settings has HDT's tree
(HSReplay.net, Overlay, Tracker, Content Creation) with a search box; the overlay's
options, which modes to record, card and window language (14 languages each), start
with Windows or minimized, the **tray icon** (close and minimize to it), starting
Hearthstone, what happens when your turn starts, HDT's **hotkeys** (any key, any of its
22 actions), **backups** (one a day, seven kept; by hand; restore), the theme and
accent, **updates**, and importing your decks and games from HDT are in it. Stats has an overview (win rates overall, going first or with
the Coin, by opponent class and by deck; Arena runs; Battlegrounds placements) and the
games (filtered by mode, time, format, deck, result or opponent; notes, delete, a
turn-by-turn log of a game). Arena stats show the wins per run from 0 to 12, each
class, and the **rewards** each run gave (asked for when a run ends).

HDT's features this tracker can't have keep their place in the window (greyed in the
menus, a page saying so in Settings): HSReplay.net sign-in, replay uploads and
statistics, collection syncing and missing cards, plugins, Discord and Twitch.

### Updates

The tracker updates itself from **GitHub Releases** of its repository
([outscaledcoder/HSDT](https://github.com/outscaledcoder/HSDT); another can be set in
Settings › Tracker › System). At each start (or *Check now*) it looks at the latest
release; if its version is newer, *Install and restart* downloads the release's `.exe`,
swaps it in for the running one (which is deleted at the next start) and restarts.

To publish a version: raise `version` in `Cargo.toml`, commit, and push a tag
`v<version>` (e.g. `git tag v0.2.0 && git push origin v0.2.0`). The **Release** workflow
(`.github/workflows/release.yml`) checks the tag against `Cargo.toml`, runs the tests,
builds `hs-tracker.exe` and attaches it to a new release, with its SHA-256 beside it
(`hs-tracker.exe.sha256`) and at the top of the release notes.

### The website

`site/` is the tracker's website, one page per part of the tracker: the home page
(`index.html`), `overlay`, `counters`, `mulligan`, `battlegrounds`, `decks`, `download`,
`help` and `whats-new`, plus `404.html`. They share `style.css` and `main.js`, and link to
each other with clean addresses (`/counters`, not `/counters.html`). The top bar and the
footer are written out in each page, so a change to them goes in every file, and so does
`sitemap.xml` when a page is added. The download buttons point at the latest release's
`.exe` (the repository is set on each page's `<html data-repo="owner/repo">`), and the
download page shows the SHA-256 GitHub lists for it, as a PowerShell line that checks
the downloaded file.

- **A new release:** add its notes at the top of `whats-new.html`, set the version on
  its `data-newer` (until then, the page says a newer version is out and links to its
  notes on GitHub), and change the notice in each page's top bar.
- **Pictures** are WebP; `img/og/` holds each page's 1200 × 630 picture for links shared
  on social sites and chats.
- **Fonts** are cut down to the characters the pages use, as WOFF. *HST Slab* is
  ChunkFive renamed, as its licence asks of a changed copy. A character added outside
  Latin and common punctuation needs the fonts cut again from the originals: ChunkFive
  is in `assets/fonts/`, and Outfit comes from its project (github.com/Outfitio/Outfit-Fonts).
- **`_headers`** tells Cloudflare how long browsers keep files: a year for fonts (so a
  changed font needs a new file name), a week for pictures, and pages, `style.css` and
  `main.js` checked on every visit.

It's hosted on **Cloudflare Pages** at https://hsdt.pages.dev (project `hsdt`): to
publish a change, run `npx wrangler pages deploy site --project-name hsdt --branch
master` (after `npx wrangler login` once). To preview it, run `npx wrangler pages dev
site`: opening the files straight from the disk breaks the links between pages.

### Translations

The window's text is in `assets/i18n/`: `keys.txt` lists every English phrase, and
`<locale>.json` maps each to that language (`{}` marks a blank filled in when shown).
A phrase missing from a table shows in English; `cargo test` checks that every table
covers every phrase and keeps its blanks.

## Getting started

```
cargo run --release
```

Or build once with `cargo build --release` and run `target\release\hs-tracker.exe`.

- **First start:** the tracker turns on the `Power`, `Decks` and `LoadingScreen` logs in
  `%LOCALAPPDATA%\Blizzard\Hearthstone\log.config` (it only adds missing sections, and
  keeps the old file as `log.config.bak`). If Hearthstone was open, restart it once.
- **Your deck** is picked up when you press Play, and every deck is added when
  Hearthstone shows your collection. You can also paste a deck code: IMPORT › *From deck code*.
  Coming from HDT? Settings › Tracker › Importing › *Import from Hearthstone Deck Tracker*.
- **Moving things:** press **Ctrl+Shift+E** (or Settings › Overlay › General › *Unlock
  overlay*), drag the outlined parts, and press it again when done. Size and opacity are
  in Settings › Overlay › Windows.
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
| `arena_rewards.json` | What each Arena run gave |
| `backups\` | The daily backups (seven kept) and those made by hand |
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
- **The mulligan:** the opening hands are dealt before the game's step becomes
  `BEGIN_MULLIGAN`, so a card drawn between that and the first turn replaces one sent
  back. (Hearthstone draws each replacement just before the card it replaces goes back,
  so the order of the two can't tell them apart.)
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
  Mulligan Guide's global statistics, deck prediction, Battlegrounds stats and comps,
  Tier 7), or read the game's memory (rank and MMR, collection, the Arena draft, the
  experience counter).
- **Not yet seen in a real log here:** spectator mode (matched on the lines Hearthstone
  is known to write). **Arena:** the draft isn't logged, so there's no deck list (the
  overlay shows what you've drawn), and runs are worked out from your games (same class
  until 3 losses or 12 wins).
- **Related cards** are worked out from the card data (tokens and Choose One options by
  card ID, the uncollectible cards of the set its text names, and the collectible cards
  it names in full, like Rehgar Earthfury's Lightning Bolt). HDT writes a rule for
  each card, so its lists also have what a Discover can offer, all of Ysera's Dream cards
  and the like, which the card data doesn't say.
- **Synergies and the Outfinder** read the card's text (English card data): what it
  names ("a Deathrattle minion", "your Dragons", "Discover a 1-Cost spell"). HDT writes a
  rule for each card, and adds HSReplay.net's card traits to the Outfinder.
- **Bob's Buddy** simulates the common combat mechanics and some cards; minions with
  other effects in combat (most Avenge, Rally, "whenever" and "after" triggers, other
  Deathrattles) are played as their stats and keywords and listed, so the odds are a
  guide when there are many. Telling shop effects from combat ones reads the card text,
  so the list is longest in languages other than English.
