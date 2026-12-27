import type { Bird } from "../../api/types";
import { hasActiveAbility } from "./birds";
import { MATERIAL_COLOR, findWorld, type Level, type Material } from "./levels";
import { currentAction } from "../../platform/keymap";
import { PHYS, type Vec, launchFromDrag, launchVelocity, predictPath } from "./physics";
import { SlingWorld, toServerShot, type Rapier, type SimShot } from "./sim";

const SCALE = 8; // world units -> canvas px
const STEP_MS = 1000 / 60; // one physics step (the server's DT)

export const MAX_SHOTS = 5; // must match backend scores.rs MAX_SHOTS
const MAX_DRAG_PX = 12 * SCALE; // pull distance for 100% power
const MIN_POWER = 0.08; // smaller pulls cancel instead of wasting a bird
const PREVIEW_SECONDS = 0.75; // short arc, Sling Squads style
const MAX_STEPS_PER_FRAME = 5; // avoid spiral-of-death after tab switch
const NEXT_BIRD_DELAY_STEPS = 30;
const PIXEL_FONT = '"Press Start 2P", ui-monospace, monospace';

export interface ShotRecord {
  bird: string;
  angle: number;
  power: number;
  ability_tap: number | null;
}

interface EngineCallbacks {
  onShotComplete: (shots: ShotRecord[]) => void;
  onStatus: (msg: string) => void;
}

/** How a target looks (the simulation keeps where it is). */
interface Look {
  isPig: boolean;
  w: number;
  h: number;
  r: number;
  material: Material;
}

interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  color: string;
}

type Phase = "ready" | "aiming" | "flying" | "between" | "finished";

export type CanvasTheme = "light" | "dark";

interface Palette {
  skyTop: string;
  skyBottom: string;
  hillBack: string;
  hillFront: string;
  grass: string;
  dirt: string;
  orb: string; // sun or moon
  cloud: string;
  stars: boolean;
  ring: string;
}

/** The theme's palette; by day each world has its own sky and ground. */
function paletteFor(theme: CanvasTheme, worldId: number): Palette {
  const base = PALETTES[theme];
  const w = findWorld(worldId);
  if (theme === "dark") return { ...base, grass: w.ground };
  return { ...base, skyTop: w.sky[0], skyBottom: w.sky[1], grass: w.ground, hillFront: w.ground };
}

const PALETTES: Record<CanvasTheme, Palette> = {
  light: {
    skyTop: "#5fb4ff",
    skyBottom: "#dff3ff",
    hillBack: "#8fe3b0",
    hillFront: "#3bce7a",
    grass: "#1f9d55",
    dirt: "#8b5a2b",
    orb: "#ffd23f",
    cloud: "#ffffff",
    stars: false,
    ring: "rgba(20,25,54,0.4)",
  },
  dark: {
    skyTop: "#070a24",
    skyBottom: "#2a3a8f",
    hillBack: "#1d3f6e",
    hillFront: "#155e3b",
    grass: "#3bce7a",
    dirt: "#4a2f17",
    orb: "#ffd23f",
    cloud: "rgba(169,177,214,0.35)",
    stars: true,
    ring: "rgba(255,210,63,0.45)",
  },
};

function mixHex(a: string, b: string, t: number): string {
  const pa = parseInt(a.slice(1), 16);
  const pb = parseInt(b.slice(1), 16);
  const ch = (s: number) =>
    Math.round(((pa >> s) & 255) * (1 - t) + ((pb >> s) & 255) * t);
  return `rgb(${ch(16)},${ch(8)},${ch(0)})`;
}

/** Small deterministic PRNG so the background is identical every render. */
function seeded(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

export class GameEngine {
  private sim: SlingWorld;
  private ctx: CanvasRenderingContext2D;
  private looks: Look[];
  /** Where each target was last drawn (px), for its break-up burst. */
  private lastPx: Vec[] = [];
  private shown: boolean[] = [];
  private particles: Particle[] = [];

  private phase: Phase = "ready";
  private shots: ShotRecord[] = [];
  private grab: Vec = { x: 0, y: 0 };
  private pointer: Vec = { x: 0, y: 0 };
  private pointerId: number | null = null;

  private flightSteps = 0;
  private betweenSteps = 0;
  private trail: Vec[] = [];
  private lastTrail: Vec[] = [];

  private raf = 0;
  private lastTime: number | null = null;
  private acc = 0;
  private dead = false;
  private detach: () => void = () => {};
  private palette: Palette;
  private bg: HTMLCanvasElement | null = null;

  constructor(
    private canvas: HTMLCanvasElement,
    R: Rapier,
    private level: Level,
    private bird: Bird,
    private callbacks: EngineCallbacks,
    theme: CanvasTheme = "dark",
  ) {
    this.palette = paletteFor(theme, this.level.world);
    canvas.width = level.width * SCALE;
    canvas.height = level.height * SCALE;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("canvas 2d context unavailable");
    this.ctx = ctx;

    // The very simulation the server runs (see sim.ts); the bird in flight
    // is always the one picked when it was launched.
    this.sim = new SlingWorld(R, level, () => this.bird);
    this.looks = [
      ...level.blocks.map((b) => ({ isPig: false, w: b.w, h: b.h, r: 0, material: b.m })),
      ...level.pigs.map((p) => ({ isPig: true, w: 0, h: 0, r: p.r, material: "wood" as Material })),
    ];
    this.shown = this.looks.map(() => true);
    this.rememberPositions();
    this.attachInput();
    this.raf = requestAnimationFrame(this.frame);
  }

  // ---------- coordinates ----------

  // World (origin bottom-left, +y up) -> canvas px (origin top-left, +y down).
  private toPx(x: number, y: number): Vec {
    return { x: x * SCALE, y: (this.level.height - y) * SCALE };
  }

  private slingPx(): Vec {
    return this.toPx(this.level.slingshotX, this.level.slingshotY);
  }

  // ---------- world ----------

  // ---------- main loop ----------

  private frame = (t: number) => {
    if (this.dead) return;
    if (this.lastTime === null) this.lastTime = t;
    this.acc = Math.min(this.acc + (t - this.lastTime), STEP_MS * MAX_STEPS_PER_FRAME);
    this.lastTime = t;
    while (this.acc >= STEP_MS) {
      this.step();
      this.acc -= STEP_MS;
    }
    this.draw();
    this.raf = requestAnimationFrame(this.frame);
  };

  private step() {
    this.stepParticles();
    if (this.phase === "flying" && this.sim.flying) {
      const shot = this.sim.currentShot;
      const done = this.sim.tick();
      this.flightSteps++;
      this.burstBroken();
      this.rememberPositions();
      const bird = this.sim.birdBody;
      if (bird && this.flightSteps % 3 === 0) {
        const p = bird.translation();
        this.trail.push(this.toPx(p.x, p.y));
      }
      if (done) {
        // Keep the shot exactly as flown (its ability time included).
        if (shot) this.shots[this.shots.length - 1] = toServerShot(shot);
        this.endShot();
      }
    } else if (this.phase === "between") {
      if (--this.betweenSteps <= 0) this.nextBird();
    }
  }

  private rememberPositions() {
    this.sim.targets.forEach((t, i) => {
      if (t.destroyed) return;
      const p = t.body.translation();
      this.lastPx[i] = this.toPx(p.x, p.y);
    });
  }

  /** A burst where each newly broken target was. */
  private burstBroken() {
    this.sim.targets.forEach((t, i) => {
      if (!t.destroyed || !this.shown[i]) return;
      this.shown[i] = false;
      const at = this.lastPx[i] ?? { x: 0, y: 0 };
      const L = this.looks[i];
      const color = L.isPig ? "#9d4edd" : MATERIAL_COLOR[L.material][0];
      for (let k = 0; k < 14; k++) {
        const a = Math.random() * Math.PI * 2;
        const sp = 1 + Math.random() * 3;
        this.particles.push({ x: at.x, y: at.y, vx: Math.cos(a) * sp, vy: Math.sin(a) * sp - 1, life: 30 + Math.random() * 20, color });
      }
    });
  }

  private stepParticles() {
    for (const p of this.particles) {
      p.x += p.vx;
      p.y += p.vy;
      p.vy += 0.15;
      p.life--;
    }
    this.particles = this.particles.filter((p) => p.life > 0);
  }

  // ---------- input (mouse + touch via Pointer Events) ----------

  private eventPos(e: PointerEvent): Vec {
    const r = this.canvas.getBoundingClientRect();
    // Account for CSS scaling of the canvas.
    return {
      x: ((e.clientX - r.left) * this.canvas.width) / r.width,
      y: ((e.clientY - r.top) * this.canvas.height) / r.height,
    };
  }

  private attachInput() {
    const c = this.canvas;
    c.style.touchAction = "none";

    const onDown = (e: PointerEvent) => {
      if (e.button !== 0 && e.pointerType === "mouse") return;
      if (this.phase === "flying") {
        this.triggerAbility();
        return;
      }
      if (this.phase !== "ready") return;
      e.preventDefault();
      this.phase = "aiming";
      this.pointerId = e.pointerId;
      this.grab = this.eventPos(e);
      this.pointer = { ...this.grab };
      try {
        c.setPointerCapture(e.pointerId);
      } catch {
        /* capture is best-effort */
      }
    };
    const onMove = (e: PointerEvent) => {
      if (this.phase === "aiming" && e.pointerId === this.pointerId) {
        this.pointer = this.eventPos(e);
      }
    };
    const onUp = (e: PointerEvent) => {
      if (this.phase !== "aiming" || e.pointerId !== this.pointerId) return;
      this.pointer = this.eventPos(e);
      this.release();
    };
    const onCancel = (e: PointerEvent) => {
      if (this.phase === "aiming" && e.pointerId === this.pointerId) this.cancelAim();
    };
    const onKey = (e: KeyboardEvent) => {
      if (this.phase === "aiming" && currentAction("sling-squad", e.code) === "cancel") this.cancelAim();
    };

    c.addEventListener("pointerdown", onDown);
    c.addEventListener("pointermove", onMove);
    c.addEventListener("pointerup", onUp);
    c.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKey);
    this.detach = () => {
      c.removeEventListener("pointerdown", onDown);
      c.removeEventListener("pointermove", onMove);
      c.removeEventListener("pointerup", onUp);
      c.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKey);
    };
  }

  private dragVector(): Vec {
    let dx = this.pointer.x - this.grab.x;
    let dy = this.pointer.y - this.grab.y;
    const len = Math.hypot(dx, dy);
    if (len > MAX_DRAG_PX) {
      dx = (dx / len) * MAX_DRAG_PX;
      dy = (dy / len) * MAX_DRAG_PX;
    }
    return { x: dx, y: dy };
  }

  private currentAim() {
    const d = this.dragVector();
    return launchFromDrag(d.x, d.y, MAX_DRAG_PX);
  }

  private cancelAim() {
    this.phase = "ready";
    this.pointerId = null;
    this.callbacks.onStatus("Aim cancelled. Pull back and release to launch.");
  }

  private release() {
    this.pointerId = null;
    const { power, angle } = this.currentAim();
    if (power < MIN_POWER) {
      this.phase = "ready";
      this.callbacks.onStatus("Pull back further to launch.");
      return;
    }
    this.launch(power, angle);
  }

  // ---------- shots ----------

  private launch(power: number, angle: number) {
    const shot: SimShot = { bird: this.bird.id, angle, power, ability_tap: null };
    this.sim.launch(shot);
    this.flightSteps = 0;
    this.trail = [{ ...this.slingPx() }];
    this.phase = "flying";
    this.shots.push(toServerShot(shot));

    const tip = hasActiveAbility(this.bird.ability) ? " Tap to use ability!" : "";
    this.callbacks.onStatus(
      `${this.bird.name} launched at ${Math.round(power * 100)}% power.${tip}`,
    );
  }

  private triggerAbility() {
    if (!hasActiveAbility(this.bird.ability) || !this.sim.tapAbility()) return;
    const bird = this.sim.birdBody;
    if (bird && this.bird.ability === "explode") {
      const p = bird.translation();
      const c = this.toPx(p.x, p.y);
      for (let i = 0; i < 24; i++) {
        const a = Math.random() * Math.PI * 2;
        const sp = 2 + Math.random() * 5;
        this.particles.push({ x: c.x, y: c.y, vx: Math.cos(a) * sp, vy: Math.sin(a) * sp, life: 25 + Math.random() * 15, color: Math.random() < 0.5 ? "#ffb703" : "#fb8500" });
      }
    }
    this.callbacks.onStatus(`${this.bird.name} ability!`);
  }

  private endShot() {
    this.lastTrail = this.trail;
    this.trail = [];
    if (this.shots.length >= MAX_SHOTS) {
      this.finishRound();
      return;
    }
    this.phase = "between";
    this.betweenSteps = NEXT_BIRD_DELAY_STEPS;
  }

  private nextBird() {
    this.phase = "ready";
    this.callbacks.onStatus(
      `Shot ${this.shots.length + 1}/${MAX_SHOTS}. Pull back and release.`,
    );
  }

  // ---------- public API ----------

  start() {
    this.phase = "ready";
    this.callbacks.onStatus(
      `Shot 1/${MAX_SHOTS}. Drag anywhere to pull the slingshot, release to fire.`,
    );
  }

  setBird(bird: Bird) {
    // Only swap birds that haven't been launched yet.
    if (this.phase === "ready" || this.phase === "between" || this.phase === "aiming") {
      this.bird = bird;
    }
  }

  /** Ends the round once; repeated calls are ignored (prevents double submit). */
  finishRound() {
    if (this.phase === "finished" || this.shots.length === 0) return;
    this.phase = "finished";
    this.callbacks.onShotComplete([...this.shots]);
  }

  shotsTaken() {
    return this.shots.length;
  }

  setTheme(theme: CanvasTheme) {
    this.palette = paletteFor(theme, this.level.world);
    this.bg = null; // re-render background lazily
  }

  destroy() {
    this.dead = true;
    cancelAnimationFrame(this.raf);
    this.detach();
    this.sim.free();
  }

  // ---------- rendering ----------

  private draw() {
    const { ctx } = this;
    if (!this.bg) this.bg = this.renderBackground();
    ctx.drawImage(this.bg, 0, 0);

    this.drawDots(this.lastTrail, "rgba(255,255,255,0.55)", 2.5);
    this.drawDots(this.trail, "rgba(255,255,255,0.9)", 3);

    this.sim.targets.forEach((t, i) => {
      if (t.destroyed) return;
      const p = t.body.translation();
      const c = this.toPx(p.x, p.y);
      const L = this.looks[i];
      if (L.isPig) this.drawPig(c.x, c.y, L.r * SCALE);
      else {
        const [fill, edge] = MATERIAL_COLOR[L.material];
        // World angles turn counter-clockwise with y up; the canvas has y down.
        this.drawBlock(c.x, c.y, L.w * SCALE, L.h * SCALE, -t.body.rotation(), fill, edge);
      }
    });

    this.drawSlingshot();

    const bird = this.sim.birdBody;
    if (bird) {
      const p = bird.translation();
      this.drawBird(this.toPx(p.x, p.y), -bird.rotation());
    }

    for (const p of this.particles) {
      ctx.globalAlpha = Math.min(1, p.life / 20);
      ctx.fillStyle = p.color;
      ctx.fillRect(p.x - 2, p.y - 2, 4, 4);
    }
    ctx.globalAlpha = 1;

    if (this.phase === "aiming") this.drawAimOverlay();
    this.drawHud();
  }

  /** Pixel-art backdrop, rendered once per theme into an offscreen canvas. */
  private renderBackground(): HTMLCanvasElement {
    const W = this.canvas.width;
    const H = this.canvas.height;
    const P = this.palette;
    const c = document.createElement("canvas");
    c.width = W;
    c.height = H;
    const g = c.getContext("2d")!;
    const rnd = seeded(7);
    const px = 8; // pixel block size

    // Stepped (banded) sky gradient for that retro look.
    const bands = 10;
    for (let i = 0; i < bands; i++) {
      g.fillStyle = mixHex(P.skyTop, P.skyBottom, i / (bands - 1));
      g.fillRect(0, Math.floor((i * H) / bands), W, Math.ceil(H / bands) + 1);
    }

    if (P.stars) {
      for (let i = 0; i < 70; i++) {
        g.fillStyle = rnd() < 0.2 ? "#ffd23f" : "rgba(245,247,255,0.85)";
        const s = rnd() < 0.15 ? 4 : 2;
        g.fillRect(Math.floor(rnd() * W), Math.floor(rnd() * H * 0.6), s, s);
      }
    }

    // Sun / moon made of chunky pixels.
    const ox = W - 110;
    const oy = 70;
    g.fillStyle = P.orb;
    for (let y = -4; y <= 4; y++) {
      for (let x = -4; x <= 4; x++) {
        if (x * x + y * y <= 18) g.fillRect(ox + x * px, oy + y * px, px, px);
      }
    }
    if (P.stars) {
      // carve a crescent
      g.fillStyle = mixHex(P.skyTop, P.skyBottom, 0.15);
      for (let y = -4; y <= 4; y++) {
        for (let x = -4; x <= 4; x++) {
          if ((x - 2) * (x - 2) + (y + 1) * (y + 1) <= 12) {
            g.fillRect(ox + x * px, oy + y * px, px, px);
          }
        }
      }
    }

    // Blocky clouds
    g.fillStyle = P.cloud;
    const clouds = [
      [140, 90],
      [380, 60],
      [560, 120],
    ];
    for (const [cx, cy] of clouds) {
      g.fillRect(cx, cy, px * 8, px * 2);
      g.fillRect(cx + px * 2, cy - px * 2, px * 4, px * 2);
      g.fillRect(cx - px, cy + px, px * 10, px);
    }

    // Two layers of stepped hills
    const hill = (color: string, base: number, amp: number, freq: number, phase: number) => {
      g.fillStyle = color;
      for (let x = 0; x < W; x += px) {
        const h = base + amp * (0.5 + 0.5 * Math.sin(x * freq + phase));
        const top = Math.floor((H - h) / px) * px;
        g.fillRect(x, top, px, H - top);
      }
    };
    hill(P.hillBack, 90, 60, 0.008, 1.3);
    hill(P.hillFront, 40, 36, 0.014, 0.2);

    // Ground strip: grass on dirt, with a pixel checker pattern
    g.fillStyle = P.dirt;
    g.fillRect(0, H - 10, W, 10);
    g.fillStyle = P.grass;
    g.fillRect(0, H - 14, W, 6);
    for (let x = 0; x < W; x += px * 2) g.fillRect(x, H - 18, px, 4);

    return c;
  }

  private drawDots(pts: Vec[], color: string, r: number) {
    const { ctx } = this;
    ctx.fillStyle = color;
    for (const p of pts) {
      ctx.beginPath();
      ctx.arc(p.x, p.y, r, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  private drawBlock(x: number, y: number, w: number, h: number, angle: number, fill: string, stroke: string) {
    const { ctx } = this;
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(angle);
    ctx.fillStyle = fill;
    ctx.fillRect(-w / 2, -h / 2, w, h);
    ctx.lineWidth = 2;
    ctx.strokeStyle = stroke;
    ctx.strokeRect(-w / 2, -h / 2, w, h);
    ctx.restore();
  }

  private drawPig(x: number, y: number, r: number) {
    const { ctx } = this;
    // Gobbo: a purple blob with two little horns, one big eye and a grin.
    ctx.fillStyle = "#c77dff";
    ctx.strokeStyle = "#3c096c";
    ctx.lineWidth = 2;
    for (const side of [-1, 1]) {
      ctx.beginPath();
      ctx.moveTo(x + side * r * 0.35, y - r * 0.75);
      ctx.lineTo(x + side * r * 0.6, y - r * 1.25);
      ctx.lineTo(x + side * r * 0.75, y - r * 0.55);
      ctx.fill();
      ctx.stroke();
    }
    ctx.fillStyle = "#9d4edd";
    ctx.beginPath();
    ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = "#ffffff";
    ctx.beginPath();
    ctx.arc(x, y - r * 0.2, r * 0.38, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#10002b";
    ctx.beginPath();
    ctx.arc(x + r * 0.08, y - r * 0.18, r * 0.16, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = "#10002b";
    ctx.beginPath();
    ctx.arc(x, y + r * 0.25, r * 0.38, 0.15 * Math.PI, 0.85 * Math.PI);
    ctx.stroke();
  }

  private drawBird(pos: Vec, angle = 0) {
    const { ctx } = this;
    const r = PHYS.BIRD_RADIUS * SCALE;
    ctx.save();
    ctx.translate(pos.x, pos.y);
    ctx.rotate(angle);
    ctx.fillStyle = this.bird.color;
    ctx.strokeStyle = "rgba(0,0,0,0.45)";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(0, 0, r, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = "#fff";
    ctx.beginPath();
    ctx.arc(r * 0.35, -r * 0.25, r * 0.28, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#000";
    ctx.beginPath();
    ctx.arc(r * 0.42, -r * 0.25, r * 0.12, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#ffb703";
    ctx.beginPath();
    ctx.moveTo(r * 0.7, 0);
    ctx.lineTo(r * 1.2, r * 0.15);
    ctx.lineTo(r * 0.7, r * 0.35);
    ctx.fill();
    ctx.restore();
  }

  private drawSlingshot() {
    const { ctx } = this;
    const s = this.slingPx();
    const groundY = this.canvas.height;
    const backFork = { x: s.x - 6, y: s.y - 4 };
    const frontFork = { x: s.x + 6, y: s.y - 4 };
    const holding = this.phase === "ready" || this.phase === "aiming";
    const d = this.phase === "aiming" ? this.dragVector() : { x: 0, y: 0 };
    const birdPos = {
      x: s.x + d.x,
      // Visual only: never draw the pulled bird inside the ground.
      y: Math.min(s.y + d.y, groundY - 14 - PHYS.BIRD_RADIUS * SCALE),
    };

    // Trunk + back arm
    ctx.strokeStyle = "#6f4518";
    ctx.lineWidth = 7;
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.moveTo(s.x, groundY);
    ctx.lineTo(s.x, s.y + 10);
    ctx.lineTo(backFork.x, backFork.y);
    ctx.stroke();

    ctx.strokeStyle = "#3d2b1f";
    ctx.lineWidth = 4;
    if (holding) {
      ctx.beginPath();
      ctx.moveTo(backFork.x, backFork.y);
      ctx.lineTo(birdPos.x, birdPos.y);
      ctx.stroke();
      this.drawBird(birdPos);
      ctx.strokeStyle = "#3d2b1f";
      ctx.lineWidth = 4;
      ctx.beginPath();
      ctx.moveTo(birdPos.x, birdPos.y);
      ctx.lineTo(frontFork.x, frontFork.y);
      ctx.stroke();
    } else {
      ctx.beginPath();
      ctx.moveTo(backFork.x, backFork.y);
      ctx.lineTo(frontFork.x, frontFork.y);
      ctx.stroke();
    }

    // Front arm (drawn last so it overlaps the band)
    ctx.strokeStyle = "#8b5a2b";
    ctx.lineWidth = 7;
    ctx.beginPath();
    ctx.moveTo(s.x, s.y + 10);
    ctx.lineTo(frontFork.x, frontFork.y);
    ctx.stroke();
    ctx.lineCap = "butt";
  }

  private drawAimOverlay() {
    const { ctx } = this;
    const s = this.slingPx();
    const { power, angle } = this.currentAim();

    // Max-pull ring
    ctx.setLineDash([4, 6]);
    ctx.strokeStyle = this.palette.ring;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(s.x, s.y, MAX_DRAG_PX, 0, Math.PI * 2);
    ctx.stroke();
    ctx.setLineDash([]);

    if (power < MIN_POWER) {
      this.label(s.x + 30, s.y - MAX_DRAG_PX - 10, "PULL BACK TO AIM", "#f5f7ff");
      return;
    }

    // Trajectory preview (same math as the server, first part of the flight)
    const v = launchVelocity(angle, power, this.bird.power);
    const start = { x: this.level.slingshotX, y: this.level.slingshotY };
    const pts = predictPath(start, v, PREVIEW_SECONDS, 3);
    pts.forEach((p, i) => {
      const px = this.toPx(p.x, p.y);
      const k = 1 - i / Math.max(1, pts.length);
      const size = Math.round(4 + 4 * k);
      ctx.globalAlpha = 0.35 + 0.65 * k;
      ctx.fillStyle = "#141936";
      ctx.fillRect(px.x - size / 2 - 1, px.y - size / 2 - 1, size + 2, size + 2);
      ctx.fillStyle = i % 2 === 0 ? "#ffffff" : "#ffd23f";
      ctx.fillRect(px.x - size / 2, px.y - size / 2, size, size);
    });
    ctx.globalAlpha = 1;

    // Segmented power meter (pixel blocks) next to the slingshot
    const color = power < 0.5 ? "#3bce7a" : power < 0.8 ? "#ffd23f" : "#ff5a5f";
    const segs = 10;
    const filled = Math.max(1, Math.round(power * segs));
    const bx = s.x - 44;
    const segH = 8;
    const top = s.y - 40 - (segH + 2) * segs;
    ctx.fillStyle = "#141936";
    ctx.fillRect(bx - 3, top - 3, 18, (segH + 2) * segs + 4);
    for (let i = 0; i < segs; i++) {
      const y = top + (segs - 1 - i) * (segH + 2);
      ctx.fillStyle = i < filled ? color : "rgba(245,247,255,0.15)";
      ctx.fillRect(bx, y, 12, segH);
    }

    const deg = Math.round((angle * 180) / Math.PI);
    this.label(
      s.x + 40,
      top - 22,
      `PWR ${Math.round(power * 100)}%  ${deg}°`,
      color,
    );
  }

  private label(x: number, y: number, text: string, color: string) {
    const { ctx } = this;
    ctx.font = `11px ${PIXEL_FONT}`;
    const w = ctx.measureText(text).width + 18;
    ctx.fillStyle = "#03040c";
    ctx.fillRect(x - w / 2 + 3, y - 13, w, 24); // drop shadow
    ctx.fillStyle = "#141936";
    ctx.fillRect(x - w / 2, y - 16, w, 24);
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.strokeRect(x - w / 2 + 1, y - 15, w - 2, 22);
    ctx.fillStyle = color;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(text, x, y - 3);
    ctx.textAlign = "start";
    ctx.textBaseline = "alphabetic";
  }

  private drawHud() {
    const { ctx } = this;
    const left = Math.max(0, MAX_SHOTS - this.shots.length);
    const pigs = this.sim.targets.filter((t) => t.isPig && !t.destroyed).length;

    ctx.fillStyle = "rgba(20,25,54,0.85)";
    ctx.fillRect(10, 10, 168, 50);
    ctx.strokeStyle = "#ffd23f";
    ctx.lineWidth = 2;
    ctx.strokeRect(11, 11, 166, 48);
    ctx.font = `9px ${PIXEL_FONT}`;
    ctx.fillStyle = "#f5f7ff";
    ctx.fillText("BIRDS", 20, 30);
    ctx.fillText("GOBBOS", 20, 50);
    for (let i = 0; i < MAX_SHOTS; i++) {
      ctx.fillStyle = i < left ? this.bird.color : "rgba(245,247,255,0.2)";
      ctx.fillRect(78 + i * 18, 21, 12, 12);
    }
    ctx.fillStyle = "#3bce7a";
    ctx.fillText(`${pigs} LEFT`, 78, 50);

    if (
      this.phase === "flying" &&
      this.sim.currentShot?.ability_tap === null &&
      hasActiveAbility(this.bird.ability)
    ) {
      this.label(this.canvas.width / 2, 32, "TAP FOR ABILITY!", "#ffd23f");
    }
  }
}
