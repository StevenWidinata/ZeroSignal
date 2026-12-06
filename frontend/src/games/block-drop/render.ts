/**
 * Draws the Block Drop board on a canvas: the board style, the stack (each
 * piece outlined by a seam, so you can see which cells fall together in a
 * cascade), the landing shadow, the falling piece and line-clear effects.
 */
import type { Bursts } from "../../platform/burst";
import { JUNK, ROWS, WIDTH, activeCells, rules, type Game } from "./engine";
import { JUNK_COLOR, PALETTE, type BlockArt, type BoardArt, type EffectArt } from "./items";

export const VISIBLE = rules.height;
const TOP = rules.hidden;

export interface Look {
  block: BlockArt;
  board: BoardArt;
  effect: EffectArt;
  /** Light graphics or reduced motion: plain effects only. */
  light: boolean;
}

/** A line clear being shown: the rows (on screen), when it started and how long it lasts. */
export interface ClearFx {
  rows: number[];
  start: number;
  ms: number;
  link: number;
}

/** Board height for a width (cells are square). */
export const boardHeight = (w: number) => (w / WIDTH) * VISIBLE;

/** The fill colour for a cell kind (1.. a piece, JUNK). */
export const colorOf = (kind: number) => (kind === JUNK ? JUNK_COLOR : PALETTE[(kind - 1) % PALETTE.length]);

/** Small deterministic numbers for static decorations. */
function hash(i: number): number {
  let x = (i + 1) * 2654435761;
  x ^= x >>> 13;
  x = Math.imul(x, 1274126177);
  return ((x ^ (x >>> 16)) >>> 0) / 4294967296;
}

export function drawBackground(ctx: CanvasRenderingContext2D, w: number, h: number, a: BoardArt) {
  ctx.fillStyle = a.bg;
  ctx.fillRect(0, 0, w, h);
  const accent = a.accent ?? a.grid;
  switch (a.style) {
    case "scanlines":
      ctx.fillStyle = "rgba(124, 255, 178, 0.05)";
      for (let y = 0; y < h; y += 3) ctx.fillRect(0, y, w, 1);
      break;
    case "stars":
      for (let i = 0; i < 60; i++) {
        ctx.globalAlpha = 0.25 + hash(i * 3) * 0.5;
        ctx.fillStyle = "#ffffff";
        const s = hash(i * 7) < 0.85 ? 1 : 2;
        ctx.fillRect(Math.floor(hash(i) * w), Math.floor(hash(i + 99) * h), s, s);
      }
      ctx.globalAlpha = 1;
      break;
    case "horizon": {
      ctx.globalAlpha = 0.22;
      ctx.fillStyle = accent;
      ctx.beginPath();
      ctx.arc(w / 2, h, w * 0.42, Math.PI, 0);
      ctx.fill();
      ctx.globalAlpha = 0.5;
      ctx.fillStyle = a.bg;
      for (let k = 0; k < 6; k++) ctx.fillRect(0, h - w * 0.4 + k * (w * 0.07), w, 2 + k);
      ctx.globalAlpha = 1;
      break;
    }
    case "bubbles":
      ctx.strokeStyle = accent;
      ctx.lineWidth = 1.5;
      for (let i = 0; i < 18; i++) {
        ctx.globalAlpha = 0.12 + hash(i * 5) * 0.15;
        ctx.beginPath();
        ctx.arc(hash(i * 11) * w, hash(i * 13 + 3) * h, 3 + hash(i * 17) * w * 0.05, 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
      break;
    case "tower": {
      // A faint lattice tower behind the stack.
      ctx.globalAlpha = 0.14;
      ctx.strokeStyle = accent;
      ctx.lineWidth = Math.max(1, w / 180);
      const cx = w / 2;
      const top = h * 0.12;
      const half = (y: number) => w * 0.04 + ((y - top) / (h - top)) * w * 0.22;
      ctx.beginPath();
      ctx.moveTo(cx - half(top), top);
      ctx.lineTo(cx - half(h), h);
      ctx.moveTo(cx + half(top), top);
      ctx.lineTo(cx + half(h), h);
      for (let y = top; y < h; y += h * 0.08) {
        const y2 = Math.min(h, y + h * 0.08);
        ctx.moveTo(cx - half(y), y);
        ctx.lineTo(cx + half(y2), y2);
        ctx.moveTo(cx + half(y), y);
        ctx.lineTo(cx - half(y2), y2);
      }
      ctx.stroke();
      ctx.fillStyle = accent;
      ctx.globalAlpha = 0.35;
      ctx.fillRect(cx - w * 0.012, top - w * 0.05, w * 0.024, w * 0.05);
      ctx.globalAlpha = 1;
      break;
    }
    default:
      break;
  }
  // Grid.
  const s = w / WIDTH;
  ctx.strokeStyle = a.grid;
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let x = 1; x < WIDTH; x++) {
    const px = Math.round(x * s) + 0.5;
    ctx.moveTo(px, 0);
    ctx.lineTo(px, h);
  }
  for (let y = 1; y < VISIBLE; y++) {
    const py = Math.round(y * s) + 0.5;
    ctx.moveTo(0, py);
    ctx.lineTo(w, py);
  }
  ctx.stroke();
}

/** Sides of a cell that touch another piece (or nothing): the piece's outside. */
export const EDGE = { top: 1, right: 2, bottom: 4, left: 8, all: 15 } as const;

/**
 * One cell in the chosen block style. Bevels and borders go only on the
 * `edges` sides (the piece's outside), so each piece reads as one solid
 * shape; inside a piece a faint line still shows the cells.
 */
export function drawCell(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number,
  color: string,
  style: BlockArt["style"],
  light: boolean,
  edges: number = EDGE.all,
  junk = false,
) {
  const e = Math.max(1, Math.round(s * 0.12));
  const has = (side: number) => (edges & side) !== 0;
  /** Strips along the outside edges: `hi` on top/left, `lo` on bottom/right. */
  const strips = (hi: string, lo: string, t = e) => {
    ctx.fillStyle = hi;
    if (has(EDGE.top)) ctx.fillRect(x, y, s, t);
    if (has(EDGE.left)) ctx.fillRect(x, y, t, s);
    ctx.fillStyle = lo;
    if (has(EDGE.bottom)) ctx.fillRect(x, y + s - t, s, t);
    if (has(EDGE.right)) ctx.fillRect(x + s - t, y, t, s);
  };
  /** Lines along the outside edges, inset by `inset`. */
  const outline = (stroke: string, width: number, inset: number) => {
    ctx.strokeStyle = stroke;
    ctx.lineWidth = width;
    ctx.beginPath();
    if (has(EDGE.top)) {
      ctx.moveTo(x, y + inset);
      ctx.lineTo(x + s, y + inset);
    }
    if (has(EDGE.bottom)) {
      ctx.moveTo(x, y + s - inset);
      ctx.lineTo(x + s, y + s - inset);
    }
    if (has(EDGE.left)) {
      ctx.moveTo(x + inset, y);
      ctx.lineTo(x + inset, y + s);
    }
    if (has(EDGE.right)) {
      ctx.moveTo(x + s - inset, y);
      ctx.lineTo(x + s - inset, y + s);
    }
    ctx.stroke();
  };
  /** The faint line between two cells of the same piece. */
  const inner = () => {
    ctx.fillStyle = "rgba(0, 0, 0, 0.14)";
    if (!has(EDGE.right)) ctx.fillRect(x + s - 1, y, 1, s);
    if (!has(EDGE.bottom)) ctx.fillRect(x, y + s - 1, s, 1);
  };
  if (junk) {
    ctx.fillStyle = color;
    ctx.fillRect(x, y, s, s);
    ctx.strokeStyle = "rgba(0, 0, 0, 0.25)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x, y + s);
    ctx.lineTo(x + s, y);
    ctx.stroke();
    return;
  }
  switch (style) {
    case "flat":
      ctx.fillStyle = color;
      ctx.fillRect(x, y, s, s);
      inner();
      break;
    case "outline": {
      ctx.fillStyle = color;
      ctx.globalAlpha = 0.18;
      ctx.fillRect(x, y, s, s);
      ctx.globalAlpha = 1;
      const w = Math.max(1.5, s * 0.1);
      outline(color, w, e * 0.8 + w / 2);
      break;
    }
    case "pixel": {
      ctx.fillStyle = color;
      ctx.fillRect(x, y, s, s);
      const q = s / 4;
      ctx.fillStyle = "rgba(0, 0, 0, 0.18)";
      for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) if ((i + j) % 2 === 1) ctx.fillRect(x + i * q, y + j * q, q, q);
      break;
    }
    case "glass":
      ctx.fillStyle = color;
      ctx.globalAlpha = 0.55;
      ctx.fillRect(x, y, s, s);
      if (has(EDGE.top) && has(EDGE.left)) {
        ctx.globalAlpha = 0.45;
        ctx.fillStyle = "#ffffff";
        ctx.beginPath();
        ctx.moveTo(x + e, y + e);
        ctx.lineTo(x + s * 0.55, y + e);
        ctx.lineTo(x + e, y + s * 0.55);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
      outline(color, 1.5, 0.75);
      break;
    case "neon": {
      ctx.fillStyle = "rgba(8, 12, 22, 0.85)";
      ctx.fillRect(x, y, s, s);
      if (!light) {
        ctx.shadowColor = color;
        ctx.shadowBlur = s * 0.35;
      }
      const w = Math.max(1.5, s * 0.1);
      outline(color, w, e);
      ctx.shadowBlur = 0;
      break;
    }
    case "circuit":
      ctx.fillStyle = color;
      ctx.fillRect(x, y, s, s);
      ctx.fillStyle = "rgba(0, 0, 0, 0.35)";
      ctx.fillRect(x + e, y + e, s - 2 * e, s - 2 * e);
      ctx.strokeStyle = color;
      ctx.lineWidth = Math.max(1, s * 0.07);
      ctx.beginPath();
      ctx.moveTo(x + s * 0.25, y + s * 0.3);
      ctx.lineTo(x + s * 0.6, y + s * 0.3);
      ctx.lineTo(x + s * 0.6, y + s * 0.7);
      ctx.stroke();
      ctx.fillStyle = color;
      ctx.fillRect(x + s * 0.6 - s * 0.08, y + s * 0.7 - s * 0.08, s * 0.16, s * 0.16);
      break;
    case "gold":
      ctx.fillStyle = "#D9A91C";
      ctx.fillRect(x, y, s, s);
      strips("#FFF0A8", "#8A6A12");
      inner();
      // A dot of the piece's own colour keeps shapes apart.
      ctx.fillStyle = color;
      ctx.fillRect(x + s * 0.38, y + s * 0.38, s * 0.24, s * 0.24);
      break;
    default: // bevel
      ctx.fillStyle = color;
      ctx.fillRect(x, y, s, s);
      strips("rgba(255, 255, 255, 0.35)", "rgba(0, 0, 0, 0.28)");
      inner();
  }
}

/** The `EDGE` sides of (x, y) where the neighbour is not in the same group. */
function edgesOf(x: number, y: number, groupAt: (x: number, y: number) => number): number {
  const g = groupAt(x, y);
  let m = 0;
  if (groupAt(x, y - 1) !== g) m |= EDGE.top;
  if (groupAt(x + 1, y) !== g) m |= EDGE.right;
  if (groupAt(x, y + 1) !== g) m |= EDGE.bottom;
  if (groupAt(x - 1, y) !== g) m |= EDGE.left;
  return m;
}

/** Seams: a dark line along each piece's outside, so pieces read as units. */
function drawSeams(ctx: CanvasRenderingContext2D, s: number, groupAt: (x: number, y: number) => number, cells: [number, number][]) {
  const t = Math.max(1.5, s * 0.07);
  ctx.fillStyle = "rgba(0, 0, 0, 0.7)";
  for (const [x, y] of cells) {
    const m = edgesOf(x, y, groupAt);
    const px = x * s;
    const py = (y - TOP) * s;
    if (m & EDGE.top) ctx.fillRect(px, py, s, t);
    if (m & EDGE.bottom) ctx.fillRect(px, py + s - t, s, t);
    if (m & EDGE.left) ctx.fillRect(px, py, t, s);
    if (m & EDGE.right) ctx.fillRect(px + s - t, py, t, s);
  }
}

function drawBat(ctx: CanvasRenderingContext2D, x: number, y: number, size: number, flap: number) {
  const w = size;
  const lift = flap * size * 0.3;
  ctx.beginPath();
  ctx.moveTo(x, y);
  ctx.quadraticCurveTo(x - w * 0.5, y - w * 0.3 - lift, x - w, y - lift);
  ctx.quadraticCurveTo(x - w * 0.6, y + w * 0.05, x - w * 0.3, y + w * 0.15);
  ctx.lineTo(x, y + w * 0.25);
  ctx.lineTo(x + w * 0.3, y + w * 0.15);
  ctx.quadraticCurveTo(x + w * 0.6, y + w * 0.05, x + w, y - lift);
  ctx.quadraticCurveTo(x + w * 0.5, y - w * 0.3 - lift, x, y);
  ctx.fill();
}

/** Start a clear effect's particles (burst, shatter); the rest are drawn each frame. */
export function spawnClearParticles(fx: ClearFx, w: number, look: Look, bursts: Bursts) {
  if (look.light) return;
  const s = w / WIDTH;
  const style = look.effect.style;
  if (style !== "burst" && style !== "shatter") return;
  for (const row of fx.rows) {
    for (let x = 0; x < WIDTH; x += 2) {
      const color = style === "burst" ? PALETTE[(x + row) % PALETTE.length] : look.effect.color;
      bursts.spawn((x + 1) * s, (row + 0.5) * s, color, {
        count: style === "burst" ? 5 : 4,
        speed: style === "burst" ? 160 : 90,
        life: 520,
        size: style === "burst" ? s * 0.22 : s * 0.3,
        gravity: style === "shatter" ? 600 : 0,
      });
    }
  }
}

export function drawClear(ctx: CanvasRenderingContext2D, w: number, fx: ClearFx, now: number, look: Look) {
  const s = w / WIDTH;
  const p = Math.min(1, Math.max(0, (now - fx.start) / fx.ms));
  const color = look.effect.color;
  const style = look.light ? "flash" : look.effect.style;
  for (const row of fx.rows) {
    const y = row * s;
    switch (style) {
      case "fade":
        ctx.globalAlpha = 0.8 * (1 - p);
        ctx.fillStyle = color;
        ctx.fillRect(0, y + (s * p) / 2, w, s * (1 - p));
        break;
      case "wipe":
        ctx.globalAlpha = 0.75 * (1 - p * 0.6);
        ctx.fillStyle = color;
        ctx.fillRect(w * p, y, w * (1 - p), s);
        break;
      case "static":
        ctx.globalAlpha = 1 - p;
        ctx.fillStyle = color;
        for (let i = 0; i < 40; i++) ctx.fillRect(Math.random() * w, y + Math.random() * s, Math.max(2, s * 0.25), Math.max(1, s * 0.08));
        break;
      case "ripple": {
        ctx.globalAlpha = 1 - p;
        ctx.strokeStyle = color;
        ctx.lineWidth = 2;
        const grow = p * s * 2.5;
        ctx.strokeRect(-grow, y - grow, w + 2 * grow, s + 2 * grow);
        ctx.globalAlpha = 0.5 * (1 - p);
        ctx.fillStyle = color;
        ctx.fillRect(0, y, w, s);
        break;
      }
      case "bats":
        ctx.globalAlpha = 1 - p * 0.8;
        ctx.fillStyle = color;
        for (let i = 0; i < 6; i++) {
          const bx = ((i + 0.5) / 6) * w + Math.sin(p * 6 + i) * s * 0.4;
          const by = y + s / 2 - p * s * (3 + (i % 3));
          drawBat(ctx, bx, by, s * 0.45, Math.sin(p * 20 + i));
        }
        break;
      case "burst":
      case "shatter":
        ctx.globalAlpha = 0.35 * (1 - p);
        ctx.fillStyle = color;
        ctx.fillRect(0, y, w, s);
        break;
      default: // flash
        ctx.globalAlpha = 0.85 * (1 - p);
        ctx.fillStyle = color;
        ctx.fillRect(0, y, w, s);
    }
  }
  ctx.globalAlpha = 1;
}

export interface Frame {
  game: Game;
  /** Line clears still showing. */
  clears: ClearFx[];
  bursts: Bursts;
  now: number;
}

/** One frame of the board, `w` CSS pixels wide. */
export function drawFrame(ctx: CanvasRenderingContext2D, w: number, f: Frame, look: Look) {
  const g = f.game;
  const s = w / WIDTH;
  const h = boardHeight(w);
  drawBackground(ctx, w, h, look.board);

  // The stack.
  const stack: [number, number][] = [];
  const groupAt = (x: number, y: number) => (x < 0 || x >= WIDTH || y < 0 || y >= ROWS ? -1 : g.groups[y * WIDTH + x] || -1);
  for (let y = TOP; y < ROWS; y++) {
    for (let x = 0; x < WIDTH; x++) {
      const k = g.kinds[y * WIDTH + x];
      if (k === 0) continue;
      stack.push([x, y]);
      drawCell(ctx, x * s, (y - TOP) * s, s, colorOf(k), look.block.style, look.light, edgesOf(x, y, groupAt), k === JUNK);
    }
  }
  drawSeams(ctx, s, groupAt, stack);

  const a = g.active;
  if (a && g.over === null) {
    const color = colorOf(a.piece.kind + 1);
    // Landing shadow.
    const land = g.landing();
    if (land && land.y !== a.y) {
      ctx.strokeStyle = color;
      ctx.lineWidth = Math.max(1, s * 0.08);
      ctx.globalAlpha = 0.55;
      for (const [x, y] of activeCells(land)) {
        if (y < TOP) continue;
        ctx.strokeRect(x * s + 1.5, (y - TOP) * s + 1.5, s - 3, s - 3);
      }
      ctx.globalAlpha = 0.08;
      ctx.fillStyle = color;
      for (const [x, y] of activeCells(land)) if (y >= TOP) ctx.fillRect(x * s, (y - TOP) * s, s, s);
      ctx.globalAlpha = 1;
    }
    const all = activeCells(a);
    const mine = new Set(all.map(([x, y]) => y * WIDTH + x));
    const inPiece = (x: number, y: number) => (x >= 0 && x < WIDTH && mine.has(y * WIDTH + x) ? 1 : 0);
    const cells = all.filter(([, y]) => y >= TOP) as [number, number][];
    for (const [x, y] of cells) drawCell(ctx, x * s, (y - TOP) * s, s, color, look.block.style, look.light, edgesOf(x, y, inPiece));
    drawSeams(ctx, s, inPiece, cells);
  }

  for (const c of f.clears) drawClear(ctx, w, c, f.now, look);
  f.bursts.draw(ctx);
}
