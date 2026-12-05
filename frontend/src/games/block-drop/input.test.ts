import { describe, expect, it } from "vitest";
import { Code, Game, rules } from "./engine";
import { BlockControl, Gestures, actionForKey } from "./input";

describe("block drop controls", () => {
  it("held keys send one down and one up; the engine repeats", () => {
    const c = new BlockControl();
    const g = new Game(1);
    c.down("left");
    c.down("left");
    c.down("hard");
    expect(c.next(g)).toEqual([Code.LEFT_DOWN, Code.HARD_DROP]);
    g.step();
    c.up("left");
    c.up("left");
    expect(c.next(g)).toEqual([Code.LEFT_UP]);
    expect(c.log).toEqual([
      [0, Code.LEFT_DOWN],
      [0, Code.HARD_DROP],
      [1, Code.LEFT_UP],
    ]);
  });

  it("never sends more than the engine allows in one tick", () => {
    const c = new BlockControl();
    const g = new Game(1);
    for (let i = 0; i < rules.max_per_tick + 5; i++) c.push(Code.TURN_CW);
    expect(c.next(g)).toHaveLength(rules.max_per_tick);
    g.step();
    expect(c.next(g)).toHaveLength(5);
  });

  it("lets go of held keys on pause", () => {
    const c = new BlockControl();
    const g = new Game(1);
    c.down("right");
    c.down("soft");
    c.next(g);
    c.releaseAll();
    expect(c.next(g)).toEqual([Code.RIGHT_UP, Code.SOFT_UP]);
  });

  it("maps the default keys", () => {
    expect(actionForKey("ArrowLeft", {})).toBe("left");
    expect(actionForKey("Space", {})).toBe("hard");
    expect(actionForKey("KeyZ", {})).toBe("ccw");
    expect(actionForKey("KeyC", {})).toBe("hold");
    expect(actionForKey("KeyP", {})).toBe("pause");
    expect(actionForKey("KeyM", {})).toBeNull();
  });

  it("touch: a tap turns, a drag moves a cell at a time", () => {
    const t = new Gestures(30);
    t.start(100, 100, 0);
    expect(t.end(103, 102, 120)).toEqual([Code.TURN_CW]);
    t.start(100, 100, 0);
    expect(t.move(125, 102)).toEqual([]);
    expect(t.move(135, 102)).toEqual([Code.RIGHT_DOWN, Code.RIGHT_UP]);
    expect(t.move(200, 104)).toEqual([Code.RIGHT_DOWN, Code.RIGHT_UP, Code.RIGHT_DOWN, Code.RIGHT_UP]);
    expect(t.move(130, 104)).toEqual([Code.LEFT_DOWN, Code.LEFT_UP, Code.LEFT_DOWN, Code.LEFT_UP]);
    expect(t.end(130, 104, 700)).toEqual([]);
  });

  it("touch: drag down soft drops, a flick drops at once, a swipe up holds", () => {
    const t = new Gestures(30);
    t.start(100, 100, 0);
    expect(t.move(102, 160)).toEqual([Code.SOFT_DOWN]);
    expect(t.end(102, 220, 900)).toEqual([Code.SOFT_UP]);
    t.start(100, 100, 0);
    t.move(100, 150);
    expect(t.end(101, 190, 120)).toEqual([Code.SOFT_UP, Code.HARD_DROP]);
    t.start(100, 200, 0);
    t.move(100, 150);
    expect(t.end(100, 120, 200)).toEqual([Code.HOLD]);
    t.start(100, 100, 0);
    t.move(100, 160);
    expect(t.cancel()).toEqual([Code.SOFT_UP]);
  });
});
