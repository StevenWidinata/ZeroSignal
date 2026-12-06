/**
 * Block Drop controls. Keys and touch gestures become the engine's input
 * codes; every tick `BlockControl.next` hands the queued codes to the engine
 * and logs them as [tick, code] for the server's replay. Holding a key is a
 * down code then an up code: the engine does the auto-repeat itself, so the
 * replay sees exactly what you saw. Pure logic (no window/store imports) so
 * it can be unit-tested.
 */
import { actionFor, type KeyOverrides } from "../../platform/keymap";
import { Code, rules, type Game } from "./engine";

export const GAME_ID = "block-drop";

export type KeyAction = "left" | "right" | "soft" | "hard" | "cw" | "ccw" | "hold" | "pause";
const ACTIONS: readonly string[] = ["left", "right", "soft", "hard", "cw", "ccw", "hold", "pause"];

/** The action for a key (respects rebinding in Settings → Controls). */
export function actionForKey(code: string, overrides: KeyOverrides): KeyAction | null {
  const a = actionFor(GAME_ID, code, overrides);
  return a !== null && ACTIONS.includes(a) ? (a as KeyAction) : null;
}

const HELD = { left: [Code.LEFT_DOWN, Code.LEFT_UP], right: [Code.RIGHT_DOWN, Code.RIGHT_UP], soft: [Code.SOFT_DOWN, Code.SOFT_UP] } as const;
type Held = keyof typeof HELD;
const ONCE: Partial<Record<KeyAction, number>> = { hard: Code.HARD_DROP, cw: Code.TURN_CW, ccw: Code.TURN_CCW, hold: Code.HOLD };

export class BlockControl {
  private queue: number[] = [];
  private held: Record<Held, boolean> = { left: false, right: false, soft: false };
  /** Every code sent, as [tick, code]. */
  readonly log: [number, number][] = [];

  /** A key went down (key repeats are ignored by the caller). */
  down(a: KeyAction): void {
    if (a === "left" || a === "right" || a === "soft") {
      if (this.held[a]) return;
      this.held[a] = true;
      this.queue.push(HELD[a][0]);
      return;
    }
    const c = ONCE[a];
    if (c !== undefined) this.queue.push(c);
  }

  up(a: KeyAction): void {
    if (a === "left" || a === "right" || a === "soft") {
      if (!this.held[a]) return;
      this.held[a] = false;
      this.queue.push(HELD[a][1]);
    }
  }

  /** One-off codes (from touch gestures). */
  push(...codes: number[]): void {
    this.queue.push(...codes);
  }

  /** Let go of every held key (pause, lost focus). */
  releaseAll(): void {
    for (const a of Object.keys(HELD) as Held[]) this.up(a);
  }

  /** Forget queued codes and held keys without sending anything (a versus resync). */
  reset(): void {
    this.queue = [];
    this.held = { left: false, right: false, soft: false };
  }

  /**
   * The codes for the coming tick of `g` (at most `room`, by default the
   * engine's limit per tick); logs them.
   */
  next(g: Game, room: number = rules.max_per_tick): number[] {
    if (g.over !== null) {
      this.queue = [];
      return [];
    }
    const out = this.queue.splice(0, Math.max(0, room));
    for (const c of out) this.log.push([g.tick, c]);
    return out;
  }
}

/**
 * Touch: drag sideways to move (one step per cell crossed), tap to turn,
 * drag down to soft drop, flick down to drop at once, swipe up to hold.
 * Positions in CSS pixels, times in ms.
 */
export class Gestures {
  private x0 = 0;
  private y0 = 0;
  private t0 = 0;
  private anchorX = 0;
  private axis: "h" | "v" | null = null;
  private soft = false;
  private active = false;

  constructor(private cell: number) {}

  setCell(cell: number): void {
    this.cell = Math.max(8, cell);
  }

  start(x: number, y: number, t: number): number[] {
    this.x0 = x;
    this.y0 = y;
    this.t0 = t;
    this.anchorX = x;
    this.axis = null;
    this.soft = false;
    this.active = true;
    return [];
  }

  move(x: number, y: number): number[] {
    if (!this.active) return [];
    const out: number[] = [];
    const dx = x - this.x0;
    const dy = y - this.y0;
    if (this.axis === null && Math.max(Math.abs(dx), Math.abs(dy)) >= 12) {
      this.axis = Math.abs(dx) >= Math.abs(dy) ? "h" : "v";
    }
    if (this.axis === "h") {
      while (x - this.anchorX >= this.cell) {
        out.push(Code.RIGHT_DOWN, Code.RIGHT_UP);
        this.anchorX += this.cell;
      }
      while (this.anchorX - x >= this.cell) {
        out.push(Code.LEFT_DOWN, Code.LEFT_UP);
        this.anchorX -= this.cell;
      }
    } else if (this.axis === "v" && !this.soft && dy >= this.cell * 1.5) {
      this.soft = true;
      out.push(Code.SOFT_DOWN);
    }
    return out;
  }

  end(x: number, y: number, t: number): number[] {
    if (!this.active) return [];
    this.active = false;
    const out: number[] = [];
    const dx = x - this.x0;
    const dy = y - this.y0;
    const ms = Math.max(1, t - this.t0);
    if (this.soft) out.push(Code.SOFT_UP);
    if (this.axis === null && Math.hypot(dx, dy) < 12 && ms < 350) {
      out.push(Code.TURN_CW);
    } else if (this.axis === "v" && dy > this.cell * 2 && ms < 260 && dy / ms > 0.6) {
      out.push(Code.HARD_DROP);
    } else if (this.axis === "v" && -dy > this.cell * 2) {
      out.push(Code.HOLD);
    }
    return out;
  }

  /** A gesture cut short (pointer lost): only let go of soft drop. */
  cancel(): number[] {
    const out = this.active && this.soft ? [Code.SOFT_UP] : [];
    this.active = false;
    this.soft = false;
    return out;
  }
}
