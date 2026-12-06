import { lazy } from "react";
import type { GameModule } from "../../platform/types";

const blockDrop: GameModule = {
  meta: {
    id: "block-drop",
    title: "Block Drop",
    tagline: "Stack falling blocks, clear rows and set off chain reactions.",
    tags: ["Puzzle", "Chains"],
    play: ["solo", "online"],
    accent: "yellow",
    icon: "🟪",
    status: "live",
    scoreLabel: "Best score",
    detailLabel: "Lines",
    boards: [{ level: 1, label: "Endless" }],
    tutorial: [
      {
        icon: "🟪",
        title: "Fill whole rows",
        text: "Move and turn the falling pieces so they fill rows from side to side. A full row clears. Pieces have 3, 4 or 5 cells.",
      },
      {
        icon: "⛓️",
        title: "Chain reactions",
        text: "Each piece keeps its cells together. When a row clears, pieces left hanging fall as one, and if they fill another row that clears too: double points, then triple.",
      },
      {
        icon: "🎮",
        title: "Controls",
        text: "Arrows or A/D move, Up or X turns, Z turns back, Down drops faster, Space drops at once and C holds a piece for later. On a phone: drag, tap, flick down, swipe up.",
      },
      {
        icon: "🏆",
        title: "Keep going",
        text: "Every 10 lines is a new level: faster, and from level 4 the bigger pieces join in. In Versus, clearing 2 or more lines at once sends junk rows to your friend.",
      },
    ],
  },
  Play: lazy(() => import("./Play")),
};

export default blockDrop;
