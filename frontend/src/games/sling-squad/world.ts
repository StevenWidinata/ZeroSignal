import Matter from "matter-js";
import type { Level, Material } from "./levels";
import { PHYS } from "./physics";

/** World units -> canvas px. */
export const SCALE = 8;
/** One physics step (matches the server's DT). */
export const STEP_MS = 1000 / 60;
/** World units per second -> matter px per step. */
export const PX_PER_STEP = SCALE * PHYS.DT;

export interface WorldTarget {
  body: Matter.Body;
  hp: number;
  isPig: boolean;
  massWorld: number;
  destroyed: boolean;
  material?: Material;
}

/** World (origin bottom-left, +y up) -> canvas px (origin top-left, +y down). */
export function toPx(level: Level, x: number, y: number): { x: number; y: number } {
  return { x: x * SCALE, y: (level.height - y) * SCALE };
}

/** The level's physics world as the browser shows it: gravity equal to the
 * server's, the ground, every block and gobbo. Kept apart from the game
 * screen so tests can step it without a canvas. */
export function createWorld(level: Level): { engine: Matter.Engine; targets: WorldTarget[] } {
  const engine = Matter.Engine.create();
  // Make matter's gravity equal the server's in px/step^2.
  engine.gravity.scale = 1;
  engine.gravity.x = 0;
  engine.gravity.y = (PHYS.GRAVITY * SCALE * PHYS.DT * PHYS.DT) / (STEP_MS * STEP_MS);

  const w = level.width * SCALE;
  const h = level.height * SCALE;
  const ground = Matter.Bodies.rectangle(w / 2, h + 0.5 * SCALE, w * 2, SCALE, {
    isStatic: true,
    restitution: 0.1,
    label: "ground",
  });
  Matter.Composite.add(engine.world, ground);

  const targets: WorldTarget[] = [];
  const add = (body: Matter.Body, hp: number, isPig: boolean, massWorld: number, material?: Material) => {
    Matter.Composite.add(engine.world, body);
    targets.push({ body, hp, isPig, massWorld, destroyed: false, material });
  };
  for (const b of level.blocks) {
    const c = toPx(level, b.x, b.y + b.h / 2);
    const body = Matter.Bodies.rectangle(c.x, c.y, b.w * SCALE, b.h * SCALE, {
      density: 0.001,
      restitution: 0.05,
      frictionAir: 0,
      label: "block",
    });
    add(body, b.hp, false, b.w * b.h * 1.0, b.m);
  }
  for (const p of level.pigs) {
    const c = toPx(level, p.x, p.y);
    const body = Matter.Bodies.circle(c.x, c.y, p.r * SCALE, {
      density: 0.0006,
      restitution: 0.1,
      frictionAir: 0,
      label: "pig",
    });
    add(body, p.hp, true, Math.PI * p.r * p.r * 0.6);
  }
  return { engine, targets };
}
