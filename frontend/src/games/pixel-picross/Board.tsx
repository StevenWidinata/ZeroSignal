import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { lineCells, strokeAction, type Action, type ControlStyle, type Tool } from "./strokes";
import { findBoard, findFill, findMark, looksVars, type Looks } from "./items";
import MarkGlyph from "./MarkGlyph";
import { Mark, type Clues } from "./rules";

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
}

/** Biggest cell for each size, so small boards don't turn huge. */
const MAX_CELL: Record<number, number> = { 5: 56, 10: 40, 15: 32, 20: 28 };
const MIN_CELL = 18;
/** A clue number takes this much of a cell's width. */
const CLUE_W = 0.62;

const longest = (lines: number[][]) => Math.max(1, ...lines.map((l) => l.length));

/** The clue panels and the grid. Strokes stay on the row or column they start on. */
export default function Board({ n, clues, marks, looks, style, tool, cursor, disabled, ghost, onPaint, onCursor }: Props) {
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
      const c = Math.floor(w / (n + kr * CLUE_W + 0.4));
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
    return row * n + c;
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
          {clues.cols.map((clue, c) => (
            <div key={c} className={`pp-colclue${c === fc ? " hl" : ""}${(c + 1) % 5 === 0 && c < n - 1 ? " b5" : ""}`}>
              {(clue.length ? clue : [0]).map((v, i) => (
                <span key={i}>{v}</span>
              ))}
            </div>
          ))}
        </div>
        <div className="pp-rowclues" aria-hidden="true">
          {clues.rows.map((clue, r) => (
            <div key={r} className={`pp-rowclue${r === fr ? " hl" : ""}${(r + 1) % 5 === 0 && r < n - 1 ? " b5" : ""}`}>
              {(clue.length ? clue : [0]).map((v, i) => (
                <span key={i}>{v}</span>
              ))}
            </div>
          ))}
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
          {marks.map((m, i) => {
            const r = Math.floor(i / n);
            const c = i % n;
            let cls = "pp-cell";
            if (m === Mark.Filled) cls += " f";
            else if (m === Mark.Cross) cls += " x";
            else if (m === Mark.Miss) cls += " miss";
            else if (ghost?.[i]) cls += " ghost";
            if ((c + 1) % 5 === 0 && c < n - 1) cls += " br";
            if ((r + 1) % 5 === 0 && r < n - 1) cls += " bb";
            if (r === fr || c === fc) cls += " hl";
            if (i === cursor) cls += " cur";
            return (
              <div key={i} id={`pp-c${i}`} className={cls} role="gridcell" aria-label={`${name(i)}: ${state(m)}. ${clueOf(i)}`} aria-selected={i === cursor}>
                {(m === Mark.Cross || m === Mark.Miss) && <MarkGlyph style={m === Mark.Miss ? "cross" : markStyle} />}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
