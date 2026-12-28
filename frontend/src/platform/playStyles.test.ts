import { describe, expect, it } from "vitest";
import { countBy, filterGames, loadFilter, ranksOnline, sortedStyles, type PlayFilter } from "./playStyles";
import { GAMES, LIVE_GAMES } from "./registry";

/** Words that describe how you play belong in `play`, not in `tags`. */
const PLAY_WORDS = /^(solo|vs ai|ai|1v1|online|daily|2 players|same device|zero-bot)$/i;

const ids = (f: PlayFilter) => filterGames(LIVE_GAMES, f).map((g) => g.meta.id);

describe("play styles", () => {
  it("every game says how it can be played, and its tags don't repeat it", () => {
    for (const g of GAMES) {
      expect(g.meta.play.length, g.meta.id).toBeGreaterThan(0);
      expect(new Set(g.meta.play).size, g.meta.id).toBe(g.meta.play.length);
      for (const t of g.meta.tags) expect(t, `${g.meta.id}: ${t}`).not.toMatch(PLAY_WORDS);
    }
  });

  it("filters the live games", () => {
    expect(ids("all")).toHaveLength(LIVE_GAMES.length);
    expect(ids("online")).toEqual(expect.arrayContaining(["chess", "checkers", "sonar", "connect-four", "tic-tac-toe", "echo-rally", "pixel-picross", "block-drop"]));
    expect(ids("offline")).toEqual(expect.arrayContaining(["snake-signal", "brick-breaker", "signal-flap", "2048", "sling-squad", "minefield", "whack-a-mole"]));
    // Two groups that split every game.
    expect(countBy(LIVE_GAMES, "online") + countBy(LIVE_GAMES, "offline")).toBe(LIVE_GAMES.length);
    expect(ids("online").filter((id) => ids("offline").includes(id))).toEqual([]);
  });

  it("every online game can also be played on one device, unless the owner chose not", () => {
    // Echo Rally and Block Drop are real-time, Pixel Picross races online and
    // Memory Match hides cards from the other player: no shared screen.
    const noLocal = ["echo-rally", "pixel-picross", "block-drop", "memory-match"];
    for (const g of filterGames(GAMES, "online")) {
      if (!noLocal.includes(g.meta.id)) expect(g.meta.play, g.meta.id).toContain("local");
    }
    // Only Memory Match has no score board (its leaderboard is online wins).
    expect(GAMES.filter(ranksOnline).map((g) => g.meta.id)).toEqual(["memory-match"]);
  });

  it("orders a game's styles like the chips", () => {
    expect(sortedStyles(["local", "online", "bot"])).toEqual(["bot", "online", "local"]);
  });

  it("falls back to All without storage", () => {
    expect(loadFilter()).toBe("all");
  });
});
