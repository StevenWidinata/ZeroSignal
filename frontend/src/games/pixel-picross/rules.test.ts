import { describe, expect, it } from "vitest";
import vectors from "../../../../shared/picross_vectors.json";
import { PACKS, PICTURES, colorsOf, inPack, packsOpen, picture, solutionOf } from "./pictures";
import {
  Mark,
  autoX,
  clues,
  doneLines,
  gridCode,
  lineDone,
  logCode,
  parseGrid,
  parseLog,
  replay,
  stars,
} from "./rules";

type Puzzle = { n: number; grid: string; rows: number[][]; cols: number[][]; picture?: string };
type Replay = { grid: string; log: string; result: { ok?: unknown; error?: string } };
type Line = { line: string; clue: number[]; done: boolean };
const V = vectors as { puzzles: Puzzle[]; replays: Replay[]; lines: Line[] };

describe("pixel picross rules", () => {
  it("gives the same clues as the server", () => {
    expect(V.puzzles.length).toBe(8);
    for (const p of V.puzzles) {
      const cells = parseGrid(p.n, p.grid)!;
      expect(gridCode(cells)).toBe(p.grid);
      expect(clues(p.n, cells)).toEqual({ rows: p.rows, cols: p.cols });
      if (p.picture) expect(gridCode(solutionOf(picture(p.picture)!))).toBe(p.grid);
    }
  });

  it("replays move logs like the server", () => {
    for (const r of V.replays) {
      const out = replay(parseGrid(5, r.grid)!, parseLog(r.log)!);
      if (r.result.error) expect(out).toBe(r.result.error);
      else expect(out).toEqual(r.result.ok);
    }
    expect(logCode(parseLog("10:3,20:4")!)).toBe("10:3,20:4");
    expect(parseLog("10:3,")).toBeNull();
    expect(parseGrid(2, "10x1")).toBeNull();
  });

  it("knows a done line", () => {
    for (const l of V.lines) {
      expect(lineDone([...l.line].map((c) => c === "1"), l.clue)).toBe(l.done);
    }
  });

  it("crosses the empty cells of done lines", () => {
    // Solution: row 0 = "#.#", rest empty except (1,1).
    const sol = [true, false, true, false, true, false, false, false, false];
    const c = clues(3, sol);
    const marks: Mark[] = [Mark.Filled, Mark.Empty, Mark.Filled, Mark.Empty, Mark.Empty, Mark.Empty, Mark.Empty, Mark.Empty, Mark.Empty];
    // Row 0 is done; columns 0 and 2 are done (one cell each); row 2 is empty = done.
    expect(doneLines(3, marks, c).rows).toEqual([true, false, true]);
    expect(autoX(3, marks, c)).toEqual([1, 3, 5, 6, 7, 8]);
    marks[4] = Mark.Filled;
    expect(autoX(3, marks, c)).toEqual([1, 3, 5, 6, 7, 8]);
    expect(stars(0)).toBe(3);
    expect(stars(2)).toBe(2);
    expect(stars(3)).toBe(1);
  });

  it("has 40 pictures, 10 per pack, all with colors", () => {
    expect(PACKS.map((p) => p.size)).toEqual([5, 10, 15, 20]);
    expect(PICTURES.length).toBe(40);
    for (const pack of PACKS) {
      const pics = inPack(pack.id);
      expect(pics.length).toBe(10);
      for (const p of pics) {
        expect(p.rows.length).toBe(pack.size);
        const sol = solutionOf(p);
        expect(colorsOf(p).map((c) => c !== null)).toEqual(sol);
      }
    }
    expect(packsOpen([])).toBe(1);
    expect(packsOpen([7])).toBe(2);
    expect(packsOpen([10, 7, 6])).toBe(3);
    expect(packsOpen([7, 7, 7, 7])).toBe(4);
  });
});
