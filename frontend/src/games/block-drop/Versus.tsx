import { useCallback, useEffect, useRef, useState } from "react";
import { rooms } from "../../api/client";
import type { BlockRoomInfo, BlockSideNumbers, RoomView } from "../../api/types";
import OnlineMatch from "../../online/OnlineMatch";
import { useGuardWhile } from "../../platform/leaveGuard";
import { playSfx } from "../../platform/sound";
import { WIDTH } from "./engine";
import { GAME_ID, Gestures } from "./input";
import { VISIBLE, colorOf, drawCell, drawFrame } from "./render";
import ControlsHelp, { HoldBox, NextBox, Pops } from "./Stage";
import { boardPointer, useBoardFx, useBoardKeys, useCanvasFit, type BoardLook } from "./useBoard";
import { BATCH_MS, VersusLink, parseBoard, type LiveInfo } from "./link";

type Act = (fn: () => Promise<RoomView>) => Promise<boolean>;

/** Block Drop versus in an online room: both of you on the same pieces, junk flying both ways. */
export default function Versus({ code, look, onExit }: { code: string; look: BoardLook; onExit: () => void }) {
  return (
    <OnlineMatch
      game="block-drop"
      code={code}
      onExit={onExit}
      leaveLabel="Leave match"
      footer="the server plays both boards along with you."
      playStatus={(room) => {
        const info = room.board.cells as BlockRoomInfo;
        if (info.phase === "countdown") return "Get ready: you both get the same pieces.";
        return "Clear 2 or more lines at once to send junk rows. Top out and you lose.";
      }}
      renderBoard={(room, act) => {
        const info = room.board.cells as BlockRoomInfo;
        if (!info.ready) return <div className="loading">Setting up the boards</div>;
        return <VersusBoard key={`${room.code}.${room.game_no}`} room={room} info={info} act={act} look={look} />;
      }}
    />
  );
}

function VersusBoard({ room, info, act, look }: { room: RoomView; info: LiveInfo; act: Act; look: BoardLook }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const [link] = useState(() => new VersusLink(info));
  const gestures = useRef(new Gestures(24));
  const inflight = useRef(false);
  const [, setFrame] = useState(0);
  const fx = useBoardFx(wrapRef, look);
  const { art, clears, bursts, tickFx, react } = fx;

  const me = room.you;
  const rivalSeat = (3 - me) as 1 | 2;
  const rivalName = room.players[rivalSeat - 1]?.username ?? "Your friend";
  const over = info.phase === "over" || room.game_over || room.status !== "playing";
  const overRef = useRef(over);
  overRef.current = over;
  const g = link.game;

  // Every view from the server sharpens our guess of its clock.
  useEffect(() => {
    link.seen(info);
  }, [link, info]);

  // A sound as the game starts.
  const started = info.phase !== "countdown";
  useEffect(() => {
    if (started && !over) playSfx("chime");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [started]);

  // Junk on its way: a warning sound when more arrives.
  const incoming = link.incomingRows();
  const lastIncoming = useRef(incoming);
  useEffect(() => {
    if (incoming > lastIncoming.current) playSfx("bonk");
    lastIncoming.current = incoming;
  }, [incoming]);

  useCanvasFit(wrapRef, canvasRef, gestures);

  // Bring the boards into view.
  useEffect(() => {
    wrapRef.current?.closest(".bd-vs")?.scrollIntoView({ block: "start", behavior: "smooth" });
  }, []);

  // Dev builds only: lets automated browser checks read the board and press keys.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const w = window as unknown as { __blockDrop?: unknown };
    w.__blockDrop = { game: link.game, control: link.control, link };
    return () => {
      delete w.__blockDrop;
    };
  }, [link]);

  /** Send what we have; a refused batch means: pick the game up from the server's copy. */
  const flush = useCallback(() => {
    if (inflight.current || overRef.current) return;
    link.advance(Date.now(), react);
    const uci = link.take();
    if (uci === null) return;
    inflight.current = true;
    const gameNo = room.game_no;
    void act(async () => {
      try {
        const r = await rooms.moveUci(room.code, uci);
        const c = r.board.cells as BlockRoomInfo;
        if (c.ready && r.game_no === gameNo) link.accepted(c);
        return r;
      } catch (e) {
        const r = await rooms.get(room.code);
        const c = r.board.cells as BlockRoomInfo;
        if (c.ready && c.phase === "playing" && r.game_no === gameNo && !r.game_over) link.adopt(c);
        else if (!(e instanceof Error && /over|resync|ahead|started/.test(e.message))) throw e;
        return r;
      }
    }).finally(() => {
      inflight.current = false;
    });
  }, [link, act, room.code, room.game_no, react]);

  // Batches go out on a timer, which keeps running in a hidden tab (slower),
  // so your board keeps up with the clock there too.
  useEffect(() => {
    if (over) return;
    const id = window.setInterval(flush, BATCH_MS);
    return () => window.clearInterval(id);
  }, [over, flush]);

  // The loop: your board follows the server's clock; draw every frame.
  useEffect(() => {
    let raf = 0;
    let lastReal = performance.now();
    const loop = () => {
      const real = performance.now();
      const realDt = Math.min(real - lastReal, 250);
      lastReal = real;
      if (!overRef.current && link.advance(Date.now(), react) > 0) setFrame((f) => (f + 1) % 1_000_000);
      tickFx(realDt, real);
      const cv = canvasRef.current;
      const ctx = cv?.getContext("2d");
      if (cv && ctx) {
        const dpr = cv.width / Math.max(1, cv.clientWidth);
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        drawFrame(ctx, cv.clientWidth, { game: link.game, clears: clears.current, bursts: bursts.current, now: real }, art.current);
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, [link, react, tickFx, art, bursts, clears]);

  // The countdown, from the server's clock.
  const [, setNow] = useState(0);
  const toStart = link.msToStart();
  useEffect(() => {
    if (toStart <= 0) return;
    const id = window.setTimeout(() => setNow(Date.now()), Math.min(250, toStart));
    return () => window.clearTimeout(id);
  });

  const playing = toStart <= 0 && !over && g.over === null;
  useGuardWhile(GAME_ID, playing);
  useBoardKeys(playing, link.control);
  const pointer = boardPointer(playing, link.control, gestures.current);

  const mine = info.sides[me - 1];
  const theirs = info.sides[rivalSeat - 1];
  const result = info.winner === null ? null : info.winner === me ? "won" : "lost";

  let overlay: React.ReactNode = null;
  if (toStart > 0 && !over) {
    overlay = (
      <div className="wam-overlay bd-count" role="timer" aria-live="assertive">
        <strong>{Math.ceil(toStart / 1000)}</strong>
        <small>Same pieces, same order</small>
      </div>
    );
  } else if (result === "won") {
    overlay = (
      <div className="wam-overlay bd-ko won" role="status">
        <strong>You win</strong>
        <small>{rivalName} topped out</small>
      </div>
    );
  } else if (g.over === "top_out" || result === "lost") {
    overlay = (
      <div className="wam-overlay bd-ko" role="status">
        <strong>Topped out</strong>
      </div>
    );
  }

  return (
    <div className="bd-vs">
      <div className="bd-hud panel" aria-live="off">
        <div className="wam-stat">
          <small>Score</small>
          <strong>{g.s.score.toLocaleString()}</strong>
        </div>
        <div className="wam-stat">
          <small>Lines</small>
          <strong>{g.s.lines}</strong>
        </div>
        <div className="wam-stat">
          <small>Sent</small>
          <strong>{g.s.junk_sent}</strong>
        </div>
        <div className={`wam-stat bd-incoming${incoming > 0 ? " on" : ""}`}>
          <small>Incoming</small>
          <strong>{incoming}</strong>
        </div>
        <div className="wam-stat bd-best">
          <small>Level</small>
          <strong>{g.s.level}</strong>
        </div>
      </div>

      <div className="bd-stage bd-vs-stage">
        <HoldBox game={g} playing={playing} onHold={() => link.control.down("hold")} />

        <div className="bd-vs-main">
          <JunkMeter rows={incoming} />
          <div ref={wrapRef} className="bd-board" {...pointer} role="img" aria-label={`Your board. Score ${g.s.score}, ${g.s.lines} lines, ${g.s.junk_sent} junk rows sent.`}>
            <canvas ref={canvasRef} />
            <Pops pops={fx.pops} />
            {overlay}
          </div>
        </div>

        <NextBox game={g} />

        <RivalPanel name={rivalName} board={info.rival.board} numbers={theirs} />
      </div>

      {over && info.winner !== null && <Summary you={mine} rival={theirs} rivalName={rivalName} />}

      {!over && <ControlsHelp />}
    </div>
  );
}

/** Junk rows on their way to you, as a bar beside your board (one notch per row). */
function JunkMeter({ rows }: { rows: number }) {
  const shown = Math.min(rows, VISIBLE);
  return (
    <div className={`bd-meter${rows > 0 ? " on" : ""}`} role="meter" aria-label="Junk rows coming" aria-valuemin={0} aria-valuemax={VISIBLE} aria-valuenow={shown}>
      <span style={{ height: `${(shown / VISIBLE) * 100}%` }} />
    </div>
  );
}

/** The rival's board, small, as the server last saw it, with their numbers. */
function RivalPanel({ name, board, numbers }: { name: string; board: string; numbers: BlockSideNumbers }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const cv = ref.current;
    const ctx = cv?.getContext("2d");
    if (!cv || !ctx) return;
    const w = cv.clientWidth || 96;
    const s = w / WIDTH;
    const h = s * VISIBLE;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = "#121826";
    ctx.fillRect(0, 0, w, h);
    parseBoard(board).forEach((row, y) =>
      row.forEach((k, x) => {
        if (k !== 0) drawCell(ctx, x * s, y * s, s, colorOf(k), "flat", true);
      }),
    );
  }, [board]);
  return (
    <section className="bd-rival panel" aria-label={`${name}'s board`}>
      <small className="bd-rival-name">{name}</small>
      <div className="bd-rival-board">
        <canvas ref={ref} aria-hidden="true" />
        {numbers.over && <span className="bd-rival-ko">Topped out</span>}
      </div>
      <dl className="bd-rival-stats">
        <div>
          <dt>Score</dt>
          <dd>{numbers.score.toLocaleString()}</dd>
        </div>
        <div>
          <dt>Lines</dt>
          <dd>{numbers.lines}</dd>
        </div>
        <div>
          <dt>Sent</dt>
          <dd>{numbers.sent}</dd>
        </div>
      </dl>
    </section>
  );
}

/** Both players' numbers once a game is over. */
function Summary({ you, rival, rivalName }: { you: BlockSideNumbers; rival: BlockSideNumbers; rivalName: string }) {
  const rows: [string, (n: BlockSideNumbers) => string][] = [
    ["Score", (n) => n.score.toLocaleString()],
    ["Lines", (n) => String(n.lines)],
    ["Junk sent", (n) => String(n.sent)],
    ["Longest chain", (n) => (n.max_chain > 1 ? `×${n.max_chain}` : "none")],
    ["Pieces", (n) => String(n.pieces)],
  ];
  return (
    <table className="bd-summary panel">
      <thead>
        <tr>
          <th scope="col">
            <span className="sr-only">Stat</span>
          </th>
          <th scope="col">You</th>
          <th scope="col">{rivalName}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(([label, f]) => (
          <tr key={label}>
            <th scope="row">{label}</th>
            <td>{f(you)}</td>
            <td>{f(rival)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
