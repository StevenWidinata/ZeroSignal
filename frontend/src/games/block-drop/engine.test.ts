import { describe, expect, it } from "vitest";
import vectors from "../../../../shared/block_drop_vectors.json";
import { BY_SIZE, Code, Game, JUNK, ROWS, SHAPES, WIDTH, decodeJunk, junkCode, replay, replayGame, rules, type Snapshot, type Summary } from "./engine";

type Run = { seed: number; junk: boolean; stop_at: number | null; inputs: [number, number][]; summary: Summary; board: string };
type Snap = { snapshot: Snapshot; inputs: [number, number][]; until: number; summary: Summary; board: string };
const runs = (vectors as unknown as { runs: Run[] }).runs;
const snap = (vectors as unknown as { snapshot: Snap }).snapshot;

/** Cells by hand: rows from the bottom up; each letter is one group, 'x' rows are junk. */
function board(rowsFromBottom: string[]): Game {
  const g = new Game(1);
  const ids = new Map<string, number>();
  rowsFromBottom.forEach((row, k) => {
    const y = ROWS - 1 - k;
    [...row].forEach((ch, x) => {
      if (ch === ".") return;
      const key = ch === "x" ? `x${k}` : ch;
      if (!ids.has(key)) ids.set(key, ids.size + 1);
      g.groups[y * WIDTH + x] = ids.get(key)!;
      g.kinds[y * WIDTH + x] = ch === "x" ? JUNK : 1;
    });
  });
  g.nextGroup = ids.size + 1;
  return g;
}

const bit = rules.pieces.findIndex((p) => p.id === "bit");
/** Lock a vertical Bit with its bottom cell in column `x` on row `bottom` (1 = bottom row). */
function lockBit(g: Game, x: number, bottom: number) {
  g.active = { piece: { kind: bit, mirror: false }, turn: 1, x: x - 1, y: ROWS - bottom - 2 };
  expect(g.fits(g.active)).toBe(true);
  (g as unknown as { lock(): void }).lock();
}

describe("block drop engine", () => {
  it("replays the shared vectors exactly like the server", () => {
    expect(runs.length).toBeGreaterThanOrEqual(7);
    for (const run of runs) {
      const g = replayGame(run.seed, run.inputs, run.stop_at, run.junk);
      if (typeof g === "string") throw new Error(`seed ${run.seed}: ${g}`);
      expect(g.s).toEqual(run.summary);
      expect(g.boardText()).toBe(run.board);
    }
    // The vectors reach high levels, chains and junk.
    expect(Math.max(...runs.map((r) => r.summary.level))).toBeGreaterThanOrEqual(15);
    expect(Math.max(...runs.map((r) => r.summary.max_chain))).toBeGreaterThanOrEqual(2);
    expect(runs.some((r) => r.board.includes("x"))).toBe(true);
  });

  it("picks a game up from the server's snapshot and ends the same way", () => {
    const g = Game.fromSnapshot(snap.snapshot);
    let j = 0;
    while (g.over === null && g.tick < snap.until) {
      const ev: number[] = [];
      while (j < snap.inputs.length && snap.inputs[j][0] === g.tick) ev.push(snap.inputs[j++][1]);
      g.step(ev);
    }
    expect(g.s).toEqual(snap.summary);
    expect(g.boardText()).toBe(snap.board);
    // And a snapshot round-trips.
    const again = Game.fromSnapshot(JSON.parse(JSON.stringify(snap.snapshot)) as Snapshot);
    expect(again.toSnapshot()).toEqual(snap.snapshot);
  });

  it("builds twelve shapes of three sizes", () => {
    expect(SHAPES).toHaveLength(12);
    expect(BY_SIZE.map((b) => b.length)).toEqual([2, 5, 5]);
    expect(decodeJunk(junkCode(4, 7))).toEqual([4, 7]);
    expect(decodeJunk(junkCode(rules.junk.max_rows + 1, 0))).toBeNull();
    expect(decodeJunk(5)).toBeNull();
  });

  it("rejects bad input lists", () => {
    expect(replay(1, [[5, 0], [4, 1]])).toBe("unsorted");
    expect(replay(1, [[5, 10]])).toBe("bad_input");
    expect(replay(1, [[5, 1.5]])).toBe("bad_input");
    expect(replay(1, [[5, junkCode(2, 3)]])).toBe("bad_input");
    expect(replay(1, new Array(rules.max_per_tick + 1).fill([3, 4]))).toBe("too_many_in_tick");
    expect(replay(1, [[9_999_999, 0]])).toBe("after_end");
    expect(replay(1, [], 300)).toMatchObject({ ended_by: "quit", ticks: 300 });
  });

  it("a two-line clear pays and sends one junk row", () => {
    const g = board([".xxxxxxxxxxx", ".ddddddddddd"]);
    lockBit(g, 0, 1);
    expect(g.s).toMatchObject({ lines: 2, best_clear: 2, max_chain: 1, score: 300, junk_sent: 1 });
    expect(g.wait).toBe(rules.clear_ticks);
  });

  it("a falling group fills a gap and clears a second link", () => {
    const g = board(["xxxxxxxxxxx.", "aaaaa.aaaaaa", ".ccccccccccc", ".....h......", ".....h......"]);
    lockBit(g, 0, 3);
    expect(g.s).toMatchObject({ lines: 2, best_clear: 1, max_chain: 2, score: 300, junk_sent: 1 });
    expect(g.events.filter((e) => e.type === "clear").map((e) => (e.type === "clear" ? e.link : 0))).toEqual([1, 2]);
    expect(g.wait).toBe(rules.clear_ticks * 2);
  });

  it("junk rises from the bottom at the next lock", () => {
    const g = new Game(4);
    g.step();
    g.step([junkCode(3, 5)]);
    g.step([Code.HARD_DROP]);
    expect(g.events.some((e) => e.type === "junk")).toBe(true);
    for (let y = ROWS - 3; y < ROWS; y++) {
      for (let x = 0; x < WIDTH; x++) expect(g.filled(x, y)).toBe(x !== 5);
    }
  });

  it("shows where the piece will land", () => {
    const g = new Game(2);
    g.step();
    const land = g.landing()!;
    expect(g.onGround(land)).toBe(true);
    g.step([Code.HARD_DROP]);
    expect(g.s.pieces).toBe(1);
  });
});
