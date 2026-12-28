import type {
  BrickCollection,
  BlockCollection,
  BlockFinish,
  BlockItemKind,
  BlockStart,
  FlapCollection,
  FlapFinish,
  FlapItemKind,
  FlapMode,
  FlapStart,
  RallyCollection,
  RallyFinish,
  RallyItemKind,
  RallyLevel,
  RallyMode,
  RallySignal,
  RallyStart,
  BrickFinish,
  BrickItemKind,
  BrickMode,
  BrickProgress,
  BrickStart,
  CheckersCollection,
  CheckersGame,
  CheckersLevel,
  CheckersSide,
  SnakeCollection,
  SnakeFinish,
  SnakeItemKind,
  SnakeMode,
  SnakeSize,
  SnakeStart,
  SonarCollection,
  SonarGame,
  SonarLevel,
  SonarOpProgress,
  SonarWorkshop,
  ChessCollection,
  ChessGame,
  ChessLevel,
  ChessSide,
  OnlineEntry,
  OnlineGame,
  RoomView,
  AccountView,
  AbProgress,
  PrefsView,
  Privacy,
  RenameResponse,
  AchievementClaim,
  AchievementsView,
  AuthResponse,
  Bird,
  BoxResponse,
  CfCollection,
  CfMatch,
  CfSpin,
  CharacterView,
  Difficulty,
  ItemWheelResponse,
  LeaderboardEntry,
  LeaderboardPeriod,
  LoadoutDto,
  LoginClaim,
  LoginStatus,
  MyScoresResponse,
  PublicProfile,
  QuestClaim,
  QuestsView,
  ShotInput,
  StatsView,
  SubmitResponse,
  TttCollection,
  TttDifficulty,
  TttMatch,
  TttSpin,
  User,
  Wallet,
  G2048Finish,
  G2048Mode,
  G2048Run,
  MfDifficulty,
  MfGame,
  SudokuCollection,
  PicrossCampaign,
  PicrossCollection,
  PicrossGame,
  PicrossItemKind,
  PicrossRaceMode,
  MemoryCollection,
  MemoryBotGame,
  MemoryBotLevel,
  MemoryMode,
  MemorySize,
  SudokuGame,
  SudokuMode,
  WamCollection,
  WeeklyClaim,
  WeeklyPrizes,
  WamFinish,
  WamMode,
  WamStart,
  WamTap,
} from "./types";

/**
 * Where the API lives. Set VITE_API_BASE_URL to call another address; when
 * it's unset, a production build calls the same address it's served from
 * (Vercel routes /api/* to the backend) and local dev calls localhost:8080.
 */
export function apiBase(env: string | undefined, prod: boolean): string {
  if (env !== undefined && env.trim() !== "") return env.trim().replace(/\/+$/, "");
  return prod ? "" : "http://localhost:8080";
}

const BASE_URL = apiBase(import.meta.env.VITE_API_BASE_URL as string | undefined, import.meta.env.PROD);

const TOKEN_KEY = "pixelplay_token";
const LEGACY_TOKEN_KEY = "angrybird_token";

export function getToken(): string | null {
  const t = localStorage.getItem(TOKEN_KEY);
  if (t) return t;
  // One-time migration so existing players stay logged in.
  const legacy = localStorage.getItem(LEGACY_TOKEN_KEY);
  if (legacy) {
    localStorage.setItem(TOKEN_KEY, legacy);
    localStorage.removeItem(LEGACY_TOKEN_KEY);
  }
  return legacy;
}

export function setToken(token: string | null) {
  if (token) localStorage.setItem(TOKEN_KEY, token);
  else localStorage.removeItem(TOKEN_KEY);
}

async function request<T>(
  path: string,
  options: RequestInit = {},
): Promise<T> {
  const headers = new Headers(options.headers);
  headers.set("Content-Type", "application/json");
  const token = getToken();
  if (token) headers.set("Authorization", `Bearer ${token}`);

  const res = await fetch(`${BASE_URL}${path}`, { ...options, headers });

  if (!res.ok) {
    let message = `request failed (${res.status})`;
    try {
      const body = await res.json();
      if (body?.error) message = body.error;
    } catch {
      /* ignore parse errors */
    }
    throw new Error(message);
  }

  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

/** Raw authenticated fetch for non-JSON bodies (photos). */
export async function authFetch(path: string, init: RequestInit = {}): Promise<Response> {
  const headers = new Headers(init.headers);
  const token = getToken();
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const res = await fetch(`${BASE_URL}${path}`, { ...init, headers });
  if (!res.ok && res.status !== 404) {
    let message = `request failed (${res.status})`;
    try {
      const body = await res.json();
      if (body?.error) message = body.error;
    } catch {
      /* ignore */
    }
    throw new Error(message);
  }
  return res;
}

export const api = {
  register(username: string, email: string, password: string) {
    return request<AuthResponse>("/api/auth/register", {
      method: "POST",
      body: JSON.stringify({ username, email, password }),
    });
  },
  login(username: string, password: string) {
    return request<AuthResponse>("/api/auth/login", {
      method: "POST",
      body: JSON.stringify({ username, password }),
    });
  },
  /** Your account; guests also get a refreshed token. */
  me() {
    return request<User & { token?: string }>("/api/me");
  },
  account() {
    return request<AccountView>("/api/me/account");
  },
  changePassword(current_password: string, new_password: string) {
    return request<AccountView>("/api/me/password", { method: "PUT", body: JSON.stringify({ current_password, new_password }) });
  },
  changeEmail(current_password: string, email: string) {
    return request<AccountView>("/api/me/email", { method: "PUT", body: JSON.stringify({ current_password, email }) });
  },
  changeUsername(username: string) {
    return request<RenameResponse>("/api/me/username", { method: "PUT", body: JSON.stringify({ username }) });
  },
  deleteAccount(current_password: string, confirm_username: string) {
    return request<{ delete_at: string }>("/api/me/delete", {
      method: "POST",
      body: JSON.stringify({ current_password, confirm_username }),
    });
  },
  prefs() {
    return request<PrefsView>("/api/me/settings");
  },
  saveSettings(settings: Record<string, unknown>) {
    return request<PrefsView>("/api/me/settings", { method: "PUT", body: JSON.stringify({ settings }) });
  },
  savePrivacy(patch: Partial<Privacy>) {
    return request<PrefsView>("/api/me/privacy", { method: "PUT", body: JSON.stringify(patch) });
  },
  /** Start a guest session (play now, register later). */
  guest() {
    return request<AuthResponse>("/api/auth/guest", { method: "POST" });
  },
  wallet() {
    return request<Wallet>("/api/me/wallet");
  },
  stats() {
    return request<StatsView>("/api/me/stats");
  },
  weeklyPrizes() {
    return request<WeeklyPrizes>("/api/me/weekly-prizes");
  },
  claimWeeklyPrizes() {
    return request<WeeklyClaim>("/api/me/weekly-prizes/claim", { method: "POST" });
  },
  dailyLogin() {
    return request<LoginStatus>("/api/me/daily-login");
  },
  claimDailyLogin() {
    return request<LoginClaim>("/api/me/daily-login/claim", { method: "POST" });
  },
  quests() {
    return request<QuestsView>("/api/me/quests");
  },
  claimQuest(slot: number) {
    return request<QuestClaim>(`/api/me/quests/${slot}/claim`, { method: "POST" });
  },
  rerollQuest(slot: number) {
    return request<QuestsView>(`/api/me/quests/${slot}/reroll`, { method: "POST" });
  },
  achievements() {
    return request<AchievementsView>("/api/me/achievements");
  },
  claimAchievement(id: string) {
    return request<AchievementClaim>(`/api/me/achievements/${encodeURIComponent(id)}/claim`, { method: "POST" });
  },
  character() {
    return request<CharacterView>("/api/me/character");
  },
  saveLoadout(loadout: LoadoutDto) {
    return request<CharacterView>("/api/me/character/loadout", {
      method: "PUT",
      body: JSON.stringify({ loadout }),
    });
  },
  savePreset(slotNo: 1 | 2 | 3, name: string, loadout: LoadoutDto) {
    return request<CharacterView>(`/api/me/character/presets/${slotNo}`, {
      method: "PUT",
      body: JSON.stringify({ name, loadout }),
    });
  },
  buyItem(itemId: string) {
    return request<CharacterView>("/api/shop/buy", {
      method: "POST",
      body: JSON.stringify({ item_id: itemId }),
    });
  },
  openMysteryBox() {
    return request<BoxResponse>("/api/shop/mystery-box", { method: "POST" });
  },
  spinItemWheel() {
    return request<ItemWheelResponse>("/api/shop/wheel", { method: "POST" });
  },
  profile(username: string) {
    return request<PublicProfile>(`/api/users/${encodeURIComponent(username)}/profile`);
  },
  // Platform: per-game leaderboards/history. gameId is URL-encoded defensively.
  /** `level` picks one board of a game (e.g. a Whack-a-Mole mode). */
  leaderboard(gameId: string, filter: { level?: number; period?: LeaderboardPeriod } = {}) {
    const q = new URLSearchParams();
    if (filter.level !== undefined) q.set("level", String(filter.level));
    if (filter.period) q.set("period", filter.period);
    const qs = q.toString();
    return request<LeaderboardEntry[]>(
      `/api/games/${encodeURIComponent(gameId)}/leaderboard${qs ? `?${qs}` : ""}`,
    );
  },
  myScores(gameId: string) {
    return request<MyScoresResponse>(
      `/api/games/${encodeURIComponent(gameId)}/scores/me`,
    );
  },
  // Sling Squad specific.
  birds() {
    return request<Bird[]>("/api/games/sling-squad/birds");
  },
  /** Sling Squad levels with your best, stars and unlocks. */
  slingSquadLevels() {
    return request<AbProgress>("/api/games/sling-squad/levels");
  },
  submitScore(level: number, shots: ShotInput[]) {
    return request<SubmitResponse>("/api/games/sling-squad/scores", {
      method: "POST",
      body: JSON.stringify({ level, shots }),
    });
  },
};

const CF = "/api/games/connect-four";
const post = <T>(path: string, body?: unknown) =>
  request<T>(path, { method: "POST", body: body === undefined ? undefined : JSON.stringify(body) });

/** Connect Four: the server owns the board; we only ever send a column. */
export const connectFour = {
  createMatch(difficulty: Difficulty, bestOf: 3 | 5, skin: string) {
    return post<CfMatch>(`${CF}/matches`, { difficulty, best_of: bestOf, skin });
  },
  /** Resolves to null when there is no unfinished series. */
  async activeMatch(): Promise<CfMatch | null> {
    try {
      return await request<CfMatch | null>(`${CF}/matches/active`);
    } catch (e) {
      if (e instanceof Error && e.message === "not found") return null;
      throw e;
    }
  },
  move(id: string, column: number) {
    return post<CfMatch>(`${CF}/matches/${encodeURIComponent(id)}/move`, { column });
  },
  undo(id: string) {
    return post<CfMatch>(`${CF}/matches/${encodeURIComponent(id)}/undo`);
  },
  nextGame(id: string) {
    return post<CfMatch>(`${CF}/matches/${encodeURIComponent(id)}/next`);
  },
  forfeit(id: string) {
    return post<CfMatch>(`${CF}/matches/${encodeURIComponent(id)}/forfeit`);
  },
  skins() {
    return request<CfCollection>(`${CF}/skins`);
  },
  spin() {
    return post<CfSpin>(`${CF}/spins`);
  },
};

const TTT = "/api/games/tic-tac-toe";

/** Tic-Tac-Toe: the server owns the board; we only ever send a cell number. */
export const ticTacToe = {
  createMatch(difficulty: TttDifficulty, bestOf: 3 | 5, face: string, board: string) {
    return post<TttMatch>(`${TTT}/matches`, { difficulty, best_of: bestOf, face, board });
  },
  async activeMatch(): Promise<TttMatch | null> {
    try {
      return await request<TttMatch | null>(`${TTT}/matches/active`);
    } catch (e) {
      if (e instanceof Error && e.message === "not found") return null;
      throw e;
    }
  },
  move(id: string, cell: number) {
    return post<TttMatch>(`${TTT}/matches/${encodeURIComponent(id)}/move`, { cell });
  },
  undo(id: string) {
    return post<TttMatch>(`${TTT}/matches/${encodeURIComponent(id)}/undo`);
  },
  nextGame(id: string) {
    return post<TttMatch>(`${TTT}/matches/${encodeURIComponent(id)}/next`);
  },
  forfeit(id: string) {
    return post<TttMatch>(`${TTT}/matches/${encodeURIComponent(id)}/forfeit`);
  },
  collection() {
    return request<TttCollection>(`${TTT}/collection`);
  },
  buy(kind: "board" | "face", id: string) {
    return post<TttCollection>(`${TTT}/buy`, { kind, id });
  },
  spin() {
    return post<TttSpin>(`${TTT}/spins`);
  },
};

/** Your private photo (used as a Tic-Tac-Toe face). Never shown to others. */
export const photo = {
  /** Resolves to null when you haven't added a photo. */
  async get(): Promise<Blob | null> {
    const res = await authFetch("/api/me/photo");
    return res.status === 204 || res.status === 404 ? null : res.blob();
  },
  async put(image: Blob): Promise<void> {
    await authFetch("/api/me/photo", { method: "PUT", headers: { "Content-Type": image.type }, body: image });
  },
  async remove(): Promise<void> {
    await authFetch("/api/me/photo", { method: "DELETE" });
  },
};

const WAM = "/api/games/whack-a-mole";

/** Whack-a-Mole: the server gives a seed and scores the taps itself. */
export const whackAMole = {
  start(mode: WamMode, grid: 3 | 4, hammer: string, theme: string) {
    return post<WamStart>(`${WAM}/runs`, { mode, grid, hammer, theme });
  },
  collection() {
    return request<WamCollection>(`${WAM}/collection`);
  },
  buy(kind: "hammer" | "theme", id: string) {
    return post<WamCollection>(`${WAM}/buy`, { kind, id });
  },
  finish(runId: string, taps: WamTap[]) {
    return post<WamFinish>(`${WAM}/runs/${encodeURIComponent(runId)}/finish`, { taps });
  },
};

const SNAKE = "/api/games/snake-signal";

/** Snake Signal: the server gives a seed and replays your turns itself. */
export const snakeSignal = {
  start(mode: SnakeMode, size: SnakeSize, skin: string, arena: string, trail: string) {
    return post<SnakeStart>(`${SNAKE}/runs`, { mode, size, skin, arena, trail });
  },
  /** `turns`: [tick, dir] pairs; `quitAt`: the tick you stopped at, if you quit. */
  finish(runId: string, turns: [number, number][], quitAt: number | null) {
    return post<SnakeFinish>(`${SNAKE}/runs/${encodeURIComponent(runId)}/finish`, { turns, quit_at: quitAt });
  },
  collection() {
    return request<SnakeCollection>(`${SNAKE}/collection`);
  },
  buy(kind: SnakeItemKind, id: string) {
    return post<SnakeCollection>(`${SNAKE}/buy`, { kind, id });
  },
};

const BRICK = "/api/games/brick-breaker";

/** Brick Breaker: the server gives a seed and replays your paddle inputs itself. */
export const brickBreaker = {
  start(mode: BrickMode, level: number | null, look: { paddle: string; ball: string; theme: string; backdrop: string }) {
    return post<BrickStart>(`${BRICK}/runs`, { mode, ...(level !== null ? { level } : {}), ...look });
  },
  /** `inputs`: [tick, x] pairs (x = paddle target, -1 launch, -2 fire); `quitAt`: the tick you stopped at, if you quit. */
  finish(runId: string, inputs: [number, number][], quitAt: number | null) {
    return post<BrickFinish>(`${BRICK}/runs/${encodeURIComponent(runId)}/finish`, { inputs, quit_at: quitAt });
  },
  levels() {
    return request<BrickProgress>(`${BRICK}/levels`);
  },
  collection() {
    return request<BrickCollection>(`${BRICK}/collection`);
  },
  buy(kind: BrickItemKind, id: string) {
    return post<BrickCollection>(`${BRICK}/buy`, { kind, id });
  },
};

const FLAP = "/api/games/signal-flap";

/** Signal Flap: the server gives a seed and replays your flaps itself. */
export const signalFlap = {
  start(mode: FlapMode, look: { drone: string; trail: string; sky: string }) {
    return post<FlapStart>(`${FLAP}/runs`, { mode, ...look });
  },
  /** `flaps`: the ticks you flapped on, in order; `quitAt`: the tick you stopped at, if you quit. */
  finish(runId: string, flaps: number[], quitAt: number | null) {
    return post<FlapFinish>(`${FLAP}/runs/${encodeURIComponent(runId)}/finish`, { flaps, quit_at: quitAt });
  },
  collection() {
    return request<FlapCollection>(`${FLAP}/collection`);
  },
  buy(kind: FlapItemKind, id: string) {
    return post<FlapCollection>(`${FLAP}/buy`, { kind, id });
  },
};

const BLOCK = "/api/games/block-drop";

/** Block Drop Endless: the server gives a seed and replays your inputs itself. */
export const blockDrop = {
  start(look: { block: string; board: string; effect: string }) {
    return post<BlockStart>(`${BLOCK}/runs`, look);
  },
  /** `inputs`: every `[tick, code]` key event in order; `quitAt`: the tick you stopped at, if you quit. */
  finish(runId: string, inputs: [number, number][], quitAt: number | null) {
    return post<BlockFinish>(`${BLOCK}/runs/${encodeURIComponent(runId)}/finish`, { inputs, quit_at: quitAt });
  },
  collection() {
    return request<BlockCollection>(`${BLOCK}/collection`);
  },
  buy(kind: BlockItemKind, id: string) {
    return post<BlockCollection>(`${BLOCK}/buy`, { kind, id });
  },
};

const RALLY = "/api/games/echo-rally";

/** Echo Rally vs Zero-Bot: the server gives a seed and replays your inputs against the bot. */
export const echoRally = {
  start(
    setup: { target: number; level: RallyLevel; mode: RallyMode; kit: string[] },
    look: { paddle: string; ball: string; court: string },
  ) {
    return post<RallyStart>(`${RALLY}/matches`, { ...setup, ...look });
  },
  /** `inputs`: `[tick, y]` paddle targets and `[tick, -1..-3]` power fires; `quitAt`: the tick you left at, if you did. */
  finish(matchId: string, inputs: [number, number][], quitAt: number | null) {
    return post<RallyFinish>(`${RALLY}/matches/${encodeURIComponent(matchId)}/finish`, { inputs, quit_at: quitAt });
  },
  collection() {
    return request<RallyCollection>(`${RALLY}/collection`);
  },
  buy(kind: RallyItemKind, id: string) {
    return post<RallyCollection>(`${RALLY}/buy`, { kind, id });
  },
};

const G2048 = "/api/games/2048/runs";

/** 2048: the server gives a seed, keeps your moves and scores them itself. */
export const game2048 = {
  start(mode: G2048Mode) {
    return post<G2048Run>(G2048, { mode });
  },
  active() {
    return request<G2048Run | null>(`${G2048}/active`);
  },
  save(runId: string, moves: string) {
    return post<{ saved: number }>(`${G2048}/${encodeURIComponent(runId)}/save`, { moves });
  },
  /** Best-effort save while the page closes (keeps going after unload). */
  saveOnLeave(runId: string, moves: string) {
    const token = getToken();
    void fetch(`${BASE_URL}${G2048}/${encodeURIComponent(runId)}/save`, {
      method: "POST",
      keepalive: true,
      headers: { "Content-Type": "application/json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
      body: JSON.stringify({ moves }),
    }).catch(() => undefined);
  },
  finish(runId: string, moves: string) {
    return post<G2048Finish>(`${G2048}/${encodeURIComponent(runId)}/finish`, { moves });
  },
};

const MF = "/api/games/minefield/games";

/** Minefield: the server keeps the mines; we send cells and get back what's visible. */
export const minefield = {
  create(difficulty: MfDifficulty) {
    return post<MfGame>(MF, { difficulty });
  },
  active() {
    return request<MfGame | null>(`${MF}/active`);
  },
  reveal(id: string, cell: number) {
    return post<MfGame>(`${MF}/${encodeURIComponent(id)}/reveal`, { cell });
  },
  chord(id: string, cell: number, flags: number[]) {
    return post<MfGame>(`${MF}/${encodeURIComponent(id)}/chord`, { cell, flags });
  },
  hint(id: string) {
    return post<MfGame>(`${MF}/${encodeURIComponent(id)}/hint`);
  },
  forfeit(id: string) {
    return post<MfGame | null>(`${MF}/${encodeURIComponent(id)}/forfeit`);
  },
};

const SUDOKU = "/api/games/sudoku";

/** Sudoku: the server keeps the solution and the clock; you send your grid. */
export const sudoku = {
  create(level: SudokuMode) {
    return post<SudokuGame>(`${SUDOKU}/games`, { level });
  },
  active() {
    return request<SudokuGame | null>(`${SUDOKU}/games/active`);
  },
  save(id: string, entries: string) {
    return post<SudokuGame>(`${SUDOKU}/games/${encodeURIComponent(id)}/save`, { entries });
  },
  check(id: string, entries: string) {
    return post<SudokuGame>(`${SUDOKU}/games/${encodeURIComponent(id)}/check`, { entries });
  },
  hint(id: string, entries: string) {
    return post<SudokuGame>(`${SUDOKU}/games/${encodeURIComponent(id)}/hint`, { entries });
  },
  giveUp(id: string) {
    return post<SudokuGame>(`${SUDOKU}/games/${encodeURIComponent(id)}/give-up`);
  },
  collection() {
    return request<SudokuCollection>(`${SUDOKU}/collection`);
  },
  buy(id: string) {
    return post<SudokuCollection>(`${SUDOKU}/buy`, { id });
  },
};

const PICROSS = "/api/games/pixel-picross";

/** Pixel Picross solo: the browser gets the solution and sends its move log
 * ("ms:cell,...") when the picture is done; the server replays and times it. */
export const picross = {
  create(req: { mode: "campaign"; picture: string } | { mode: "random"; size: 10 | 15 | 20 }) {
    return post<PicrossGame>(`${PICROSS}/games`, req);
  },
  active() {
    return request<PicrossGame | null>(`${PICROSS}/games/active`);
  },
  finish(id: string, log: string) {
    return post<PicrossGame>(`${PICROSS}/games/${encodeURIComponent(id)}/finish`, { log });
  },
  giveUp(id: string) {
    return post<PicrossGame>(`${PICROSS}/games/${encodeURIComponent(id)}/give-up`);
  },
  campaign() {
    return request<PicrossCampaign>(`${PICROSS}/campaign`);
  },
  collection() {
    return request<PicrossCollection>(`${PICROSS}/collection`);
  },
  /** A cosmetic, or a race power (kind "power"). */
  buy(kind: PicrossItemKind | "power", id: string) {
    return post<PicrossCollection>(`${PICROSS}/buy`, { kind, id });
  },
};

const MEMORY = "/api/games/memory-match";

/** Memory Match is played in online rooms (`rooms`); this is the power-up locker. */
export const memoryMatch = {
  collection() {
    return request<MemoryCollection>(`${MEMORY}/collection`);
  },
  buy(id: string) {
    return post<MemoryCollection>(`${MEMORY}/buy`, { id });
  },
  /** Games vs Zero-Bot. `kit` (Chaos only): 3 power ids. */
  botStart(level: MemoryBotLevel, mode: MemoryMode, size: MemorySize, kit?: string[]) {
    return post<MemoryBotGame>(`${MEMORY}/bot`, { level, mode, size, ...(kit ? { kit: kit.join(",") } : {}) });
  },
  botActive() {
    return request<MemoryBotGame | null>(`${MEMORY}/bot/active`);
  },
  botMove(id: string, action: string) {
    return post<MemoryBotGame>(`${MEMORY}/bot/${id}/move`, { action });
  },
  botResign(id: string) {
    return post<MemoryBotGame>(`${MEMORY}/bot/${id}/resign`);
  },
};

const SONAR = "/api/games/sonar";

/** Sonar vs Zero-Bot and the fleet / sea shop. */
export const sonar = {
  create(level: SonarLevel, fleet: string, fleetSkin: string, sea: string) {
    return post<SonarGame>(`${SONAR}/games`, { level, fleet, fleet_skin: fleetSkin, sea, mode: "tactics" });
  },
  /** Start Campaign mission `op` (its level comes from the mission). */
  createMission(op: number, level: SonarLevel, fleet: string, fleetSkin: string, sea: string) {
    return post<SonarGame>(`${SONAR}/games`, { level, fleet, fleet_skin: fleetSkin, sea, mode: "campaign", op });
  },
  campaign() {
    return request<SonarOpProgress[]>(`${SONAR}/campaign`);
  },
  active() {
    return request<SonarGame | null>(`${SONAR}/games/active`);
  },
  fire(id: string, cell: number, ping = false) {
    return post<SonarGame>(`${SONAR}/games/${encodeURIComponent(id)}/fire`, { cell, ping });
  },
  workshop() {
    return request<SonarWorkshop>(`${SONAR}/workshop`);
  },
  /** Buy the next Mk of one Tactics power ("air_strike", "salvo", …). */
  upgrade(power: string) {
    return post<SonarWorkshop>(`${SONAR}/workshop/upgrade`, { power });
  },
  /** Any move as a code ("a12h", "o2", …: see games/sonar/rules.ts). */
  move(id: string, code: string) {
    return post<SonarGame>(`${SONAR}/games/${encodeURIComponent(id)}/fire`, { move: code });
  },
  resign(id: string) {
    return post<SonarGame>(`${SONAR}/games/${encodeURIComponent(id)}/resign`);
  },
  collection() {
    return request<SonarCollection>(`${SONAR}/collection`);
  },
  buy(kind: "fleet" | "sea", id: string) {
    return post<SonarCollection>(`${SONAR}/buy`, { kind, id });
  },
};

const CHESS = "/api/games/chess";

/** Chess vs Zero-Bot and the board / piece shop. */
export const chess = {
  create(level: ChessLevel, color: ChessSide | "random", board: string, pieces: string) {
    return post<ChessGame>(`${CHESS}/games`, { level, color, board, pieces });
  },
  active() {
    return request<ChessGame | null>(`${CHESS}/games/active`);
  },
  move(id: string, uci: string) {
    return post<ChessGame>(`${CHESS}/games/${encodeURIComponent(id)}/move`, { uci });
  },
  undo(id: string) {
    return post<ChessGame>(`${CHESS}/games/${encodeURIComponent(id)}/undo`);
  },
  resign(id: string) {
    return post<ChessGame>(`${CHESS}/games/${encodeURIComponent(id)}/resign`);
  },
  collection() {
    return request<ChessCollection>(`${CHESS}/collection`);
  },
  buy(kind: "board" | "pieces", id: string) {
    return post<ChessCollection>(`${CHESS}/buy`, { kind, id });
  },
};

const CHECKERS = "/api/games/checkers";

/** Checkers vs Zero-Bot and the board / piece shop. */
export const checkers = {
  create(level: CheckersLevel, side: CheckersSide | "random", board: string, pieces: string) {
    return post<CheckersGame>(`${CHECKERS}/games`, { level, side, board, pieces });
  },
  active() {
    return request<CheckersGame | null>(`${CHECKERS}/games/active`);
  },
  move(id: string, mv: string) {
    return post<CheckersGame>(`${CHECKERS}/games/${encodeURIComponent(id)}/move`, { mv });
  },
  undo(id: string) {
    return post<CheckersGame>(`${CHECKERS}/games/${encodeURIComponent(id)}/undo`);
  },
  resign(id: string) {
    return post<CheckersGame>(`${CHECKERS}/games/${encodeURIComponent(id)}/resign`);
  },
  collection() {
    return request<CheckersCollection>(`${CHECKERS}/collection`);
  },
  buy(kind: "board" | "pieces", id: string) {
    return post<CheckersCollection>(`${CHECKERS}/buy`, { kind, id });
  },
};

/** Online rooms: the server checks every move; `get` waits up to 20 s for news. */
export const rooms = {
  /** Sonar rooms are always Tactics (ship powers). Memory Match rooms take a mode and size. */
  create(
    game: OnlineGame,
    bestOf: number,
    options?: {
      memory_mode?: MemoryMode;
      memory_size?: MemorySize;
      rally_mode?: RallyMode;
      rally_target?: number;
      picross_mode?: PicrossRaceMode;
      picross_size?: number;
    },
  ) {
    return post<RoomView>("/api/rooms", { game, best_of: bestOf, ...options });
  },
  join(code: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/join`);
  },
  get(code: string, since?: number, signal?: AbortSignal) {
    const q = since === undefined ? "" : `?since=${since}`;
    return request<RoomView>(`/api/rooms/${encodeURIComponent(code)}${q}`, { signal });
  },
  move(code: string, cell: number) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/move`, { cell });
  },
  /** Chess: a UCI move ("e2e4", "e7e8q"). */
  moveUci(code: string, uci: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/move`, { uci });
  },
  /** Chess: offer a draw, or accept / decline the other player's offer. */
  /** Memory Match Chaos: bring 3 powers into this game ("shuffle,swap,peek"). */
  kit(code: string, kit: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/kit`, { kit });
  },
  /** Sonar: hide your fleet for this game. */
  fleet(code: string, fleet: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/fleet`, { fleet });
  },
  /** Sonar Tactics: any move code ("a12h", "o2", …), sent like a checkers move. */
  sonarMove(code: string, move: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/move`, { uci: move });
  },
  /** Sonar: fire at a square, or ping the 3×3 area around it. */
  fire(code: string, cell: number, ping = false) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/move`, { cell, ping });
  },
  draw(code: string, action: "offer" | "accept" | "decline") {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/draw`, { action });
  },
  /** Echo Rally: pass a WebRTC link message to the other seat. */
  signal(code: string, signal: RallySignal) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/signal`, { signal });
  },
  /** Echo Rally: how this game ended, [host's points, guest's points]. */
  score(code: string, gameNo: number, score: [number, number]) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/score`, { game_no: gameNo, score });
  },
  next(code: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/next`);
  },
  emote(code: string, emote: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/emote`, { emote });
  },
  leave(code: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/leave`);
  },
  rematch(code: string) {
    return post<RoomView>(`/api/rooms/${encodeURIComponent(code)}/rematch`);
  },
  leaderboard(game: OnlineGame) {
    return request<OnlineEntry[]>(`/api/rooms/leaderboard?game=${game}`);
  },
};
