import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { picross } from "../../api/client";
import type { PicrossGame } from "../../api/types";
import { MyReaction } from "../../character/Live";
import { SaveScorePrompt } from "../../components/Guest";
import { currentAction } from "../../platform/keymap";
import { playSfx } from "../../platform/sound";
import { useWallet } from "../../store/wallet";
import Board from "./Board";
import { clock, misses, moveCursor, paint, readSaved, solvedBy, type Action, type ControlStyle, type Saved, type Tool } from "./strokes";
import { findFill, itemName, type Looks } from "./items";
import Picture from "./Picture";
import { colorsOf, picture } from "./pictures";
import { MISTAKE_PENALTY_MS, Mark, logCode, parseGrid, type Fill } from "./rules";

const savedKey = (id: string) => `zs.picross.game.${id}`;

function store(id: string, s: Saved | null) {
  try {
    if (s) localStorage.setItem(savedKey(id), JSON.stringify(s));
    else localStorage.removeItem(savedKey(id));
  } catch {
    /* storage blocked */
  }
}

function Stars({ n }: { n: number }) {
  return (
    <span className="pp-stars" role="img" aria-label={`${n} of 3 stars`}>
      {[1, 2, 3].map((i) => (
        <span key={i} className={i <= n ? "on" : ""} aria-hidden="true">
          ★
        </span>
      ))}
    </span>
  );
}
export { Stars };

interface Props {
  initial: PicrossGame;
  looks: Looks;
  style: ControlStyle;
  onStyle: (s: ControlStyle) => void;
  /** Label and action of the "next" button after a solve. */
  next: { label: string; go: () => void } | null;
  onMenu: () => void;
}

/** One solo puzzle. The board and the move log stay in this browser until the picture is done. */
export default function Game({ initial, looks, style, onStyle, next, onMenu }: Props) {
  const [game, setGame] = useState(initial);
  const n = game.size;
  const solution = useMemo(() => parseGrid(n, game.grid) ?? [], [n, game.grid]);
  const restored = useMemo(() => readSaved(localStorage.getItem(savedKey(initial.id)), initial.size), [initial.id, initial.size]);
  const [marks, setMarks] = useState<Mark[]>(() => restored?.marks ?? new Array<Mark>(n * n).fill(Mark.Empty));
  // The live board: strokes can arrive faster than React re-renders.
  const live = useRef(marks);
  const log = useRef<Fill[]>(restored?.log ?? []);
  const [tool, setTool] = useState<Tool>("fill");
  const [cursor, setCursor] = useState(0);
  const [penalty, setPenalty] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmGiveUp, setConfirmGiveUp] = useState(false);
  const [now, setNow] = useState(() => performance.now());
  const synced = useRef({ elapsed: initial.elapsed_ms, at: performance.now() });
  const playing = game.status === "playing";
  const solved = playing && solvedBy(marks, solution);
  const wrong = misses(marks);
  const painted = marks.filter((m) => m === Mark.Filled).length;
  const goal = solution.filter(Boolean).length;
  const pic = game.picture ? picture(game.picture) : undefined;

  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => setNow(performance.now()), 250);
    return () => window.clearInterval(id);
  }, [playing]);
  const clockMs = () => synced.current.elapsed + (performance.now() - synced.current.at);
  const shownMs = game.result?.time_ms ?? (playing ? synced.current.elapsed + (now - synced.current.at) + wrong * MISTAKE_PENALTY_MS : game.elapsed_ms);

  useEffect(() => {
    if (playing) store(game.id, { marks, log: log.current });
  }, [marks, playing, game.id]);

  const finish = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const g = await picross.finish(game.id, logCode(log.current));
      store(g.id, null);
      setGame(g);
      playSfx("win");
      useWallet.getState().celebrate(g.result?.rewards);
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not save the solve");
    } finally {
      setBusy(false);
    }
  }, [game.id]);

  // The last fill completes the picture: send the log.
  const sent = useRef(false);
  useEffect(() => {
    if (solved && !sent.current) {
      sent.current = true;
      void finish();
    }
  }, [solved, finish]);

  function onPaint(cells: number[], action: Action) {
    if (!playing || solved) return;
    const r = paint(live.current, solution, game.clues, n, cells, action, style);
    if (r.marks.every((m, i) => m === live.current[i])) return;
    live.current = r.marks;
    if (r.fills.length) {
      let ms = Math.floor(clockMs());
      const last = log.current[log.current.length - 1]?.ms ?? 0;
      ms = Math.max(ms, last);
      for (const cell of r.fills) log.current.push({ ms, cell });
    }
    if (r.misses.length) {
      playSfx("lose");
      setPenalty((p) => p + 1);
    } else if (r.fills.length) playSfx("tick");
    setMarks(r.marks);
  }

  async function giveUp() {
    setBusy(true);
    setError(null);
    try {
      const g = await picross.giveUp(game.id);
      store(g.id, null);
      setGame(g);
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not give up");
    } finally {
      setBusy(false);
    }
  }

  // Keys (Settings → Controls).
  useEffect(() => {
    if (!playing) return;
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable)) return;
      if (document.querySelector("dialog[open]")) return;
      const a = currentAction("pixel-picross", e.code);
      if (!a) return;
      e.preventDefault();
      if (a === "up" || a === "down" || a === "left" || a === "right") setCursor((c) => moveCursor(n, c, a));
      else if (a === "fill") {
        const m = live.current[cursor];
        onPaint([cursor], m === Mark.Empty || (style === "cycle" && m === Mark.Cross) ? "fill" : "none");
      } else if (a === "cross") onPaint([cursor], live.current[cursor] === Mark.Cross ? "clear" : "cross");
      else if (a === "tool") setTool((x) => (x === "fill" ? "cross" : "fill"));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const res = game.result;
  const won = !!res?.won;
  const camp = res?.campaign;
  const revealColors = pic ? colorsOf(pic) : solution.map((s) => (s ? findFill(looks.fill).art.color : null));
  const ghost = game.status === "gave_up" ? solution.map((s, i) => s && marks[i] !== Mark.Filled) : null;

  return (
    <div className="pp-play">
      <div className="pp-layout">
        {won ? (
          <div className="pp-reveal panel">
            <Picture n={n} colors={revealColors} develop label={pic ? pic.name : "Your solved board"} />
          </div>
        ) : (
          <Board
            n={n}
            clues={game.clues}
            marks={marks}
            looks={looks}
            style={style}
            tool={tool}
            cursor={cursor}
            disabled={!playing || busy}
            ghost={ghost}
            onPaint={onPaint}
            onCursor={setCursor}
          />
        )}

        <aside className="pp-side panel" aria-label="Controls">
          <div className="pp-clock">
            <strong>{clock(shownMs)}</strong>
            <small>
              {painted}/{goal} painted
            </small>
          </div>
          <p className={`pp-mistakes${wrong ? " some" : ""}`} key={penalty} aria-live="polite">
            {wrong === 0 ? "No mistakes" : `${wrong} ${wrong === 1 ? "mistake" : "mistakes"} · +${wrong * 30} s`}
          </p>

          {playing ? (
            <>
              {style === "toggle" ? (
                <div className="pp-tools" role="radiogroup" aria-label="Tool">
                  <button type="button" role="radio" aria-checked={tool === "fill"} className={`pp-tool${tool === "fill" ? " on" : ""}`} onClick={() => setTool("fill")}>
                    <span className="pp-tool-fill" aria-hidden="true" /> Fill
                  </button>
                  <button type="button" role="radio" aria-checked={tool === "cross"} className={`pp-tool${tool === "cross" ? " on" : ""}`} onClick={() => setTool("cross")}>
                    <span className="pp-tool-x" aria-hidden="true">
                      ×
                    </span>{" "}
                    X
                  </button>
                </div>
              ) : (
                <p className="pp-note">Tap a square once for an X, again to fill it. Right-click clears an X.</p>
              )}
              <label className="pp-style">
                <span>Controls</span>
                <select value={style} onChange={(e) => onStyle(e.target.value as ControlStyle)}>
                  <option value="toggle">Fill / X tools</option>
                  <option value="cycle">Tap: X, then fill</option>
                </select>
              </label>
              {style === "toggle" && <p className="pp-note">Drag to paint a line. Right-click puts an X.</p>}
              {solved && <p className="pp-note">{busy ? "Saving your solve…" : "Done"}</p>}
              <div className="pp-giveup">
                {confirmGiveUp ? (
                  <>
                    <span>Give up and see the picture?</span>
                    <button className="btn-sm" onClick={() => void giveUp()} disabled={busy}>
                      Yes, give up
                    </button>
                    <button className="btn-sm btn-ghost" onClick={() => setConfirmGiveUp(false)}>
                      Keep going
                    </button>
                  </>
                ) : (
                  <button className="btn-sm btn-ghost" onClick={() => setConfirmGiveUp(true)} disabled={busy || solved}>
                    Give up
                  </button>
                )}
              </div>
            </>
          ) : (
            <div className="game-controls">
              {next && (
                <button className="btn-green" onClick={next.go}>
                  {next.label}
                </button>
              )}
              <button className="btn-ghost" onClick={onMenu}>
                ← Menu
              </button>
            </div>
          )}
        </aside>
      </div>

      {error && (
        <div className="error" role="alert">
          {error}
          {solved && (
            <button className="btn-sm" onClick={() => void finish()} disabled={busy}>
              Try again
            </button>
          )}
        </div>
      )}

      {!playing && (
        <div className="panel mf-result pp-result" role="status">
          <MyReaction pose={won ? "cheer" : "sad"} />
          <h2>{won ? (pic ? pic.name : "Solved") : "Here's the picture"}</h2>
          {won && res?.stars && <Stars n={res.stars} />}
          {won && res?.score != null && (
            <p className="mf-score">
              <strong>{res.score.toLocaleString()}</strong> points
              {res.new_best && <span className="tag tag-yellow">★ New best</span>}
              {!res.new_best && (res.previous_best ?? 0) > 0 && <span className="tag">Best: {(res.previous_best ?? 0).toLocaleString()}</span>}
            </p>
          )}
          {won && (
            <dl className="wam-stats">
              <div>
                <dt>Time</dt>
                <dd>{clock(res?.time_ms ?? 0)}</dd>
              </div>
              <div>
                <dt>Mistakes</dt>
                <dd>{res?.mistakes ?? 0}</dd>
              </div>
              {camp && (
                <div>
                  <dt>Best time</dt>
                  <dd>
                    {clock(camp.best_ms)}
                    {res?.new_best && !camp.first_solve ? " (new)" : ""}
                  </dd>
                </div>
              )}
            </dl>
          )}
          {camp?.first_solve && <p className="pp-note">Added to your gallery.</p>}
          {camp && !camp.first_solve && camp.new_stars > 0 && (
            <p className="pp-note">
              {camp.new_stars} new {camp.new_stars === 1 ? "star" : "stars"} on this picture
            </p>
          )}
          {camp?.opened_pack && <p className="unlock">A new pack is open in the campaign.</p>}
          {res?.drop && <p className="unlock">Lucky drop: you won the {itemName(res.drop)}.</p>}
          {!won && <p className="wam-hint">The squares you hadn't painted show in a lighter tone.</p>}
          {won && <SaveScorePrompt />}
        </div>
      )}
    </div>
  );
}
