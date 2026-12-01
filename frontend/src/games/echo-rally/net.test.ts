import { describe, expect, it } from "vitest";
import { Game, NO_INPUT, type Control, type Power } from "./engine";
import { applySnap, gameFromSnap, gameKey, readGuestMsg, readHostMsg, readSnap, snapOf } from "./net";

/** Both paddles chase the nearest ball; side 0 fires a power now and then. */
function controls(g: Game): [Control, Control] {
  const b = g.balls[0];
  const y = b ? b.y : 18000;
  const fire = g.tick % 400 === 100 ? Math.trunc(g.tick / 400) % 3 : null;
  return [
    { target: y, fire },
    { target: y + ((g.tick >> 5) % 2 ? 1500 : -1500), fire: g.tick === 900 ? 1 : null },
  ];
}

const KITS: [Power[], Power[]] = [
  ["grow", "multi-ball", "curve"],
  ["fog", "smash", "ghost"],
];

function playOut(g: Game, upTo = 200_000) {
  while (g.over === null && g.tick < upTo) g.step(controls(g));
}

describe("snapshots", () => {
  it("carry a match on exactly where it was", () => {
    const whole = new Game(77, 5, KITS);
    playOut(whole);
    expect(whole.over).not.toBeNull();

    const first = new Game(77, 5, KITS);
    playOut(first, 1500);
    // Through JSON, like the link.
    const snap = readSnap(JSON.parse(JSON.stringify(snapOf(first))));
    expect(snap).not.toBeNull();
    const second = gameFromSnap(snap!);
    playOut(second);
    expect(second.s).toEqual(whole.s);
  });

  it("restore into the same object", () => {
    const g = new Game(5, 7, [[], []]);
    for (let i = 0; i < 300; i++) g.step([NO_INPUT, NO_INPUT]);
    const snap = snapOf(g);
    for (let i = 0; i < 50; i++) g.step([NO_INPUT, NO_INPUT]);
    applySnap(g, snap);
    expect(g.tick).toBe(300);
    expect(snapOf(g)).toEqual(snap);
  });

  it("refuse broken ones", () => {
    const good = snapOf(new Game(1, 5, [[], []]));
    expect(readSnap(good)).not.toBeNull();
    expect(readSnap({ ...good, target: 6 })).toBeNull();
    expect(readSnap({ ...good, pads: [good.pads[0]] })).toBeNull();
    expect(readSnap({ ...good, pads: [{ ...good.pads[0], kit: ["laser"], used: [false] }, good.pads[1]] })).toBeNull();
    expect(readSnap({ ...good, balls: [{ x: "1" }] })).toBeNull();
    expect(readSnap({ ...good, tick: 1.5 })).toBeNull();
    expect(readSnap(null)).toBeNull();
  });
});

describe("messages", () => {
  const key = gameKey(2, 991);
  it("from the host", () => {
    const snap = snapOf(new Game(1, 5, [[], []]));
    const msg = JSON.stringify({
      t: "st",
      key,
      run: "play",
      wait: 0,
      snap,
      ev: [{ type: "hit", side: 1, speed: 600, x: 1, y: 2 }, { type: "boom" }],
    });
    const m = readHostMsg(msg);
    expect(m?.t).toBe("st");
    if (m?.t === "st") expect(m.ev).toEqual([{ type: "hit", side: 1, speed: 600, x: 1, y: 2 }]);
    expect(readHostMsg(JSON.stringify({ t: "hi", key }))).toEqual({ t: "hi", key });
    expect(readHostMsg(JSON.stringify({ t: "st", key, run: "dance", wait: 0, snap }))).toBeNull();
    expect(readHostMsg("{not json")).toBeNull();
    expect(readHostMsg({ t: "hi", key })).toBeNull();
  });

  it("from the guest", () => {
    expect(readGuestMsg(JSON.stringify({ t: "in", y: 99_999, k: 3 }))).toEqual({ t: "in", y: 36000, k: 3 });
    expect(readGuestMsg(JSON.stringify({ t: "fire", key, slot: 2 }))).toEqual({ t: "fire", key, slot: 2 });
    expect(readGuestMsg(JSON.stringify({ t: "fire", key, slot: 3 }))).toBeNull();
    expect(readGuestMsg(JSON.stringify({ t: "in", y: "up", k: 1 }))).toBeNull();
    expect(readGuestMsg(JSON.stringify({ t: "hi", key: "x".repeat(41) }))).toBeNull();
  });
});
