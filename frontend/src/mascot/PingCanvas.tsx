import { useEffect, useMemo, useRef, type CSSProperties } from "react";
import { PingBrain } from "./engine";
import { renderFrame, type Pose } from "./sprite";

/** The canvas grid Ping is drawn on (his 44×44 sprite plus room for effects). */
export const GRID = 64;
export const OFFSET_X = 10;
export const OFFSET_Y = 12;
/** Least time between two drawn frames (30 fps, with slack for 60 Hz timing). */
const DRAW_MS = 30;

/** "#rrggbb" as one opaque pixel in ImageData's byte order (cached). */
const packed = new Map<string, number>();
const littleEndian = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;
export function rgba(hex: string): number {
  let v = packed.get(hex);
  if (v === undefined) {
    const n = parseInt(hex.slice(1, 7), 16);
    const r = (n >> 16) & 255;
    const g = (n >> 8) & 255;
    const b = n & 255;
    v = (littleEndian ? ((255 << 24) | (b << 16) | (g << 8) | r) : ((r << 24) | (g << 16) | (b << 8) | 255)) >>> 0;
    packed.set(hex, v);
  }
  return v;
}

interface Props {
  /** Drive an existing brain (the live mascot), or omit and give a `pose`. */
  brain?: PingBrain;
  /** A pose that loops on its own (tutorials, empty states). Null = plain idle with blinks. */
  pose?: Pose | null;
  /** Screen pixels per sprite pixel. */
  scale: number;
  /** Reduced motion: idles don't start on their own. */
  still?: boolean;
  night?: boolean;
  className?: string;
  style?: CSSProperties;
}

/** Draws Ping on a pixelated canvas and keeps him animated. Decorative: wrap it in a labelled control when interactive. */
export default function PingCanvas({ brain, pose = null, scale, still = false, night = false, className, style }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  const own = useMemo(() => brain ?? new PingBrain({ fixed: pose }), [brain, pose]);
  // Paint at a whole number of pixels per cell (no seams); CSS shrinks it when `scale` isn't whole.
  const paint = Math.max(1, Math.ceil(scale));
  const px = GRID * paint;
  const size = GRID * scale;

  useEffect(() => {
    own.night = night;
  }, [own, night]);

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    // Paint the 64×64 frame into one pixel buffer, then scale it up in a
    // single draw (one fillRect per pixel cost far more every frame).
    const small = document.createElement("canvas");
    small.width = small.height = GRID;
    const sctx = small.getContext("2d");
    if (!sctx) return;
    const image = sctx.createImageData(GRID, GRID);
    const pixels = new Uint32Array(image.data.buffer);
    ctx.imageSmoothingEnabled = false;
    // Off screen, Ping keeps thinking but isn't drawn.
    let visible = true;
    const watch = typeof IntersectionObserver === "undefined" ? null : new IntersectionObserver(([e]) => (visible = e.isIntersecting));
    watch?.observe(canvas);
    let frame = 0;
    let last = performance.now();
    let drawn = -Infinity;
    const tick = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      own.update(dt, still);
      // A 64-pixel sprite looks the same at 30 frames a second, for half the work.
      if (visible && now - drawn >= DRAW_MS) {
        drawn = now;
        const f = renderFrame(own.state(), own.particles, GRID, OFFSET_X, OFFSET_Y);
        for (let i = 0; i < pixels.length; i++) {
          const c = f.fx[i] ?? f.sprite[i];
          pixels[i] = c ? rgba(c) : 0;
        }
        sctx.putImageData(image, 0, 0);
        ctx.clearRect(0, 0, px, px);
        ctx.drawImage(small, 0, 0, px, px);
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(frame);
      watch?.disconnect();
    };
  }, [own, paint, px, still]);

  return <canvas ref={ref} width={px} height={px} className={className} style={{ ...style, width: size, height: size }} aria-hidden="true" />;
}
