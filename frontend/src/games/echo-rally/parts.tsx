/** Pieces shared by the match against Zero-Bot and the online match. */
import { useEffect, type RefObject } from "react";
import type { Paddle } from "./engine";
import type { RallyControl } from "./input";
import { findPower } from "./items";
import PowerIcon from "./PowerIcon";
import { boardHeight } from "./render";

/** What a used power is doing now. */
export function powerState(p: Paddle, rival: Paddle, slot: number): string {
  if (!p.used[slot]) return "Ready";
  const secs = (t: number) => `${Math.ceil(t / 60)} s`;
  switch (p.kit[slot]) {
    case "grow":
      return p.grow > 0 ? secs(p.grow) : "Used";
    case "shield":
      return p.shield > 0 ? secs(p.shield) : "Used";
    case "echo":
      return p.echo > 0 ? secs(p.echo) : "Used";
    case "shrink":
      return rival.shrink > 0 ? secs(rival.shrink) : "Used";
    case "freeze":
      return rival.freeze > 0 ? secs(rival.freeze) : "Used";
    case "fog":
      return rival.fog > 0 ? secs(rival.fog) : "Used";
    case "smash":
      return p.smash ? "Next return" : "Used";
    case "curve":
      return p.curve ? "Next return" : "Used";
    case "ghost":
      return p.ghost ? "Next return" : "Used";
    default:
      return "Used";
  }
}

/** Keeps the canvas the size of its box (sharp on hi-dpi screens). */
export function useFitCanvas(wrapRef: RefObject<HTMLDivElement | null>, canvasRef: RefObject<HTMLCanvasElement | null>): void {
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
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [wrapRef, canvasRef]);
}

/** Your kit's buttons, and the powers the other side brought. */
export function PowerKit({
  me,
  them,
  playing,
  buttons,
  powerKeys,
  rival,
  onFire,
}: {
  me: Paddle;
  them: Paddle;
  playing: boolean;
  buttons: boolean;
  powerKeys: string[];
  /** "Zero-Bot" or the friend's name. */
  rival: string;
  onFire: (slot: number) => void;
}) {
  return (
    <div className="rally-powers">
      <div className="rally-kit" role="group" aria-label="Your powers">
        {me.kit.map((p, i) => {
          const state = powerState(me, them, i);
          const ready = !me.used[i];
          return (
            <button
              key={p}
              type="button"
              className={`rally-power${ready ? "" : " used"}${state !== "Ready" && state !== "Used" ? " active" : ""}`}
              disabled={!ready || !playing}
              onPointerDown={(e) => {
                // Fire on press, not release: timing matters.
                e.preventDefault();
                if (playing) onFire(i);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  if (playing) onFire(i);
                }
              }}
              aria-label={`${findPower(p).name}: ${findPower(p).text} ${state}`}
            >
              <PowerIcon power={p} />
              <span className="rally-power-name">{findPower(p).name}</span>
              <small>{state}</small>
              {!buttons && <kbd>{powerKeys[i]}</kbd>}
            </button>
          );
        })}
      </div>
      {them.kit.length > 0 && (
        <div className="rally-botkit" aria-label={`${rival}'s powers`}>
          <small>{rival} brings</small>
          <ul>
            {them.kit.map((p, i) => (
              <li key={p} className={them.used[i] ? "used" : ""} title={findPower(p).text}>
                <PowerIcon power={p} size={16} />
                {findPower(p).name}
                {them.used[i] && <span className="sr-only"> (used)</span>}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

/** Hold-down up and down buttons for phones. */
export function PhonePads({ control, playing }: { control: RallyControl; playing: boolean }) {
  const hold = (on: () => void, off: () => void) => ({
    onPointerDown: (e: React.PointerEvent) => {
      e.preventDefault();
      if (playing) on();
    },
    onPointerUp: off,
    onPointerLeave: off,
    onPointerCancel: off,
    onContextMenu: (e: React.MouseEvent) => e.preventDefault(),
  });
  return (
    <div className="rally-pads" role="group" aria-label="Paddle controls">
      <button
        type="button"
        className="rally-pad"
        aria-label="Move up"
        {...hold(
          () => (control.up = true),
          () => (control.up = false),
        )}
      >
        ▲
      </button>
      <button
        type="button"
        className="rally-pad"
        aria-label="Move down"
        {...hold(
          () => (control.down = true),
          () => (control.down = false),
        )}
      >
        ▼
      </button>
    </div>
  );
}
