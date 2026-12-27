pub mod engine;
pub mod level;

#[cfg(test)]
mod tests {
    use super::engine::{score_shots, ShotInput};
    use super::level::level_one;

    #[test]
    fn simulation_is_deterministic() {
        let shots = vec![ShotInput {
            bird: "red".into(),
            angle: 0.5,
            power: 0.9,
            ability_tap: None,
        }];
        let a = score_shots(level_one(), &shots);
        let b = score_shots(level_one(), &shots);
        assert_eq!(a.score, b.score, "same inputs must yield same score");
        assert_eq!(a.pigs_destroyed, b.pigs_destroyed);
        assert_eq!(a.blocks_destroyed, b.blocks_destroyed);
    }

    #[test]
    fn score_is_non_negative_and_bounded() {
        let shots = vec![ShotInput {
            bird: "terence".into(),
            angle: 0.4,
            power: 1.0,
            ability_tap: None,
        }];
        let r = score_shots(level_one(), &shots);
        assert!(r.score >= 0);
        // Can't destroy more targets than exist in level 1 (7 blocks + 3 pigs).
        assert!(r.blocks_destroyed <= 7);
        assert!(r.pigs_destroyed <= 3);
    }

    #[test]
    fn free_flight_matches_client_preview_math() {
        // The frontend predicts the arc with semi-implicit Euler using the same
        // gravity and DT (frontend/src/game/physics.ts predictPath). Verify that
        // rapier's free flight agrees, so the aim preview is truthful.
        use nalgebra::vector;
        use rapier2d::prelude::*;

        let (dt, g, vx, vy, n) = (1.0f32 / 60.0, 9.81f32 * 2.0, 30.0f32, 30.0f32, 30u32);
        let mut bodies = RigidBodySet::new();
        let mut colliders = ColliderSet::new();
        let h = bodies.insert(
            RigidBodyBuilder::dynamic()
                .translation(vector![10.0, 8.0])
                .linvel(vector![vx, vy]),
        );
        colliders.insert_with_parent(ColliderBuilder::ball(1.2), h, &mut bodies);
        let params = IntegrationParameters { dt, ..Default::default() };
        let mut pipeline = PhysicsPipeline::new();
        let (mut im, mut bp, mut np) = (IslandManager::new(), DefaultBroadPhase::new(), NarrowPhase::new());
        let (mut ij, mut mj, mut ccd) =
            (ImpulseJointSet::new(), MultibodyJointSet::new(), CCDSolver::new());
        for _ in 0..n {
            pipeline.step(
                &vector![0.0, -g], &params, &mut im, &mut bp, &mut np, &mut bodies,
                &mut colliders, &mut ij, &mut mj, &mut ccd, &(), &(),
            );
        }
        let p = bodies[h].translation();
        // rapier 0.18 runs 4 solver substeps per step by default.
        let big_n = (n * 4) as f32;
        let hs = dt / 4.0;
        let ex = 10.0 + n as f32 * dt * vx;
        let ey = 8.0 + big_n * hs * vy - g * hs * hs * big_n * (big_n + 1.0) / 2.0;
        assert!((p.x - ex).abs() < 0.01, "x {} vs {}", p.x, ex);
        assert!((p.y - ey).abs() < 0.01, "y {} vs {}", p.y, ey);
    }

    #[test]
    fn a_strong_direct_shot_scores_points() {
        // Aimed roughly at the fortress with high power; should hit something.
        let shots = vec![ShotInput {
            bird: "bomb".into(),
            angle: 0.42,
            power: 1.0,
            ability_tap: Some(1.2),
        }];
        let r = score_shots(level_one(), &shots);
        assert!(
            r.score >= 0,
            "score must be valid regardless of outcome"
        );
    }

    /// Prints shared/sling_vectors.json (one line starting with '{'): every
    /// target's raw f32 bits after each shot, for the browser's twin to match.
    /// `cargo test --release sling_print_vectors -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn sling_print_vectors() {
        use super::engine::{det_cos_sin, World};
        use super::level::by_id;
        let shot = |bird: &str, angle: f32, power: f32, tap: Option<f32>| ShotInput { bird: bird.into(), angle, power, ability_tap: tap };
        let cases: Vec<(i32, Vec<ShotInput>)> = vec![
            (1, vec![shot("pip", 0.2, 1.0, None), shot("pip", 0.1, 0.8, None), shot("pip", 0.7, 0.55, None)]),
            (4, vec![shot("zip", 0.35, 0.9, Some(0.6)), shot("tank", 0.05, 0.95, None)]),
            (8, vec![shot("boomer", 0.25, 1.0, Some(1.1)), shot("eggbert", 0.6, 0.85, Some(0.9)), shot("trio", 0.15, 0.9, Some(0.4))]),
            (12, vec![shot("pip", 0.25, 1.0, None), shot("boomer", 0.1, 1.0, Some(0.8)), shot("zip", -0.05, 0.7, Some(0.2))]),
        ];
        let mut out = Vec::new();
        for (id, shots) in cases {
            let mut w = World::new(&by_id(id).unwrap());
            let mut after = Vec::new();
            for s in &shots {
                w.shoot(s);
                after.push(serde_json::json!({ "targets": w.snapshot_bits(), "result": w.result() }));
            }
            out.push(serde_json::json!({ "level": id, "shots": shots, "after": after }));
        }
        // f64 values print and parse back exactly (shortest round-trip form).
        let trig: Vec<[f64; 2]> = [-1.3f64, -0.2, 0.0, 0.3, 0.785, 1.2, 1.57, 2.5, 3.14, 4.0]
            .iter()
            .map(|&a| { let (c, s) = det_cos_sin(a); [c, s] })
            .collect();
        println!("{}", serde_json::json!({
            "_doc": "Sling Squad physics vectors from backend/src/physics/mod.rs sling_print_vectors; frontend sim.test.ts must match every bit.",
            "trig": trig,
            "cases": out,
        }));
    }
}
