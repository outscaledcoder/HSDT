# Feature parity with Hearthstone Deck Tracker

Built from HDT's source (v1.59.8, November 2026: its settings, overlay controls and log
handlers) and its installed copy. HDT's code is "All Rights Reserved", so nothing is
copied from it: it's only a reference for *what* HDT does. Everything here is written
from scratch, using the game's own logs and card data.

Legend: ✅ done · 🔨 in progress · ⏳ planned · ❌ not possible (reason given)

Last updated 19 November 2026. Next up, in order: Battlegrounds opponents' boards, then
the related-card features.

## Overlay

| Feature | HDT setting(s) | Status |
| --- | --- | --- |
| Overlay pinned to the Hearthstone window, click-through, scales with it (deck lists at HDT's fixed 217 × 34 bars) | `VisibleOverlay`, `OverlayPlayerScaling`, `OverlayOpponentScaling` | ✅ |
| Move overlay elements ("edit overlay" mode) | `PlayerDeckLeft/Top`, `OpponentDeckLeft/Top`, … | ✅ |
| Hide when Hearthstone isn't in front / in menus / spectating | `HideInBackground`, `HideInMenu`, `HideOverlayInSpectator` | ✅ (spectating: matched on the log lines Hearthstone writes for it; not yet seen in a real log here) |
| Opacity per panel | `PlayerOpacity`, `OpponentOpacity`, `SecretsOpacity` | ✅ (and size per panel) |
| Your deck: cards left, drawn greyed out | — | ✅ |
| Remove drawn cards instead of greying them | `RemoveCardsFromDeck` | ✅ |
| Highlight cards in hand / last drawn / discarded | `HighlightCardsInHand`, `HighlightLastDrawn`, `HighlightDiscarded` | ✅ |
| Draw chances | `HideDrawChances`, `HideOpponentDrawChances` | ✅ (hover) |
| Deck and hand counts, fatigue | `HidePlayerCardCount`, `HideOpponentCardCount` | ✅ |
| Cards shuffled in, face-down replacements | — | ✅ |
| Cards known to be on top / bottom of the deck | `HidePlayerCardsTop/Bottom` | ✅ (from Dredge, which shows which cards it looked at; a shuffle clears it) |
| E.T.C. / Zilliax sideboards | `HidePlayerSideboards` | ✅ (greyed out once the card is played) |
| Deck title and record on the overlay | `ShowDeckTitle`, `ShowDeckWins` | ✅ |
| Opponent: cards played from deck, created cards | `OpponentIncludeCreated` | ✅ |
| Opponent hand: turn drawn, mulligan, coin, returned, created-by, stolen | `HideOpponentCardAge`, `HideOpponentCardMarks` | ✅ in the opponent panel (the Coin is spotted even when it's dealt face down) |
| …drawn on the opponent's actual hand cards, as HDT does | `HideOpponentCardAge`, `HideOpponentCardMarks` | ✅ on by default (Settings: *…on their cards*); HDT's own badge and icons (read from its .exe), drawn-by and forged marks; positions measured in games; checked in live games |
| Link the opponent's deck (paste their code, track what's left) | `EnableLinkOpponentDeckInNonFriendly` | ✅ (Friendly games unless allowed everywhere; unlinked when the game ends) |
| Secrets helper with automatic elimination | `HideSecrets`, `AutoGrayoutSecrets`, `RemoveSecretsFromList` | ✅ |
| Turn timer and total time per player, alert | `HideTimers`, `TimerAlert`, `TimerAlertSeconds` | ✅ |
| Board attack totals | `HidePlayerAttackIcon`, `HideOpponentAttackIcon` | ✅ |
| Counters (corpses, spells cast, Herald, spell schools, …) | `HidePlayerCounters`, `HideOpponentCounters` | ✅ (corpses, spells cast, minions died, armor, healing, Hero Power uses, Herald, mana spent, spell schools, Jade Golem, Excavate tier; shown when the deck can use them, with the card that uses them as an icon. Hovering shows a panel of cards, e.g. the treasures the next Excavate can give) |
| Card images on hover | `OverlayCardToolTips` | ✅ |
| Game result notification | `ShowGameResultNotifications` | ✅ |
| Battery level | `ShowBatteryLife`, `ShowBatteryLifePercent` | ✅ |
| Card bar themes | `CardBarTheme`, `RarityCardGems` | ✅ (framed, dark, classic, minimal; cost gems coloured by rarity) |
| Active effects | `HidePlayerActiveEffects`, `HideOpponentActiveEffects` | ✅ (read from the enchantments the game puts on each player and hero, so no per-card list is needed; hover shows the card behind one) |
| Max resources widget | `HidePlayerMaxResourcesWidget`, `HideOpponentMaxResourcesWidget` | ✅ (max mana, max health and hand size when a card changes them) |
| Related cards (per-card "what this generates") | `HidePlayerRelatedCards`, `HideOpponentRelatedCards` | ⏳ partly possible: HDT keeps or downloads per-card data; an approximation from the card data is planned |
| Highlight synergies | `HidePlayerHighlightSynergies` | ⏳ partly possible, same reason |
| The Outfinder (pool of cards a random or Discover effect can give) | `OutfinderEnabled` | ⏳ partly possible: the pool can be worked out, but HDT's trait tags (removal, card draw…) come from HSReplay.net |
| Board entry order | `ShowBoardEntryOrder` | ✅ HDT's badges and layout; where minions are on screen comes from the log's on-screen copy (HDT reads the game's memory) |
| Mulligan guide (stats per card) | `EnableMulliganGuide` | ❌ HSReplay.net premium data |
| Opponent deck prediction | — | ❌ HSReplay.net archetype data |

## Game modes

| Feature | Status |
| --- | --- |
| Constructed (Ranked, Casual, Friendly, vs AI, Brawl) | ✅ |
| Arena: track games and runs | ✅ games and runs; runs are worked out from the games (same class until 3 losses or 12 wins), since the logs don't mark a new draft. No deck list in Arena: the overlay shows what you've drawn |
| Arena draft helper (Arenasmith), pick overlay | ❌ memory reading + HSReplay.net premium |
| Battlegrounds: minions by tier and tribe, turn counter, results | ✅ (Duos-only minions only in Duos, and only the lobby's tribes: HDT reads them from the game's memory; here they're worked out from the minions the game shows, once five tribes have turned up, with every tribe listed until then) |
| Battlegrounds minion book (every tier's minions as the game draws them, by type) | ✅ like the game's own book: tier shields, types, the minions in their frames, hovered instead of clicked (the overlay lets clicks through to the game) |
| Battlegrounds: opponents' last-seen boards | ✅ hover an opponent in the leaderboard: their board as your last combat with them began, and how many turns ago |
| Battlegrounds counters (Blood Gem, Eternal Knight, Undead, Beetles, free refreshes, gold next turn, Deity, …) | ✅ HDT's 17, for you, each shown when HDT would; read from the values the game keeps on your player and its hidden enchantments. Constructed counters, max mana and the game's bookkeeping enchantments are left out in Battlegrounds |
| Bob's Buddy combat simulator | ❌ closed-source DLL; a simulator is a project of its own |
| Battlegrounds hero/quest/trinket stats, comp guides, meta snapshot, tier 7 | ❌ HSReplay.net services |
| Mercenaries tasks and ability overlay | ❌ memory reading; mode is retired |

## App

| Feature | HDT setting(s) | Status |
| --- | --- | --- |
| Main window | — | ✅ HDT's layout and light theme: title bar commands, HDT's menu, deck picker (deck types, class buttons, HDT's deck rows, active deck, no-deck mode), My games, the deck's list and mana curve; Settings (HDT's tree) and Stats slide in; HDT's features not here keep a greyed or placeholder spot |
| Deck manager: list, import code/clipboard, rename, archive, delete, export code | — | ✅ |
| Auto-import all your decks when Hearthstone logs them, auto-select the one you queue | `ConstructedAutoImportNew`, `AutoDeckDetection` | ✅ (deck changes are kept as versions) |
| Mana curve, deck stats, matchups | — | ✅ |
| Game history with filters, notes, delete | `ShowNoteDialogAfterGame` | ✅ (plus a turn-by-turn log of each game) |
| Stats with filters (mode, format, time, class, opponent, coin, result) | `ConstructedStats*Filter` | ✅ (filters: mode, format, time, deck; split by opponent class, coin and deck. History also filters by result and opponent) |
| Which modes to record | `RecordRanked`, `RecordCasual`, … | ✅ (spectated games are never recorded) |
| Discard zero-turn games | `DiscardZeroTurnGame` | ✅ |
| Import decks and games from HDT | — | ✅ |
| Store each game's log (replay file) | `RecordReplays` | ✅ |
| Flash the taskbar when your turn starts | `TurnStartAction` | ✅ |
| Hotkeys | — | ✅ (show/hide overlay, edit overlay, bring the window back) |
| Start Hearthstone, close with Hearthstone, start with Windows | `StartHearthstoneWithHDT`, `CloseWithHearthstone`, `StartWithWindows` | ✅ |
| Card language | `SelectedLanguage` | ✅ |
| Rank, MMR, collection, reward-track XP | ❌ memory reading (HearthMirror, closed source) |
| HSReplay.net upload, collection sync, sign-in | ❌ needs HSReplay's API and account |
| Twitch extension | ❌ HSReplay/Twitch service |
| Plugins | ❌ HDT's are C#/.NET |
| Auto-update | ✅ from GitHub Releases (the repository set in Settings) |
| UI translations | ✅ the 14 card languages |
