import { describe, expect, it } from "vitest";
import type { BlockJunk, BlockSideNumbers } from "../../api/types";
import { Code, Game, JUNK, decodeJunk, junkCode } from "./engine";
import { MAX_STEPS, VersusLink, clockAt, parseBoard, type LiveInfo } from "./link";

const T0 = 1_000_000;
const numbers: BlockSideNumbers = { score: 0, lines: 0, level: 1, pieces: 0, sent: 0, max_chain: 0, over: false, tick: 0, incoming: 0 };

function info(game: Game, incoming: BlockJunk[], now: number): LiveInfo {
  return {
    phase: "playing",
    ready: true,
    seed: 7,
    start: T0,
    now,
    clock: clockAt(now - T0),
    winner: null,
    sides: [numbers, numbers],
    you: { game: game.toSnapshot(), incoming },
    rival: { board: "" },
  };
}

/** The server's side, cut down: steps its copy with each batch and checks the junk. */
class FakeServer {
  game = new Game(7);
  incoming: BlockJunk[] = [];
  batch(uci: string): "ok" | "wrong junk" | "late" | "stale" {
    const [head, ...rest] = uci.split(" ");
    const upto = Number(head.slice(1));
    if (upto < this.game.tick) return "stale";
    const inputs = rest.map((p) => p.split(".").map(Number) as [number, number]);
    const g = Game.fromSnapshot(this.game.toSnapshot());
    let k = 0;
    let taken = 0;
    while (g.tick < upto && g.over === null) {
      const ev: number[] = [];
      while (k < inputs.length && inputs[k][0] === g.tick) {
        const c = inputs[k][1];
        const j = decodeJunk(c);
        if (j) {
          const want = this.incoming[taken];
          if (!want || want.rows !== j[0] || want.gap !== j[1]) return "wrong junk";
          taken++;
        }
        ev.push(c);
        k++;
      }
      if (this.incoming[taken] && this.incoming[taken].due <= g.tick) return "late";
      g.step(ev);
    }
    this.game = g;
    this.incoming.splice(0, taken);
    return "ok";
  }
}

const at = (tick: number) => T0 + Math.ceil((tick * 1000) / 60) + 1;

describe("versus link", () => {
  it("follows the server's clock, not the frame rate", () => {
    const server = new FakeServer();
    const link = new VersusLink(info(server.game, [], T0 - 2000), T0 - 2000);
    expect(link.msToStart(T0 - 2000)).toBe(2000);
    expect(link.advance(T0 - 500)).toBe(0);
    expect(link.advance(at(30))).toBe(30);
    expect(link.game.tick).toBe(30);
    // A long gap (hidden tab) is made up in parts.
    expect(link.advance(at(1000))).toBe(MAX_STEPS);
    expect(link.game.tick).toBe(30 + MAX_STEPS);
  });

  it("sends every input once and the server's copy matches", () => {
    const server = new FakeServer();
    const link = new VersusLink(info(server.game, [], T0), T0);
    let t = 0;
    for (let round = 0; round < 60; round++) {
      t += 9;
      if (round % 3 === 0) link.control.down("hard");
      if (round % 5 === 1) {
        link.control.down("left");
        link.control.up("left");
      }
      if (round % 7 === 2) link.control.down("cw");
      link.advance(at(t));
      const uci = link.take();
      if (link.game.over !== null && uci === null) break;
      expect(uci).not.toBeNull();
      expect(server.batch(uci!)).toBe("ok");
      link.accepted(info(server.game, server.incoming, at(t)), at(t));
    }
    expect(link.take()).toBeNull();
    expect(server.game.toSnapshot()).toEqual(link.game.toSnapshot());
    expect(link.game.s.pieces).toBeGreaterThan(10);
  });

  it("takes junk in as soon as the server says, and it rises at the next lock", () => {
    const server = new FakeServer();
    const link = new VersusLink(info(server.game, [], T0), T0);
    link.advance(at(10));
    expect(server.batch(link.take()!)).toBe("ok");
    // The rival clears: 2 rows are on their way, due in 2 s.
    server.incoming.push({ rows: 2, gap: 3, due: 10 + 120 });
    link.advance(at(12));
    expect(server.batch(link.take()!)).toBe("ok");
    link.accepted(info(server.game, server.incoming, at(12)), at(12));
    expect(link.incomingRows()).toBe(2);
    link.advance(at(13));
    const b = link.take()!;
    expect(b).toContain(`12.${junkCode(2, 3)}`);
    expect(server.batch(b)).toBe("ok");
    link.accepted(info(server.game, server.incoming, at(13)), at(13));
    expect(server.incoming).toEqual([]);
    expect(link.incomingRows()).toBe(2); // waiting for the lock
    link.control.down("hard");
    link.advance(at(20));
    expect(server.batch(link.take()!)).toBe("ok");
    expect(link.game.kinds.filter((k) => k === JUNK).length).toBe(2 * 11);
    expect(link.incomingRows()).toBe(0);
    expect(server.game.toSnapshot()).toEqual(link.game.toSnapshot());
  });

  it("never takes the same junk twice when an answer crosses a batch", () => {
    const server = new FakeServer();
    const link = new VersusLink(info(server.game, [], T0), T0);
    link.advance(at(10));
    const first = link.take()!;
    server.incoming.push({ rows: 1, gap: 5, due: 10 + 120 });
    expect(server.batch(first)).toBe("ok");
    link.advance(at(12));
    // The answer to the first batch lists the junk...
    link.accepted(info(server.game, server.incoming, at(12)), at(12));
    // ...but the next batch goes out before a tick passed, so it isn't in it.
    const second = link.take()!;
    expect(second).not.toContain(`.${junkCode(1, 5)}`);
    // The junk goes into the inputs after that.
    link.advance(at(13));
    // The second batch's answer still lists it: it must not go in again.
    expect(server.batch(second)).toBe("ok");
    link.accepted(info(server.game, server.incoming, at(13)), at(13));
    link.advance(at(15));
    const third = link.take()!;
    expect(third.split(" ").filter((p) => p.endsWith(`.${junkCode(1, 5)}`))).toHaveLength(1);
    expect(server.batch(third)).toBe("ok");
    expect(server.incoming).toEqual([]);
    expect(server.game.toSnapshot()).toEqual(link.game.toSnapshot());
  });

  it("picks the game up from the server's copy and lets go of held keys", () => {
    const server = new FakeServer();
    const link = new VersusLink(info(server.game, [], T0), T0);
    link.control.down("left");
    link.advance(at(5));
    expect(server.batch(link.take()!)).toBe("ok");
    expect(server.game.left).toBe(true);
    // Something went wrong: start again from the server's copy.
    link.advance(at(40));
    link.take();
    server.incoming.push({ rows: 1, gap: 0, due: 200 });
    link.adopt(info(server.game, server.incoming, at(40)), at(40));
    expect(link.game.tick).toBe(5);
    link.advance(at(41));
    // The left key is let go, and the junk taken in, on the first tick.
    const uci = link.take()!;
    expect(uci).toContain(`5.${Code.LEFT_UP}`);
    expect(uci).toContain(`5.${junkCode(1, 0)}`);
    expect(server.batch(uci)).toBe("ok");
    expect(server.game.toSnapshot()).toEqual(link.game.toSnapshot());
  });

  it("reads the rival's board text", () => {
    const rows = parseBoard("..ab......../xxxxx.xxxxxx");
    expect(rows).toHaveLength(2);
    expect(rows[0].slice(0, 4)).toEqual([0, 0, 1, 2]);
    expect(rows[1][5]).toBe(0);
    expect(rows[1][0]).toBe(JUNK);
    expect(parseBoard("")).toEqual([]);
  });
});
