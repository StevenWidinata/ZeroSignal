import { useCallback, useEffect, useRef, useState } from "react";
import { RunOverlay, useCountdown } from "../../components/run/Countdown";
import { Bursts } from "../../platform/burst";
import { keyLabel, keysFor } from "../../platform/keymap";
import { useGuardWhile } from "../../platform/leaveGuard";
import { useRunClock } from "../../platform/runClock";
import { playSfx } from "../../platform/sound";
import { useSettings, vibrate } from "../../store/settings";
import { rules, type Game, type GameEvent } from "./engine";
import { BlockControl, GAME_ID, Gestures, actionForKey } from "./input";
import { findBlock, findBoard, findEffect } from "./items";
import PiecePreview from "./PiecePreview";
import { END_TEXT } from "./prefs";
import { boardHeight, drawFrame, spawnClearParticles, type ClearFx, type Look } from "./render";

interface Pop {
  id: number;
  /** Board position in % (0..100). */
  x: number;
  y: number;
  text: string;
  tone: "good" | "gold" | "bad";
}

export interface RoundLook {
  block: string;
  board: string;
  effect: string;
}

interface Props {
  game: Game;
  look: RoundLook;
  /** Your best before this run (0 = none), to cheer when you pass it. */
  best: number;
  /** Run over: every input as [tick, code], and the quit tick if you quit. */
  onDone: (inputs: [number, number][], quitAt: number | null) => void;
}

const TICK_MS = 1000 / 60;
/** Longest real time handed to the loop in one frame (tab switches etc.). */
const MAX_FRAME_MS = 250;
const MAX_TICKS_PER_FRAME = 6;
/** How long a line-clear effect shows (ms). */
const CLEAR_MS = 450;

/** One live run: countdown, fixed 60 ticks/s loop, canvas, HUD, controls. */
export default function Round({ game, look, best, onDone }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const [, setFrame] = useState(0);
  const [pops, setPops] = useState<Pop[]>([]);
  const [confirmEnd, setConfirmEnd] = useState(false);
  const control = useRef(new BlockControl());
  const gestures = useRef(new Gestures(24));
  const acc = useRef(0);
  const lastNow = useRef(0);
  const done = useRef(false);
  const popId = useRef(0);
  const cheered = useRef(best <= 0);
  const clears = useRef<ClearFx[]>([]);
  const bursts = useRef(new Bursts());
  const onDoneRef = useRef(onDone);
  onDoneRef.current = onDone;
  const light = useSettings((s) => s.lightGraphics || s.reducedMotion);
  const shakeOn = useSettings((s) => s.screenShake && !s.reducedMotion);
  const keys = useSettings((s) => s.keys);

  const { now, start, pause, resume, paused, pausedRef } = useRunClock(undefined, () => done.current);
  const countdown = useCountdown(start);
  useGuardWhile(GAME_ID, countdown.done && game.over === null);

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
  }, []);

  /** Sounds, effects and pops for what happened on a tick. */
  const react = useCallback(
    (events: GameEvent[], levelBefore: number) => {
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
            break;
          case "top_out":
            playSfx("lose");
            vibrate([50, 30, 80]);
            if (shakeOn) shakeBoard();
            break;
          default:
            break;
        }
      }
      if (game.s.level > levelBefore) {
        playSfx("reward");
        addPop(`Level ${game.s.level}`, "good", 22, 1100);
      }
      if (!cheered.current && game.s.score > best) {
        cheered.current = true;
        playSfx("reward");
        addPop("New best", "gold", 14, 1300);
      }
    },
    [game, best, addPop, shakeOn, shakeBoard],
  );

  const finishRun = useCallback((quitAt: number | null) => {
    if (done.current) return;
    done.current = true;
    control.current.releaseAll();
    // Let the top-out play out before the results.
    window.setTimeout(() => onDoneRef.current(control.current.log, quitAt), quitAt === null ? 1100 : 150);
  }, []);

  // Fit the canvas to its box (sharp on hi-dpi screens).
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
  }, []);

  // Bring the whole round (HUD, pieces and board) into view.
  useEffect(() => {
    wrapRef.current?.closest(".bd-round")?.scrollIntoView({ block: "start", behavior: "smooth" });
  }, []);

  // Dev builds only: lets automated browser checks read the board and press keys.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const w = window as unknown as { __blockDrop?: unknown };
    w.__blockDrop = { game, control: control.current };
    return () => {
      delete w.__blockDrop;
    };
  }, [game]);

  // The loop: fixed ticks from the game clock, drawing every frame.
  useEffect(() => {
    let raf = 0;
    let lastReal = performance.now();
    const loop = () => {
      const real = performance.now();
      const realDt = Math.min(real - lastReal, MAX_FRAME_MS);
      lastReal = real;
      const t = now();
      if (countdown.done && !pausedRef.current && game.over === null) {
        acc.current += Math.min(t - lastNow.current, MAX_FRAME_MS);
        let steps = 0;
        while (game.over === null && steps < MAX_TICKS_PER_FRAME && acc.current >= TICK_MS) {
          acc.current -= TICK_MS;
          const level = game.s.level;
          game.step(control.current.next(game));
          react(game.events, level);
          steps++;
        }
        if (game.over !== null) finishRun(null);
        setFrame((f) => (f + 1) % 1_000_000);
      }
      lastNow.current = t;
      bursts.current.step(realDt);
      clears.current = clears.current.filter((c) => real - c.start < c.ms);

      const cv = canvasRef.current;
      const ctx = cv?.getContext("2d");
      if (cv && ctx) {
        const dpr = cv.width / Math.max(1, cv.clientWidth);
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        drawFrame(ctx, cv.clientWidth, { game, clears: clears.current, bursts: bursts.current, now: real }, art.current);
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, [game, now, pausedRef, countdown.done, react, finishRun]);

  const playing = countdown.done && !paused && game.over === null && !confirmEnd;

  const doPause = useCallback(() => {
    control.current.releaseAll();
    pause();
  }, [pause]);

  const endRun = useCallback(() => {
    if (done.current || game.over !== null) return;
    const at = game.tick;
    game.quit();
    setConfirmEnd(false);
    resume();
    finishRun(at);
  }, [game, finishRun, resume]);

  // Keyboard: key down and key up, so holding a key auto-repeats in the engine.
  useEffect(() => {
    const onDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const a = actionForKey(e.code, useSettings.getState().keys);
      if (a === null) return;
      e.preventDefault();
      if (a === "pause") {
        if (e.repeat || !countdown.done || game.over !== null || confirmEnd) return;
        if (paused) resume();
        else doPause();
        return;
      }
      if (playing && !e.repeat) control.current.down(a);
    };
    const onUp = (e: KeyboardEvent) => {
      const a = actionForKey(e.code, useSettings.getState().keys);
      if (a !== null && a !== "pause") control.current.up(a);
    };
    const onBlur = () => control.current.releaseAll();
    window.addEventListener("keydown", onDown);
    window.addEventListener("keyup", onUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onDown);
      window.removeEventListener("keyup", onUp);
      window.removeEventListener("blur", onBlur);
    };
  }, [playing, paused, resume, doPause, countdown.done, game, confirmEnd]);

  // Touch and mouse on the board: drag to move, tap to turn, flick to drop.
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!playing) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    control.current.push(...gestures.current.start(e.clientX, e.clientY, e.timeStamp));
  };
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!playing) return;
    control.current.push(...gestures.current.move(e.clientX, e.clientY));
  };
  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const codes = gestures.current.end(e.clientX, e.clientY, e.timeStamp);
    if (playing) control.current.push(...codes);
  };
  const onPointerCancel = () => control.current.push(...gestures.current.cancel());

  const g = game;
  const pauseKey = keyLabel(keysFor(GAME_ID, "pause", keys)[1] ?? "KeyP");
  const label = (id: string, fallback: string) => keyLabel(keysFor(GAME_ID, id, keys)[0] ?? fallback);
  const touchOnly = typeof window !== "undefined" && window.matchMedia?.("(pointer: coarse)").matches;

  return (
    <div className="bd-round">
      <div className="bd-hud panel" aria-live="off">
        <div className="wam-stat">
          <small>Score</small>
          <strong>{g.s.score.toLocaleString()}</strong>
        </div>
        <div className="wam-stat">
          <small>Level</small>
          <strong>{g.s.level}</strong>
        </div>
        <div className="wam-stat">
          <small>Lines</small>
          <strong>{g.s.lines}</strong>
        </div>
        <div className="wam-stat bd-best">
          <small>Best</small>
          <strong>{Math.max(best, g.s.score).toLocaleString()}</strong>
        </div>
        <div className="wam-hud-btns">
          <button className="btn-ghost btn-sm" onClick={paused ? resume : doPause} disabled={!countdown.done || g.over !== null || confirmEnd}>
            {paused ? "Resume" : "Pause"}
          </button>
          <button
            className="btn-ghost btn-sm"
            disabled={!countdown.done || g.over !== null}
            onClick={() => {
              doPause();
              setConfirmEnd(true);
            }}
          >
            End run
          </button>
        </div>
      </div>

      <div className="bd-stage">
        <button
          type="button"
          className="bd-side bd-hold panel"
          disabled={!playing || g.holdUsed}
          onClick={() => control.current.down("hold")}
          aria-label={g.hold ? "Hold the piece (swap with the held one)" : "Hold the piece"}
          title="Hold the piece"
        >
          <small>Hold</small>
          <PiecePreview piece={g.hold} dim={g.holdUsed} />
        </button>

        <div
          ref={wrapRef}
          className="bd-board"
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerCancel}
          onContextMenu={(e) => e.preventDefault()}
          role="img"
          aria-label={`Block Drop board. Score ${g.s.score}, level ${g.s.level}, ${g.s.lines} lines.`}
        >
          <canvas ref={canvasRef} />
          {pops.map((p) => (
            <span key={p.id} className={`bd-pop ${p.tone}`} style={{ left: `${p.x}%`, top: `${p.y}%` }} aria-hidden="true">
              {p.text}
            </span>
          ))}
          {g.over !== null && g.over !== "quit" && (
            <div className="wam-overlay bd-ko" role="status">
              <strong>{END_TEXT[g.over]}</strong>
            </div>
          )}
          {confirmEnd ? (
            <div className="wam-overlay">
              <div className="wam-paused">
                <strong>End this run?</strong>
                <small>Your score so far still counts.</small>
                <div className="game-controls">
                  <button className="btn-green" onClick={endRun}>
                    End run
                  </button>
                  <button
                    className="btn-ghost"
                    autoFocus
                    onClick={() => {
                      setConfirmEnd(false);
                      resume();
                    }}
                  >
                    Keep playing
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <RunOverlay countdown={countdown.label} paused={paused && g.over === null} onResume={resume} hint={`Press ${pauseKey} to resume`} />
          )}
        </div>

        <div className="bd-side bd-next panel">
          <small>Next</small>
          {g.queue.map((p, i) => (
            <PiecePreview key={i} piece={p} label={i === 0 ? "Next piece" : undefined} />
          ))}
        </div>
      </div>

      <p className="wam-hint bd-help">
        {touchOnly
          ? "Drag sideways to move, tap to turn, drag down to drop faster, flick down to drop at once, swipe up to hold."
          : `${label("left", "ArrowLeft")} ${label("right", "ArrowRight")} move, ${label("cw", "ArrowUp")} and ${label("ccw", "KeyZ")} turn, ${label("soft", "ArrowDown")} drops faster, ${label("hard", "Space")} drops at once, ${label("hold", "KeyC")} holds. ${pauseKey} pauses.`}
      </p>
    </div>
  );
}
