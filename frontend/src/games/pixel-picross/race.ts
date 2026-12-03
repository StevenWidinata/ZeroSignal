/**
 * Online race logic kept free of React so it can be tested: the power
 * list (shared/picross_powers.json, the same file the server reads), kit
 * picking, building the board you see from the server's view plus your
 * own notes, and the power effects drawn on it.
 */
import raw from "../../../../shared/picross_powers.json";
import type { PicrossCollection, PicrossEffect, PicrossPowerId, PicrossSideYou } from "../../api/types";
import { Mark, autoX, type Clues } from "./rules";

type Rarity = "common" | "rare" | "epic" | "legendary";
export type PowerItem = { id: PicrossPowerId; name: string; rarity: Rarity; price: number | null; at: "self" | "rival"; ms: number; text: string };

export const POWERS = raw.powers as PowerItem[];
export const COUNTDOWN_MS: number = raw.countdown_ms;
export const MISTAKE_FREEZE_MS: number = raw.mistake_freeze_ms;
export const KIT_SIZE = 3;
/** Fills wait this long to go out together while you drag. */
export const BATCH_MS = 120;
/** The server takes at most this many squares at once. */
export const MAX_BATCH = 40;
export const SIZES = [5, 10, 15, 20] as const;

export const findPower = (id: string) => POWERS.find((p) => p.id === id);

/** Free powers are always yours; paid ones once the collection says so. */
export function ownsPower(c: PicrossCollection | null, id: string): boolean {
  const p = findPower(id);
  if (!p) return false;
  return p.price === null || !!c?.powers.find((x) => x.id === id)?.owned;
}

/** The saved kit, cut down to powers you own (no repeats, at most 3). */
export function usableKit(saved: readonly string[], owns: (id: string) => boolean): PicrossPowerId[] {
  const out: PicrossPowerId[] = [];
  for (const id of saved) if (findPower(id) && owns(id) && !out.includes(id as PicrossPowerId)) out.push(id as PicrossPowerId);
  return out.slice(0, KIT_SIZE);
}

/** Add or remove a power from the kit being picked (a 4th pick is refused). */
export function toggleKit(kit: readonly PicrossPowerId[], id: PicrossPowerId): PicrossPowerId[] {
  if (kit.includes(id)) return kit.filter((k) => k !== id);
  return kit.length >= KIT_SIZE ? [...kit] : [...kit, id];
}

/**
 * The board as you see it:
 * - squares the server confirmed are painted, wrong fills are locked Xs;
 * - your own X notes (kept in this browser);
 * - finished lines get Xs, from confirmed squares only;
 * - squares sent but not answered yet show as painted, flagged `pending`.
 */
export function raceMarks(
  n: number,
  you: Pick<PicrossSideYou, "painted" | "crossed">,
  notes: ReadonlySet<number>,
  pending: ReadonlySet<number>,
  clues: Clues,
): { marks: Mark[]; pending: boolean[] } {
  const marks = new Array<Mark>(n * n).fill(Mark.Empty);
  for (const c of notes) if (c >= 0 && c < n * n) marks[c] = Mark.Cross;
  for (const c of you.painted) marks[c] = Mark.Filled;
  for (const c of you.crossed) marks[c] = Mark.Miss;
  for (const c of autoX(n, marks, clues)) marks[c] = Mark.Cross;
  const flags = new Array<boolean>(n * n).fill(false);
  for (const c of pending) {
    if (marks[c] === Mark.Filled || marks[c] === Mark.Miss) continue;
    marks[c] = Mark.Filled;
    flags[c] = true;
  }
  return { marks, pending: flags };
}

/** Effects still running at `now` (server ms), by power. */
export function activeEffects(effects: readonly PicrossEffect[], now: number): Partial<Record<PicrossPowerId, PicrossEffect>> {
  const out: Partial<Record<PicrossPowerId, PicrossEffect>> = {};
  for (const e of effects) if (e.until > now) out[e.power] = e;
  return out;
}

/** Ink Blot covers the clues in one corner: half the column clues and half the row clues. */
export function inkCover(n: number, corner: number): { rows: boolean[]; cols: boolean[] } {
  const half = Math.ceil(n / 2);
  const left = corner === 0 || corner === 3;
  const top = corner === 0 || corner === 1;
  const idx = Array.from({ length: n }, (_, i) => i);
  return {
    cols: idx.map((c) => (left ? c < half : c >= n - half)),
    rows: idx.map((r) => (top ? r < half : r >= n - half)),
  };
}

/** Fog: only a 5x5 window around the focus square stays visible. */
export function inFogWindow(n: number, focus: number, cell: number): boolean {
  return Math.abs(Math.floor(focus / n) - Math.floor(cell / n)) <= 2 && Math.abs((focus % n) - (cell % n)) <= 2;
}

/** Mirror: the square drawn at display position `i` (columns flipped). */
export function mirrorCell(n: number, i: number): number {
  return Math.floor(i / n) * n + (n - 1 - (i % n));
}

/** A row clue's order on screen (Shuffle Clues), or the real order. */
export function rowOrder(n: number, order: readonly number[] | undefined): number[] {
  const ok = order && order.length === n && [...order].sort((a, b) => a - b).every((v, i) => v === i);
  return ok ? [...order] : Array.from({ length: n }, (_, i) => i);
}

/** A power use, said from your side. */
export function logLine(e: { seat: number; power: PicrossPowerId; blocked: boolean }, me: number, rival: string): string {
  const name = findPower(e.power)?.name ?? e.power;
  const mine = e.seat === me;
  if (e.blocked) return mine ? `Your ${name} hit ${rival}'s Shield.` : `Your Shield stopped ${rival}'s ${name}.`;
  const p = findPower(e.power);
  if (mine) return p?.at === "rival" ? `You sent ${name} at ${rival}.` : `You used ${name}.`;
  return p?.at === "rival" ? `${rival} sent ${name} at you.` : `${rival} used ${name}.`;
}

/** Seconds left until `until`, rounded up (0 when it's past). */
export const secsLeft = (until: number, now: number) => Math.max(0, Math.ceil((until - now) / 1000));

/** Your X notes for one race game, kept in this browser. */
export const notesKey = (code: string, gameNo: number) => `zs.picross.race.${code}.${gameNo}`;

export function readNotes(raw: string | null, n: number): Set<number> {
  try {
    const v = JSON.parse(raw ?? "[]");
    return new Set(Array.isArray(v) ? v.filter((c) => Number.isInteger(c) && c >= 0 && c < n * n) : []);
  } catch {
    return new Set();
  }
}
