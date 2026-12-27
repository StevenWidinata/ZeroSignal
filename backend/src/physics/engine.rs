//! Authoritative, deterministic physics simulation.
//!
//! The client sends only *shot inputs* (which bird, angle, power, and an
//! optional ability-tap time). The server re-simulates every shot here with a
//! fixed timestep and computes the real score. Because the client never sends a
//! score, and the simulation is server-side, scores cannot be forged.
//!
//! The browser runs the very same simulation (`frontend/src/games/sling-squad/
//! sim.ts`) on rapier's deterministic web build (same rapier version, built
//! with `enhanced-determinism`), so what the player sees is what counts. Keep
//! the two line for line: every f32 operation here has a `Math.fround` twin
//! there, and `shared/sling_vectors.json` checks they agree bit for bit.

use nalgebra::vector;
use rapier2d::prelude::*;
use serde::{Deserialize, Serialize};

use crate::birds::{self, Ability};
use crate::physics::level::Level;

/// Maximum launch speed (world units / second) at power = 1.0.
const MAX_LAUNCH_SPEED: f32 = 70.0;
/// Fixed simulation timestep.
const DT: f32 = 1.0 / 60.0;
/// Max steps simulated per shot (~8 seconds) to bound compute.
const MAX_STEPS_PER_SHOT: u32 = 480;
/// Speed below which a shot is considered "settled" and we stop early.
const SETTLE_SPEED: f32 = 0.6;
const BIRD_RADIUS: f32 = 1.2;
/// The bird damages targets whose centre is closer than this.
const IMPACT_RADIUS: f32 = 3.0;
/// Steps the fort settles for before the first bird (so nothing floats
/// while the player aims).
pub const SETTLE_STEPS: u32 = 60;

/// A single shot submitted by the client.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ShotInput {
    pub bird: String,
    /// Launch angle in radians (0 = +x, pi/2 = up).
    pub angle: f32,
    /// Launch power in [0, 1].
    pub power: f32,
    /// Optional time (seconds after launch) at which the ability is triggered.
    pub ability_tap: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimResult {
    pub score: i32,
    pub pigs_destroyed: usize,
    pub blocks_destroyed: usize,
}

/// Points awarded.
const POINTS_PER_PIG: i32 = 1000;
const POINTS_PER_BLOCK: i32 = 150;

struct Target {
    handle: RigidBodyHandle,
    hp: f32,
    destroyed: bool,
    is_pig: bool,
}

/// cos and sin from plain f64 arithmetic (no platform maths library), so the
/// browser's twin computes the very same launch velocity.
pub fn det_cos_sin(angle: f64) -> (f64, f64) {
    const TWO_OVER_PI: f64 = 0.636_619_772_367_581_4;
    const PIO2_HI: f64 = 1.570_796_326_734_125_6;
    const PIO2_LO: f64 = 6.077_100_506_506_192e-11;
    let k = (angle * TWO_OVER_PI + 0.5).floor();
    let r = (angle - k * PIO2_HI) - k * PIO2_LO;
    let r2 = r * r;
    // Taylor series, enough terms for |r| <= pi/4.
    let s = r * (1.0 + r2 * (-1.0 / 6.0 + r2 * (1.0 / 120.0 + r2 * (-1.0 / 5040.0 + r2 * (1.0 / 362_880.0 + r2 * (-1.0 / 39_916_800.0))))));
    let c = 1.0 + r2 * (-0.5 + r2 * (1.0 / 24.0 + r2 * (-1.0 / 720.0 + r2 * (1.0 / 40320.0 + r2 * (-1.0 / 3_628_800.0 + r2 * (1.0 / 479_001_600.0))))));
    match (k as i64).rem_euclid(4) {
        0 => (c, s),
        1 => (-s, c),
        2 => (-c, -s),
        _ => (s, -c),
    }
}

/// A level's physics world: built once, then shot at.
pub struct World {
    width: f32,
    slingshot: [f32; 2],
    bodies: RigidBodySet,
    colliders: ColliderSet,
    islands: IslandManager,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    impulse_joints: ImpulseJointSet,
    multibody_joints: MultibodyJointSet,
    ccd: CCDSolver,
    pipeline: PhysicsPipeline,
    params: IntegrationParameters,
    gravity: Vector<Real>,
    targets: Vec<Target>,
}

impl World {
    pub fn new(level: &Level) -> Self {
        let mut bodies = RigidBodySet::new();
        let mut colliders = ColliderSet::new();

        // Ground
        let ground = bodies.insert(RigidBodyBuilder::fixed().translation(vector![level.width / 2.0, -0.5]));
        colliders.insert_with_parent(ColliderBuilder::cuboid(level.width, 0.5).restitution(0.1), ground, &mut bodies);

        let mut targets: Vec<Target> = Vec::new();
        // Blocks (dynamic, destructible)
        for b in &level.blocks {
            let rb = bodies.insert(RigidBodyBuilder::dynamic().translation(vector![b.x, b.y + b.h / 2.0]));
            colliders.insert_with_parent(
                ColliderBuilder::cuboid(b.w / 2.0, b.h / 2.0).density(1.0).restitution(0.05),
                rb,
                &mut bodies,
            );
            targets.push(Target { handle: rb, hp: b.hp, destroyed: false, is_pig: false });
        }
        // Pigs (dynamic, destructible)
        for p in &level.pigs {
            let rb = bodies.insert(RigidBodyBuilder::dynamic().translation(vector![p.x, p.y]));
            colliders.insert_with_parent(ColliderBuilder::ball(p.r).density(0.6).restitution(0.1), rb, &mut bodies);
            targets.push(Target { handle: rb, hp: p.hp, destroyed: false, is_pig: true });
        }

        let mut world = World {
            width: level.width,
            slingshot: [level.slingshot_x, level.slingshot_y],
            bodies,
            colliders,
            islands: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            ccd: CCDSolver::new(),
            pipeline: PhysicsPipeline::new(),
            params: IntegrationParameters { dt: DT, ..Default::default() },
            gravity: vector![0.0, -9.81 * 2.0],
            targets,
        };
        for _ in 0..SETTLE_STEPS {
            world.step();
        }
        world
    }

    fn step(&mut self) {
        self.pipeline.step(
            &self.gravity,
            &self.params,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.ccd,
            &(),
            &(),
        );
    }

    /// Fly one bird until it settles, leaves the screen or runs out of time.
    pub fn shoot(&mut self, shot: &ShotInput) {
        let variant = birds::find(&shot.bird).unwrap_or(&birds::BIRDS[0]);
        let power = shot.power.clamp(0.0, 1.0);
        let speed = MAX_LAUNCH_SPEED * power * variant.power;
        let (c, s) = det_cos_sin(f64::from(shot.angle));
        let vx = speed * (c as f32);
        let vy = speed * (s as f32);

        // Spawn the bird at the slingshot.
        let bird = self.bodies.insert(
            RigidBodyBuilder::dynamic()
                .translation(vector![self.slingshot[0], self.slingshot[1]])
                .linvel(vector![vx, vy])
                .ccd_enabled(true),
        );
        self.colliders.insert_with_parent(
            ColliderBuilder::ball(BIRD_RADIUS).density(variant.mass).restitution(0.1),
            bird,
            &mut self.bodies,
        );

        let mut ability_fired = false;
        for step in 0..MAX_STEPS_PER_SHOT {
            let elapsed = step as f32 * DT;
            // Trigger ability at the requested time (once).
            if !ability_fired {
                if let Some(tap) = shot.ability_tap {
                    if elapsed >= tap {
                        self.fire_ability(variant.ability, bird);
                        ability_fired = true;
                    }
                }
            }
            self.step();
            // Damage targets near the bird (simple, deterministic impact model).
            self.apply_impacts(bird);
            // Early-out once the bird has settled or left the screen.
            let b = &self.bodies[bird];
            let v = b.linvel();
            let on_ground = b.translation().y <= 1.5;
            if v.norm() < SETTLE_SPEED && on_ground && elapsed > 0.5 {
                break;
            }
            if b.translation().x > self.width + 10.0 || b.translation().x < -10.0 {
                break;
            }
        }

        // Remove the bird before the next shot.
        self.bodies.remove(bird, &mut self.islands, &mut self.colliders, &mut self.impulse_joints, &mut self.multibody_joints, true);
    }

    fn fire_ability(&mut self, ability: Ability, bird: RigidBodyHandle) {
        let vel = *self.bodies[bird].linvel();
        let pos = *self.bodies[bird].translation();
        match ability {
            Ability::Dash => {
                let dir = if vel.norm() > 0.01 { vel.normalize() } else { vector![1.0, 0.0] };
                let boosted = vel + dir * 40.0;
                self.bodies[bird].set_linvel(boosted, true);
            }
            Ability::EggDrop => {
                self.bodies[bird].set_linvel(vector![vel.x, vel.y - 50.0], true);
            }
            Ability::Explode => {
                // Radial impulse to nearby targets (the only other dynamic bodies).
                let blast_radius = 10.0;
                let blast_strength = 220.0;
                for t in &self.targets {
                    let body = &mut self.bodies[t.handle];
                    let d = body.translation() - pos;
                    let dist = d.norm();
                    if dist < blast_radius && dist > 0.001 {
                        let falloff = 1.0 - (dist / blast_radius);
                        let impulse = d.normalize() * blast_strength * falloff;
                        body.apply_impulse(impulse, true);
                    }
                }
            }
            Ability::Split => {
                // Nudge the bird upward to simulate a split spread.
                self.bodies[bird].set_linvel(vector![vel.x * 1.2, vel.y + 15.0], true);
            }
            Ability::None | Ability::Heavy => {}
        }
    }

    /// Deterministic impact model: when the bird is near a target, subtract
    /// kinetic energy from the target's hp. Destroyed targets are teleported
    /// far below the world so they stop participating (avoids mid-step collider
    /// removal, which would corrupt the island manager state).
    fn apply_impacts(&mut self, bird: RigidBodyHandle) {
        let b = &self.bodies[bird];
        let (bird_pos, bird_vel, bird_mass) = (*b.translation(), b.linvel().norm(), b.mass());
        for t in self.targets.iter_mut() {
            if t.destroyed {
                continue;
            }
            let tpos = *self.bodies[t.handle].translation();
            let dist = (bird_pos - tpos).norm();
            if dist < IMPACT_RADIUS {
                let impact = 0.5 * bird_mass * bird_vel * bird_vel * 0.02;
                if impact > 1.0 {
                    t.hp -= impact;
                    if t.hp <= 0.0 {
                        t.destroyed = true;
                        let body = &mut self.bodies[t.handle];
                        body.set_translation(vector![-1000.0, -1000.0], true);
                        body.set_linvel(vector![0.0, 0.0], true);
                        body.set_angvel(0.0, true);
                    }
                }
            }
        }
    }

    pub fn result(&self) -> SimResult {
        let pigs_destroyed = self.targets.iter().filter(|t| t.is_pig && t.destroyed).count();
        let blocks_destroyed = self.targets.iter().filter(|t| !t.is_pig && t.destroyed).count();
        SimResult {
            score: pigs_destroyed as i32 * POINTS_PER_PIG + blocks_destroyed as i32 * POINTS_PER_BLOCK,
            pigs_destroyed,
            blocks_destroyed,
        }
    }

    /// Every target's x, y, angle and hp as raw f32 bits (blocks, then pigs):
    /// the shared vectors compare these with the browser.
    pub fn snapshot_bits(&self) -> Vec<[u32; 4]> {
        self.targets
            .iter()
            .map(|t| {
                let b = &self.bodies[t.handle];
                [b.translation().x.to_bits(), b.translation().y.to_bits(), b.rotation().angle().to_bits(), t.hp.to_bits()]
            })
            .collect()
    }
}

pub struct Simulation {
    level: Level,
}

impl Simulation {
    pub fn new(level: Level) -> Self {
        Self { level }
    }

    /// Replay all shots and return the authoritative score.
    pub fn run(&self, shots: &[ShotInput]) -> SimResult {
        let mut world = World::new(&self.level);
        for shot in shots {
            world.shoot(shot);
        }
        world.result()
    }
}

/// Convenience entry point used by handlers.
pub fn score_shots(level: Level, shots: &[ShotInput]) -> SimResult {
    Simulation::new(level).run(shots)
}
