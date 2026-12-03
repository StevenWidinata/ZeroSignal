import { useEffect, useRef, useState } from "react";
import { rooms } from "../../api/client";
import type { PicrossPowerId, PicrossRoomInfo, RoomView } from "../../api/types";
import { currentAction } from "../../platform/keymap";
import { playSfx } from "../../platform/sound";
import OnlineMatch from "../../online/OnlineMatch";
import Board from "./Board";
import type { Looks } from "./items";
import KitPicker, { type PowerShop } from "./KitPicker";
import PowerIcon from "./PowerIcon";
import {
  BATCH_MS,
  MAX_BATCH,
  activeEffects,
  findPower,
  logLine,
  notesKey,
  raceMarks,
  readNotes,
  rowOrder,
  secsLeft,
} from "./race";
import { Mark, parseGrid } from "./rules";
import { clock, moveCursor, touches, type Action, type ControlStyle, type Tool } from "./strokes";

type Act = (fn: () => Promise<RoomView>) => Promise<boolean>;
type RaceInfo = Extract<PicrossRoomInfo, { phase: "race" }>;

interface Shared {
  shop: PowerShop;
  looks: Looks;
  style: ControlStyle;
  onStyle: (s: ControlStyle) => void;
}

/** Messages the server sends when a move arrives a moment too late or early. */
const STALE = /frozen|already over|hasn't started/;

/** Pixel Picross race in an online room: powers first (Chaos), then the race. */
export default function OnlineRace({ code, onExit, ...shared }: { code: string; onExit: () => void } & Shared) {
  return (
    <OnlineMatch
      game="pixel-picross"
      code={code}
      onExit={onExit}
      leaveLabel="Leave race"
      footer="the server checks every square."
      playStatus={(room) => {
        const b = room.board.cells as PicrossRoomInfo;
        if (b.phase === "kits") return "Pick 3 powers. The race starts when you're both ready.";
        return "First to paint the whole picture wins.";
      }}
      renderBoard={(room, act) => <RaceRoom room={room} act={act} {...shared} />}
    />
  );
}

function RaceRoom({ room, act, ...shared }: { room: RoomView; act: Act } & Shared) {
  const info = room.board.cells as PicrossRoomInfo;
  if (info.phase === "race") return <Race key={`${room.code}.${room.game_no}`} room={room} info={info} act={act} {...shared} />;
  const mineIn = info.kits_in[room.you - 1];
  if (!mineIn && room.status === "playing" && !room.game_over)
    return (
      <KitPicker
        shop={shared.shop}
        rivalReady={info.kits_in[2 - room.you]}
        onReady={(kit) => void act(() => rooms.kit(room.code, kit.join(",")))}
      />
    );
  return (
    <div className="panel pp-wait">
      <p>Your powers are packed. Waiting for your friend to pick theirs.</p>
      <p className="pp-note">
        {info.size}×{info.size} board. You'll see each other's powers when the race starts.
      </p>
    </div>
  );
}

function Race({ room, info, act, looks, style, onStyle }: { room: RoomView; info: RaceInfo; act: Act } & Omit<Shared, "shop">) {
  const n = info.size;
  const code = room.code;
  const you = info.you;
  const rival = info.rival;
  const rivalName = room.players[2 - room.you]?.username ?? "Your friend";

  // Server time: the view carries the server's clock when it was made.
  const [offset, setOffset] = useState(() => info.now - Date.now());
  useEffect(() => setOffset(info.now - Date.now()), [info.now]);
  const [tick, setTick] = useState(() => Date.now());
  const over = info.winner !== null || room.game_over;
  useEffect(() => {
    if (over) return;
    const id = window.setInterval(() => setTick(Date.now()), 200);
    return () => window.clearInterval(id);
  }, [over]);
  const now = tick + offset;

  const key = notesKey(code, room.game_no);
  const [notes, setNotes] = useState(() => readNotes(localStorage.getItem(key), n));
  useEffect(() => {
    try {
      localStorage.setItem(key, JSON.stringify([...notes]));
    } catch {
      /* storage blocked */
    }
  }, [key, notes]);

  const [pending, setPending] = useState<Set<number>>(() => new Set());
  const [tool, setTool] = useState<Tool>("fill");
  const [cursor, setCursor] = useState(0);
  const queue = useRef<number[]>([]);
  const inflight = useRef(false);
  const timer = useRef<number | null>(null);

  const started = now >= info.start_at;
  const frozen = now < you.frozen_until;
  const fx = activeEffects(you.effects, now);
  const { marks, pending: pendFlags } = raceMarks(n, you, notes, pending, info.clues);
  const live = useRef(marks);
  live.current = marks;
  const canPaint = started && !over && !frozen;

  // A sound for each wrong fill the server reports.
  const misses = useRef(you.crossed.length);
  useEffect(() => {
    if (you.crossed.length > misses.current) playSfx("lose");
    misses.current = you.crossed.length;
  }, [you.crossed.length]);
  // A sound when the race opens.
  useEffect(() => {
    if (started && !over) playSfx("chime");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [started]);

  /** Send queued fills together; a late answer (frozen, over) just refreshes the room. */
  const send = (move: string) =>
    act(async () => {
      try {
        return await rooms.moveUci(code, move);
      } catch (e) {
        if (e instanceof Error && STALE.test(e.message)) return rooms.get(code);
        throw e;
      }
    });

  function flush() {
    timer.current = null;
    if (inflight.current || !queue.current.length) return;
    const batch = queue.current.splice(0, MAX_BATCH);
    inflight.current = true;
    void send(batch.map((c) => `f${c}`).join(" ")).then((ok) => {
      inflight.current = false;
      setPending((p) => {
        const next = new Set(p);
        batch.forEach((c) => next.delete(c));
        return next;
      });
      if (!ok) queue.current = [];
      if (queue.current.length) schedule();
    });
  }
  function schedule() {
    if (timer.current === null) timer.current = window.setTimeout(flush, BATCH_MS);
  }
  useEffect(() => () => {
    if (timer.current !== null) window.clearTimeout(timer.current);
  }, []);
  // Frozen or over: drop what hasn't gone out yet.
  useEffect(() => {
    if (canPaint) return;
    queue.current = [];
    setPending(new Set());
  }, [canPaint]);

  function onPaint(cells: number[], action: Action) {
    if (!canPaint) return;
    const m = live.current.slice();
    const fills: number[] = [];
    const add: number[] = [];
    const clear: number[] = [];
    for (const c of cells) {
      if (!touches(action, m[c], style)) continue;
      if (action === "fill") {
        fills.push(c);
        m[c] = Mark.Filled;
      } else if (action === "cross") {
        add.push(c);
        m[c] = Mark.Cross;
      } else if (notes.has(c)) {
        clear.push(c);
        m[c] = Mark.Empty;
      }
    }
    live.current = m;
    if (add.length || clear.length || fills.length)
      setNotes((s) => {
        const next = new Set(s);
        add.forEach((c) => next.add(c));
        [...clear, ...fills].forEach((c) => next.delete(c));
        return next;
      });
    if (fills.length) {
      playSfx("tick");
      setPending((p) => new Set([...p, ...fills]));
      queue.current.push(...fills);
      schedule();
    }
  }

  function firePower(id: PicrossPowerId) {
    if (!started || over || you.used.includes(id)) return;
    playSfx("zap");
    void send(`power:${id}`);
  }

  // Keys (Settings → Controls): arrows, fill, X, tool, powers 1-3.
  useEffect(() => {
    if (over) return;
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable)) return;
      if (document.querySelector("dialog[open]")) return;
      const a = currentAction("pixel-picross", e.code);
      if (!a) return;
      e.preventDefault();
      if (a === "up" || a === "down" || a === "left" || a === "right") setCursor((c) => moveCursor(n, c, a));
      else if (a === "fill") {
        const m = live.current[cursor];
        onPaint([cursor], m === Mark.Empty || (style === "cycle" && m === Mark.Cross) ? "fill" : "none");
      }
      else if (a === "cross") onPaint([cursor], live.current[cursor] === Mark.Cross ? "clear" : "cross");
      else if (a === "tool") setTool((x) => (x === "fill" ? "cross" : "fill"));
      else if (a.startsWith("power")) {
        const id = you.kit[Number(a.slice(5)) - 1];
        if (id) firePower(id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // The end: the squares you didn't get show lighter.
  const solution = info.solution ? parseGrid(n, info.solution) : null;
  const ghost = solution ? solution.map((s, i) => s && marks[i] !== Mark.Filled) : null;
  const iWon = info.winner === room.you;
  const endMs = (iWon ? you.done_at : rival.done_at) ?? now;
  const elapsed = started ? (over ? endMs : now) - info.start_at : 0;

  let overlay: React.ReactNode = null;
  if (!started) {
    overlay = (
      <div className="pp-overlay pp-countdown" role="timer" aria-live="assertive">
        <strong>{secsLeft(info.start_at, now)}</strong>
        <span>Get ready</span>
      </div>
    );
  } else if (fx.blackout && !over) {
    overlay = (
      <div className="pp-overlay pp-blackout">
        <span>Blackout · {secsLeft(fx.blackout.until, now)}</span>
      </div>
    );
  } else if (frozen && !over) {
    overlay = (
      <div className="pp-overlay pp-frost">
        <span>Frozen · {secsLeft(you.frozen_until, now)}</span>
      </div>
    );
  }

  const feed = [...info.log].reverse().slice(0, 3);
  const pct = (k: number) => `${Math.round((k / Math.max(1, info.goal)) * 100)}%`;
  const hitBy = (Object.keys(fx) as PicrossPowerId[]).filter((p) => p !== "blackout");

  return (
    <div className="pp-play pp-race">
      <div className="pp-progress" aria-label="Race progress">
        <div className="pp-progress-row">
          <span>You</span>
          <span className="pp-bar">
            <span style={{ width: pct(you.painted.length) }} />
          </span>
          <span className="pp-count">
            {you.painted.length}/{info.goal}
          </span>
        </div>
        <div className="pp-progress-row rival">
          <span>{rivalName}</span>
          <span className="pp-bar">
            <span style={{ width: pct(rival.progress) }} />
          </span>
          <span className="pp-count">
            {rival.progress}/{info.goal}
          </span>
        </div>
      </div>

      <div className="pp-layout">
        <Board
          n={n}
          clues={info.clues}
          marks={marks}
          looks={looks}
          style={style}
          tool={tool}
          cursor={cursor}
          disabled={!canPaint}
          ghost={ghost}
          onPaint={onPaint}
          onCursor={setCursor}
          race={{
            pending: pendFlags,
            lit: over ? [] : you.lit,
            mirror: !!fx.mirror && !over,
            fog: !!fx.fog && !over,
            ink: fx["ink-blot"] && !over ? (fx["ink-blot"].arg?.[0] ?? 0) : null,
            rowOrder: fx["shuffle-clues"] && !over ? rowOrder(n, fx["shuffle-clues"].arg) : null,
            overlay,
          }}
        />

        <aside className="pp-side panel" aria-label="Race controls">
          <div className="pp-clock">
            <strong>{clock(elapsed)}</strong>
            <small>{you.mistakes === 0 ? "No mistakes" : `${you.mistakes} ${you.mistakes === 1 ? "mistake" : "mistakes"}`}</small>
          </div>

          {info.mode === "chaos" && (
            <div className="pp-powers" role="group" aria-label="Your powers">
              {you.kit.map((id, i) => {
                const p = findPower(id);
                const used = you.used.includes(id);
                return (
                  <button
                    key={id}
                    type="button"
                    className={`pp-power${used ? " used" : ""}`}
                    disabled={used || !started || over}
                    onClick={() => firePower(id)}
                    title={p?.text}
                    aria-label={`${p?.name ?? id}${used ? ", used" : ""}. ${p?.text ?? ""}`}
                  >
                    <kbd aria-hidden="true">{i + 1}</kbd>
                    <PowerIcon power={id} />
                    <span>{p?.name ?? id}</span>
                  </button>
                );
              })}
            </div>
          )}

          {(you.shield || hitBy.length > 0) && !over && (
            <ul className="pp-status">
              {you.shield && <li className="good">Shield up</li>}
              {hitBy.map((p) => (
                <li key={p}>
                  {findPower(p)?.name} · {secsLeft(fx[p]!.until, now)} s
                </li>
              ))}
            </ul>
          )}

          {info.mode === "chaos" && (
            <div className="pp-rival-kit">
              <span className="pp-note">{rivalName}'s powers</span>
              <span className="pp-rival-icons">
                {rival.kit.map((id) => (
                  <span key={id} className={rival.used.includes(id) ? "used" : ""} title={`${findPower(id)?.name}${rival.used.includes(id) ? " (used)" : ""}`}>
                    <PowerIcon power={id} size={18} />
                  </span>
                ))}
                {rival.shield && <span className="pp-tag">Shield up</span>}
              </span>
            </div>
          )}

          {feed.length > 0 && (
            <ul className="pp-feed" aria-live="polite">
              {feed.map((e) => (
                <li key={`${e.at}.${e.seat}.${e.power}`}>{logLine(e, room.you, rivalName)}</li>
              ))}
            </ul>
          )}

          {!over && (
            <>
              {style === "toggle" ? (
                <div className="pp-tools" role="radiogroup" aria-label="Tool">
                  <button type="button" role="radio" aria-checked={tool === "fill"} className={`pp-tool${tool === "fill" ? " on" : ""}`} onClick={() => setTool("fill")}>
                    <span className="pp-tool-fill" aria-hidden="true" /> Fill
                  </button>
                  <button type="button" role="radio" aria-checked={tool === "cross"} className={`pp-tool${tool === "cross" ? " on" : ""}`} onClick={() => setTool("cross")}>
                    <span className="pp-tool-x" aria-hidden="true">
                      ×
                    </span>{" "}
                    X
                  </button>
                </div>
              ) : (
                <p className="pp-note">Tap a square once for an X, again to fill it.</p>
              )}
              <label className="pp-style">
                <span>Controls</span>
                <select value={style} onChange={(e) => onStyle(e.target.value as ControlStyle)}>
                  <option value="toggle">Fill / X tools</option>
                  <option value="cycle">Tap: X, then fill</option>
                </select>
              </label>
              <p className="pp-note">A wrong fill freezes you for 5 seconds.</p>
            </>
          )}

          {over && (
            <p className="pp-race-end" role="status">
              {iWon ? `You finished in ${clock(elapsed)}.` : `${rivalName} finished first, in ${clock(elapsed)}. You had ${you.painted.length} of ${info.goal}.`}
            </p>
          )}
        </aside>
      </div>
    </div>
  );
}
