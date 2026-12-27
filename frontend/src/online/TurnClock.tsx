import { useEffect, useMemo, useRef, useState } from "react";
import type { RoomView } from "../api/types";
import { playSfx } from "../platform/sound";

/** Counts down the server's move clock (or the setup clock), red in the
 * last 10 seconds, with one tick when your own time gets short. */
export default function TurnClock({ room }: { room: RoomView }) {
  const ms = room.turn_left_ms;
  const mine = room.clock_for.includes(room.you);
  // The server sends what's left at the moment it answered: count from there.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const endsAt = useMemo(() => (ms == null ? null : Date.now() + ms), [room]);
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (endsAt == null) return;
    setNow(Date.now());
    const id = window.setInterval(() => setNow(Date.now()), 250);
    return () => window.clearInterval(id);
  }, [endsAt]);

  const secs = endsAt == null ? null : Math.ceil(Math.max(0, endsAt - now) / 1000);
  const warned = useRef(false);
  useEffect(() => {
    warned.current = false;
  }, [room.game_no, room.moves.length]);
  useEffect(() => {
    if (mine && secs !== null && secs > 0 && secs <= 10 && !warned.current) {
      warned.current = true;
      playSfx("tick");
    }
  }, [mine, secs]);

  if (secs == null || room.clock_for.length === 0) return null;
  const text = `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
  return (
    <span
      className={`turn-clock${secs <= 10 ? " low" : ""}`}
      role="timer"
      aria-label={`${mine ? "Your" : "Their"} time left: ${text}`}
      title={mine ? "Your time for this move" : "Their time for this move"}
    >
      ⏱ {text}
    </span>
  );
}
