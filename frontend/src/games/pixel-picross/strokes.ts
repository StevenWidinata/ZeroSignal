/**
 * Board logic for a solo game, kept free of React so it can be tested:
 * what a stroke does, painting it, and the move log the server replays.
 */
import { Mark, autoX, type Clues, type Fill } from "./rules";

/** Default: click or drag paints with the chosen tool. Cycle: a tap puts
 * an X, a tap on an X fills it. */
export type ControlStyle = "toggle" | "cycle";
export type Tool = "fill" | "cross";
/** What one stroke does to the cells it passes. */
export type Action = "fill" | "cross" | "clear" | "none";

/**
 * The action of a stroke, from the cell it starts on.
 * - toggle: the tool paints; starting on an X with the X tool clears Xs.
 * - cycle: an empty cell gets an X, an X gets filled.
 * A right click (`alt`) always works with Xs.
 */
export function strokeAction(style: ControlStyle, tool: Tool, start: Mark, alt: boolean): Action {
  if (start === Mark.Filled || start === Mark.Miss) return "none";
  if (alt || (style === "toggle" && tool === "cross")) return start === Mark.Cross ? "clear" : "cross";
  if (style === "cycle") return start === Mark.Cross ? "fill" : "cross";
  return start === Mark.Empty ? "fill" : "none";
}

/** Can this action change this cell? Fill paints over an X only in cycle mode. */
export function touches(action: Action, mark: Mark, style: ControlStyle): boolean {
  switch (action) {
    case "fill":
      return mark === Mark.Empty || (style === "cycle" && mark === Mark.Cross);
    case "cross":
      return mark === Mark.Empty;
    case "clear":
      return mark === Mark.Cross;
    default:
      return false;
  }
}

export type PaintResult = {
  marks: Mark[];
  /** Fills to add to the log, in order. */
  fills: number[];
  /** Cells that were wrong fills (now locked Xs). */
  misses: number[];
};

/** Applies an action to cells (already filtered or not) and then auto-X. */
export function paint(
  marks: readonly Mark[],
  solution: readonly boolean[],
  clues: Clues,
  n: number,
  cells: readonly number[],
  action: Action,
  style: ControlStyle,
): PaintResult {
  const next = marks.slice();
  const fills: number[] = [];
  const misses: number[] = [];
  for (const c of cells) {
    if (!touches(action, next[c], style)) continue;
    if (action === "fill") {
      fills.push(c);
      if (solution[c]) next[c] = Mark.Filled;
      else {
        next[c] = Mark.Miss;
        misses.push(c);
      }
    } else next[c] = action === "cross" ? Mark.Cross : Mark.Empty;
  }
  if (fills.length) for (const c of autoX(n, next, clues)) next[c] = Mark.Cross;
  return { marks: next, fills, misses };
}

/** Cells on the straight line from `a` to `b`, locked to the stroke's row or column. */
export function lineCells(n: number, a: number, b: number): number[] {
  const [ar, ac, br, bc] = [Math.floor(a / n), a % n, Math.floor(b / n), b % n];
  const out: number[] = [];
  if (Math.abs(br - ar) > Math.abs(bc - ac)) {
    const step = br > ar ? 1 : -1;
    for (let r = ar; r !== br + step; r += step) out.push(r * n + ac);
  } else {
    const step = bc > ac ? 1 : -1;
    for (let c = ac; c !== bc + step; c += step) out.push(ar * n + c);
  }
  return out;
}

export const solvedBy = (marks: readonly Mark[], solution: readonly boolean[]) =>
  solution.every((s, i) => !s || marks[i] === Mark.Filled);

export const misses = (marks: readonly Mark[]) => marks.filter((m) => m === Mark.Miss).length;

/** Moves the keyboard cursor, stopping at the edges. */
export function moveCursor(n: number, cell: number, dir: "up" | "down" | "left" | "right"): number {
  const r = Math.floor(cell / n);
  const c = cell % n;
  if (dir === "up") return r > 0 ? cell - n : cell;
  if (dir === "down") return r < n - 1 ? cell + n : cell;
  if (dir === "left") return c > 0 ? cell - 1 : cell;
  return c < n - 1 ? cell + 1 : cell;
}

/** "4:07" (or "1:02:03" past an hour). */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** Saved in this browser so a reload keeps the board: marks and the log. */
export type Saved = { marks: Mark[]; log: Fill[] };

export function readSaved(raw: string | null, size: number): Saved | null {
  if (!raw) return null;
  try {
    const v = JSON.parse(raw) as Saved;
    if (!Array.isArray(v.marks) || v.marks.length !== size * size || !Array.isArray(v.log)) return null;
    if (!v.marks.every((m) => m === 0 || m === 1 || m === 2 || m === 3)) return null;
    if (!v.log.every((f) => Number.isInteger(f?.ms) && Number.isInteger(f?.cell))) return null;
    return v;
  } catch {
    return null;
  }
}
