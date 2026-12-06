/**
 * Block Drop versus: the browser's side of the link to the server.
 *
 * Your board runs here, one tick at a time, kept to the server's clock (the
 * room tells us its time and when tick 0 was). Every input goes into a batch
 * ("u<tick> <tick>.<code> ..."), sent every 150 ms; the server steps its own
 * copy of your game with it, so both always agree. Junk your rival sends
 * shows up in the server's answers: it goes into your inputs right away (as
 * a junk code), and rises at your next lock. If the server ever refuses a
 * batch, the screen picks the game up again from the server's copy.
 */
import type { BlockJunk, BlockRoomInfo } from "../../api/types";
import { Code, Game, JUNK, WIDTH, junkCode, rules, type GameEvent, type Snapshot } from "./engine";
import { BlockControl } from "./input";

export type LiveInfo = Extract<BlockRoomInfo, { ready: true }>;

/** How often a batch goes out. */
export const BATCH_MS = 150;
/** Most ticks one call to `advance` steps (catching up after a hidden tab goes in parts). */
export const MAX_STEPS = 90;

/** The tick the server's clock is at, `ms` after tick 0 (as the server works it out). */
export function clockAt(ms: number): number {
  return ms <= 0 ? 0 : Math.floor((ms * 60) / 1000);
}

export class VersusLink {
  game: Game;
  readonly control = new BlockControl();
  private start = 0;
  /** Server time minus local time, as best we know it. */
  private offset = -Infinity;
  /** Inputs played here and not sent yet. */
  private unsent: [number, number][] = [];
  /** Junk inputs among `unsent`. */
  private unsentAcks = 0;
  /** Junk the server told us about that isn't in our inputs yet. */
  private toAck: BlockJunk[] = [];
  /** The tick the last batch went up to. */
  private sentUpto = 0;

  constructor(info: LiveInfo, nowLocal = Date.now()) {
    this.game = new Game(0);
    this.adopt(info, nowLocal);
  }

  /** Pick up the server's copy of your game (start, reload, resync). */
  adopt(info: LiveInfo, nowLocal = Date.now()): void {
    this.game = Game.fromSnapshot(info.you.game as Snapshot);
    this.start = info.start;
    this.offset = info.now - nowLocal;
    this.unsent = [];
    this.unsentAcks = 0;
    this.toAck = info.you.incoming.slice();
    this.sentUpto = this.game.tick;
    this.control.reset();
    // Keys the server's copy still holds down would never be let go: let go now.
    if (this.game.left) this.control.push(Code.LEFT_UP);
    if (this.game.right) this.control.push(Code.RIGHT_UP);
    if (this.game.soft) this.control.push(Code.SOFT_UP);
  }

  /** Any answer from the server: a better guess of its clock. */
  seen(info: LiveInfo, nowLocal = Date.now()): void {
    // A view's time is from before it reached us, so the largest gap is the closest.
    this.offset = Math.max(this.offset, info.now - nowLocal);
  }

  /** The server's clock, in ticks. */
  clock(nowLocal = Date.now()): number {
    return clockAt(nowLocal + this.offset - this.start);
  }

  /** Milliseconds until tick 0 (0 once it's going). */
  msToStart(nowLocal = Date.now()): number {
    return Math.max(0, this.start - (nowLocal + this.offset));
  }

  /** Junk rows coming your way: taken in and waiting for your next lock, or not in yet. */
  incomingRows(): number {
    return this.game.pending.reduce((n, [r]) => n + r, 0) + this.toAck.reduce((n, j) => n + j.rows, 0);
  }

  /** Step your game up to the server's clock. `onStep` sees each tick's events. */
  advance(nowLocal = Date.now(), onStep?: (events: GameEvent[]) => void): number {
    const g = this.game;
    const target = Math.min(this.clock(nowLocal), g.tick + MAX_STEPS);
    let steps = 0;
    while (g.tick < target && g.over === null) {
      const ev: number[] = [];
      while (this.toAck.length > 0 && ev.length < rules.max_per_tick) {
        const j = this.toAck.shift()!;
        ev.push(junkCode(j.rows, j.gap));
        this.unsentAcks++;
      }
      ev.push(...this.control.next(g, rules.max_per_tick - ev.length));
      for (const c of ev) this.unsent.push([g.tick, c]);
      g.step(ev);
      onStep?.(g.events);
      steps++;
    }
    return steps;
  }

  /** The batch to send now, or null when nothing changed since the last one. */
  take(): string | null {
    const g = this.game;
    if (g.tick === this.sentUpto && this.unsent.length === 0) return null;
    const uci = [`u${g.tick}`, ...this.unsent.map(([t, c]) => `${t}.${c}`)].join(" ");
    this.unsent = [];
    this.unsentAcks = 0;
    this.sentUpto = g.tick;
    return uci;
  }

  /**
   * The server took our batch; its answer lists the junk still to take in.
   * Junk already in our next (unsent) inputs is still on that list, so it's
   * skipped.
   */
  accepted(info: LiveInfo, nowLocal = Date.now()): void {
    this.seen(info, nowLocal);
    const left = info.you.incoming.slice(this.unsentAcks);
    this.toAck = left;
  }
}

/** The rival's board text as rows of cell kinds: 0 empty, 1.. a piece, JUNK. */
export function parseBoard(text: string): number[][] {
  if (!text) return [];
  return text.split("/").map((row) =>
    Array.from({ length: WIDTH }, (_, x) => {
      const ch = row[x] ?? ".";
      if (ch === ".") return 0;
      if (ch === "x") return JUNK;
      return ch.charCodeAt(0) - 96;
    }),
  );
}

/** Who won this game, from your side. */
export function outcomeFor(info: LiveInfo, you: 1 | 2): "won" | "lost" | null {
  if (info.winner === null) return null;
  return info.winner === you ? "won" : "lost";
}
