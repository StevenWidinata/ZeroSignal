import type { PicrossPowerId } from "../../api/types";

/** One line drawing per race power, on a 24 x 24 grid. */
const PATHS: Record<PicrossPowerId, string> = {
  reveal: "M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6S2 12 2 12zM12 9.5a2.5 2.5 0 100 5 2.5 2.5 0 000-5z",
  "solve-line": "M3 9h18v6H3zM9 9v6M15 9v6M5 12h2M11 12h2M17 12h2",
  freeze: "M12 2v20M3.5 7l17 10M3.5 17l17-10M9 4l3 2 3-2M9 20l3-2 3 2",
  "ink-blot": "M12 3c2 3 6 4.5 6 8.5a6 6 0 01-12 0C6 7.5 10 6 12 3zM19 19.5h.01M5 20h.01M20 15h.01",
  shield: "M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z",
  fog: "M3 8c3-2 6 2 9 0s6-2 9 0M3 13c3-2 6 2 9 0s6-2 9 0M3 18c3-2 6 2 9 0s6-2 9 0",
  mirror: "M12 3v18M9 7l-5 5 5 5M15 7l5 5-5 5",
  eraser: "M4 15l9-9 6 6-7 7H8zM9.5 10.5l6 6M13 21h8",
  "shuffle-clues": "M4 7h3l9 10h4M4 17h3l9-10h4M18 5l2 2-2 2M18 15l2 2-2 2",
  blackout: "M20 14.5A8 8 0 019.5 4a8 8 0 1010.5 10.5z",
};

export default function PowerIcon({ power, size = 20 }: { power: PicrossPowerId; size?: number }) {
  return (
    <svg
      className="pp-power-icon"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[power]} />
    </svg>
  );
}
