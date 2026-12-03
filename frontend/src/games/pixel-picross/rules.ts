/**
 * Pixel Picross rules, a copy of `backend/src/pixel_picross/rules.rs`:
 * clues, finished lines, auto-X and the replay of a solo move log. Both are
 * checked against `shared/picross_vectors.json`; change them together.
 */

/** Seconds added to the clock for each wrong fill. */
export const MISTAKE_PENALTY_MS = 30_000;

/** What a cell on the player's board shows. */
export const enum Mark {
  Empty = 0,
  Filled = 1,
  /** A note: "not painted". The player can clear it. */
  Cross = 2,
  /** A wrong fill: shown as an X that can't be cleared. */
  Miss = 3,
}

export type Clues = { rows: number[][]; cols: number[][] };

/** Lengths of the painted runs in a line; an empty line has no runs. */
export function runs(line: readonly boolean[]): number[] {
  const out: number[] = [];
  let run = 0;
  for (const c of line) {
    if (c) run++;
    else if (run > 0) {
      out.push(run);
      run = 0;
    }
  }
  if (run > 0) out.push(run);
  return out;
}

/** "0"/"1" per cell, row by row (how the server sends a grid). */
export function parseGrid(n: number, code: string): boolean[] | null {
  if (code.length !== n * n || /[^01]/.test(code)) return null;
  return [...code].map((c) => c === "1");
}

export function gridCode(cells: readonly boolean[]): string {
  return cells.map((c) => (c ? "1" : "0")).join("");
}

/** From picture rows: '.' is empty, any other character painted. */
export function gridFromRows(rows: readonly string[]): boolean[] {
  return rows.flatMap((r) => [...r].map((c) => c !== "."));
}

export const rowOf = <T>(cells: readonly T[], n: number, r: number): T[] => cells.slice(r * n, r * n + n);
export const colOf = <T>(cells: readonly T[], n: number, c: number): T[] =>
  Array.from({ length: n }, (_, r) => cells[r * n + c]);

export function clues(n: number, cells: readonly boolean[]): Clues {
  return {
    rows: Array.from({ length: n }, (_, r) => runs(rowOf(cells, n, r))),
    cols: Array.from({ length: n }, (_, c) => runs(colOf(cells, n, c))),
  };
}

const same = (a: readonly number[], b: readonly number[]) => a.length === b.length && a.every((v, i) => v === b[i]);

/**
 * A line is done when its painted cells match its clue. Painted cells are
 * always right (wrong fills turn into an X), so a match means every cell of
 * the line is painted. Works in the race too, where the browser never sees
 * the solution.
 */
export function lineDone(painted: readonly boolean[], clue: readonly number[]): boolean {
  return same(runs(painted), clue);
}

/** Which rows and columns are done on a board. */
export function doneLines(n: number, marks: readonly Mark[], c: Clues): { rows: boolean[]; cols: boolean[] } {
  const painted = marks.map((m) => m === Mark.Filled);
  return {
    rows: c.rows.map((clue, r) => lineDone(rowOf(painted, n, r), clue)),
    cols: c.cols.map((clue, col) => lineDone(colOf(painted, n, col), clue)),
  };
}

/** Auto-X: the empty cells of every done line, to be crossed. */
export function autoX(n: number, marks: readonly Mark[], c: Clues): number[] {
  const { rows, cols } = doneLines(n, marks, c);
  const out: number[] = [];
  for (let i = 0; i < n * n; i++) {
    if (marks[i] === Mark.Empty && (rows[Math.floor(i / n)] || cols[i % n])) out.push(i);
  }
  return out;
}

/** Stars for a solved puzzle: 0 mistakes = 3, 1-2 = 2, 3+ = 1. */
export function stars(mistakes: number): 1 | 2 | 3 {
  return mistakes === 0 ? 3 : mistakes <= 2 ? 2 : 1;
}

/** One fill in a solo move log: ms since the start, cell index. */
export type Fill = { ms: number; cell: number };
export type ReplayOut = { mistakes: number; painted: number; solved: boolean; last_ms: number };
export type ReplayError = "bad_cell" | "time_backwards" | "repeat" | "after_solved";

/** Same rules as the server: a fill on a painted cell of the solution
 * paints it, any other fill is a mistake; repeats are refused. */
export function replay(solution: readonly boolean[], fills: readonly Fill[]): ReplayOut | ReplayError {
  const total = solution.length;
  const goal = solution.filter(Boolean).length;
  const done = new Array<boolean>(total).fill(false);
  const out: ReplayOut = { mistakes: 0, painted: 0, solved: goal === 0, last_ms: 0 };
  for (const f of fills) {
    if (!Number.isInteger(f.cell) || f.cell < 0 || f.cell >= total) return "bad_cell";
    if (f.ms < out.last_ms) return "time_backwards";
    if (out.solved) return "after_solved";
    if (done[f.cell]) return "repeat";
    done[f.cell] = true;
    out.last_ms = f.ms;
    if (solution[f.cell]) {
      out.painted++;
      out.solved = out.painted === goal;
    } else {
      out.mistakes++;
    }
  }
  return out;
}

/** "ms:cell,ms:cell": how the log is sent to the server. */
export const logCode = (fills: readonly Fill[]): string => fills.map((f) => `${f.ms}:${f.cell}`).join(",");

export function parseLog(s: string): Fill[] | null {
  if (s === "") return [];
  const out: Fill[] = [];
  for (const part of s.split(",")) {
    const m = /^(\d+):(\d+)$/.exec(part);
    if (!m) return null;
    out.push({ ms: Number(m[1]), cell: Number(m[2]) });
  }
  return out;
}
