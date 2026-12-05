/**
 * Block Drop rules. A line-for-line copy of
 * `backend/src/block_drop/engine.rs`: the server replays your inputs with the
 * Rust version, so both must give identical results. Both read
 * `shared/block_drop_rules.json`, use only integer math, and are checked
 * against `shared/block_drop_vectors.json`. Change both files together.
 *
 * The board is 12 wide; pieces of 3, 4 and 5 cells fall from the top (bigger
 * ones more often as the level rises). A full row clears; then every loose
 * group of cells (the cells of one piece stay stuck together) falls as one
 * unit until it lands, which can fill more rows: a chain. Each link of a
 * chain multiplies the points. In versus, clears send junk rows (one gap
 * each) that arrive as input events and rise from the bottom at the next
 * lock.
 */
import RULES from "../../../../shared/block_drop_rules.json";
import { Rng } from "../../platform/seeded";

type PieceDef = { id: string; name: string; rows: string[]; mirror?: boolean };
export const rules = RULES as typeof RULES & { pieces: PieceDef[] };

/** Rows in the board, the hidden ones included. */
export const ROWS = rules.hidden + rules.height;
export const WIDTH = rules.width;

type Cell = readonly [number, number];

export type Shape = {
  /** Box size (N x N); turns rotate inside it. */
  n: number;
  /** Cells per piece: 3, 4 or 5. */
  size: number;
  /** cells[side][turn] = [x, y] inside the box. */
  cells: Cell[][][];
};

function buildShape(def: PieceDef): Shape {
  const n = def.rows.length;
  if (n < 2 || !def.rows.every((r) => r.length === n)) throw new Error(`${def.id}: rows must make a square`);
  const base: Cell[] = [];
  def.rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) if (row[x] === "#") base.push([x, y]);
  });
  if (base.length < 3 || base.length > 5) throw new Error(`${def.id}: a piece has 3, 4 or 5 cells`);
  const mirrored: Cell[] = base.map(([x, y]) => [n - 1 - x, y]);
  const turns = (start: Cell[]): Cell[][] => {
    const out: Cell[][] = [];
    let cur = start;
    for (let i = 0; i < 4; i++) {
      out.push(cur);
      // A quarter turn clockwise (y grows downwards).
      cur = cur.map(([x, y]) => [n - 1 - y, x] as Cell);
    }
    return out;
  };
  return { n, size: base.length, cells: [turns(base), turns(mirrored)] };
}

export const SHAPES: Shape[] = rules.pieces.map(buildShape);
/** Piece indexes by size: [3 cells, 4 cells, 5 cells], in rules order. */
export const BY_SIZE: number[][] = [[], [], []];
SHAPES.forEach((s, i) => BY_SIZE[s.size - 3].push(i));

/** `kinds` value of a junk cell (pieces are 1 + their index). */
export const JUNK = 255;

/** Input event codes. Junk is `JUNK_BASE + (rows - 1) * width + gap`. */
export const Code = {
  LEFT_DOWN: 0,
  LEFT_UP: 1,
  RIGHT_DOWN: 2,
  RIGHT_UP: 3,
  TURN_CW: 4,
  TURN_CCW: 5,
  SOFT_DOWN: 6,
  SOFT_UP: 7,
  HARD_DROP: 8,
  HOLD: 9,
  LAST_PLAYER: 9,
  JUNK_BASE: 100,
} as const;

/** The junk event code for `rows` rows with the gap in column `gap`. */
export function junkCode(rows: number, gap: number): number {
  return Code.JUNK_BASE + (rows - 1) * WIDTH + gap;
}

/** [rows, gap] of a junk event code, if it is one. */
export function decodeJunk(c: number): [number, number] | null {
  if (c < Code.JUNK_BASE) return null;
  const rows = Math.floor((c - Code.JUNK_BASE) / WIDTH) + 1;
  const gap = (c - Code.JUNK_BASE) % WIDTH;
  return rows <= rules.junk.max_rows ? [rows, gap] : null;
}

export type End = "top_out" | "time" | "quit";

/** What a game came to (same fields as the Rust Summary). */
export type Summary = {
  score: number;
  lines: number;
  level: number;
  pieces: number;
  /** Most chain links from one piece. */
  max_chain: number;
  /** Most lines in one clear step. */
  best_clear: number;
  /** Junk rows sent (versus). */
  junk_sent: number;
  ticks: number;
  ended_by: End | null;
};

export type Piece = { kind: number; mirror: boolean };
export type Active = { piece: Piece; turn: number; x: number; y: number };

export function activeCells(a: Active): Cell[] {
  const s = SHAPES[a.piece.kind];
  return s.cells[a.piece.mirror ? 1 : 0][a.turn].map(([cx, cy]) => [a.x + cx, a.y + cy] as Cell);
}

/** What happened in the last step, for sounds and effects (not in Rust). */
export type GameEvent =
  | { type: "spawn" }
  | { type: "move" }
  | { type: "turn" }
  | { type: "hold" }
  | { type: "hard"; rows: number }
  | { type: "lock"; cells: Cell[] }
  | { type: "clear"; rows: number[]; link: number }
  | { type: "junk"; rows: number }
  | { type: "top_out" };

const idx = (x: number, y: number) => y * WIDTH + x;

/** The Rust `Game` serialized (field names as in Rust). Online versus hands these back and forth. */
export interface Snapshot {
  rng: number;
  groups: number[];
  kinds: number[];
  next_group: number;
  active: Active | null;
  queue: Piece[];
  bags: number[][];
  hold: Piece | null;
  hold_used: boolean;
  wait: number;
  left: boolean;
  right: boolean;
  dir: number;
  das_t: number;
  soft: boolean;
  fall_t: number;
  lock_t: number;
  resets: number;
  low_y: number;
  pending: [number, number][];
  tick: number;
  over: End | null;
  s: Summary;
}

export class Game {
  rng: Rng;
  /** Group id per cell (0 = empty); the cells of one piece share an id. */
  groups: Uint32Array;
  /** 0 = empty, 1 + piece index, or JUNK. */
  kinds: Uint8Array;
  nextGroup = 1;
  active: Active | null = null;
  queue: Piece[] = [];
  bags: number[][] = [[], [], []];
  hold: Piece | null = null;
  holdUsed = false;
  /** Ticks until the next piece comes in (when none is falling). */
  wait = 0;
  left = false;
  right = false;
  /** Held direction: -1, 0 or 1. */
  dir = 0;
  dasT = 0;
  soft = false;
  fallT = 0;
  lockT = 0;
  resets = 0;
  lowY = 0;
  /** Junk waiting for the next lock: [rows, gap]. */
  pending: [number, number][] = [];
  tick = 0;
  over: End | null = null;
  s: Summary = { score: 0, lines: 0, level: 1, pieces: 0, max_chain: 0, best_clear: 0, junk_sent: 0, ticks: 0, ended_by: null };
  events: GameEvent[] = [];

  constructor(seed: number) {
    this.rng = new Rng(seed);
    this.groups = new Uint32Array(WIDTH * ROWS);
    this.kinds = new Uint8Array(WIDTH * ROWS);
    while (this.queue.length < rules.next_count) this.queue.push(this.draw());
  }

  /** Pick a game up from a snapshot (the server's copy of it). */
  static fromSnapshot(snap: Snapshot): Game {
    const g = new Game(0);
    g.rng.state = snap.rng;
    g.groups = Uint32Array.from(snap.groups);
    g.kinds = Uint8Array.from(snap.kinds);
    g.nextGroup = snap.next_group;
    g.active = snap.active ? { piece: { ...snap.active.piece }, turn: snap.active.turn, x: snap.active.x, y: snap.active.y } : null;
    g.queue = snap.queue.map((p) => ({ ...p }));
    g.bags = snap.bags.map((b) => b.slice());
    g.hold = snap.hold ? { ...snap.hold } : null;
    g.holdUsed = snap.hold_used;
    g.wait = snap.wait;
    g.left = snap.left;
    g.right = snap.right;
    g.dir = snap.dir;
    g.dasT = snap.das_t;
    g.soft = snap.soft;
    g.fallT = snap.fall_t;
    g.lockT = snap.lock_t;
    g.resets = snap.resets;
    g.lowY = snap.low_y;
    g.pending = snap.pending.map(([r, c]) => [r, c] as [number, number]);
    g.tick = snap.tick;
    g.over = snap.over;
    g.s = { ...snap.s };
    return g;
  }

  /** This game as a snapshot (`fromSnapshot` reads it back). */
  toSnapshot(): Snapshot {
    return {
      rng: this.rng.state,
      groups: Array.from(this.groups),
      kinds: Array.from(this.kinds),
      next_group: this.nextGroup,
      active: this.active ? { piece: { ...this.active.piece }, turn: this.active.turn, x: this.active.x, y: this.active.y } : null,
      queue: this.queue.map((p) => ({ ...p })),
      bags: this.bags.map((b) => b.slice()),
      hold: this.hold ? { ...this.hold } : null,
      hold_used: this.holdUsed,
      wait: this.wait,
      left: this.left,
      right: this.right,
      dir: this.dir,
      das_t: this.dasT,
      soft: this.soft,
      fall_t: this.fallT,
      lock_t: this.lockT,
      resets: this.resets,
      low_y: this.lowY,
      pending: this.pending.map(([r, c]) => [r, c] as [number, number]),
      tick: this.tick,
      over: this.over,
      s: { ...this.s },
    };
  }

  filled(x: number, y: number): boolean {
    return this.kinds[idx(x, y)] !== 0;
  }

  /** The next piece from the bags, by the current level's mix. */
  private draw(): Piece {
    const m = rules.mix;
    const level = this.s.level;
    const small = Math.max(m.small_min, Math.max(0, m.small_start - (level - 1)));
    const big = level < m.big_from ? 0 : Math.min(m.big_max, (level - m.big_from + 1) * m.big_step);
    const roll = this.rng.below(100);
    const size = roll < small ? 0 : roll < small + big ? 2 : 1;
    if (this.bags[size].length === 0) {
      const bag = BY_SIZE[size].slice();
      let i = bag.length;
      while (i > 1) {
        i -= 1;
        const j = this.rng.below(i + 1);
        const t = bag[i];
        bag[i] = bag[j];
        bag[j] = t;
      }
      this.bags[size] = bag;
    }
    const kind = this.bags[size].pop()!;
    const mirror = !!rules.pieces[kind].mirror && this.rng.below(2) === 1;
    return { kind, mirror };
  }

  fits(a: Active): boolean {
    return activeCells(a).every(([x, y]) => x >= 0 && x < WIDTH && y >= 0 && y < ROWS && !this.filled(x, y));
  }

  onGround(a: Active): boolean {
    return !this.fits({ ...a, y: a.y + 1 });
  }

  /** Where the falling piece would land (for the landing shadow). */
  landing(): Active | null {
    const a = this.active;
    if (!a) return null;
    let b = a;
    while (this.fits({ ...b, y: b.y + 1 })) b = { ...b, y: b.y + 1 };
    return b;
  }

  /** Bring `piece` in at the top; no room = top out. */
  private enter(piece: Piece) {
    const shape = SHAPES[piece.kind];
    const bottom = Math.max(...shape.cells[piece.mirror ? 1 : 0][0].map(([, y]) => y));
    const a: Active = { piece, turn: 0, x: Math.floor((WIDTH - shape.n) / 2), y: rules.hidden - bottom };
    this.fallT = 0;
    this.lockT = 0;
    this.resets = rules.lock_resets;
    this.lowY = a.y;
    if (this.fits(a)) {
      this.active = a;
      this.events.push({ type: "spawn" });
    } else {
      this.active = null;
      this.over = "top_out";
      this.events.push({ type: "top_out" });
    }
  }

  private spawn() {
    const p = this.queue.shift()!;
    this.queue.push(this.draw());
    this.enter(p);
  }

  /** After a move or turn: touching down again gives more time, a few times. */
  private shifted() {
    const a = this.active;
    if (a && this.onGround(a) && this.resets > 0) {
      this.resets -= 1;
      this.lockT = 0;
    }
  }

  private tryMove(dx: number) {
    const a = this.active;
    if (!a) return;
    const b = { ...a, x: a.x + dx };
    if (this.fits(b)) {
      this.active = b;
      this.shifted();
      this.events.push({ type: "move" });
    }
  }

  private tryTurn(turns: number) {
    const a = this.active;
    if (!a) return;
    const turn = (a.turn + turns) % 4;
    for (const [kx, ky] of rules.kicks) {
      const b = { ...a, turn, x: a.x + kx, y: a.y + ky };
      if (this.fits(b)) {
        this.active = b;
        this.shifted();
        this.events.push({ type: "turn" });
        return;
      }
    }
  }

  private hardDrop() {
    const a0 = this.active;
    if (!a0) return;
    let a = a0;
    let d = 0;
    while (this.fits({ ...a, y: a.y + 1 })) {
      a = { ...a, y: a.y + 1 };
      d += 1;
    }
    this.active = a;
    this.s.score += rules.hard_points * d;
    this.events.push({ type: "hard", rows: d });
    this.lock();
  }

  private doHold() {
    const a = this.active;
    if (!a) return;
    if (this.holdUsed) return;
    this.holdUsed = true;
    this.active = null;
    const h = this.hold;
    this.hold = a.piece;
    this.events.push({ type: "hold" });
    if (h) this.enter(h);
    else this.spawn();
  }

  private event(c: number) {
    switch (c) {
      case Code.LEFT_DOWN:
        this.left = true;
        this.dir = -1;
        this.dasT = 0;
        this.tryMove(-1);
        break;
      case Code.LEFT_UP:
        this.left = false;
        if (this.dir === -1) {
          this.dir = this.right ? 1 : 0;
          this.dasT = 0;
        }
        break;
      case Code.RIGHT_DOWN:
        this.right = true;
        this.dir = 1;
        this.dasT = 0;
        this.tryMove(1);
        break;
      case Code.RIGHT_UP:
        this.right = false;
        if (this.dir === 1) {
          this.dir = this.left ? -1 : 0;
          this.dasT = 0;
        }
        break;
      case Code.TURN_CW:
        this.tryTurn(1);
        break;
      case Code.TURN_CCW:
        this.tryTurn(3);
        break;
      case Code.SOFT_DOWN:
        this.soft = true;
        break;
      case Code.SOFT_UP:
        this.soft = false;
        break;
      case Code.HARD_DROP:
        this.hardDrop();
        break;
      case Code.HOLD:
        this.doHold();
        break;
      default: {
        const j = decodeJunk(c);
        if (j) this.pending.push(j);
      }
    }
  }

  /** One tick with this tick's input events, in order. */
  step(events: readonly number[] = []) {
    this.events = [];
    if (this.over !== null) return;
    if (this.active === null) {
      if (this.wait > 0) this.wait -= 1;
      if (this.wait === 0) this.spawn();
    }
    for (const c of events) {
      if (this.over !== null) break;
      this.event(c);
    }
    if (this.over === null && this.dir !== 0) {
      this.dasT += 1;
      if (this.active !== null && this.dasT >= rules.das && (this.dasT - rules.das) % rules.arr === 0) this.tryMove(this.dir);
    }
    if (this.over === null && this.active !== null) {
      const a = this.active;
      const lv = Math.min(this.s.level, rules.gravity.length) - 1;
      let every = rules.gravity[lv];
      if (this.soft) every = Math.min(every, rules.soft_ticks);
      this.fallT += 1;
      if (this.fallT >= every) {
        this.fallT = 0;
        const b = { ...a, y: a.y + 1 };
        if (this.fits(b)) {
          this.active = b;
          if (this.soft) this.s.score += rules.soft_points;
          if (b.y > this.lowY) {
            this.lowY = b.y;
            this.resets = rules.lock_resets;
          }
        }
      }
    }
    if (this.over === null && this.active !== null) {
      if (this.onGround(this.active)) {
        this.lockT += 1;
        if (this.lockT >= rules.lock_ticks) this.lock();
      } else {
        this.lockT = 0;
      }
    }
    this.tick += 1;
    this.s.ticks = this.tick;
    if (this.over === null && this.tick >= rules.max_ticks) {
      this.over = "time";
      this.s.ended_by = "time";
    }
    if (this.over !== null) this.s.ended_by = this.over;
  }

  quit() {
    if (this.over === null) {
      this.over = "quit";
      this.s.ended_by = "quit";
    }
  }

  /**
   * Set the falling piece into the board, clear rows, let loose groups fall
   * (chains), then raise any waiting junk.
   */
  private lock() {
    const a = this.active;
    if (!a) return;
    this.active = null;
    const g = this.nextGroup;
    this.nextGroup += 1;
    const cells = activeCells(a);
    for (const [x, y] of cells) {
      const i = idx(x, y);
      this.groups[i] = g;
      this.kinds[i] = a.piece.kind + 1;
    }
    this.s.pieces += 1;
    this.holdUsed = false;
    this.events.push({ type: "lock", cells });

    let chain = 0;
    let sent = 0;
    for (;;) {
      const full: number[] = [];
      for (let y = 0; y < ROWS; y++) {
        let all = true;
        for (let x = 0; x < WIDTH; x++) {
          if (!this.filled(x, y)) {
            all = false;
            break;
          }
        }
        if (all) full.push(y);
      }
      if (full.length === 0) break;
      chain += 1;
      const n = full.length;
      const k = Math.min(n, 5);
      this.s.score += rules.line_points[k] * this.s.level * chain;
      sent += rules.junk.send[k];
      this.s.lines += n;
      this.s.best_clear = Math.max(this.s.best_clear, n);
      this.events.push({ type: "clear", rows: full, link: chain });
      for (const y of full) {
        for (let x = 0; x < WIDTH; x++) {
          const i = idx(x, y);
          this.groups[i] = 0;
          this.kinds[i] = 0;
        }
      }
      this.settle();
      this.s.level = 1 + Math.floor(this.s.lines / rules.lines_per_level);
    }
    if (chain > 1) sent += (chain - 1) * rules.junk.chain_bonus;
    this.s.max_chain = Math.max(this.s.max_chain, chain);
    this.s.junk_sent += sent;

    const pending = this.pending;
    this.pending = [];
    for (const [rows, gap] of pending) this.raiseJunk(rows, gap);
    this.wait = chain > 0 ? Math.min(rules.clear_ticks * chain, rules.clear_wait_max) : rules.spawn_ticks;
    if (this.over !== null) this.s.ended_by = this.over;
  }

  /**
   * Connected groups of cells (same group id, side by side), found by
   * scanning from the bottom row up, left to right.
   */
  private components(): number[][] {
    const seen = new Uint8Array(this.groups.length);
    const out: number[][] = [];
    for (let y = ROWS - 1; y >= 0; y--) {
      for (let x = 0; x < WIDTH; x++) {
        const start = idx(x, y);
        if (seen[start] || this.groups[start] === 0) continue;
        const id = this.groups[start];
        const comp: number[] = [];
        const stack = [start];
        seen[start] = 1;
        while (stack.length > 0) {
          const i = stack.pop()!;
          comp.push(i);
          const cx = i % WIDTH;
          const cy = Math.floor(i / WIDTH);
          for (const [dx, dy] of [
            [0, 1],
            [0, -1],
            [-1, 0],
            [1, 0],
          ]) {
            const nx = cx + dx;
            const ny = cy + dy;
            if (nx < 0 || nx >= WIDTH || ny < 0 || ny >= ROWS) continue;
            const j = idx(nx, ny);
            if (!seen[j] && this.groups[j] === id) {
              seen[j] = 1;
              stack.push(j);
            }
          }
        }
        out.push(comp);
      }
    }
    return out;
  }

  /** Let every loose group fall as one unit until nothing moves. */
  private settle() {
    for (;;) {
      let moved = false;
      for (const comp of this.components()) {
        const cells = comp.map((i) => [i % WIDTH, Math.floor(i / WIDTH), this.groups[i], this.kinds[i]] as const);
        for (const [x, y] of cells) {
          const i = idx(x, y);
          this.groups[i] = 0;
          this.kinds[i] = 0;
        }
        let d = 0;
        while (cells.every(([x, y]) => y + d + 1 < ROWS && !this.filled(x, y + d + 1))) d += 1;
        for (const [x, y, g, k] of cells) {
          const i = idx(x, y + d);
          this.groups[i] = g;
          this.kinds[i] = k;
        }
        if (d > 0) moved = true;
      }
      if (!moved) break;
    }
  }

  /**
   * Push the stack up `rows` rows and fill them with junk (one gap per row).
   * Cells pushed off the top end the game.
   */
  private raiseJunk(rows: number, gap: number) {
    const w = WIDTH;
    if (this.kinds.subarray(0, rows * w).some((k) => k !== 0)) this.over = "top_out";
    this.groups.copyWithin(0, rows * w);
    this.kinds.copyWithin(0, rows * w);
    for (let y = ROWS - rows; y < ROWS; y++) {
      const g = this.nextGroup;
      this.nextGroup += 1;
      for (let x = 0; x < w; x++) {
        const i = y * w + x;
        if (x === gap) {
          this.groups[i] = 0;
          this.kinds[i] = 0;
        } else {
          this.groups[i] = g;
          this.kinds[i] = JUNK;
        }
      }
    }
    this.events.push({ type: "junk", rows });
  }

  /**
   * The board as text, top row first, rows joined by '/': '.' empty, 'a'.. a
   * piece, 'x' junk. For test vectors.
   */
  boardText(): string {
    const rows: string[] = [];
    for (let y = 0; y < ROWS; y++) {
      let s = "";
      for (let x = 0; x < WIDTH; x++) {
        const k = this.kinds[idx(x, y)];
        s += k === 0 ? "." : k === JUNK ? "x" : String.fromCharCode(97 + k - 1);
      }
      rows.push(s);
    }
    return rows.join("/");
  }
}

export type ReplayError = "too_many_inputs" | "unsorted" | "too_many_in_tick" | "bad_input" | "after_end";

/** Check an input list: [tick, code] pairs in tick order. Junk codes only when `junk` (versus). */
export function checkInputs(inputs: readonly (readonly [number, number])[], junk: boolean): ReplayError | null {
  if (inputs.length > rules.max_inputs) return "too_many_inputs";
  let run = 0;
  for (let i = 0; i < inputs.length; i++) {
    const [t, c] = inputs[i];
    if (!Number.isInteger(t) || t < 0 || !Number.isInteger(c) || c < 0) return "bad_input";
    const ok = c <= Code.LAST_PLAYER || (junk && decodeJunk(c) !== null);
    if (!ok) return "bad_input";
    if (i > 0) {
      const prev = inputs[i - 1][0];
      if (t < prev) return "unsorted";
      run = t === prev ? run + 1 : 1;
    } else {
      run = 1;
    }
    if (run > rules.max_per_tick) return "too_many_in_tick";
  }
  return null;
}

/** Play `inputs` from `seed` until the game ends (or is quit at `stopAt`). */
export function replayGame(
  seed: number,
  inputs: readonly (readonly [number, number])[],
  stopAt: number | null = null,
  junk = false,
): Game | ReplayError {
  const err = checkInputs(inputs, junk);
  if (err) return err;
  const g = new Game(seed);
  let i = 0;
  const events: number[] = [];
  while (g.over === null) {
    if (stopAt !== null && g.tick >= stopAt) {
      g.quit();
      break;
    }
    events.length = 0;
    while (i < inputs.length && inputs[i][0] === g.tick) {
      events.push(inputs[i][1]);
      i += 1;
    }
    g.step(events);
  }
  if (i < inputs.length) return "after_end";
  return g;
}

export function replay(
  seed: number,
  inputs: readonly (readonly [number, number])[],
  stopAt: number | null = null,
  junk = false,
): Summary | ReplayError {
  const g = replayGame(seed, inputs, stopAt, junk);
  return typeof g === "string" ? g : g.s;
}
