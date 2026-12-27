import { useCallback, useRef, useState } from "react";

/**
 * Re-render a real-time round's screen only when what it shows changed.
 * The canvas is drawn by the game loop every frame; the React parts (score,
 * lives, timers) don't need a render 60 times a second. Call the returned
 * function from the loop with a string of everything the screen shows.
 */
export function useHudRefresh(): (key: string) => void {
  const [, setFrame] = useState(0);
  const last = useRef<string | null>(null);
  return useCallback((key: string) => {
    if (key === last.current) return;
    last.current = key;
    setFrame((f) => (f + 1) % 1_000_000);
  }, []);
}
