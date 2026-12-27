// The browser's twin of the server's Sling Squad simulation
// (backend/src/physics/engine.rs `World`). Same rapier version, built with
// enhanced determinism, and the same operations in the same order: every f32
// step there is a Math.fround here. shared/sling_vectors.json (checked by
// sim.test.ts) proves the two agree bit for bit, so what the player watches
// is exactly what the server scores.
import RAPIER from "@dimforge/rapier2d-deterministic-compat";
import type { Ability } from "../../api/types";
import type { Level } from "./levels";

export type Rapier = typeof RAPIER;

const f = Math.fround;
const MAX_LAUNCH_SPEED = f(70);
export const DT = f(1 / 60);
const MAX_STEPS_PER_SHOT = 480;
const SETTLE_SPEED = f(0.6);
export const BIRD_RADIUS = f(1.2);
const IMPACT_RADIUS = f(3);
const GRAVITY = -f(f(9.81) * 2);
const POINTS_PER_PIG = 1000;
const POINTS_PER_BLOCK = 150;
/** Steps the fort settles for before the first bird (the server's SETTLE_STEPS). */
const SETTLE_STEPS = 60;

let ready: Promise<Rapier> | null = null;
/** Load rapier's WebAssembly once (it ships inside the package). */
export function loadRapier(): Promise<Rapier> {
  ready ??= RAPIER.init().then(() => RAPIER);
  return ready;
}

export interface SimShot {
  bird: string;
  angle: number;
  power: number;
  ability_tap: number | null;
}

/** A bird's stats as the server has them. */
export interface SimBird {
  id: string;
  mass: number;
  power: number;
  ability: Ability;
}

export interface SimTarget {
  body: InstanceType<Rapier["RigidBody"]>;
  hp: number;
  destroyed: boolean;
  isPig: boolean;
}

/** cos and sin from plain f64 arithmetic: the server's `det_cos_sin`. */
export function detCosSin(angle: number): [number, number] {
  const TWO_OVER_PI = 0.6366197723675814;
  const PIO2_HI = 1.5707963267341256;
  const PIO2_LO = 6.077100506506192e-11;
  const k = Math.floor(angle * TWO_OVER_PI + 0.5);
  const r = angle - k * PIO2_HI - k * PIO2_LO;
  const r2 = r * r;
  const s = r * (1 + r2 * (-1 / 6 + r2 * (1 / 120 + r2 * (-1 / 5040 + r2 * (1 / 362880 + r2 * (-1 / 39916800))))));
  const c = 1 + r2 * (-0.5 + r2 * (1 / 24 + r2 * (-1 / 720 + r2 * (1 / 40320 + r2 * (-1 / 3628800 + r2 * (1 / 479001600))))));
  switch (((k % 4) + 4) % 4) {
    case 0:
      return [c, s];
    case 1:
      return [-s, c];
    case 2:
      return [-c, -s];
    default:
      return [s, -c];
  }
}

/** nalgebra's f32 norm of (x, y). */
function norm(x: number, y: number): number {
  return f(Math.sqrt(f(f(x * x) + f(y * y))));
}

/** Round a shot to what the server will read (f32), before sending it. */
export function toServerShot(s: SimShot): SimShot {
  return { bird: s.bird, angle: f(s.angle), power: f(s.power), ability_tap: s.ability_tap === null ? null : f(s.ability_tap) };
}

interface Flight {
  shot: SimShot;
  bird: SimBird;
  body: InstanceType<Rapier["RigidBody"]>;
  step: number;
  abilityFired: boolean;
}

export class SlingWorld {
  readonly world: InstanceType<Rapier["World"]>;
  readonly targets: SimTarget[] = [];
  private flight: Flight | null = null;
  private readonly width: number;
  private readonly sling: [number, number];

  constructor(
    private readonly R: Rapier,
    level: Level,
    private readonly birds: (id: string) => SimBird,
  ) {
    this.width = f(level.width);
    this.sling = [f(level.slingshotX), f(level.slingshotY)];
    const w = new R.World({ x: 0, y: GRAVITY });
    w.timestep = DT;
    this.world = w;

    // Ground
    const ground = w.createRigidBody(R.RigidBodyDesc.fixed().setTranslation(f(this.width / 2), f(-0.5)));
    w.createCollider(R.ColliderDesc.cuboid(this.width, f(0.5)).setRestitution(f(0.1)), ground);
    // Blocks, then pigs, in level order (the server's handle order).
    for (const b of level.blocks) {
      const body = w.createRigidBody(R.RigidBodyDesc.dynamic().setTranslation(f(b.x), f(f(b.y) + f(f(b.h) / 2))));
      w.createCollider(R.ColliderDesc.cuboid(f(f(b.w) / 2), f(f(b.h) / 2)).setDensity(1).setRestitution(f(0.05)), body);
      this.targets.push({ body, hp: f(b.hp), destroyed: false, isPig: false });
    }
    for (const p of level.pigs) {
      const body = w.createRigidBody(R.RigidBodyDesc.dynamic().setTranslation(f(p.x), f(p.y)));
      w.createCollider(R.ColliderDesc.ball(f(p.r)).setDensity(f(0.6)).setRestitution(f(0.1)), body);
      this.targets.push({ body, hp: f(p.hp), destroyed: false, isPig: true });
    }
    for (let i = 0; i < SETTLE_STEPS; i++) w.step();
  }

  /** The bird in flight, if any. */
  get birdBody(): InstanceType<Rapier["RigidBody"]> | null {
    return this.flight?.body ?? null;
  }

  get flying(): boolean {
    return this.flight !== null;
  }

  /** Seconds the current bird has flown (the server's `elapsed`). */
  get elapsed(): number {
    return this.flight ? f(this.flight.step * DT) : 0;
  }

  /** Spawn the bird and start its flight (no physics step yet). */
  launch(shot: SimShot): void {
    const R = this.R;
    const bird = this.birds(shot.bird);
    const power = Math.min(1, Math.max(0, f(shot.power)));
    const speed = f(f(MAX_LAUNCH_SPEED * power) * f(bird.power));
    const [c, s] = detCosSin(f(shot.angle));
    const vx = f(speed * f(c));
    const vy = f(speed * f(s));
    const body = this.world.createRigidBody(
      R.RigidBodyDesc.dynamic().setTranslation(this.sling[0], this.sling[1]).setLinvel(vx, vy).setCcdEnabled(true),
    );
    this.world.createCollider(R.ColliderDesc.ball(BIRD_RADIUS).setDensity(f(bird.mass)).setRestitution(f(0.1)), body);
    this.flight = { shot: { ...shot, ability_tap: shot.ability_tap === null ? null : f(shot.ability_tap) }, bird, body, step: 0, abilityFired: false };
  }

  /** Ask for the ability now (live play): it fires at the next step, and
   * the shot records that step's time so the server fires it there too. */
  tapAbility(): boolean {
    const fl = this.flight;
    if (!fl || fl.abilityFired || fl.shot.ability_tap !== null) return false;
    fl.shot.ability_tap = f(fl.step * DT);
    return true;
  }

  /** The shot as it will be sent (its ability time included). */
  get currentShot(): SimShot | null {
    return this.flight ? { ...this.flight.shot } : null;
  }

  /** One step of the flight. Returns true when the shot is over (the bird
   * is then removed, like on the server). */
  tick(): boolean {
    const fl = this.flight;
    if (!fl) return true;
    const elapsed = f(fl.step * DT);
    if (!fl.abilityFired && fl.shot.ability_tap !== null && elapsed >= fl.shot.ability_tap) {
      this.fireAbility(fl);
      fl.abilityFired = true;
    }
    this.world.step();
    this.applyImpacts(fl.body);
    fl.step++;
    const t = fl.body.translation();
    const v = fl.body.linvel();
    let done = norm(v.x, v.y) < SETTLE_SPEED && t.y <= 1.5 && elapsed > 0.5;
    if (t.x > f(this.width + 10) || t.x < -10) done = true;
    if (fl.step >= MAX_STEPS_PER_SHOT) done = true;
    if (done) {
      this.world.removeRigidBody(fl.body);
      this.flight = null;
    }
    return done;
  }

  /** A whole shot at once (tests and replays). */
  shoot(shot: SimShot): void {
    this.launch(shot);
    while (!this.tick()) {
      /* fly */
    }
  }

  private fireAbility(fl: Flight): void {
    const body = fl.body;
    const vel = body.linvel();
    const pos = body.translation();
    switch (fl.bird.ability) {
      case "dash": {
        const n = norm(vel.x, vel.y);
        const [dx, dy] = n > f(0.01) ? [f(vel.x / n), f(vel.y / n)] : [1, 0];
        body.setLinvel({ x: f(vel.x + f(dx * 40)), y: f(vel.y + f(dy * 40)) }, true);
        break;
      }
      case "egg_drop":
        body.setLinvel({ x: vel.x, y: f(vel.y - 50) }, true);
        break;
      case "explode":
        for (const t of this.targets) {
          const tp = t.body.translation();
          const dx = f(tp.x - pos.x);
          const dy = f(tp.y - pos.y);
          const dist = norm(dx, dy);
          if (dist < 10 && dist > f(0.001)) {
            const falloff = f(1 - f(dist / 10));
            const n = norm(dx, dy);
            const ix = f(f(f(dx / n) * 220) * falloff);
            const iy = f(f(f(dy / n) * 220) * falloff);
            t.body.applyImpulse({ x: ix, y: iy }, true);
          }
        }
        break;
      case "split":
        body.setLinvel({ x: f(vel.x * f(1.2)), y: f(vel.y + 15) }, true);
        break;
      default:
        break;
    }
  }

  private applyImpacts(bird: InstanceType<Rapier["RigidBody"]>): void {
    const bp = bird.translation();
    const bv = bird.linvel();
    const vel = norm(bv.x, bv.y);
    const mass = bird.mass();
    for (const t of this.targets) {
      if (t.destroyed) continue;
      const tp = t.body.translation();
      const dist = norm(f(bp.x - tp.x), f(bp.y - tp.y));
      if (dist < IMPACT_RADIUS) {
        const impact = f(f(f(f(0.5 * mass) * vel) * vel) * f(0.02));
        if (impact > 1) {
          t.hp = f(t.hp - impact);
          if (t.hp <= 0) {
            t.destroyed = true;
            t.body.setTranslation({ x: -1000, y: -1000 }, true);
            t.body.setLinvel({ x: 0, y: 0 }, true);
            t.body.setAngvel(0, true);
          }
        }
      }
    }
  }

  result(): { score: number; pigs_destroyed: number; blocks_destroyed: number } {
    const pigs = this.targets.filter((t) => t.isPig && t.destroyed).length;
    const blocks = this.targets.filter((t) => !t.isPig && t.destroyed).length;
    return { score: pigs * POINTS_PER_PIG + blocks * POINTS_PER_BLOCK, pigs_destroyed: pigs, blocks_destroyed: blocks };
  }

  /** Every target's x, y, angle and hp as raw f32 bits (vectors). */
  snapshotBits(): [number, number, number, number][] {
    const buf = new DataView(new ArrayBuffer(4));
    const bits = (v: number) => {
      buf.setFloat32(0, v);
      return buf.getUint32(0);
    };
    return this.targets.map((t) => {
      const p = t.body.translation();
      return [bits(p.x), bits(p.y), bits(t.body.rotation()), bits(t.hp)];
    });
  }

  free(): void {
    this.world.free();
  }
}
