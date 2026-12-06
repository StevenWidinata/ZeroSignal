# Zero Signal roadmap and decisions

This file keeps agreed decisions so they survive across work sessions.
Workflow rules: ask the owner before deciding anything unclear; small commits
prefixed `feat:` / `fix:` / `refactor:`; one branch per feature group, pushed
after each commit; after a branch passes all tests it is fast-forward merged
into `main` (owner approved this).

## Phase 1 (done, merged into main)

- Shared economy: coins, tokens, XP/levels, 1,000 coin daily cap, `wallet_ledger`.
- Character: 23 slots, 158 items (`shared/character_items.json`), wardrobe, 3
  outfit presets, coin shop, mystery box, token wheel, public profiles.
- Tic-Tac-Toe: vs AI (Easy, Medium, unbeatable Hard) and vs friend; boards,
  faces, private photo face (`shared/tic_tac_toe_items.json`).
- Whack-a-Mole: coming-soon card only.

## Phase 2 (done, merged into main)

Branches, each merged into `main` after tests pass:
`feat/daily-rewards`, `feat/achievements`, `feat/music`, `feat/accessibility`.

### Daily day boundary
- Everything daily resets at **00:00 WIB (UTC+7)**: login reward, quests and
  the daily coin cap. The cap currently resets at 00:00 UTC and must move.

### Daily login reward (`feat/daily-rewards`, done)
- 7-day streak: day 1 = 10 coins, 2 = 15, 3 = 20, 4 = 25, 5 = 30, 6 = 40,
  7 = 100 coins + 1 token. After day 7 the streak restarts at day 1.
- Missing a day resets the streak to day 1.
- A pop-up with a "Claim" button appears when you open the site.
- Login rewards do **not** count toward the daily coin cap.

### Daily quests (`feat/daily-rewards`, done)
- 3 random quests per day from a pool of 12 (listed in README), e.g. "Win 2
  Connect Four games vs Medium or harder", "Play 3 Tic-Tac-Toe games vs the
  AI", "Score 5,000 in Sling Squad", "Win a series without undo", "Open a
  mystery box".
- Each pays 20 to 60 coins + XP via a **Claim** button. Claiming all 3 gives
  a bonus token. Quest coins don't count toward the daily cap.
- Only server-verified results count. 1 free reroll per day that swaps
  **one** unfinished quest.
- Shown both as a Hub panel and on the `/quests` page (nav badge when ready).

### Achievements (`feat/achievements`, done)
- 25 one-time achievements (listed in README), progress computed live from
  verified data, so old progress counts. Claim button pays coins + equal XP
  and a title. Locked ones are visible with progress bars.
- Every achievement gives its own title (25 new achievement-only titles).
- Every title has a tier by how hard it is: bronze (color), silver (+ icon),
  gold (+ glow), mythic (+ animation). Existing titles get tiers by rarity.
- "Legend" already existed (level 30), so the level-25 title is "Living Legend".
- Shown on `/achievements`, the public profile, wardrobe and leaderboards.

### Background music (`feat/music`, done)
- Chiptune generated in code (Web Audio), no music files.
- 3 tracks: hub, calm (Tic-Tac-Toe / Connect Four), upbeat (Sling Squad).
- Separate music on/off + volume in Settings. Default **on at 40%**, starting
  after the first click (browsers block autoplay).

### Colorblind mode (`feat/accessibility`, done)
- One "colorblind-friendly" switch (option a): color-safe palette everyone can
  tell apart, plus shapes on top of colors (e.g. marks on Connect Four chips).

### Tutorials (`feat/accessibility`, done)
- Short 3–4 step "how to play" the first time each game is opened, plus a "?"
  button to see it again. Seen tutorials are remembered in the browser.

## Phase 3: Whack-a-Mole + settings (agreed 2026-11-11, in progress)

Status: `feat/whack-a-mole` (v1), `feat/minefield`, `feat/settings-plus`, `feat/stats`, `feat/whack-a-mole-extras` and `feat/2048` done and merged.

Owner said "go with your picks" for the 10 ideas. Branch order:
`feat/whack-a-mole` → `feat/settings-plus` → `feat/whack-a-mole-extras`.

### Whack-a-Mole v1 (`feat/whack-a-mole`, done): ideas 1, 2, 3, 9, 10
- **Setup screen before each round:** mode, grid size (3×3 or 4×4).
- **Modes:** Classic (60 s), Frenzy (30 s, faster and shorter moles),
  Survival (no clock, 3 lives, gets faster, max 5 min), Daily Challenge
  (Classic rules, 3×3, same moles for everyone that WIB day, its own
  leaderboard for today).
- **Moles:** normal 100, ninja 150 (very short), helmet 250 (2 hits),
  golden 500 (rare), bomb (don't hit: −300, or −1 life in Survival; breaks
  the combo), ice (+3 s on timed modes, +1 life in Survival, max 3).
  Every kind has its own shape/icon, so colorblind players can tell them apart.
- **Combo:** streak ×1.5 at 5 hits in a row, **FEVER ×3** at 10+ (board
  glows). An empty tap, bomb hit or escaped mole ends the streak.
  Survival: an escaped normal/ninja/helmet mole costs a life.
- **4×4 grid** pays ×1.2 score. Keyboard: 1–9 (3×3, numpad layout),
  `1234 / QWER / ASDF / ZXCV` (4×4). Mouse and touch work everywhere.
- **Anti-cheat:** `POST start` gives a run id + seed; both sides build the
  same mole schedule from the seed (same PRNG in TS and Rust). The client
  sends only taps `(ms, hole)`; the server replays them, checks timing
  (sorted, inside the round, ≥ 40 ms apart, real time ≥ round length) and
  computes the score. One finish per run; runs expire after 15 min.
- **Rewards:** same formula as Sling Squad (1 coin / 1,000 points, 10–100 XP,
  token 3% → 15%), counts toward the daily cap.
- **Quests (+3):** play 3 rounds (20/30), score 5,000 in a round (40/60),
  hit 5 golden moles today (40/60).
- **Achievements (+4, each with a title):** First Bonk (first round),
  Fever Pitch (reach FEVER), Mole Master (10,000 in one round),
  Survivor (last 120 s in Survival).
- **Results screen:** score, accuracy, average reaction time, best combo,
  hits per mole type, heat map of the holes, new-best badge, rewards.
- Leaderboard: one tab per mode (Daily shows today only). Upbeat music,
  hit sounds, tutorial, light-graphics and colorblind support.

### Settings (`feat/settings-plus`, done)
- Also added: vibration on phones. "Ask before leaving" covers Whack-a-Mole, Sling Squad (after the first shot) and Minefield.
- Screen shake on/off, reduced motion (separate from light graphics),
  text size (S/M/L), ask before leaving a match, "reset tutorials" button.

### Whack-a-Mole extras (`feat/whack-a-mole-extras`, done): ideas 4–8
Owner said "yes do whack-a-mole extras" (2026-11-11). Details:
- **Boss mole** (idea 4): a giant mole every 20 s (Frenzy 12 s, Survival
  30 s). It stays up 3.5 s and takes 8 hits; each hit pays 50 (combo and
  grid bonuses apply) and the knock-out pays a 1,000 bonus. An escaped boss
  costs nothing. Hits on it build the combo.
- **Power-ups** (idea 5), rare moles that give an effect when hit:
  Double (×2 points for 6 s), Shield (your next combo-breaker is forgiven,
  holds up to 2), Slow-mo (the game clock runs at half speed for 5 s).
- **Hammer skins** (idea 6): Wooden Mallet (free), Squeaky Toy, Frying
  Pan, Fish, Neon Ban-Hammer, Golden Hammer. Each has its own cursor, hit
  effect color and sound. Bought with coins, or a lucky drop: a round that
  scores 3,000+ has a 5% chance to drop one you don't own.
- **Board themes** (idea 7): Garden (free), Neon Arcade, Graveyard,
  Beach, Space. Each changes the board, holes and mole colors. Same shop
  and drop rules. The server checks you own the hammer and theme at start.
- **Your character** (idea 8) stands beside the board and reacts
  (FEVER, bombs, boss knock-outs).
- Both engines (Rust + TS) change together; shared test vectors updated.
- New achievement: Boss Breaker (knock out a boss mole).

### Minefield (`feat/minefield`, done; agreed 2026-11-11: "make all ideas you can")
Owner picked Minefield from the 10 new-game ideas. v1 includes:
1. **3 sizes + Daily:** Beginner 9×9 / 10 mines, Intermediate 16×16 / 40,
   Expert 16×30 / 99, Daily (Intermediate size, same board for everyone,
   one ranked try per WIB day, timer starts when it opens).
2. **No-guess boards:** every board can be solved by logic alone. The
   server only keeps boards its solver can finish from the first click.
3. **Safe first click:** the first click always opens an area.
4. **Server holds the mines:** the client only ever sees revealed cells,
   so peeking is impossible. Mines are shown only after the game ends.
5. **Chording:** click a number whose flags are all placed to open the rest.
6. **Flags and ? marks;** on phones a Flag-mode switch and long-press.
7. **Keyboard play:** arrows move, Space/Enter open, F flag, D chord.
8. **Hints:** up to 3 per game, each opens a safe cell and adds 20 s.
9. **Score:** base + speed bonus (Beginner 1,000 + 20/s under 60 s,
   Intermediate 3,000 + 15/s under 240 s, Expert 8,000 + 12/s under
   600 s; Daily as Intermediate). Leaderboard tab per size + Today's Daily.
10. **Results:** time, 3BV, 3BV/s, click efficiency, hints, full board
    reveal on loss (wrong flags crossed out).
- **Rewards:** win coins Beginner 5 / Intermediate 20 / Expert 60 /
  Daily 25; XP win 20 × (1/2/4, Daily 2), loss 5; token 2% / 8% / 25% /
  Daily 10%. Quests (+3): clear 2 boards; clear Intermediate or harder;
  clear a board with no hints. Achievements (+4): First Sweep, Expert
  Sweeper, Speed Sweeper (Beginner under 20 s), Daily Devotee (5 Daily wins).
- Later (extras): board skins, Blitz mode, lives mode.

### Website upgrades to schedule after that
- Stats page (done, `feat/stats`), weekly leaderboards, Indonesian language, PWA, cleaner Hub.

### Weekly leaderboards (`feat/weekly-leaderboards`, done; agreed 2026-11-11)
- Weeks run Monday 00:00 → Monday 00:00 WIB. Every leaderboard gets an
  **All time / This week / Last week** switch (Daily boards stay "today").
  The page shows when the week resets.
- Best-score games rank by the best score in the week. Connect Four and
  Tic-Tac-Toe store running totals, so scores get a `gained` column
  (points that result added, backfilled for old rows) and weekly boards
  rank by points gained that week.
- **Weekly prizes:** top 3 last week on each board (Sling Squad, Connect
  Four, Tic-Tac-Toe, each Whack-a-Mole mode, each Minefield size; not the
  Daily boards) win #1 150 coins + 1 token, #2 100, #3 50. Claimed from a
  banner on the Hub and Leaderboards (once per board per week, not counted
  toward the daily cap).

### Cleaner Hub (`feat/cleaner-hub`, done; agreed 2026-11-12)
- Logged out: a compact hero (no duplicate theme/settings buttons, no
  stale "Coming soon: 0" stat), "Create account" + "Log in", then games.
- Logged in: the hero becomes a **welcome strip**: your character, name,
  level and XP bar, coins, and a **Continue** button for the last game
  you played, plus shortcuts to Stats and Achievements.
- **Recently played** row (last 3 games, remembered in this browser) next
  to **Today's quests**; weekly prizes banner above them when you have any.
- Game grid fits all games on one row on desktop; cards show your best
  score (or points) and a NEW badge on the newest games.

### 2048 (`feat/2048`, done; agreed 2026-11-13: "go with your picks")
- **Play:** arrows / WASD / swipe slide every tile; equal tiles merge and a
  2 (90%) or 4 (10%) appears after each move. The game ends when no move
  changes the board. You can keep going past 2048.
- **Modes:** Classic 4×4 (×1), Big 5×5 (×0.8), Tiny 3×3 (×2), Daily
  (Classic rules, same tile drops for everyone that WIB day, one ranked try,
  its own "today" board). Boards: 1 Classic, 2 Big, 3 Tiny, 4 Daily.
- **Undo:** up to 3 per game (Daily: none); undo can go back up to 3 moves.
  Undo games still rank, but don't count for "Pure Skill".
- **Anti-cheat:** `POST start` gives a run id + seed; tile drops come from
  the same mulberry32 PRNG in Rust and TS. The client sends only the move
  string (`U D L R`, `Z` = undo); the server replays it and computes score
  and biggest tile. A move that changes nothing is rejected. At most 25
  moves per second of real time.
- **Saving:** the client saves its moves to the server every few moves and
  when the tab is hidden (append-only: a save must extend the stored moves).
  One unfinished game per player; it is kept 24 h after the last save, can
  be continued on any device, and can be finished early ("End game").
- **Score:** sum of merged tile values × the mode multiplier. Leaderboards
  show the score and the player's biggest tile; weekly boards and prizes on
  Classic, Big and Tiny.
- **Rewards:** Sling Squad formula on the score (1 coin / 1,000, 10–100 XP,
  token 3% → 15%), +30 coins for a 2048 tile, +80 more and a 50% token
  chance for 4096. All count toward the daily cap.
- **Quests (+3):** play 3 games (20/30), make a 512 tile (40/60), score
  10,000 in one game (40/60).
- **Achievements (+4, each with a title):** First Slide (finish a game),
  2048! (reach 2048), Tile Tycoon (reach 4096), Pure Skill (2048 without undo).
- Slide/merge animations, merge sounds, "Quiet Board" music, tutorial,
  colorblind (numbers always shown, safe palette), light graphics (no
  animations), results screen (score, biggest tile, moves, time, undos,
  new best), Hub card with NEW badge, Stats card.

### Guest play (`feat/guest-play`, done; agreed 2026-11-13)
- **Play first, account later:** every game opens without logging in. The
  first time a visitor opens a game, the site quietly creates a **guest
  account** (no name/password; kept in that browser, token valid 30 days).
- Guests earn coins, XP, tokens, quest progress and item drops like anyone,
  but are **hidden from leaderboards, weekly prizes and profiles**.
- **Login-only:** Shop and character (wardrobe), the daily login reward,
  claiming quests and achievements (progress still tracked), public profile,
  and the Tic-Tac-Toe photo face (personal data). Guests see a "register or
  log in" screen instead.
- **Register as a guest:** the guest account becomes the real account,
  so everything is kept.
- **Log in to an existing account as a guest:** the guest's scores, games,
  items and quest days the account doesn't have move over; coins, tokens
  and XP are paid through the normal reward path (coins count toward the
  account's 1,000/day cap, so guests can't be farmed). Where both have the
  same thing (today's quests, an unfinished game, today's Daily) the
  account's wins. Connect Four / Tic-Tac-Toe running totals are recomputed.
  Then the guest is deleted.
- **Clean-up:** guests not seen for 30 days are deleted (at startup, then
  daily). At most 20 new guests per hour per IP. Guests can't log in with
  a password; usernames can't start with "guest".
- **Reminders:** a slim "Playing as a guest" banner and a "Register to save
  this score" button on every results screen. No pop-ups.

### Settings upgrade (agreed 2026-11-13: owner picked all 16 ideas)
The settings dialog gets tabs: Display · Sound · Gameplay · Controls ·
Account · Privacy. Built in this order, one branch each:
1. **Account** (`feat/settings-account`, done): change password; change email
   (needs password); change username (free, once every 30 days); delete
   account with a **7-day grace period** (locked and hidden at once, really
   deleted after 7 days, logging in cancels). Guests see "Register to use".
2. **Saving and privacy** (`feat/settings-sync`, done): settings saved to the
   account and synced across devices (account wins on login; guests stay
   local); reset to defaults (exists); hide me on leaderboards (no weekly
   prizes then); private profile (name only); switches for the daily-login
   pop-up, level-up pop-up and reward toasts; a separate UI-click volume.
3. **Display and shortcuts** (`feat/settings-display`, done): high contrast,
   readable font (replaces the pixel font), FPS counter, fullscreen switch,
   shortcut keys (M mute, F fullscreen, Esc pause/close), a list of every
   game's keys.
4. **Rebind keys** (`feat/settings-keys`, done): 2048, Whack-a-Mole, Minefield,
   Connect Four, Tic-Tac-Toe; conflict warning; reset keys.
5. **Language** (`feat/i18n`): English / Bahasa Indonesia for the whole
   site, games and server errors. New visitors get their browser's
   language. Claude translates; the owner reviews the Indonesian.

### Ten changes (agreed 2026-11-14, plan approved; built in this order)
Commits go to `main` step by step (each step live once tested); owner is the only author.
- **A. Hub polish** (`feat/hub-polish`, done): 4 game cards per row (6 games = 4 + 2);
  a big, clearly visible back button on every page; **10 free mood themes**
  (Neon Arcade, Daylight, Sunset Chill, Ocean Calm, Forest, Candy Pop,
  Midnight Focus, Game Boy Green, Sakura, Cyberpunk) in Settings → Display,
  synced to the account.
- **B. More free items** (`feat/free-items`, done): +4 Connect Four skins, +4
  Tic-Tac-Toe boards, +6 faces, +3 hammers, +3 Whack-a-Mole themes, 4 free
  2048 tile styles, +20 starter character items. Paid items unchanged.
- **C. Sling Squad levels** (`feat/sling-squad-levels`, done): 12 levels in 3 worlds
  from `shared/sling_squad_levels.json` (read by Rust and TS), level select
  with 1–3 stars, unlock by clearing, per-level leaderboards, quest + 2
  achievements.
- **C2. Sling Squad** (`feat/sling-squad`, done; agreed 2026-11-14): the
  slingshot game used another game's name and characters, so it became
  **Sling Squad** with original birds (Pip, Zip, Boomer, Eggbert, Tank, Trio)
  and purple one-eyed **gobbos** instead of pigs. Migration 0019 renames the
  game id and bird ids in saved scores; old `/play/angry-bird` links redirect.
  Themed chips in other games got the new names and art; their ids stay.
- **D. Living characters** (`feat/living-characters`, done): animated 2D pixel
  character (idle, wave, cheer, sad, think) + emotes; shown on the Hub,
  results, leaderboard top 3, and both sides of Connect Four / Tic-Tac-Toe
  (AI = "Zero-Bot").
- **E. Online play** (`feat/online-play`, done): turn-based Connect Four and
  Tic-Tac-Toe between two devices via room code/link; server checks every
  move; polling/long-poll (Vercel has no sockets); forfeit after 2 min away;
  XP only (no coins); "Online" leaderboard by wins.
- **F. Game Kit** (`feat/game-kit`, done): `docs/GAME_KIT.md` rules so every game
  feels the same; shared ModeSelect / ResultsPanel / GameHeader used by all
  games; "Coming soon" cards and a /roadmap page.
- **Planned games:** Reversi, Dots & Boxes (Sonar, Snake Signal, Checkers,
  Sudoku, Memory Match, Brick Breaker, Signal Flap, Echo Rally, Pixel
  Picross and Block Drop are live). All follow the Game Kit.
- **Ideas (build when the owner picks):** Live Arcade Lobby, Community Boss
  Raid, Ghost races, Pet that grows, Glitch Hour, Free seasons, Crews, Share
  cards, Chiptune Jukebox, Weekend tournaments.
- Then: language (English / Bahasa Indonesia).

### Chess (`feat/chess`; agreed and done 2026-11-15, live)
- **Modes:** 🌐 Online vs a friend (existing rooms: code/link, guests ok, the
  server checks every move, 2-minute away forfeit, rematch, emotes);
  🤖 vs Zero-Bot in 4 levels (Easy makes mistakes, Medium, Hard, Master =
  deeper server search); 👥 same device (pass and play); 📅 Daily puzzle
  ("mate in 2" / "win material", same for everyone each WIB day, own board).
- **No clocks and no Elo for now** (owner's choice). Online leaderboard by
  wins, like Connect Four and Tic-Tac-Toe.
- **Rules from libraries:** `cozy-chess` (Rust, MIT) on the server and
  `chess.js` (BSD) in the browser: castling, en passant, promotion, check,
  checkmate, stalemate, repetition, 50-move rule, insufficient material.
  Tests: perft counts on known positions + an end-to-end online game.
- **Board:** click or drag, legal-move dots, last-move and check highlights,
  promotion picker, move list (SAN), resign / offer draw, board flips for
  black, undo vs AI (max 3), keyboard play, colorblind-safe pieces.
- **Lots of looks (owner asked for more):** 12 board styles (6 free) and 8
  piece sets (4 free), drawn in code (no image files). Sets look really
  different: classic, outline, pixel art, neon, candy, and emoji "models"
  (Animals, Space, Food) on a base that shows the side. Picked on the setup
  screen; the rest bought with coins or won after AI wins.
- **Fast:** chess code and `chess.js` load only on the chess page; Zero-Bot
  thinks on the server.
- **Game Kit:** shared header/setup/results, your character vs Zero-Bot or
  your friend (cheer on checkmate, sad on loss), 4-step tutorial for
  beginners, themes, sounds.
- **Rewards:** vs Zero-Bot coins + XP by level; online XP only (no coins);
  Daily puzzle coins. Quests (+3): play 3 games, win vs Medium or harder,
  solve the Daily. Achievements (+4): First Checkmate, Beat Master, Puzzle
  Streak (7 Dailies), Lightning Mate (checkmate in under 20 moves).
- **Built:** all four modes; 180 Daily puzzles, all "mate in 2", found by
  Zero-Bot self-play and checked by the mate solver ("win material" puzzles
  are left for later); online chess uses the rooms with UCI moves and draw
  offers (resigning online = leaving the room, so it ends the series);
  chess loads only on its page (~25 kB gzipped).

### Sonar (`feat/sonar`; agreed and done 2026-11-15, live)
- **Rules:** 10×10, fleet 5-4-3-3-2, ships can't touch, one shot per turn,
  2 sonar pings each (count ship squares in a 3×3). Rules shared by Rust and
  TypeScript with shared test vectors.
- **Modes:** vs Zero-Bot (Easy / Medium / Hard probability map / Master with
  smart pings), Daily Hunt (same hidden fleet for everyone, fewest shots
  wins, one try), online rooms with secret fleets, same device with a cover
  screen between turns.
- **Rewards:** vs Zero-Bot coins + XP by level, lucky drops on Hard+ wins;
  Daily Hunt coins by shots; online XP only. 3 quests, 4 achievements
  (First Splash, Fleet Admiral, Eagle Eye, Untouchable).
- **Looks:** 8 fleets and 8 seas (4 free each). Loads only on its page.

### Snake Signal (`feat/snake-signal`; agreed and done 2026-11-16)
- **Modes:** 🧱 Classic (walls), 🌀 Wrap (edges are portals), 📅 Daily (same
  seed for everyone each WIB day, Medium board, one ranked try). Boards S 15×15
  (×1.3), M 20×20 (×1), L 26×26 (×0.85), folded into the score. No bot, duel or
  online modes (owner's choice; live online snake would need sockets).
- **Twists (all four picked):** power-ups (Boost ×2 + can eat the bug, Phase
  through your tail, Magnet, Slow-mo, Snip), glitch hazards (blocks flash a
  warning then turn solid; a wandering 👾 bug), combo chain ×2/×3/×5 plus
  close-call bonuses, and a signal bar that drains so runs can't circle forever.
- **Fair scores:** tick-based rules in Rust + TypeScript reading
  `shared/snake_rules.json`, checked against `shared/snake_vectors.json`. The
  browser sends `[tick, dir]` turns (and the tick you quit at, if you ended the
  run); the server replays them and checks the run took at least that long.
  Ending a run yourself banks the score so far. Runs under 100 ticks score but
  pay nothing.
- **Look and feel:** smooth neon canvas (the snake glides between cells),
  particles, crash shake, weak-signal static; light graphics / reduced motion
  turn the effects off. Swipe on the board or an optional D-pad (on by
  default on touch screens), 2-turn input queue, rebindable keys.
- **Shop:** 8 skins, 8 arenas, 6 trails (half free); 20% lucky drop on runs of
  5,000+. Quests +3 (play 3, score 3,000, reach ×5), achievements +4 (Signal
  Found, Long Cable, Glitch Eater, Full Bars). Stats page card.
- Also: shared countdown / pause / results card / particle helpers
  (`refactor/run-kit`) now used by Whack-a-Mole, 2048 and Snake Signal.

### Dailies everywhere + polish (`feat/daily-hub`; agreed and done 2026-11-16)
- **Changed 2026-11-22 (owner):** the Today's Dailies block left the Hub ("useless");
  each game keeps its Daily. Hub filters are now All · Online · Offline: every
  online game also plays on one device, so Online and Same device were one group.
- **Today's Dailies** on the Hub: every game's Daily (Snake Signal, Whack-a-Mole,
  Minefield, 2048, Chess puzzle, Sonar Hunt) with played / in progress / done,
  your score and today's rank; ▶ opens the game on its Daily (`?daily=1`), 🏆
  opens its Daily board (`/leaderboard/<game>?board=daily`). `GET /api/me/dailies`.
- **Share card** on every Daily result: "Copy result" (and the phone's Share
  sheet) with the score, today's rank, an emoji line and a link.
- **Fixes:** Whack-a-Mole Daily is now one ranked try a day (quitting asks
  first); Stats page cards for Chess and Sonar; Chess keys listed (and
  rebindable) in Settings → Controls.

### Whack-a-Mole Normal (`feat/whack-normal`; asked 2026-11-16)
- Friends found Whack-a-Mole too hard, so there's a new **🙂 Normal** mode:
  60 seconds, moles stay up ~25% longer and come ~15% less often, fewer
  double moles, bosses every 25 s. Its own board (level 5, weekly prizes);
  the default for new players. Classic, Frenzy, Survival and the Daily are
  unchanged and keep their scores.

### Hub play-style filter (`feat/hub-filters`; agreed and done 2026-11-17)
- Chips above the games: All · Solo · Vs Zero-Bot · Online (2 devices) · Same
  device · Daily, with counts, remembered in the browser. Every card shows
  play badges (icon + word); tags now only describe the game. Each game's meta
  has `play: PlayStyle[]`.

### Checkers (`feat/checkers`; agreed and done 2026-11-17)
- **Rules:** classic English draughts on 8×8: dark moves first, men move and
  capture forward, captures are forced and chain, crowning ends the move,
  no legal move loses, draw after 80 quiet plies or a third repetition.
  Rust + TypeScript copies checked by perft (7, 49, 302, 1469, 7361) and 60
  shared positions.
- **Modes:** vs Zero-Bot (Easy / Medium / Hard / Master, each clearly stronger
  than the one below in self-play), online rooms (any device, moves as
  notation like "22x15x8"), same device (board turns for each player), and a
  Daily puzzle: the same "win in 2–4" for everyone, 3 tries, Zero-Bot defends,
  180 puzzles found by self-play and checked by the solver.
- **Extras:** up to 3 undos vs Zero-Bot (they cancel the win bonus), 8 boards +
  8 piece sets (half free; lucky drops on Hard+ wins), 3 quests, 4
  achievements (First Crown, Draughts Master, Iron Wall, Jump Master), Stats
  card, Today's Dailies entry, share card, rebindable keys, colourblind-safe
  pieces (light pieces have an inner ring, kings a crown).
- Next (agreed): Reversi, then Dots & Boxes (2 players), then rooms for 3–4 players.

### Sonar Tactics (`feat/sonar-tactics`; agreed 2026-11-19, done 2026-11-22)
- **Tactics mode** next to Classic (vs Zero-Bot, online, same device; the
  Daily Hunt stays Classic). One power per ship that recharges every few
  moves: Air Strike, Salvo, Radar Sweep, Torpedo (+ the sub runs silent) and
  Flare. 2 mines each, 3 supply crates per sea, Overdrive after 3 hits in a
  row. Zero-Bot plays every power at every level.
- **Screens (owner picked):** power cards under the grids (2 rows on phones)
  with an Overdrive / Shield / Pings line; aim = pick a power, tap a square to
  preview, tap again or Fire to confirm (R turns lines); mines are their own
  step after ships; a Classic / Tactics switch above the levels.
- **Ship Workshop:** Mk II 150 coins, Mk III 350 per power; only vs Zero-Bot
  and in the Campaign (online and same device stay Mk I). Zero-Bot is Mk I on
  Easy/Medium, Mk II on Hard, Mk III on Master. One full-width row per power.
- **Campaign:** 12 missions (Shakedown, Fog Bank, Minefield, Supply Run, Short
  on Ammo, Silent Fleet, Powerless, Iron Hull, Night Raid, Ghost Ships, Last
  Stand, Iron Admiral boss), opened one by one. Stars = win / within the move
  target / no ship lost; each new star pays 10 × the mission number once; no
  leaderboard points.
- **Extras:** 3 quests (win a Tactics game, use 6 powers, open 2 crates), 4
  achievements with titles (Tactician, Shipwright, Commodore, Iron Admiral),
  the tutorial covers Tactics, the Campaign and the Workshop (still 4 pages:
  tutorials stay 3–4 pages). Migrations 0029–0032 (one per step).
- **One site (owner, 2026-11-22):** Sonar stays inside Zero Signal because it
  shares accounts, coins, quests, achievements and leaderboards. Its code is
  self-contained (`backend/src/sonar/`, `frontend/src/games/sonar/`,
  `shared/sonar_*.json`), so it can still be split off later if it grows its
  own audience.

### Sudoku (`feat/sudoku`; agreed and done 2026-11-22)
- **Modes (owner picked):** Easy, Medium, Hard, Expert on the classic 9×9 +
  a Daily (the same Medium puzzle for everyone each WIB day, one try). One
  leaderboard per level (weekly prizes) + Today's Daily. Offline on the Hub.
- **Fair play:** every puzzle has one solution and is graded by the logic a
  person needs (Easy naked singles → Expert triples / X-Wing). A bank of
  graded puzzles is made offline and stays on the server, which keeps the
  solution and the clock; your grid is saved as you play.
- **No checking until the grid is full (owner picked):** Check marks wrong
  squares and the clock keeps running. Helpers: Notes, highlights (only what's
  on screen), 3 hints per game (+30 s, with the reason). No undo.
- **Score:** level base + 10 per second under par; points never count a solve
  faster than 1.5 s per open square (anti-bot). Giving up pays nothing.
- **Screens (owner picked):** board + side panel (the pad goes under the
  board on phones, one row of 9), level cards + a Daily card, a Notes toggle.
- **Extras:** 8 board themes (4 free, lucky drops on Hard+ wins), 3 quests,
  4 achievements (Grid Filler, Number Sage, Quick Pencil, Week of Nines),
  Stats card, Today's Dailies entry, share card, rebindable keys.

### Memory Match (`feat/memory-match`; agreed and done 2026-11-24)
- **Online only (owner picked):** no Zero-Bot, no solo, no Daily. Two players
  take turns on one shared board (a pair = go again, a miss passes the turn),
  most pairs wins. The host picks 4×4 / 4×6 / 6×6 and best of 1 / 3 / 5.
- **Two modes (owner picked):** Classic (plain pairs) and Chaos: 10
  confusing power-ups, 5 free (Shuffle, Swap, Peek, Fog, Second Chance) and 5
  bought once with coins (Mirror 300, Lock 300, Rotate 350, X-Ray 400, Scatter
  500). Each player brings 3 different ones per game; each works once, one per
  turn, while no card of theirs is half-flipped. No bomb / joker / timer.
- **Fair play:** the server keeps the layout (a secret seed per game) and runs
  the rules; Peek / X-Ray faces go only to their user, once. A Lock that would
  leave fewer than 2 cards to flip is dropped.
- **Screens (owner picked):** mode cards + a room box on the menu with a Power
  locker, a card-grid power picker before each Chaos game, the power bar under
  the board. The Leaderboard page shows online champions for online-only games.
- **Extras:** 3 quests (40 → 43), 4 achievements (64 → 68: Sharp Eye, Total
  Recall, Chaos Master, Full Locker), Stats card, rebindable keys. The "New"
  ribbon was removed from every hub card the same day.

### Brick Breaker (`feat/brick-breaker`; agreed and done 2026-11-25)
- **Modes (owner picked):** a 24-level Campaign (2 worlds of 12, levels open
  one by one), Endless waves, and a Daily (today's waves for everyone, one
  try). 3 lives; stars = lives left on a clear.
- **Rules:** normal, tough (2-3 hits), steel, explosive and moving bricks;
  drops Wide, Multi-ball, Slow, Extra life, Laser, Sticky (placed by hand in
  the Campaign, from the seed in Endless/Daily). One speed curve for everyone.
- **Fair play:** fixed 60 ticks/s, integer-only engine copied line for line in
  Rust and TS with shared vectors; the server replays the paddle inputs
  (clamped paddle speed, clock, order and expiry checks). Test bots clear
  every level (an aiming bot in under 4 minutes each).
- **Boards:** Endless, Campaign (stars, then summed best scores, stored as
  stars x 10,000,000 + score and shown apart), Daily. Weekly prizes on
  Endless and Campaign.
- **Rewards:** score coins/XP, 10 coins once per new star (outside the cap),
  20% lucky drop on 3-star clears and Endless/Daily 10,000+. 32 cosmetics (8
  paddles, balls, brick themes, backdrops; half free).
- **Extras:** 3 quests (43 -> 46: Brick by Brick, Level Up, Wave Rider), 4
  achievements (68 -> 72: Wall Breaker, Brick Master, Wave Survivor, Chain
  Reaction / Demolisher), Stats card, share card, Today's Dailies entry,
  rebindable keys and phone buttons.

### Signal Flap (`feat/signal-flap`; agreed and done 2026-11-26)
- **Modes (owner picked):** Endless and a Daily (today's course for everyone,
  one try). A signal drone flies through gaps in antenna towers; one hit on a
  tower, the ground or the ceiling ends the run.
- **Rules:** gaps narrow and the speed steps up with distance, gaps slide from
  gap 15, signal bars to pick up. Score = gaps + bars (boards show the gaps
  too). One speed curve for everyone. One button (click/tap, Space/Up/W).
- **Fair play:** fixed 60 ticks/s, integer-only engine copied line for line in
  Rust and TS with shared vectors; the server replays the flap ticks (clock,
  order and expiry checks). A test search flies 500 gaps on every test seed.
- **Boards:** Endless and Daily; weekly prizes on Endless.
- **Rewards:** score coins/XP like Snake Signal (runs under 10 s pay nothing),
  20% lucky drop on runs scoring 50+. 24 cosmetics (8 drones, trails, skies;
  half free).
- **Extras:** 3 quests (46 -> 49: Lift Off, Bar Collector, Long Flight), 4
  achievements (72 -> 76: Clear Signal / Signal Pilot, Long Range, Bar
  Hoarder, Daily Flyer), Stats card, share card, Today's Dailies entry,
  rebindable keys.

### Echo Rally (`feat/echo-rally`; agreed 2026-11-28, done 2026-12-02)
- **Replaces Pong Online (owner picked):** against Zero-Bot (4 levels) or a
  friend online; no shared keyboard and no Daily. First to 5, 7 or 11; online
  rooms are also best of 1, 3 or 5.
- **Rules:** the hit spot sets the angle (classic, no spin), the ball speeds up
  every return and resets each point. Classic, or Chaos with a kit of 3 of 10
  powers, each fired once per match (5 free, 5 bought: Curve, Freeze,
  Multi-ball, Ghost, Fog). Zero-Bot uses powers more on higher levels.
- **Fair play:** fixed 60 ticks/s, integer-only engine and bot copied line for
  line in Rust and TS with shared vectors; the server replays every bot match
  from its seed and the player's inputs. Leaving a match pays nothing.
- **Online:** direct WebRTC link (STUN only), signalling over the rooms
  long-poll, the host's browser runs the match and both players report the
  score; a dropped player has 30 s to come back before a forfeit.
- **Board:** one running-total vs Zero-Bot board, (level x target) points per
  win, with weekly prizes. Rewards like Checkers plus a 20% lucky drop on Hard
  and Master wins. 24 cosmetics (8 paddles, balls, courts; half free).
- **Extras:** 3 quests (49 -> 52: Rally Starter, Long Rally, Power Play), 4
  achievements (76 -> 80: Rally Master, Endless Echo, Shutout, Chaos
  Conductor), Stats card, rebindable keys and phone buttons.

### Dailies retired (`feat/remove-dailies`; agreed and done 2026-12-03)
- **Owner's call:** the Dailies weren't adding much to the site, so every
  game Daily is gone: the Daily modes of Snake Signal, Brick Breaker, Signal
  Flap, Whack-a-Mole, Minefield, 2048 and Sudoku, the Chess and Checkers
  daily puzzles and the Sonar Daily Hunt, with their share cards, "today"
  boards, Ping's Daily nudge and the Daily play-style chip. The sections
  above describe them as they were built.
- **Data deleted for good (migration 0039):** Daily scores and runs, the
  puzzle and Hunt tables; Chess, Checkers and Sonar running totals lose the
  points the puzzles and Hunts added. Coins and XP already paid stay.
- **Achievements 80 -> 74** (Daily Devotee, Puzzle Streak, Jump Master, Eagle
  Eye, Week of Nines and Daily Flyer removed with their titles) and **quests
  52 -> 48** (the four Daily quests; one held today is swapped for a new
  quest). Daily login rewards and daily quests stay.
- New games follow the Game Kit without a Daily.

### Pixel Picross (`feat/pixel-picross`; agreed 2026-12-03, done 2026-12-04)
- **Campaign:** 40 pictures in 4 packs of 10 (5×5 Signals & icons, 10×10
  Animals, 15×15 Zero Signal world, 20×20 Places & space); the next pack
  opens after 7 solves, any order inside a pack. Stars by mistakes (0 = 3,
  1-2 = 2, 3+ = 1); the solved picture fades into colour in a gallery.
- **Random:** 10×10, 15×15 and 20×20 boards made on the server, unique and
  line-solvable (no guessing); points from time (1,000 / 2,000 / 4,000 at
  par, +10 a second under it), one board per size with weekly prizes.
- **Rules:** a wrong fill becomes an X and adds 30 s. Helpers: auto-X on
  finished lines and row/column highlight, no hints. Controls: drag,
  right-click, Fill/X toggle; tap-to-cycle as a setting.
- **Fair play:** the server picks the puzzle, keeps the clock and replays the fill log;
  faster than 0.4 s per painted square is refused.
- **Online races:** first real-time room game through the server: both
  solve the same puzzle, first to finish wins, a mistake freezes you 5 s,
  sizes 5-20, best of 1/3/5. Classic or Chaos with a kit of 3 of 10 powers
  (Reveal, Solve Line, Freeze, Ink Blot, Shield free; Fog, Mirror, Eraser,
  Shuffle Clues, Blackout bought), used once each, run on the server.
- **Rewards and looks:** coins on a picture's first solve plus 10 per new
  star on replays; random boards pay by size with a 20% lucky drop on
  20×20. 24 cosmetics (8 boards, fills, X marks; half free).
- **Extras:** 3 quests (48 -> 51: Pixel Painter, Clean Canvas, Race Day), 4
  achievements (74 -> 78: Gallery Complete, Perfect Palette, Speed Painter,
  Chaos Artist), Stats card, rebindable keys.

### Block Drop (`feat/block-drop`; agreed 2026-12-05, done 2026-12-06)
- **Pieces:** our own 12 shapes of 3, 4 and 5 cells (Bit, Elbow; Bar, Hook,
  Step, Tee, Block; Plus, Cup, Long Hook, Stairs, Pole), some mirrored, from
  shuffled bags; five-cell pieces from level 4, more as the level rises.
- **Twist:** gravity cascade: each piece keeps its cells together, and after
  a clear loose pieces fall as one and can clear more rows (chain x2, x3...).
- **Modes:** Endless (level every 10 lines, faster up to 15) and online
  versus (same pieces; junk 2 lines = 1, 3 = 2, 4+ = 4, +1 per chain link,
  one gap; top-out loses; best of 1/3/5; 30 s away forfeits). No Campaign,
  Sprint, Zero-Bot or Daily.
- **Board:** 12 x 22 with shadow, hold, next 3 and lock delay; phone swipes
  and taps.
- **Fair play:** 60-tick integer engine, the same in Rust and TypeScript
  (shared rules + vectors); Endless runs replayed from their input log;
  versus boards stepped on the server from input batches, which also sends
  the junk.
- **Rewards and looks:** 1 coin per 1,000 points (cap 150 a run), XP every
  run, 20% lucky drop at 20,000+; one Endless board with weekly prizes.
  24 cosmetics (8 block styles, boards, clear effects; half free).
- **Extras:** 3 quests (51 -> 54: Stacker, Chain Gang, Line Crew), 4
  achievements (78 -> 82: Tower Keeper, Chain Reactor, Big Drop, Junk
  Mailer), Stats card, rebindable keys.

### Sonar powers everywhere (`feat/sonar-powers-everywhere`, `feat/sonar-daily-powers`; agreed and done 2026-11-22)
- Owner found Sonar boring with only pings (the menu opened on Classic and the
  Tactics switch was easy to miss): every game now has ship powers.
- **Classic retired:** vs Zero-Bot, same device and online rooms are always
  Tactics; unfinished Classic games and rooms still play and old scores stay.
- **Daily Hunt with powers (owner picked):** all five powers at Mk I, never
  lost (no fleet of your own); each shot, ping or power is one move and the
  score counts moves; Overdrive and an Extra shot crate are free; 3 crates
  (Extra ping / Extra shot only) in the same squares for everyone; no mines.
  Reward thresholds (30 / 45 moves) and Eagle Eye (30 moves) kept as they were.

## Phase 3b (planned)

- Weekly leaderboards (reset each week, all-time board stays) — done.
- Game replays (step through Connect Four / Tic-Tac-Toe moves).
- Install as an app (PWA, add to home screen).

## Phase 4 (planned)

- Online multiplayer (live games between devices; server checks every move,
  so these can pay rewards).
- Friends list and challenge links.

## Extra ideas (approved, not yet scheduled)

1. Mystery boxes — done in Phase 1.
2. Outfit presets — done in Phase 1.
3. Your character in the games — partly done (character face in Tic-Tac-Toe).
4. Seasonal items (Halloween, Christmas, sold only at that time).
5. Level-up rewards screen — done (level-up pop-up lists unlocks).
6. Stats page (win rate per game/AI level, best streak, coins earned) — done.
7. Rename and profile bio (rename once a month or for coins).
8. Admin page (player count, give coins, add shop items, remove bad photos/names).
9. Report button for photos/profiles.
10. Daily coin cap — done (1,000 coins/day).

## Also discussed

- Deployment: not decided yet. Before deploying, set a real random
  `JWT_SECRET` and the real `CORS_ORIGIN`. Likely hosts: managed Postgres
  (Neon/Supabase/Railway), backend on Railway/Render/Fly.io (needs a
  Dockerfile), frontend on Vercel/Netlify/Cloudflare Pages.
- Local dev database: local PostgreSQL 18 service, user/db `angrybird`
  (matches `backend/.env.example`).
