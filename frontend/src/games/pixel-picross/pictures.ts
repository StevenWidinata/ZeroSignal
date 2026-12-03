/**
 * The 40 campaign pictures (`shared/picross_pictures.json`, also read by the
 * server): 4 packs of 10, one size per pack, with a color palette for the
 * reveal once a picture is solved.
 */
import book from "../../../../shared/picross_pictures.json";
import { gridFromRows } from "./rules";

export type Pack = { id: string; name: string; size: number };
export type Picture = { id: string; pack: string; name: string; rows: string[] };

type Book = { unlock_after: number; packs: Pack[]; palette: Record<string, string>; pictures: Picture[] };
const B = book as Book;

export const UNLOCK_AFTER = B.unlock_after;
export const PACKS: readonly Pack[] = B.packs;
export const PICTURES: readonly Picture[] = B.pictures;

export const picture = (id: string): Picture | undefined => PICTURES.find((p) => p.id === id);
export const inPack = (pack: string): Picture[] => PICTURES.filter((p) => p.pack === pack);
export const solutionOf = (p: Picture): boolean[] => gridFromRows(p.rows);

/** Color of each cell for the reveal (null = empty). */
export const colorsOf = (p: Picture): (string | null)[] =>
  p.rows.flatMap((r) => [...r].map((c) => (c === "." ? null : (B.palette[c] ?? null))));

/** Packs open so far, given solves per pack (by pack index). */
export function packsOpen(solvedPerPack: readonly number[]): number {
  let open = 1;
  while (open < PACKS.length && (solvedPerPack[open - 1] ?? 0) >= UNLOCK_AFTER) open++;
  return open;
}
