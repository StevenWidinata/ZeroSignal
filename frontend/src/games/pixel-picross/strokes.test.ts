import { describe, expect, it } from "vitest";
import { clock, lineCells, misses, moveCursor, paint, readSaved, solvedBy, strokeAction, touches } from "./strokes";
import { Mark, clues, parseGrid, replay } from "./rules";

// 3x3 plus sign.
const sol = parseGrid(3, "010111010")!;
const cl = clues(3, sol);
const empty = () => new Array<Mark>(9).fill(Mark.Empty);

describe("pixel picross board", () => {
  it("picks a stroke's action from its first cell", () => {
    expect(strokeAction("toggle", "fill", Mark.Empty, false)).toBe("fill");
    expect(strokeAction("toggle", "fill", Mark.Cross, false)).toBe("none");
    expect(strokeAction("toggle", "cross", Mark.Empty, false)).toBe("cross");
    expect(strokeAction("toggle", "cross", Mark.Cross, false)).toBe("clear");
    expect(strokeAction("toggle", "fill", Mark.Empty, true)).toBe("cross");
    expect(strokeAction("toggle", "fill", Mark.Filled, false)).toBe("none");
    // Cycle: empty -> X -> filled.
    expect(strokeAction("cycle", "fill", Mark.Empty, false)).toBe("cross");
    expect(strokeAction("cycle", "fill", Mark.Cross, false)).toBe("fill");
    expect(strokeAction("cycle", "fill", Mark.Cross, true)).toBe("clear");
    expect(strokeAction("cycle", "fill", Mark.Miss, false)).toBe("none");
    expect(touches("fill", Mark.Cross, "toggle")).toBe(false);
    expect(touches("fill", Mark.Cross, "cycle")).toBe(true);
  });

  it("paints, turns wrong fills into locked Xs and auto-crosses done lines", () => {
    const r = paint(empty(), sol, cl, 3, [3, 4, 5], "fill", "toggle");
    expect(r.fills).toEqual([3, 4, 5]);
    expect(r.misses).toEqual([]);
    // Row 1 done (nothing to cross in it); columns 0 and 2 done: their empties crossed.
    expect(r.marks).toEqual([Mark.Cross, 0, Mark.Cross, 1, 1, 1, Mark.Cross, 0, Mark.Cross]);
    const r2 = paint(r.marks, sol, cl, 3, [0], "fill", "cycle");
    expect(r2.misses).toEqual([0]);
    expect(r2.marks[0]).toBe(Mark.Miss);
    const r3 = paint(r2.marks, sol, cl, 3, [1, 7], "fill", "toggle");
    expect(solvedBy(r3.marks, sol)).toBe(true);
    expect(misses(r3.marks)).toBe(1);
    // The log the board builds replays to the same result on the server rules.
    const log = [...r.fills, ...r2.fills, ...r3.fills].map((cell, i) => ({ ms: i * 100, cell }));
    expect(replay(sol, log)).toEqual({ mistakes: 1, painted: 5, solved: true, last_ms: 500 });
    // Crosses and clears never log.
    const x = paint(empty(), sol, cl, 3, [0, 2], "cross", "toggle");
    expect(x.fills).toEqual([]);
    expect(paint(x.marks, sol, cl, 3, [0, 1], "clear", "toggle").marks.slice(0, 3)).toEqual([0, 0, Mark.Cross]);
  });

  it("locks strokes to a row or column", () => {
    expect(lineCells(5, 6, 9)).toEqual([6, 7, 8, 9]);
    expect(lineCells(5, 9, 6)).toEqual([9, 8, 7, 6]);
    expect(lineCells(5, 6, 21)).toEqual([6, 11, 16, 21]);
    // Mostly sideways: stays on the row.
    expect(lineCells(5, 6, 13)).toEqual([6, 7, 8]);
    expect(lineCells(5, 6, 6)).toEqual([6]);
  });

  it("moves, formats and restores", () => {
    expect([moveCursor(3, 0, "up"), moveCursor(3, 0, "down"), moveCursor(3, 2, "right"), moveCursor(3, 4, "left")]).toEqual([0, 3, 2, 3]);
    expect(clock(0)).toBe("0:00");
    expect(clock(247_900)).toBe("4:07");
    expect(clock(3_723_000)).toBe("1:02:03");
    expect(readSaved(null, 3)).toBeNull();
    expect(readSaved("{bad", 3)).toBeNull();
    expect(readSaved(JSON.stringify({ marks: [0, 1], log: [] }), 3)).toBeNull();
    expect(readSaved(JSON.stringify({ marks: empty(), log: [{ ms: 1, cell: 2 }] }), 3)).toEqual({ marks: empty(), log: [{ ms: 1, cell: 2 }] });
  });
});
