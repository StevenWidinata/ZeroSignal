/**
 * Pixel Picross cosmetics: the same JSON the backend uses
 * (shared/picross_items.json). The server decides ownership and prices;
 * the choice of what to wear stays in this browser.
 */
import { useState } from "react";
import raw from "../../../../shared/picross_items.json";
import type { PicrossCollection, PicrossItemKind } from "../../api/types";
import type { ControlStyle } from "./strokes";

type Rarity = "common" | "rare" | "epic" | "legendary";
export type BoardArt = { style: string; bg: string; cell: string; line: string; bold: string; clue: string; done: string };
export type InkArt = { style: string; color: string };
export type Item<A> = { id: string; name: string; rarity: Rarity; price: number | null; art: A };

export const BOARDS = raw.boards as Item<BoardArt>[];
export const FILLS = raw.fills as Item<InkArt>[];
export const MARKS = raw.marks as Item<InkArt>[];

export const LISTS = { board: BOARDS, fill: FILLS, mark: MARKS } as const;
export const KIND_NAME: Record<PicrossItemKind, string> = { board: "Board", fill: "Fill", mark: "X mark" };

export const findBoard = (id: string) => BOARDS.find((b) => b.id === id) ?? BOARDS[0];
export const findFill = (id: string) => FILLS.find((b) => b.id === id) ?? FILLS[0];
export const findMark = (id: string) => MARKS.find((b) => b.id === id) ?? MARKS[0];

/** "fill:gem" -> "Gem fill". */
export function itemName(key: string): string {
  const [kind, id] = key.split(":") as [PicrossItemKind, string];
  const it = LISTS[kind]?.find((i) => i.id === id);
  return it ? `${it.name} ${KIND_NAME[kind].toLowerCase()}` : key;
}

export const collectionList = (c: PicrossCollection, kind: PicrossItemKind) =>
  kind === "board" ? c.boards : kind === "fill" ? c.fills : c.marks;

/** Free items are always yours; paid ones once the collection says so. */
export function owns(c: PicrossCollection | null, kind: PicrossItemKind, id: string): boolean {
  const it = LISTS[kind].find((i) => i.id === id);
  if (!it) return false;
  return it.price === null || !!(c && collectionList(c, kind).find((i) => i.id === id)?.owned);
}

export type Looks = { board: string; fill: string; mark: string };
const LOOKS_KEY = "zs.picross.looks";
const STYLE_KEY = "zs.picross.controls";

function readLooks(): Looks {
  const d: Looks = { board: BOARDS[0].id, fill: FILLS[0].id, mark: MARKS[0].id };
  try {
    const v = JSON.parse(localStorage.getItem(LOOKS_KEY) ?? "{}") as Partial<Looks>;
    return { board: v.board ?? d.board, fill: v.fill ?? d.fill, mark: v.mark ?? d.mark };
  } catch {
    return d;
  }
}

/** What you wear, remembered in this browser. */
export function useLooks(): [Looks, (kind: PicrossItemKind, id: string) => void] {
  const [looks, setLooks] = useState(readLooks);
  const set = (kind: PicrossItemKind, id: string) =>
    setLooks((l) => {
      const next = { ...l, [kind]: id };
      try {
        localStorage.setItem(LOOKS_KEY, JSON.stringify(next));
      } catch {
        /* storage blocked */
      }
      return next;
    });
  return [looks, set];
}

/** Only wear what you own (falls back to the free default). */
export function wearable(looks: Looks, c: PicrossCollection | null): Looks {
  return {
    board: owns(c, "board", looks.board) ? looks.board : BOARDS[0].id,
    fill: owns(c, "fill", looks.fill) ? looks.fill : FILLS[0].id,
    mark: owns(c, "mark", looks.mark) ? looks.mark : MARKS[0].id,
  };
}

export function useControlStyle(): [ControlStyle, (s: ControlStyle) => void] {
  const [style, setStyle] = useState<ControlStyle>(() => {
    try {
      return localStorage.getItem(STYLE_KEY) === "cycle" ? "cycle" : "toggle";
    } catch {
      return "toggle";
    }
  });
  const set = (s: ControlStyle) => {
    setStyle(s);
    try {
      localStorage.setItem(STYLE_KEY, s);
    } catch {
      /* storage blocked */
    }
  };
  return [style, set];
}

/** CSS variables that paint the board, fills and marks. */
export function looksVars(l: Looks): Record<string, string> {
  const b = findBoard(l.board).art;
  return {
    "--pp-bg": b.bg,
    "--pp-cell": b.cell,
    "--pp-line": b.line,
    "--pp-bold": b.bold,
    "--pp-clue": b.clue,
    "--pp-done": b.done,
    "--pp-fill": findFill(l.fill).art.color,
    "--pp-mark": findMark(l.mark).art.color,
  };
}
