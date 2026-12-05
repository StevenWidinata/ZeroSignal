import { SHAPES, type Piece } from "./engine";
import { PALETTE } from "./items";

/** A piece as it comes in (first turn), centred in a square, for hold and next. */
export default function PiecePreview({ piece, dim = false, label }: { piece: Piece | null; dim?: boolean; label?: string }) {
  if (!piece) {
    return <svg className="bd-piece empty" viewBox="0 0 5 5" role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true} />;
  }
  const cells = SHAPES[piece.kind].cells[piece.mirror ? 1 : 0][0];
  const xs = cells.map(([x]) => x);
  const ys = cells.map(([, y]) => y);
  const w = Math.max(...xs) - Math.min(...xs) + 1;
  const h = Math.max(...ys) - Math.min(...ys) + 1;
  const ox = (5 - w) / 2 - Math.min(...xs);
  const oy = (5 - h) / 2 - Math.min(...ys);
  const color = PALETTE[piece.kind % PALETTE.length];
  return (
    <svg className={`bd-piece${dim ? " dim" : ""}`} viewBox="0 0 5 5" role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true}>
      {cells.map(([x, y]) => (
        <rect key={`${x},${y}`} x={x + ox + 0.04} y={y + oy + 0.04} width={0.92} height={0.92} fill={color} stroke="rgba(0, 0, 0, 0.45)" strokeWidth={0.08} />
      ))}
    </svg>
  );
}
