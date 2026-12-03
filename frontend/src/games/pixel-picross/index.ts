import { lazy } from "react";
import type { GameModule } from "../../platform/types";

const pixelPicross: GameModule = {
  meta: {
    id: "pixel-picross",
    title: "Pixel Picross",
    tagline: "Solve the number clues to paint a hidden pixel picture.",
    tags: ["Logic", "Pictures"],
    play: ["solo", "online"],
    accent: "blue",
    icon: "🖼️",
    status: "live",
    scoreLabel: "Best score",
    boards: [
      { level: 1, label: "10×10" },
      { level: 2, label: "15×15" },
      { level: 3, label: "20×20" },
    ],
    tutorial: [
      {
        icon: "🔢",
        title: "Read the clues",
        text: "The numbers beside a row are the runs of painted squares in it, in order: 3 1 means three in a row, a gap, then one.",
      },
      {
        icon: "🖌️",
        title: "Paint and cross",
        text: "Fill the squares you're sure of and put an X where nothing goes. Drag to do a whole line. A finished line crosses its empty squares for you.",
      },
      {
        icon: "⏱️",
        title: "Mistakes cost time",
        text: "A wrong fill shows at once, turns into an X and adds 30 seconds. Fewer mistakes earn more stars in the campaign.",
      },
      {
        icon: "🖼️",
        title: "Fill the gallery",
        text: "Solve 7 pictures in a pack to open the next one. Random boards go on 10×10, 15×15 and 20×20 leaderboards: faster scores more.",
      },
    ],
  },
  Play: lazy(() => import("./Play")),
};

export default pixelPicross;
