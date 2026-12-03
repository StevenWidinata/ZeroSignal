import { describe, expect, it } from "vitest";
import { Mark, clues, parseGrid } from "./rules";
import {
  COUNTDOWN_MS,
  KIT_SIZE,
  MISTAKE_FREEZE_MS,
  POWERS,
  activeEffects,
  inFogWindow,
  inkCover,
  logLine,
  mirrorCell,
  ownsPower,
  raceMarks,
  readNotes,
  rowOrder,
  secsLeft,
  toggleKit,
  usableKit,
} from "./race";

describe("race powers", () => {
  it("lists the 10 powers the server knows, 5 free", () => {
    expect(POWERS.map((p) => p.id)).toEqual([
      "reveal",
      "solve-line",
      "freeze",
      "ink-blot",
      "shield",
      "fog",
      "mirror",
      "eraser",
      "shuffle-clues",
      "blackout",
    ]);
    expect(POWERS.filter((p) => p.price === null)).toHaveLength(5);
    expect(POWERS.filter((p) => p.price !== null).map((p) => p.price)).toEqual([300, 350, 400, 450, 500]);
    expect([COUNTDOWN_MS, MISTAKE_FREEZE_MS, KIT_SIZE]).toEqual([3000, 5000, 3]);
  });

  it("owns free powers and bought ones", () => {
    expect(ownsPower(null, "freeze")).toBe(true);
    expect(ownsPower(null, "fog")).toBe(false);
    const c = { boards: [], fills: [], marks: [], powers: [{ id: "fog", name: "Fog", rarity: "rare", price: 300, owned: true }] };
    expect(ownsPower(c as never, "fog")).toBe(true);
    expect(ownsPower(c as never, "nope")).toBe(false);
  });

  it("picks at most 3 different powers you own", () => {
    const owns = (id: string) => id !== "fog";
    expect(usableKit(["fog", "reveal", "reveal", "nope", "shield", "freeze", "mirror"], owns)).toEqual(["reveal", "shield", "freeze"]);
    expect(toggleKit(["reveal"], "reveal")).toEqual([]);
    expect(toggleKit(["reveal", "fog", "shield"], "freeze")).toEqual(["reveal", "fog", "shield"]);
    expect(toggleKit(["reveal"], "freeze")).toEqual(["reveal", "freeze"]);
  });
});

describe("the race board", () => {
  // A 5x5 plus: rows 0/4 have 1 square, rows 1-3 three.
  const sol = parseGrid(5, "0010001110011100111000100")!;
  const c = clues(5, sol);

  it("shows confirmed squares, wrong fills, notes and pending fills", () => {
    const { marks, pending } = raceMarks(5, { painted: [2], crossed: [0] }, new Set([4, 2]), new Set([7, 2]), c);
    expect(marks[2]).toBe(Mark.Filled);
    expect(pending[2]).toBe(false);
    expect(marks[0]).toBe(Mark.Miss);
    expect(marks[7]).toBe(Mark.Filled);
    expect(pending[7]).toBe(true);
    // Row 0 is done (clue 1, square 2 painted): the rest of it gets Xs.
    expect([marks[1], marks[3], marks[4]]).toEqual([Mark.Cross, Mark.Cross, Mark.Cross]);
  });

  it("only counts confirmed squares for finished lines", () => {
    const { marks } = raceMarks(5, { painted: [], crossed: [] }, new Set(), new Set([2]), c);
    expect(marks[1]).toBe(Mark.Empty);
  });

  it("reads saved notes defensively", () => {
    expect([...readNotes("[1,2,99,-1,\"x\"]", 5)]).toEqual([1, 2]);
    expect(readNotes("not json", 5).size).toBe(0);
    expect(readNotes(null, 5).size).toBe(0);
  });
});

describe("effects", () => {
  it("keeps the ones still running", () => {
    const a = activeEffects(
      [
        { power: "fog", until: 100 },
        { power: "mirror", until: 300 },
      ],
      200,
    );
    expect(Object.keys(a)).toEqual(["mirror"]);
    expect(secsLeft(1001, 0)).toBe(2);
    expect(secsLeft(0, 10)).toBe(0);
  });

  it("ink covers one corner's clues", () => {
    expect(inkCover(5, 0)).toEqual({ cols: [true, true, true, false, false], rows: [true, true, true, false, false] });
    expect(inkCover(4, 2)).toEqual({ cols: [false, false, true, true], rows: [false, false, true, true] });
    expect(inkCover(4, 3).cols).toEqual([true, true, false, false]);
    expect(inkCover(4, 3).rows).toEqual([false, false, true, true]);
  });

  it("fog leaves a 5x5 window, mirror flips columns, shuffle checks its order", () => {
    expect(inFogWindow(10, 0, 22)).toBe(true);
    expect(inFogWindow(10, 0, 3)).toBe(false);
    expect(inFogWindow(10, 55, 33)).toBe(true);
    expect(mirrorCell(5, 0)).toBe(4);
    expect(mirrorCell(5, 7)).toBe(7);
    expect(mirrorCell(5, 9)).toBe(5);
    expect(rowOrder(3, [2, 0, 1])).toEqual([2, 0, 1]);
    expect(rowOrder(3, [2, 2, 1])).toEqual([0, 1, 2]);
    expect(rowOrder(3, undefined)).toEqual([0, 1, 2]);
  });

  it("says each power use from your side", () => {
    expect(logLine({ seat: 1, power: "fog", blocked: false }, 1, "Sam")).toBe("You sent Fog at Sam.");
    expect(logLine({ seat: 2, power: "fog", blocked: false }, 1, "Sam")).toBe("Sam sent Fog at you.");
    expect(logLine({ seat: 2, power: "reveal", blocked: false }, 1, "Sam")).toBe("Sam used Reveal.");
    expect(logLine({ seat: 1, power: "freeze", blocked: true }, 1, "Sam")).toBe("Your Freeze hit Sam's Shield.");
    expect(logLine({ seat: 2, power: "freeze", blocked: true }, 1, "Sam")).toBe("Your Shield stopped Sam's Freeze.");
  });
});
