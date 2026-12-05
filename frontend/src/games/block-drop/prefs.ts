import type { BlockItemKind } from "../../api/types";
import type { End } from "./engine";

export const END_TEXT: Record<End, string> = {
  top_out: "Stacked to the top",
  time: "Time cap reached",
  quit: "You ended the run",
};

export interface Prefs {
  block: string;
  board: string;
  effect: string;
}

const PREFS_KEY = "zerosignal_block_drop_prefs";
export const DEFAULT_PREFS: Prefs = { block: "bevel", board: "midnight", effect: "flash" };

export function loadPrefs(isValid: (kind: BlockItemKind, id: string) => boolean): Prefs {
  try {
    const v = JSON.parse(localStorage.getItem(PREFS_KEY) ?? "null") as Partial<Prefs> | null;
    if (!v) return DEFAULT_PREFS;
    const pick = (kind: BlockItemKind) => {
      const id = v[kind];
      return typeof id === "string" && isValid(kind, id) ? id : DEFAULT_PREFS[kind];
    };
    return { block: pick("block"), board: pick("board"), effect: pick("effect") };
  } catch {
    return DEFAULT_PREFS;
  }
}

export function savePrefs(p: Prefs): void {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(p));
  } catch {
    /* storage may be blocked */
  }
}

/** "1:05" from game ticks (60 per second). */
export function playTime(ticks: number): string {
  const s = Math.round(ticks / 60);
  return `${Math.trunc(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
