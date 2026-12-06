import { keyLabel, keysFor } from "../../platform/keymap";
import { useSettings } from "../../store/settings";
import type { Game } from "./engine";
import { GAME_ID } from "./input";
import PiecePreview from "./PiecePreview";
import type { Pop } from "./useBoard";

/** Floating words over the board ("Chain ×2", "Level 4"). */
export function Pops({ pops }: { pops: Pop[] }) {
  return (
    <>
      {pops.map((p) => (
        <span key={p.id} className={`bd-pop ${p.tone}`} style={{ left: `${p.x}%`, top: `${p.y}%` }} aria-hidden="true">
          {p.text}
        </span>
      ))}
    </>
  );
}

/** The hold box; also a button, for phones. */
export function HoldBox({ game, playing, onHold }: { game: Game; playing: boolean; onHold: () => void }) {
  return (
    <button
      type="button"
      className="bd-side bd-hold panel"
      disabled={!playing || game.holdUsed}
      onClick={onHold}
      aria-label={game.hold ? "Hold the piece (swap with the held one)" : "Hold the piece"}
      title="Hold the piece"
    >
      <small>Hold</small>
      <PiecePreview piece={game.hold} dim={game.holdUsed} />
    </button>
  );
}

/** The next pieces. */
export function NextBox({ game }: { game: Game }) {
  return (
    <div className="bd-side bd-next panel">
      <small>Next</small>
      {game.queue.map((p, i) => (
        <PiecePreview key={i} piece={p} label={i === 0 ? "Next piece" : undefined} />
      ))}
    </div>
  );
}

/** How to play, in the player's own keys (or gestures on a touch screen). */
export default function ControlsHelp({ pause }: { pause?: string }) {
  const keys = useSettings((s) => s.keys);
  const label = (id: string, fallback: string) => keyLabel(keysFor(GAME_ID, id, keys)[0] ?? fallback);
  const touchOnly = typeof window !== "undefined" && window.matchMedia?.("(pointer: coarse)").matches;
  return (
    <p className="wam-hint bd-help">
      {touchOnly
        ? "Drag sideways to move, tap to turn, drag down to drop faster, flick down to drop at once, swipe up to hold."
        : `${label("left", "ArrowLeft")} ${label("right", "ArrowRight")} move, ${label("cw", "ArrowUp")} and ${label("ccw", "KeyZ")} turn, ${label("soft", "ArrowDown")} drops faster, ${label("hard", "Space")} drops at once, ${label("hold", "KeyC")} holds.${pause ? ` ${pause} pauses.` : ""}`}
    </p>
  );
}
