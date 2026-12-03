import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { lineCells, strokeAction, type Action, type ControlStyle, type Tool } from "./strokes";
import { findBoard, findFill, findMark, looksVars, type Looks } from "./items";
import MarkGlyph from "./MarkGlyph";
import { inFogWindow, inkCover, mirrorCell } from "./race";
import { Mark, type Clues } from "./rules";

/** What an online race adds to the board: unanswered fills, Reveal's
 * squares, and the effects of the rival's powers. */
export interface RaceLook {
  /** Fills sent but not answered yet. */
  pending: readonly boolean[];
  lit: readonly number[];
  /** Columns drawn flipped (Mirror). */
  mirror: boolean;
  /** Only a 5x5 window around the cursor shows (Fog). */
  fog: boolean;
  /** Ink Blot's corner, 0-3 clockwise from top-left. */
  ink: number | null;
  /** Shuffle Clues: the row clue drawn in each row. */
  rowOrder: readonly number[] | null;
  /** Drawn over the whole board (countdown, freeze, blackout). */
  overlay?: ReactNode;
}

interface Props {
  n: number;
  clues: Clues;
  marks: readonly Mark[];
  looks: Looks;
  style: ControlStyle;
  tool: Tool;
  /** Keyboard cursor (highlighted with its row and column). */
  cursor: number;
  disabled?: boolean;
  /** After a give-up: solution cells you hadn't painted. */
  ghost?: readonly boolean[] | null;
  onPaint: (cells: number[], action: Action) => void;
  onCursor: (cell: number) => void;
  race?: RaceLook;
}

/** Biggest cell for each size, so small boards don't turn huge. */
const MAX_CELL: Record<number, number> = { 5: 56, 10: 40, 15: 32, 20: 28 };
const MIN_CELL = 18;
/** A clue number takes this much of a cell's width. */
const CLUE_W = 0.62;
const BOARD_EDGE = 44;

const longest = (lines: number[][]) => Math.max(1, ...lines.map((l) => l.length));

/** The clue panels and the grid. Strokes stay on the row or column they start on. */
export default function Board({ n, clues, marks, looks, style, tool, cursor, disabled, ghost, onPaint, onCursor, race }: Props) {
  const wrap = useRef<HTMLDivElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const kr = longest(clues.rows);
  const kc = longest(clues.cols);
  const [cell, setCell] = useState(24);
  const [hover, setHover] = useState<number | null>(null);
  const stroke = useRef<{ start: number; action: Action; done: Set<number>; pointer: number } | null>(null);

  // Size cells from the space there is.
  useLayoutEffect(() => {
    const el = wrap.current;
    if (!el) return;
    const fit = () => {
      const w = el.clientWidth;
      // The board's padding, border and clue padding take about BOARD_EDGE px.
      const c = Math.floor((w - BOARD_EDGE) / (n + kr * CLUE_W));
      setCell(Math.max(MIN_CELL, Math.min(MAX_CELL[n] ?? 28, c)));
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [n, kr]);

  const cellAt = (x: number, y: number): number | null => {
    const r = grid.current?.getBoundingClientRect();
    if (!r) return null;
    const c = Math.floor(((x - r.left) / r.width) * n);
    const row = Math.floor(((y - r.top) / r.height) * n);
    if (c < 0 || c >= n || row < 0 || row >= n) return null;
    return race?.mirror ? mirrorCell(n, row * n + c) : row * n + c;
  };

  function down(e: React.PointerEvent) {
    if (disabled || (e.pointerType === "mouse" && e.button !== 0 && e.button !== 2)) return;
    const c = cellAt(e.clientX, e.clientY);
    if (c === null) return;
    e.preventDefault();
    onCursor(c);
    const action = strokeAction(style, tool, marks[c], e.button === 2);
    if (action === "none") return;
    grid.current?.setPointerCapture(e.pointerId);
    stroke.current = { start: c, action, done: new Set([c]), pointer: e.pointerId };
    onPaint([c], action);
  }

  function move(e: React.PointerEvent) {
    const c = cellAt(e.clientX, e.clientY);
    if (e.pointerType === "mouse") setHover(c);
    const s = stroke.current;
    if (!s || s.pointer !== e.pointerId || c === null) return;
    const fresh = lineCells(n, s.start, c).filter((x) => !s.done.has(x));
    if (!fresh.length) return;
    fresh.forEach((x) => s.done.add(x));
    onPaint(fresh, s.action);
  }

  const end = () => {
    stroke.current = null;
  };
  useEffect(() => {
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    return () => {
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
    };
  }, []);

  const focus = hover ?? cursor;
  const fr = Math.floor(focus / n);
  const fc = focus % n;
  // Screen position <-> square: Mirror flips the columns.
  const at = (d: number) => (race?.mirror ? mirrorCell(n, d) : d);
  const colAt = (dc: number) => (race?.mirror ? n - 1 - dc : dc);
  const ink = race?.ink != null ? inkCover(n, race.ink) : null;
  const order = race?.rowOrder ?? null;
  const lit = new Set(race?.lit ?? []);
  const fillStyle = findFill(looks.fill).art.style;
  const markStyle = findMark(looks.mark).art.style;
  const vars = {
    ...looksVars(looks),
    "--n": n,
    "--cell": `${cell}px`,
    "--kr": kr,
    "--kc": kc,
  } as React.CSSProperties;
  const clueText = (c: number[]) => (c.length ? c.join(" ") : "0");
  const name = (i: number) => `row ${Math.floor(i / n) + 1}, column ${(i % n) + 1}`;
  const clueOf = (i: number) => `Row clue ${clueText(clues.rows[Math.floor(i / n)])}, column clue ${clueText(clues.cols[i % n])}`;
  const state = (m: Mark) => (m === Mark.Filled ? "painted" : m === Mark.Cross ? "crossed" : m === Mark.Miss ? "wrong fill, crossed" : "empty");

  return (
    <div className="pp-board-wrap" ref={wrap}>
      <div className={`pp-board bstyle-${findBoard(looks.board).art.style}`} style={vars}>
        <div className="pp-corner" aria-hidden="true" />
        <div className="pp-colclues" aria-hidden="true">
          {clues.cols.map((_, dc) => {
            const c = colAt(dc);
            const clue = clues.cols[c];
            return (
              <div key={dc} className={`pp-colclue${c === fc ? " hl" : ""}${ink?.cols[dc] ? " inked" : ""}`}>
                {(clue.length ? clue : [0]).map((v, i) => (
                  <span key={i}>{v}</span>
                ))}
              </div>
            );
          })}
        </div>
        <div className="pp-rowclues" aria-hidden="true">
          {clues.rows.map((_, r) => {
            const real = clues.rows[order ? order[r] : r];
            const shown = real.length ? (race?.mirror ? [...real].reverse() : real) : [0];
            return (
              <div key={r} className={`pp-rowclue${r === fr ? " hl" : ""}${ink?.rows[r] ? " inked" : ""}`}>
                {shown.map((v, i) => (
                  <span key={i}>{v}</span>
                ))}
              </div>
            );
          })}
        </div>
        <div
          ref={grid}
          className={`pp-grid fill-${fillStyle}${disabled ? " off" : ""}`}
          role="grid"
          tabIndex={disabled ? -1 : 0}
          aria-activedescendant={`pp-c${cursor}`}
          aria-label={`${n} by ${n} picture grid. Arrow keys move, Space fills, X crosses.`}
          aria-rowcount={n}
          aria-colcount={n}
          onPointerDown={down}
          onPointerMove={move}
          onPointerLeave={() => setHover(null)}
          onContextMenu={(e) => e.preventDefault()}
        >
          {marks.map((_, d) => {
            const i = at(d);
            const m = marks[i];
            const r = Math.floor(d / n);
            const c = d % n;
            let cls = "pp-cell";
            if (m === Mark.Filled) cls += " f";
            else if (m === Mark.Cross) cls += " x";
            else if (m === Mark.Miss) cls += " miss";
            else if (ghost?.[i]) cls += " ghost";
            if ((c + 1) % 5 === 0 && c < n - 1) cls += " br";
            if ((r + 1) % 5 === 0 && r < n - 1) cls += " bb";
            if (r === fr || colAt(c) === fc) cls += " hl";
            if (i === cursor) cls += " cur";
            if (race?.pending[i]) cls += " pend";
            if (lit.has(i) && m === Mark.Empty) cls += " lit";
            if (race?.fog && !inFogWindow(n, focus, i)) cls += " fog";
            return (
              <div key={i} id={`pp-c${i}`} className={cls} role="gridcell" aria-label={`${name(i)}: ${state(m)}. ${clueOf(i)}`} aria-selected={i === cursor}>
                {(m === Mark.Cross || m === Mark.Miss) && <MarkGlyph style={m === Mark.Miss ? "cross" : markStyle} />}
              </div>
            );
          })}
        </div>
        {race?.overlay}
      </div>
    </div>
  );
}
