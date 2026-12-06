import type { GameModule, PlayStyle } from "../platform/types";

/**
 * Planned games, shown as "Coming soon" (ids match backend/src/games.rs).
 * Every one follows docs/GAME_KIT.md: setup screen with modes,
 * server-checked scores, per-mode and weekly leaderboards, 3 quests,
 * 4 achievements, free + paid cosmetics and the shared results screen.
 *
 * None right now: add the next one with `soon(...)`.
 */
export const soon = (
  id: string,
  title: string,
  icon: string,
  accent: "yellow" | "green" | "blue",
  tagline: string,
  tags: string[],
  play: PlayStyle[],
): GameModule => ({ meta: { id, title, icon, accent, tagline, tags, play, status: "soon", scoreLabel: "Best score" } });

export const UPCOMING: GameModule[] = [];
