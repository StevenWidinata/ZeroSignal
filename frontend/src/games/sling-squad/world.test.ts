import Matter from "matter-js";
import { describe, expect, it } from "vitest";
import { LEVELS } from "./levels";
import { SCALE, STEP_MS, createWorld } from "./world";

/** What the player sees must match the server's check that every fort
 * stands on its own: after a second to settle, no block slides or tips
 * and no gobbo rolls away. */
describe("forts stand still in the browser's physics", () => {
  for (const level of LEVELS) {
    it(`level ${level.id} (${level.name})`, () => {
      const { engine, targets } = createWorld(level);
      for (let i = 0; i < 60; i++) Matter.Engine.update(engine, STEP_MS);
      const start = targets.map((t) => ({ x: t.body.position.x, y: t.body.position.y, a: t.body.angle }));
      for (let i = 0; i < 300; i++) Matter.Engine.update(engine, STEP_MS);
      const moved = targets.map((t, i) => ({
        what: `${t.isPig ? "gobbo" : "block"} ${i}`,
        dist: Math.hypot(t.body.position.x - start[i].x, t.body.position.y - start[i].y) / SCALE,
        // A gobbo is round: turning in place doesn't matter.
        tilt: t.isPig ? 0 : Math.abs(t.body.angle - start[i].a),
      }));
      // Gobbos may settle a little (about 0.4 units, then they stop).
      const bad = moved.filter((m, i) => m.dist > (targets[i].isPig ? 1 : 0.5) || m.tilt > 0.1);
      expect(bad, JSON.stringify(bad)).toEqual([]);
    });
  }
});
