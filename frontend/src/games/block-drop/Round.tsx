import { useCallback, useEffect, useRef, useState } from "react";
import { RunOverlay, useCountdown } from "../../components/run/Countdown";
import { useHudRefresh } from "../../platform/hud";
import { keyLabel, keysFor } from "../../platform/keymap";
import { useGuardWhile } from "../../platform/leaveGuard";
import { useRunClock } from "../../platform/runClock";
import { playSfx } from "../../platform/sound";
import { useSettings } from "../../store/settings";
import type { Game, GameEvent } from "./engine";
import { BlockControl, GAME_ID, Gestures } from "./input";
import { END_TEXT } from "./prefs";
import { drawFrame } from "./render";
import ControlsHelp, { HoldBox, NextBox, Pops } from "./Stage";
import { boardPointer, useBoardFx, useBoardKeys, useCanvasFit, type BoardLook } from "./useBoard";

export type RoundLook = BoardLook;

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

/** One live run: countdown, fixed 60 ticks/s loop, canvas, HUD, controls. */
export default function Round({ game, look, best, onDone }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const refreshHud = useHudRefresh();
  const [confirmEnd, setConfirmEnd] = useState(false);
  const control = useRef(new BlockControl());
  const gestures = useRef(new Gestures(24));
  const acc = useRef(0);
  const lastNow = useRef(0);
  const done = useRef(false);
  const cheered = useRef(best <= 0);
  const onDoneRef = useRef(onDone);
  onDoneRef.current = onDone;
  const fx = useBoardFx(wrapRef, look);
  const { addPop, art, clears, bursts, tickFx, react: boardReact } = fx;

  const { now, start, pause, resume, paused, pausedRef } = useRunClock(undefined, () => done.current);
  const countdown = useCountdown(start);
  useGuardWhile(GAME_ID, countdown.done && game.over === null);

  /** Sounds and effects for a tick, plus the Endless cheers (level up, new best). */
  const react = useCallback(
    (events: GameEvent[], levelBefore: number) => {
      boardReact(events);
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
    [game, best, addPop, boardReact],
  );

  const finishRun = useCallback((quitAt: number | null) => {
    if (done.current) return;
    done.current = true;
    control.current.releaseAll();
    // Let the top-out play out before the results.
    window.setTimeout(() => onDoneRef.current(control.current.log, quitAt), quitAt === null ? 1100 : 150);
  }, []);

  useCanvasFit(wrapRef, canvasRef, gestures);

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
        // The HUD plus the Hold and Next boxes.
        refreshHud(
          `${game.s.score}|${game.s.level}|${game.s.lines}|${game.over}|${JSON.stringify(game.hold)}|${game.holdUsed}|${JSON.stringify(game.queue)}`,
        );
      }
      lastNow.current = t;
      tickFx(realDt, real);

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
  }, [game, now, pausedRef, countdown.done, react, finishRun, tickFx, art, bursts, clears]);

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

  useBoardKeys(playing, control.current, () => {
    if (!countdown.done || game.over !== null || confirmEnd) return;
    if (paused) resume();
    else doPause();
  });
  const pointer = boardPointer(playing, control.current, gestures.current);

  const g = game;
  const keys = useSettings((s) => s.keys);
  const pauseKey = keyLabel(keysFor(GAME_ID, "pause", keys)[1] ?? "KeyP");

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
        <HoldBox game={g} playing={playing} onHold={() => control.current.down("hold")} />

        <div
          ref={wrapRef}
          className="bd-board"
          {...pointer}
          role="img"
          aria-label={`Block Drop board. Score ${g.s.score}, level ${g.s.level}, ${g.s.lines} lines.`}
        >
          <canvas ref={canvasRef} />
          <Pops pops={fx.pops} />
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

        <NextBox game={g} />
      </div>

      <ControlsHelp pause={pauseKey} />
    </div>
  );
}
