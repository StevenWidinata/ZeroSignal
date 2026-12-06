/**
 * What every Block Drop board on screen shares (Endless and versus): the
 * canvas fitted to its box, sounds and effects for what happened on a tick,
 * and the keyboard and touch controls.
 */
import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { Bursts } from "../../platform/burst";
import { playSfx } from "../../platform/sound";
import { useSettings, vibrate } from "../../store/settings";
import { rules, type GameEvent } from "./engine";
import { BlockControl, Gestures, actionForKey } from "./input";
import { findBlock, findBoard, findEffect } from "./items";
import { boardHeight, spawnClearParticles, type ClearFx, type Look } from "./render";

export interface Pop {
  id: number;
  /** Board position in % (0..100). */
  x: number;
  y: number;
  text: string;
  tone: "good" | "gold" | "bad";
}

export interface BoardLook {
  block: string;
  board: string;
  effect: string;
}

/** How long a line-clear effect shows (ms). */
const CLEAR_MS = 450;

/** Pops, clear effects, particles and sounds for one board. */
export function useBoardFx(wrapRef: RefObject<HTMLDivElement | null>, look: BoardLook) {
  const [pops, setPops] = useState<Pop[]>([]);
  const popId = useRef(0);
  const clears = useRef<ClearFx[]>([]);
  const bursts = useRef(new Bursts());
  const light = useSettings((s) => s.lightGraphics || s.reducedMotion);
  const shakeOn = useSettings((s) => s.screenShake && !s.reducedMotion);

  const art = useRef<Look>({
    block: findBlock(look.block).art,
    board: findBoard(look.board).art,
    effect: findEffect(look.effect).art,
    light,
  });
  art.current.light = light;

  const addPop = useCallback((text: string, tone: Pop["tone"], y = 30, ms = 900) => {
    const id = ++popId.current;
    setPops((p) => [...p.slice(-4), { id, x: 50, y, text, tone }]);
    window.setTimeout(() => setPops((p) => p.filter((q) => q.id !== id)), ms);
  }, []);

  /** A short shake (Web Animations, so the canvas isn't rebuilt). */
  const shakeBoard = useCallback(() => {
    if (!shakeOn) return;
    wrapRef.current?.animate(
      [
        { transform: "translate(0, 0)" },
        { transform: "translate(-5px, 2px)" },
        { transform: "translate(4px, -2px)" },
        { transform: "translate(-3px, -1px)" },
        { transform: "translate(0, 0)" },
      ],
      { duration: 280 },
    );
  }, [shakeOn, wrapRef]);

  /** Sounds, effects and pops for what happened on a tick. */
  const react = useCallback(
    (events: GameEvent[]) => {
      const w = wrapRef.current?.clientWidth ?? 300;
      for (const e of events) {
        switch (e.type) {
          case "hard":
            playSfx("drop");
            break;
          case "lock":
            playSfx("land");
            break;
          case "hold":
            playSfx("slide");
            break;
          case "clear": {
            const rows = e.rows.map((y) => y - rules.hidden).filter((y) => y >= 0);
            const fx: ClearFx = { rows, start: performance.now(), ms: CLEAR_MS, link: e.link };
            clears.current.push(fx);
            spawnClearParticles(fx, w, art.current, bursts.current);
            if (e.link > 1) {
              playSfx("powerup");
              vibrate(20);
              addPop(`Chain ×${e.link}`, "gold", 40, 1000);
            } else {
              playSfx(e.rows.length >= 3 ? "golden" : "chime");
              vibrate(10);
              if (e.rows.length >= 3) addPop(`${e.rows.length} lines`, "good", 40);
            }
            break;
          }
          case "junk":
            playSfx("clank");
            shakeBoard();
            break;
          case "top_out":
            playSfx("lose");
            vibrate([50, 30, 80]);
            shakeBoard();
            break;
          default:
            break;
        }
      }
    },
    [wrapRef, addPop, shakeBoard],
  );

  /** Drop effects that have finished (call once a frame). */
  const tickFx = useCallback((realDt: number, real: number) => {
    bursts.current.step(realDt);
    clears.current = clears.current.filter((c) => real - c.start < c.ms);
  }, []);

  return { pops, addPop, art, clears, bursts, react, tickFx };
}

/** Keep the canvas the size of its box (sharp on hi-dpi screens) and tell the gestures the cell size. */
export function useCanvasFit(wrapRef: RefObject<HTMLDivElement | null>, canvasRef: RefObject<HTMLCanvasElement | null>, gestures: { current: Gestures }) {
  useEffect(() => {
    const el = wrapRef.current;
    const cv = canvasRef.current;
    if (!el || !cv) return;
    const fit = () => {
      const w = el.clientWidth;
      const h = boardHeight(w);
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      cv.width = Math.round(w * dpr);
      cv.height = Math.round(h * dpr);
      cv.style.width = `${w}px`;
      cv.style.height = `${h}px`;
      gestures.current.setCell(w / rules.width);
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [wrapRef, canvasRef, gestures]);
}

/**
 * Keyboard: key down and key up, so holding a key auto-repeats in the
 * engine. `onPause` gets the pause key (Endless only).
 */
export function useBoardKeys(playing: boolean, control: BlockControl, onPause?: () => void) {
  const pauseRef = useRef(onPause);
  pauseRef.current = onPause;
  useEffect(() => {
    const onDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable)) return;
      const a = actionForKey(e.code, useSettings.getState().keys);
      if (a === null) return;
      if (a === "pause") {
        if (!pauseRef.current) return;
        e.preventDefault();
        if (!e.repeat) pauseRef.current();
        return;
      }
      e.preventDefault();
      if (playing && !e.repeat) control.down(a);
    };
    const onUp = (e: KeyboardEvent) => {
      const a = actionForKey(e.code, useSettings.getState().keys);
      if (a !== null && a !== "pause") control.up(a);
    };
    const onBlur = () => control.releaseAll();
    window.addEventListener("keydown", onDown);
    window.addEventListener("keyup", onUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onDown);
      window.removeEventListener("keyup", onUp);
      window.removeEventListener("blur", onBlur);
    };
  }, [playing, control]);
}

/** Touch and mouse on the board: drag to move, tap to turn, flick to drop. */
export function boardPointer(playing: boolean, control: BlockControl, gestures: Gestures) {
  return {
    onPointerDown: (e: React.PointerEvent<HTMLDivElement>) => {
      if (!playing) return;
      if (e.pointerType === "mouse" && e.button !== 0) return;
      e.preventDefault();
      e.currentTarget.setPointerCapture(e.pointerId);
      control.push(...gestures.start(e.clientX, e.clientY, e.timeStamp));
    },
    onPointerMove: (e: React.PointerEvent<HTMLDivElement>) => {
      if (!playing) return;
      control.push(...gestures.move(e.clientX, e.clientY));
    },
    onPointerUp: (e: React.PointerEvent<HTMLDivElement>) => {
      const codes = gestures.end(e.clientX, e.clientY, e.timeStamp);
      if (playing) control.push(...codes);
    },
    onPointerCancel: () => control.push(...gestures.cancel()),
    onContextMenu: (e: React.MouseEvent) => e.preventDefault(),
  };
}
