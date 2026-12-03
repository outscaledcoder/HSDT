# Feature parity with Hearthstone Deck Tracker

Built from HDT's source (v1.60.7, November 2026: its 409 settings, every Settings page,
its menus, dialogs, overlay controls and log handlers) and its installed copy. HDT's
code is "All Rights Reserved", so nothing is copied from it: it's only a reference for
*what* HDT does. Everything here is written from scratch, using the game's own logs and
card data.

Legend: ✅ done · ≈ done, worked out differently (see the note) · ❌ not possible (reason given)

Last updated 2 December 2026.

## Overlay

| Feature | HDT setting(s) | Status |
| --- | --- | --- |
| Overlay pinned to the Hearthstone window, click-through, scales with it (deck lists at HDT's fixed 217 × 34 bars) | `VisibleOverlay`, `OverlayPlayerScaling`, `OverlayOpponentScaling` | ✅ |
| Move overlay elements ("unlock overlay") | `PlayerDeckLeft/Top`, … | ✅ |
| Hide when Hearthstone isn't in front / in menus / spectating; hide completely | `HideInBackground`, `HideInMenu`, `HideOverlayInSpectator`, `HideOverlay` | ✅ (spectating: matched on the log lines Hearthstone writes for it) |
| Hide the deck lists, the timers | `HideDecksInOverlay`, `HideTimers` | ✅ |
| Keep the lists after a game until the next | `KeepDecksVisible` | ✅ |
| Opacity and size per panel; the same size for both lists | `PlayerOpacity`, `OpponentOpacity`, `SecretsOpacity`, `UseSameScaling` | ✅ |
| Lists centred vertically | `OverlayCenterPlayerStackPanel`, `OverlayCenterOpponentStackPanel` | ✅ |
| Your deck: cards left, drawn greyed out or removed | `RemoveCardsFromDeck` | ✅ |
| Highlight cards in hand / last drawn / discarded | `HighlightCardsInHand`, `HighlightLastDrawn`, `HighlightDiscarded` | ✅ |
| Cards you created in your list | `ShowPlayerGet` | ✅ |
| Draw chances, deck and hand counts, fatigue | `HideDrawChances`, `HidePlayerCardCount`, … | ✅ |
| Cards known to be on top / bottom of the deck | `HidePlayerCardsTop/Bottom` | ✅ (from Dredge) |
| E.T.C. / Zilliax sideboards | `HidePlayerSideboards` | ✅ |
| Deck title and record on the overlay | `ShowDeckTitle`, `ShowDeckWins` | ✅ |
| Opponent: cards played from deck, created cards | `OpponentIncludeCreated` | ✅ |
| Opponent hand: turn drawn, mulligan, coin, returned, created-by, stolen — on their cards, as HDT draws them | `HideOpponentCardAge`, `HideOpponentCardMarks` | ✅ |
| Link the opponent's deck | `EnableLinkOpponentDeckInNonFriendly` | ✅ |
| Secrets helper with automatic elimination | `HideSecrets`, `AutoGrayoutSecrets`, `RemoveSecretsFromList` | ✅ |
| Turn timer and total time per player, alert | `HideTimers`, `TimerAlert`, `TimerAlertSeconds` | ✅ |
| Board attack totals | `HidePlayerAttackIcon`, `HideOpponentAttackIcon` | ✅ |
| Counters | `HidePlayerCounters`, `HideOpponentCounters` | ✅ all 66 of HDT's, named in the tracker's language, with HDT's cards for each (every printing) and its rules: shown for you when your deck has one of its cards, for the opponent once it counts enough and their class could have them. Among them C'Thun, Galakrond, Jade Golem, Excavate, Herald, Imbue, Pogo-Hopper, Chaotic Tendril, Elemental streak, Libram and Leyline discounts, Silver Hand Recruit buffs, Wheel of DEATH, Abyssal Curse, Kil'jaeden, cards drawn and played (this turn, this game), Dragons/Beasts/Deathrattles summoned, minions died, spell schools, minion types, Holy and 5+ Cost spells, blood runes, Y'Shaarj's mana, The Ceaseless Expanse, Anachronos's minions, Ashalon's adaptations, Animal Companion's upgrades, damage taken on your turns and the Deathwing discount |
| Card images on hover, with flavor text | `OverlayCardToolTips`, `ShowFlavorText` | ✅ |
| Game result notification, how long it stays | `ShowGameResultNotifications`, `NotificationFadeOutDelay` | ✅ |
| Battery level | `ShowBatteryLife`, `ShowBatteryLifePercent` | ✅ |
| Card bar themes, rarity gems | `CardBarTheme`, `RarityCardGems` | ✅ |
| Card animations | `OverlayCardAnimations` | ✅ |
| Active effects, max resources widget | `HidePlayerActiveEffects`, `HidePlayerMaxResourcesWidget`, … | ✅ |
| Board entry order | `ShowBoardEntryOrder` | ✅ |
| Related cards | `HidePlayerRelatedCards`, `HideOpponentRelatedCards` | ≈ from the card data: tokens, Choose One options, cards the text names (HDT writes a rule per card, e.g. Discover pools) |
| Highlight synergies | `HidePlayerHighlightSynergies` | ≈ from the cards' text, both ways ("a Deathrattle minion that costs (3) or less", "your Dragons", "a Fire spell", "Overloaded", "after your hero attacks"); HDT writes a rule per card |
| The Outfinder | `OutfinderEnabled`, `OutfinderUsePercentages` | ≈ the pool a Discover or random effect draws from, worked out from its text: size, types, costs, keywords. HDT's trait tags (removal, card draw) are HSReplay.net's. In-hand hover ❌ (needs the game's memory) |
| Mulligan guide | `EnableMulliganGuide`, `EnableMulliganGV2` | ≈ from your own games with the deck, not HSReplay.net's: over each card while you mulligan, its rank, your win rate with it in your opening hand and how often you keep it, placed as HDT places its own. The deck's page lists every card. Games recorded earlier get their opening hands from their saved logs |
| Opponent deck prediction | — | ❌ HSReplay.net archetype data |

## Deck and timer windows, streaming

| Feature | HDT setting(s) | Status |
| --- | --- | --- |
| Your deck, the opponent's and the turn timers in windows of their own | `PlayerWindowOnStart`, `OpponentWindowOnStart`, `TimerWindowOnStartup` | ✅ |
| On top (only while Hearthstone is in front), background colour, card pictures on hover | `WindowsTopmost`, `WindowsTopmostIfHsForeground`, `WindowsBackgroundHex` | ✅ |
| Capturable overlay for streaming software, colour key, masked when Hearthstone isn't in front | `ShowCapturableOverlay`, `StreamingOverlayBackground`, `MaskCapturableOverlay` | ✅ |
| Twitch extension | `SendTwitchExtensionData` | ❌ HSReplay/Twitch service |

## Game modes

| Feature | Status |
| --- | --- |
| Constructed (Ranked, Casual, Friendly, vs AI, Brawl) | ✅ |
| Arena: games and runs, Arena stats (wins per run, classes), rewards asked for when a run ends | ✅ runs are worked out from the games (same class until 3 losses or 12 wins) |
| Arena draft helper (Arenasmith), opponent packages | ❌ memory reading + HSReplay.net premium |
| Battlegrounds: minions by tier and tribe, turn counter, results, minion book | ✅ |
| Battlegrounds: the minion book between games, in the lobby | ✅ (`ShowMinionBrowserBetweenGames`) |
| Battlegrounds: opponents' last-seen boards | ✅ |
| Battlegrounds counters | ✅ HDT's 17 |
| Battlegrounds session recap: the lobby's tribes and those left out, the latest games with their final boards, between games too, in a window, reset | ✅ (`ShowSessionRecap*`); the rating (MMR) ❌ (the game's memory) |
| Bob's Buddy | ≈ a combat simulator of its own: attack order, Taunt, Divine Shield, Poisonous, Venomous, Windfury, Mega-Windfury, Reborn, summoning Deathrattles, the Deities, the Eternal Knights, Plaguerunner, the Undead's Attack bonus, Wildfire Elemental; other effects in combat are played as stats and named. On 85 real combats the most likely outcome was right in 77 |
| Battlegrounds hero/quest/trinket/comp stats, guides, meta snapshot, Tier 7, tavern markers | ❌ HSReplay.net services |
| Mercenaries | ❌ memory reading; mode is retired |

## Main window and decks

| Feature | HDT setting(s) | Status |
| --- | --- | --- |
| HDT's main window: title bar, menus, deck picker, My Games, deck list and curve, flyouts | — | ✅ |
| Deck editor: NEW deck of a class, EDIT DECK, CLONE, FROM LAST GAME; card search (with card text), cost/type/set filters, Wild, card limits; save over, as a new version or as a new deck | `CardDbIncludeWildOnlyCards`, `UseFullTextSearch` | ✅ |
| Notes, tags (edit, quick set, add, delete, reorder), tag filter (all/any), favourites first | `TagOperation`, `SortDecksFavoritesFirst` | ✅ |
| Deck sorting (last played, new first, last edited, most played, name, win rate, tag), by class | `SelectedDeckSorting`, `SortDecksByClass` | ✅ |
| Deck types: Arena (move to arena), Brawl (decks only played there) | — | ✅ |
| Version history, with changes, and putting an old list back | — | ✅ |
| Deck screenshot (save, copy) | — | ✅ |
| Import from web (any page with a deck code), update from web, open website | `TagDecksOnImport` | ✅ |
| Pasting a deck code into the window | `PasteImportingChoice` | ✅ |
| Export: deck code, card names | `ExportIncludeVersion` | ✅ |
| Show missing cards | — | ❌ needs the collection (memory reading or HSReplay.net) |
| Auto-import decks, auto-select the queued deck, follow Hearthstone's changes | `ConstructedAutoImportNew`, `AutoDeckDetection`, `ConstructedAutoUpdate` | ✅ |
| Use a deck when clicked | `AutoUseDeck` | ✅ |
| Show My Games, mana curve, news bar; deck names in capitals; date on decks | `ShowMyGamesPanel`, `ManaCurveMyDecks`, `DeckPickerCaps`, `SelectedDateOnDecks` | ✅ |
| Card pictures on hover in the window | `WindowCardToolTips` | ✅ |
| Themes (light, dark), accent colours, class icons (round, square), compact deck list | `AppTheme`, `AccentName`, `ClassIconStyle`, `DeckPickerItemLayout` | ✅ |
| Stats with filters, game history, notes, game log | `ConstructedStats*Filter` | ✅ |
| Keep a deck's games when deleting it | `KeepStatsWhenDeletingDeck` | ✅ |
| Discard games played with a deck of another class | `DiscardGameIfIncorrectDeck` | ✅ |
| Which modes to record, discard zero-turn games, keep game logs | `Record*`, `DiscardZeroTurnGame`, `RecordReplays` | ✅ |
| Note after each game, or once back in the menus | `ShowNoteDialogAfterGame`, `NoteDialogDelayed` | ✅ |
| Import decks and games from HDT | — | ✅ |

## Tracker

| Feature | HDT setting(s) | Status |
| --- | --- | --- |
| Tray icon (show, start Hearthstone, exit); close and minimize to the tray; start minimized | `CloseToTray`, `MinimizeToTray`, `StartMinimized` | ✅ |
| Start with Windows, start Hearthstone, close with Hearthstone | `StartWithWindows`, `StartHearthstoneWithHDT`, `CloseWithHearthstone` | ✅ |
| When your turn starts: nothing, flash Hearthstone, bring it to the front | `TurnStartAction` | ✅ |
| Friendly challenge alert | `ChallengeAction` | ❌ HDT reads challenges from the game's memory |
| Hotkeys: any key, any of HDT's 22 actions (toggles, edit deck, import, screenshots, note, start Hearthstone, stats, reload, close) | — | ✅ |
| Backups: one on the first start of each day (7 kept), by hand, restore, delete | — | ✅ |
| Folders: data, Hearthstone, logs, pictures | — | ✅ |
| Card language, window language (14) | `SelectedLanguage` | ✅ |
| Auto-update | — | ✅ from GitHub Releases |
| Rank, MMR, collection, reward-track XP | — | ❌ memory reading (HearthMirror, closed source) |
| HSReplay.net upload, collection sync, sign-in | `HsReplayAutoUpload`, `SyncCollection` | ❌ needs HSReplay's API and account |
| Plugins | — | ❌ HDT's are C#/.NET |
