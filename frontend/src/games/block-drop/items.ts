/**
 * Block Drop block styles, boards and line-clear effects
 * (shared/block_drop_items.json). The server decides ownership and prices;
 * this file only knows how they look.
 */
import raw from "../../../../shared/block_drop_items.json";
import type { BlockItemKind } from "../../api/types";

export interface BlockArt {
  style: "bevel" | "flat" | "outline" | "pixel" | "glass" | "neon" | "circuit" | "gold";
}
export interface BoardArt {
  style: "plain" | "scanlines" | "stars" | "horizon" | "bubbles" | "tower";
  bg: string;
  grid: string;
  accent?: string;
}
export interface EffectArt {
  style: "flash" | "fade" | "burst" | "wipe" | "static" | "shatter" | "ripple" | "bats";
  color: string;
}

export interface Item<A> {
  id: string;
  name: string;
  rarity: "common" | "rare" | "epic" | "legendary";
  price: number | null;
  art: A;
}

export const PALETTE: string[] = raw.palette;
export const JUNK_COLOR: string = raw.junk;
export const BLOCKS = raw.blocks as Item<BlockArt>[];
export const BOARDS = raw.boards as Item<BoardArt>[];
export const EFFECTS = raw.effects as Item<EffectArt>[];

export const LISTS = { block: BLOCKS, board: BOARDS, effect: EFFECTS } as const;

export const findBlock = (id: string) => BLOCKS.find((s) => s.id === id) ?? BLOCKS[0];
export const findBoard = (id: string) => BOARDS.find((s) => s.id === id) ?? BOARDS[0];
export const findEffect = (id: string) => EFFECTS.find((s) => s.id === id) ?? EFFECTS[0];

/** "board:dusk" → "Dusk board". */
export function itemName(key: string): string {
  const [kind, id] = key.split(":") as [BlockItemKind, string];
  const it = (LISTS[kind] as Item<unknown>[] | undefined)?.find((i) => i.id === id);
  const noun = kind === "effect" ? "clear effect" : kind === "block" ? "block style" : kind;
  return it ? `${it.name} ${noun}` : key;
}

export const isItem = (kind: BlockItemKind, id: string) => (LISTS[kind] as Item<unknown>[]).some((i) => i.id === id);
