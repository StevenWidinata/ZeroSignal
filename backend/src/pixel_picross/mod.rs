//! Pixel Picross: number clues on every row and column describe a hidden
//! pixel picture. A picture campaign, random boards with one solution that
//! never needs a guess, and an online race.
// Used by the API from step 2 on.
#![allow(dead_code)]

pub mod generator;
pub mod pictures;
pub mod rules;
pub mod solver;

/// `shared/picross_vectors.json`, checked here and by
/// `frontend/src/games/pixel-picross/rules.test.ts`. Reprint with
/// `cargo test --release picross_print_vectors -- --ignored --nocapture`.
#[cfg(test)]
mod vectors {
    use super::generator::generate;
    use super::pictures::book;
    use super::rules::{clues, line_done, parse_log, replay, Grid};
    use serde_json::{json, Value};

    const V: &str = include_str!("../../../shared/picross_vectors.json");

    fn puzzles() -> Vec<Value> {
        let mut out = Vec::new();
        for (n, seed) in [(10usize, 1u32), (15, 2), (20, 3), (5, 4)] {
            let g = generate(n, seed);
            let c = clues(&g);
            out.push(json!({ "n": n, "seed": seed, "grid": g.code(), "rows": c.rows, "cols": c.cols }));
        }
        for id in ["heart", "owl", "ping", "castle"] {
            let g = book().picture(id).unwrap().grid();
            let c = clues(&g);
            out.push(json!({ "n": g.n, "picture": id, "grid": g.code(), "rows": c.rows, "cols": c.cols }));
        }
        out
    }

    fn replays() -> Vec<Value> {
        let heart = book().picture("heart").unwrap().grid();
        let solved: Vec<String> =
            (0..25).filter(|&i| heart.cells[i]).enumerate().map(|(k, i)| format!("{}:{}", k * 700, i)).collect();
        let with_miss = {
            let mut v = vec!["50:0".to_string(), "60:2".to_string()];
            v.extend(solved.iter().map(|s| {
                let (ms, c) = s.split_once(':').unwrap();
                format!("{}:{}", ms.parse::<u32>().unwrap() + 100, c)
            }));
            v
        };
        let logs = [
            solved.join(","),
            with_miss.join(","),
            solved[..10].join(","),
            "".to_string(),
            "100:1,90:3".to_string(),
            "100:1,200:1".to_string(),
            "100:25".to_string(),
            format!("{},99999:0", solved.join(",")),
        ];
        logs.iter()
            .map(|log| {
                let fills = parse_log(log).unwrap();
                let r = match replay(&heart, &fills) {
                    Ok(o) => json!({ "ok": o }),
                    Err(e) => json!({ "error": e }),
                };
                json!({ "n": 5, "grid": heart.code(), "log": log, "result": r })
            })
            .collect()
    }

    fn lines() -> Vec<Value> {
        let cases: [(&str, &[u8]); 6] =
            [("10110", &[1, 2]), ("10100", &[1, 2]), ("00000", &[]), ("11111", &[5]), ("01110", &[3]), ("11011", &[2, 1])];
        cases
            .iter()
            .map(|(line, clue)| {
                let painted: Vec<bool> = line.bytes().map(|b| b == b'1').collect();
                json!({ "line": line, "clue": clue, "done": line_done(&painted, clue) })
            })
            .collect()
    }

    fn all() -> Value {
        json!({ "puzzles": puzzles(), "replays": replays(), "lines": lines() })
    }

    #[test]
    #[ignore]
    fn picross_print_vectors() {
        println!("{}", serde_json::to_string(&all()).unwrap());
    }

    #[test]
    fn matches_the_shared_vectors() {
        let want: Value = serde_json::from_str(V).unwrap();
        assert_eq!(all(), want, "rerun picross_print_vectors");
        // And a stored grid parses back.
        let p = &want["puzzles"][0];
        assert!(Grid::parse(10, p["grid"].as_str().unwrap()).is_some());
    }
}
