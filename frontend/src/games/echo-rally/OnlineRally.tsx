/**
 * Echo Rally in an online room: pick powers (Chaos), link the two browsers
 * directly, play each game of the series, and report how it ended. The room
 * screen around it (players, series, rematch, leave) is the shared
 * `OnlineMatch`.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { rooms } from "../../api/client";
import type { RallyCollection, RallyRoomInfo, RoomView } from "../../api/types";
import OnlineMatch from "../../online/OnlineMatch";
import { kitOk, rules, type Power } from "./engine";
import { findPower, owns } from "./items";
import KitPicker from "./KitPicker";
import { RallyLink, type LinkStatus } from "./link";
import { gameKey } from "./net";
import OnlineCourt, { forgetMatch } from "./OnlineCourt";
import type { RoundLook } from "./Round";

type Act = (fn: () => Promise<RoomView>) => Promise<boolean>;

export interface RallyShop {
  collection: RallyCollection | null;
  coins: number;
  busy: boolean;
  onBuy: (id: Power) => void;
}

interface Setup {
  look: RoundLook;
  buttons: boolean;
  /** The kit picked on the setup screen, to start from. */
  kit: Power[];
  shop: RallyShop;
}

const info = (room: RoomView) => room.board.cells as RallyRoomInfo;

export default function OnlineRally({ code, onExit, setup }: { code: string; onExit: () => void; setup: Setup }) {
  return (
    <OnlineMatch
      game="echo-rally"
      code={code}
      onExit={onExit}
      renderBoard={(room, act) => <RallyRoom room={room} act={act} setup={setup} />}
      playStatus={(room) => {
        const i = info(room);
        if (!i.ready) return "Pick your powers";
        return `${i.mode === "chaos" ? "Chaos" : "Classic"} · first to ${i.target}${i.restarts > 0 ? " · replayed: your scores didn't match" : ""}`;
      }}
      footer="your browsers play over a direct link, so each can see the other's network address; a game counts when both report the same score."
    />
  );
}

function RallyRoom({ room, act, setup }: { room: RoomView; act: Act; setup: Setup }) {
  const i = info(room);
  const host = room.you === 1;
  const active = room.status === "playing";
  const [link, setLink] = useState<RallyLink | null>(null);
  const [status, setStatus] = useState<LinkStatus>("connecting");
  const listener = useRef<((data: string) => void) | null>(null);
  const actRef = useRef(act);
  actRef.current = act;
  const latest = useRef(i);
  latest.current = i;

  // One link for the whole series; closed when the room stops playing.
  useEffect(() => {
    if (!active) return;
    const l = new RallyLink(room.you === 1, {
      post: (s) => actRef.current(() => rooms.signal(room.code, s)),
      message: (d) => listener.current?.(d),
      status: setStatus,
    });
    setLink(l);
    setStatus("connecting");
    l.start(latest.current.signal, latest.current.my_signal);
    return () => {
      l.close();
      setLink(null);
    };
  }, [active, room.code, room.you]);

  const signalText = JSON.stringify(i.signal);
  useEffect(() => {
    link?.signal(latest.current.signal);
  }, [link, signalText]);

  const listen = useCallback((fn: ((data: string) => void) | null) => {
    listener.current = fn;
  }, []);

  // Report how the game ended, again every few seconds until the room has it.
  const [report, setReport] = useState<{ key: string; gameNo: number; score: [number, number] } | null>(null);
  const reportIn = i.reports_in[room.you - 1];
  const nowKey = gameKey(room.game_no, i.seed);
  useEffect(() => {
    if (!report || report.key !== nowKey || reportIn || room.game_over || !active) return;
    const send = () => void actRef.current(() => rooms.score(room.code, report.gameNo, report.score));
    send();
    const id = window.setInterval(send, 4000);
    return () => window.clearInterval(id);
  }, [report, nowKey, reportIn, room.game_over, active, room.code]);

  // The series is over: the host's saved match is no longer needed.
  useEffect(() => {
    if (room.status !== "playing") forgetMatch(room.code);
  }, [room.status, room.code]);

  const names: [string, string] = [room.players[0]?.username ?? "Host", room.players[1]?.username ?? "Friend"];
  const rival = names[2 - room.you];

  if (!i.ready) {
    if (!i.kits_in[room.you - 1] && active && !room.game_over) {
      return <RoomKit setup={setup} rivalReady={i.kits_in[2 - room.you]} onReady={(kit) => act(() => rooms.kit(room.code, kit.join(",")))} />;
    }
    return (
      <div className="panel mm-wait">
        <p>Your powers are packed. Waiting for {rival} to pick theirs…</p>
        <p className="wam-hint">You'll see each other's powers when the game starts.</p>
      </div>
    );
  }

  if (room.game_over || !active) {
    const s = i.score;
    if (!s) return null;
    const mine = s[room.you - 1];
    const theirs = s[2 - room.you];
    return (
      <div className="panel rally-online-score" role="status">
        <span>Game {room.game_no}</span>
        <strong>
          You {mine} – {theirs} {rival}
        </strong>
      </div>
    );
  }

  const kits: [Power[], Power[]] = i.kits ? [i.kits[0].split(",") as Power[], i.kits[1].split(",") as Power[]] : [[], []];
  const key = nowKey;
  const waiting = reportIn && !i.reports_in[2 - room.you];
  return (
    <>
      <OnlineCourt
        key={key}
        code={room.code}
        host={host}
        matchKey={key}
        seed={i.seed}
        target={i.target}
        kits={kits}
        names={names}
        link={link}
        linkStatus={status}
        listen={listen}
        look={setup.look}
        buttons={setup.buttons}
        onOver={(score) => setReport({ key, gameNo: room.game_no, score })}
      />
      {waiting && <p className="wam-hint rally-report">Result sent. Waiting for {rival}'s screen to confirm it…</p>}
    </>
  );
}

/** Pick the 3 powers for this game, starting from the setup screen's kit. */
function RoomKit({ setup, rivalReady, onReady }: { setup: Setup; rivalReady: boolean; onReady: (kit: Power[]) => Promise<boolean> }) {
  const { shop } = setup;
  const own = (k: Power[]) => k.filter((p) => owns(shop.collection, "power", p));
  const [kit, setKit] = useState<Power[]>(() => own(setup.kit));
  const [sent, setSent] = useState(false);
  const ok = kitOk(own(kit));
  return (
    <div className="panel rally-roomkit">
      <KitPicker kit={own(kit)} collection={shop.collection} coins={shop.coins} busy={shop.busy} onKit={setKit} onBuy={shop.onBuy} />
      <div className="game-controls">
        <button
          className="btn-green"
          disabled={!ok || sent}
          onClick={() => {
            setSent(true);
            void onReady(own(kit)).then((done) => setSent(done));
          }}
        >
          {ok
            ? `Bring ${own(kit)
                .map((p) => findPower(p).name)
                .join(", ")}`
            : `Pick ${rules.kit_size} powers`}
        </button>
      </div>
      <p className="wam-hint">{rivalReady ? "Your friend is ready." : "Your friend is picking too."} Each power fires once per game.</p>
    </div>
  );
}
