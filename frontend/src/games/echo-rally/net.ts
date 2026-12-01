/**
 * Echo Rally online: what the two browsers say to each other over their
 * direct link. The host's browser runs the match and sends a snapshot of the
 * whole court about 30 times a second; the guest sends where it wants its
 * paddle and the powers it fires. Everything that arrives is checked before
 * use, so a broken or hostile message is dropped instead of crashing the page.
 * Pure logic (no window or store imports) so it can be unit-tested.
 */
import { Game, POWERS, rules, type Ball, type End, type GameEvent, type Paddle, type Power, type Summary } from "./engine";

/** Everything needed to carry on a match from where it is. */
export interface Snap {
  rng: number;
  tick: number;
  target: number;
  pads: [Paddle, Paddle];
  balls: Ball[];
  serve_wait: number;
  serve_to: number;
  multi: number;
  rally: number;
  over: End | null;
  s: Summary;
}

/** Where the host's match is: waiting for the link, counting down, playing, or done. */
export type Run = "wait" | "count" | "play" | "over";

/** Host to guest. */
export type HostMsg =
  | { t: "hi"; key: string }
  | {
      t: "st";
      key: string;
      run: Run;
      /** Countdown ms left (run "count"). */
      wait: number;
      snap: Snap;
      /** What happened since the last snapshot (sounds and calls). */
      ev: GameEvent[];
    };

/** Guest to host. */
export type GuestMsg =
  | { t: "hi"; key: string }
  /** Paddle target; `k` counts up so a late packet can't undo a newer one. */
  | { t: "in"; y: number; k: number }
  | { t: "fire"; key: string; slot: number };

/** One game of a room: its number and seed (a replayed game gets a new seed). */
export const gameKey = (gameNo: number, seed: number) => `${gameNo}:${seed}`;

/** Ticks between the host's snapshots (60 / 2 = 30 a second). */
export const SNAP_EVERY = 2;

// ---------------------------------------------------------------------------
// Snapshots
// ---------------------------------------------------------------------------

const copyPad = (p: Paddle): Paddle => ({
  ...p,
  kit: [...p.kit],
  used: [...p.used],
});

export function snapOf(g: Game): Snap {
  return {
    rng: g.rng.state,
    tick: g.tick,
    target: g.target,
    pads: [copyPad(g.pads[0]), copyPad(g.pads[1])],
    balls: g.balls.map((b) => ({ ...b })),
    serve_wait: g.serve_wait,
    serve_to: g.serve_to,
    multi: g.multi,
    rally: g.rally,
    over: g.over,
    s: {
      ...g.s,
      score: [...g.s.score],
      hits: [...g.s.hits],
      powers: [...g.s.powers],
    },
  };
}

/** Puts `g` exactly where `snap` is (keeps the same object for the drawing code). */
export function applySnap(g: Game, snap: Snap): void {
  g.rng.state = snap.rng;
  g.tick = snap.tick;
  g.target = snap.target;
  g.pads = [copyPad(snap.pads[0]), copyPad(snap.pads[1])];
  g.balls = snap.balls.map((b) => ({ ...b }));
  g.serve_wait = snap.serve_wait;
  g.serve_to = snap.serve_to;
  g.multi = snap.multi;
  g.rally = snap.rally;
  g.over = snap.over;
  g.s = {
    ...snap.s,
    score: [...snap.s.score],
    hits: [...snap.s.hits],
    powers: [...snap.s.powers],
  };
  g.events = [];
}

export function gameFromSnap(snap: Snap): Game {
  const g = new Game(0, snap.target, [snap.pads[0].kit, snap.pads[1].kit]);
  applySnap(g, snap);
  return g;
}

// ---------------------------------------------------------------------------
// Checking what arrives
// ---------------------------------------------------------------------------

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const isInt = (v: unknown): v is number => typeof v === "number" && Number.isSafeInteger(v);
const ints = (o: Obj, keys: string[]) => keys.every((k) => isInt(o[k]));
const bools = (o: Obj, keys: string[]) => keys.every((k) => typeof o[k] === "boolean");
const pair = (v: unknown): v is [number, number] => Array.isArray(v) && v.length === 2 && v.every(isInt);
const side = (v: unknown) => v === 0 || v === 1;
const ENDS: End[] = ["win", "time", "quit"];

function readPaddle(v: unknown): Paddle | null {
  if (!isObj(v)) return null;
  if (!ints(v, ["y", "target", "score", "grow", "shrink", "freeze", "shield", "echo", "fog"])) return null;
  if (!bools(v, ["smash", "curve", "ghost"])) return null;
  const kit = v.kit;
  const used = v.used;
  if (!Array.isArray(kit) || kit.length > rules.kit_size || !kit.every((p) => POWERS.includes(p as Power))) return null;
  if (!Array.isArray(used) || used.length !== kit.length || !used.every((u) => typeof u === "boolean")) return null;
  return {
    y: v.y as number,
    target: v.target as number,
    score: v.score as number,
    kit: kit as Power[],
    used: used as boolean[],
    grow: v.grow as number,
    shrink: v.shrink as number,
    freeze: v.freeze as number,
    shield: v.shield as number,
    echo: v.echo as number,
    fog: v.fog as number,
    smash: v.smash as boolean,
    curve: v.curve as boolean,
    ghost: v.ghost as boolean,
  };
}

function readBall(v: unknown): Ball | null {
  if (!isObj(v)) return null;
  if (!ints(v, ["x", "y", "vx", "vy", "speed", "flight", "bend", "bend_ticks"])) return null;
  if (!bools(v, ["curve", "ghost"])) return null;
  if (v.owner !== null && !side(v.owner)) return null;
  return {
    x: v.x as number,
    y: v.y as number,
    vx: v.vx as number,
    vy: v.vy as number,
    speed: v.speed as number,
    flight: v.flight as number,
    owner: v.owner as number | null,
    curve: v.curve as boolean,
    bend: v.bend as number,
    bend_ticks: v.bend_ticks as number,
    ghost: v.ghost as boolean,
  };
}

function readSummary(v: unknown): Summary | null {
  if (!isObj(v)) return null;
  if (!pair(v.score) || !pair(v.hits) || !pair(v.powers)) return null;
  if (!ints(v, ["ticks", "game_ms", "longest_rally"])) return null;
  if (v.winner !== null && !side(v.winner)) return null;
  if (v.ended_by !== null && !ENDS.includes(v.ended_by as End)) return null;
  return {
    score: v.score,
    winner: v.winner as number | null,
    ended_by: v.ended_by as End | null,
    ticks: v.ticks as number,
    game_ms: v.game_ms as number,
    hits: v.hits,
    longest_rally: v.longest_rally as number,
    powers: v.powers,
  };
}

export function readSnap(v: unknown): Snap | null {
  if (!isObj(v)) return null;
  if (!ints(v, ["rng", "tick", "target", "serve_wait", "serve_to", "multi", "rally"])) return null;
  if (!rules.targets.includes(v.target as number) || !side(v.serve_to)) return null;
  if (v.over !== null && !ENDS.includes(v.over as End)) return null;
  if (!Array.isArray(v.pads) || v.pads.length !== 2) return null;
  const pads = v.pads.map(readPaddle);
  if (!Array.isArray(v.balls) || v.balls.length > 2) return null;
  const balls = v.balls.map(readBall);
  const s = readSummary(v.s);
  if (!pads[0] || !pads[1] || balls.some((b) => b === null) || !s) return null;
  return {
    rng: v.rng as number,
    tick: v.tick as number,
    target: v.target as number,
    pads: [pads[0], pads[1]],
    balls: balls as Ball[],
    serve_wait: v.serve_wait as number,
    serve_to: v.serve_to as number,
    multi: v.multi as number,
    rally: v.rally as number,
    over: v.over as End | null,
    s,
  };
}

/** Events for sounds and calls; anything odd is skipped. */
function readEvents(v: unknown): GameEvent[] {
  if (!Array.isArray(v)) return [];
  const out: GameEvent[] = [];
  for (const e of v.slice(0, 64)) {
    if (!isObj(e)) continue;
    switch (e.type) {
      case "serve":
      case "wall":
        out.push({ type: e.type });
        break;
      case "hit":
        if (side(e.side) && ints(e, ["speed", "x", "y"]))
          out.push({
            type: "hit",
            side: e.side as number,
            speed: e.speed as number,
            x: e.x as number,
            y: e.y as number,
          });
        break;
      case "shield":
        if (side(e.side) && isInt(e.y)) out.push({ type: "shield", side: e.side as number, y: e.y });
        break;
      case "point":
        if (side(e.side)) out.push({ type: "point", side: e.side as number });
        break;
      case "fire":
        if (side(e.side) && POWERS.includes(e.power as Power))
          out.push({
            type: "fire",
            side: e.side as number,
            power: e.power as Power,
          });
        break;
      case "over":
        if (e.winner === null || side(e.winner)) out.push({ type: "over", winner: e.winner as number | null });
        break;
    }
  }
  return out;
}

const RUNS: Run[] = ["wait", "count", "play", "over"];

/** A message from the host, or null if it isn't one. */
export function readHostMsg(data: unknown): HostMsg | null {
  const v = parse(data);
  if (!isObj(v) || typeof v.key !== "string" || v.key.length > 40) return null;
  if (v.t === "hi") return { t: "hi", key: v.key };
  if (v.t !== "st" || !RUNS.includes(v.run as Run) || !isInt(v.wait)) return null;
  const snap = readSnap(v.snap);
  return snap
    ? {
        t: "st",
        key: v.key,
        run: v.run as Run,
        wait: v.wait,
        snap,
        ev: readEvents(v.ev),
      }
    : null;
}

/** A message from the guest, or null if it isn't one. */
export function readGuestMsg(data: unknown): GuestMsg | null {
  const v = parse(data);
  if (!isObj(v)) return null;
  if (v.t === "in") return isInt(v.y) && isInt(v.k) ? { t: "in", y: Math.min(Math.max(v.y, 0), rules.height), k: v.k } : null;
  if (typeof v.key !== "string" || v.key.length > 40) return null;
  if (v.t === "hi") return { t: "hi", key: v.key };
  if (v.t === "fire" && isInt(v.slot) && v.slot >= 0 && v.slot < rules.kit_size) return { t: "fire", key: v.key, slot: v.slot };
  return null;
}

function parse(data: unknown): unknown {
  if (typeof data !== "string" || data.length > 32_000) return null;
  try {
    return JSON.parse(data);
  } catch {
    return null;
  }
}
