import { describe, expect, it } from "vitest";
import vectors from "../../../../shared/sling_vectors.json";
import { FALLBACK_BIRDS } from "./birds";
import { findLevel } from "./levels";
import { SlingWorld, detCosSin, loadRapier, type SimShot } from "./sim";

const bird = (id: string) => FALLBACK_BIRDS.find((b) => b.id === id) ?? FALLBACK_BIRDS[0];

function f64bits(v: number): string {
  const d = new DataView(new ArrayBuffer(8));
  d.setFloat64(0, v);
  return d.getBigUint64(0).toString();
}

describe("Sling Squad physics matches the server bit for bit", () => {
  it("launch trigonometry", () => {
    const angles = [-1.3, -0.2, 0.0, 0.3, 0.785, 1.2, 1.57, 2.5, 3.14, 4.0];
    const got = angles.map((a) => detCosSin(a).map(f64bits));
    expect(got).toEqual(vectors.trig.map((p) => p.map(f64bits)));
  });

  for (const c of vectors.cases) {
    it(`level ${c.level}: ${c.shots.map((s) => s.bird).join(", ")}`, async () => {
      const R = await loadRapier();
      const w = new SlingWorld(R, findLevel(c.level), bird);
      try {
        c.shots.forEach((s, i) => {
          w.shoot(s as SimShot);
          expect(w.result(), `result after shot ${i + 1}`).toEqual(c.after[i].result);
          expect(w.snapshotBits(), `targets after shot ${i + 1}`).toEqual(c.after[i].targets);
        });
      } finally {
        w.free();
      }
    });
  }
});
