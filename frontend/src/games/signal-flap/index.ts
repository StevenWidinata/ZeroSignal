import { lazy } from "react";
import type { GameModule } from "../../platform/types";

const signalFlap: GameModule = {
  meta: {
    id: "signal-flap",
    title: "Signal Flap",
    tagline: "One button. Fly the drone through the tower gaps as far as you can.",
    tags: ["Reflex", "One button"],
    play: ["solo"],
    accent: "yellow",
    icon: "📡",
    status: "live",
    scoreLabel: "Best score",
    detailLabel: "Gaps",
    boards: [{ level: 1, label: "Endless" }],
    tutorial: [
      {
        icon: "📡",
        title: "Flap to fly",
        text: "Click or tap the board, or press Space, to flap. The drone hovers until your first flap, so start when you're ready.",
      },
      {
        icon: "🗼",
        title: "Through the gaps",
        text: "Fly through the gap in each antenna tower. Touching a tower, the ground or the top of the sky ends the run.",
      },
      {
        icon: "📶",
        title: "Grab signal bars",
        text: "Every gap and every signal bar is 1 point. The gaps get narrower and faster as you go, and some start to slide.",
      },
      {
        icon: "🏆",
        title: "A new course every run",
        text: "Every run has its own course. Fly as far as you can and beat your best. The server replays every run.",
      },
    ],
  },
  Play: lazy(() => import("./Play")),
};

export default signalFlap;
