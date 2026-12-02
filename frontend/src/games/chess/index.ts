import { lazy } from "react";
import type { GameModule } from "../../platform/types";

const chess: GameModule = {
  meta: {
    id: "chess",
    title: "Chess",
    tagline: "Checkmate Zero-Bot, or play a friend online or on one device.",
    tags: ["Strategy", "12 boards"],
    play: ["bot", "online", "local"],
    accent: "blue",
    icon: "♟️",
    status: "live",
    scoreLabel: "Points",
    boards: [{ label: "♟️ All points" }],
    tutorial: [
      {
        icon: "♟️",
        title: "Move your pieces",
        text: "Tap a piece to see where it can go (the dots), then tap a dot. You can also drag pieces. White moves first.",
      },
      {
        icon: "👑",
        title: "Checkmate wins",
        text: "Attack the enemy king so it can't escape: that's checkmate. If a player has no legal move but isn't in check, it's a draw (stalemate).",
      },
      {
        icon: "🤖",
        title: "Pick your rival",
        text: "Play Zero-Bot from Easy to Master, a friend on this device, or a friend online with a room code.",
      },
      {
        icon: "🎨",
        title: "Coins and looks",
        text: "Wins against Zero-Bot pay coins and points for the leaderboard. Spend coins on boards and piece sets in the shop.",
      },
    ],
  },
  Play: lazy(() => import("./Play")),
};

export default chess;
