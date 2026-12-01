/**
 * One Echo Rally game against a friend. The host's browser runs the match at
 * 60 ticks a second and sends a snapshot about 30 times a second; the guest
 * draws those, moves its own paddle at once, and runs the court forward a
 * few ticks between snapshots so the ball moves smoothly. When the link
 * drops, the host stops the clock until it comes back. At the end both
 * browsers report the score to the room.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import PingCanvas from "../../mascot/PingCanvas";
import type { Pose } from "../../mascot/sprite";
import { Bursts } from "../../platform/burst";
import { keyLabel, keysFor } from "../../platform/keymap";
import { useGuardWhile } from "../../platform/leaveGuard";
import { playSfx } from "../../platform/sound";
import { useSettings, vibrate } from "../../store/settings";
import { clamp, Game, NO_INPUT, padH, rules, type Control, type GameEvent, type Power } from "./engine";
import { GAME_ID, RallyControl, actionForKey, courtY } from "./input";
import { findBall, findCourt, findPaddle, findPower } from "./items";
import type { LinkStatus, RallyLink } from "./link";
import { applySnap, gameFromSnap, readGuestMsg, readHostMsg, readSnap, snapOf, SNAP_EVERY, type Run } from "./net";
import { PhonePads, PowerKit, useFitCanvas } from "./parts";
import { drawFrame, RING_MS, type Look, type Ring } from "./render";
import type { RoundLook } from "./Round";

const TICK_MS = 1000 / 60;
const MAX_FRAME_MS = 250;
const MAX_TICKS_PER_FRAME = 6;
const COUNT_MS = 3000;
/** Guest: run ahead of the last snapshot by at most this many ticks. */
const MAX_AHEAD = 4;
/** Host: pause when the guest has said nothing for this long (it sends every 100 ms in play, every second otherwise). */
const GUEST_QUIET_MS = 2500;
/** How long each side waits for a dropped link before the room may end it. */
export const RETURN_SECS = 30;
/** No link after this long: say it may be the network. */
const SLOW_LINK_MS = 20_000;
/** The other player's paddle: a plain bar in the court's net colour. */
const RIVAL_PADDLE = {
  style: "solid",
  color: "#C9CED8",
  edge: "#C9CED8",
} as const;

const SAVE_PREFIX = "zerosignal_rally_room_";

/** Host: keep the match on this device, so reopening the page carries on. */
function saveMatch(code: string, key: string, g: Game) {
  try {
    localStorage.setItem(SAVE_PREFIX + code, JSON.stringify({ key, snap: snapOf(g) }));
  } catch {
    /* storage may be full or blocked */
  }
}

function loadMatch(code: string, key: string): Game | null {
  try {
    const v = JSON.parse(localStorage.getItem(SAVE_PREFIX + code) ?? "null") as { key?: unknown; snap?: unknown } | null;
    if (!v || v.key !== key) return null;
    const snap = readSnap(v.snap);
    return snap ? gameFromSnap(snap) : null;
  } catch {
    return null;
  }
}

export function forgetMatch(code: string) {
  try {
    localStorage.removeItem(SAVE_PREFIX + code);
  } catch {
    /* ignore */
  }
}

interface Props {
  code: string;
  host: boolean;
  /** This game: `gameKey(game_no, seed)`. */
  matchKey: string;
  seed: number;
  target: number;
  /** [host's, guest's]; empty in Classic. */
  kits: [Power[], Power[]];
  /** [host's name, guest's name]. */
  names: [string, string];
  link: RallyLink | null;
  linkStatus: LinkStatus;
  /** Where messages from the other browser go while this court is up. */
  listen: (fn: ((data: string) => void) | null) => void;
  look: RoundLook;
  buttons: boolean;
  /** Final score [host, guest], reported once. */
  onOver: (score: [number, number]) => void;
}

export default function OnlineCourt({ code, host, matchKey, seed, target, kits, names, link, linkStatus, listen, look, buttons, onOver }: Props) {
  const me = host ? 0 : 1;
  const them = 1 - me;
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const [, setFrame] = useState(0);
  const game = useRef<Game>(null as unknown as Game);
  if (game.current === null) game.current = (host && loadMatch(code, matchKey)) || new Game(seed, target, kits);
  const control = useRef(new RallyControl(me));
  const prevPads = useRef<[number, number]>([game.current.pads[0].y, game.current.pads[1].y]);
  const prevBalls = useRef<{ x: number; y: number }[]>([]);
  const rings = useRef<Ring[]>([]);
  const bursts = useRef(new Bursts());
  const acc = useRef(0);
  const [run, setRun] = useState<Run>("wait");
  const runRef = useRef<Run>("wait");
  const countEnd = useRef(0);
  const [countLeft, setCountLeft] = useState(0);
  const [call, setCall] = useState<{ text: string; pose: Pose | null }>({
    text: `First to ${target}`,
    pose: null,
  });
  const callTimer = useRef(0);
  const reported = useRef(false);
  const onOverRef = useRef(onOver);
  onOverRef.current = onOver;
  const statusRef = useRef(linkStatus);
  statusRef.current = linkStatus;
  // Host: what the guest sent. Guest: what it wants and when it last heard.
  const guestHi = useRef<string | null>(null);
  const guestY = useRef<number | null>(null);
  const guestK = useRef(-1);
  const guestFires = useRef<number[]>([]);
  /** Host: when the guest was last heard from (a closed tab can take a while to drop the link). */
  const guestAt = useRef(0);
  const evBuf = useRef<GameEvent[]>([]);
  const lastSnapSent = useRef(0);
  const lastSnapTick = useRef(-1);
  const lastSnapAt = useRef(0);
  const ahead = useRef(0);
  const myTarget = useRef(rules.height / 2);
  const ownY = useRef(game.current.pads[me].y);
  const sentK = useRef(0);
  const lastSentY = useRef<number | null>(null);
  const lastHi = useRef(0);
  const linkSince = useRef(performance.now());
  const [slowLink, setSlowLink] = useState(false);
  const [lostAt, setLostAt] = useState<number | null>(null);
  const [lostLeft, setLostLeft] = useState(RETURN_SECS);

  const light = useSettings((s) => s.lightGraphics || s.reducedMotion);
  const keys = useSettings((s) => s.keys);
  useGuardWhile(GAME_ID, run === "play" || run === "count");

  const art = useRef<Look>({
    paddles: me === 0 ? [findPaddle(look.paddle).art, RIVAL_PADDLE] : [RIVAL_PADDLE, findPaddle(look.paddle).art],
    ball: findBall(look.ball).art,
    court: findCourt(look.court).art,
    light,
  });
  art.current.light = light;

  const setRunState = useCallback((r: Run) => {
    if (runRef.current === r) return;
    runRef.current = r;
    setRun(r);
  }, []);

  const referee = useCallback((text: string, pose: Pose | null, ms = 1600) => {
    setCall({ text, pose });
    window.clearTimeout(callTimer.current);
    callTimer.current = window.setTimeout(() => setCall((c) => ({ ...c, pose: null })), ms);
  }, []);
  useEffect(() => () => window.clearTimeout(callTimer.current), []);

  const rival = names[them];

  /** Sounds, rings and calls for what happened, from this screen's side. */
  const react = useCallback(
    (events: GameEvent[]) => {
      const g = game.current;
      const px = wrapRef.current?.clientWidth ?? 640;
      const s = px / rules.width;
      const fx = !art.current.light;
      const court = art.current.court;
      for (const e of events) {
        switch (e.type) {
          case "serve":
            playSfx("click");
            break;
          case "hit":
            playSfx("batPong");
            if (fx)
              rings.current.push({
                x: e.x,
                y: e.y,
                born: performance.now(),
                color: court.accent,
              });
            break;
          case "wall":
            playSfx("tick");
            break;
          case "shield":
            playSfx("clang");
            if (fx) bursts.current.spawn((e.side === 0 ? 0 : rules.width) * s, e.y * s, court.accent, { count: 10, speed: 120, life: 400 });
            referee(e.side === me ? "Your shield held" : `${rival}'s shield held`, "echo");
            break;
          case "fire":
            playSfx("powerup");
            referee(e.side === me ? findPower(e.power).name : `${rival} used ${findPower(e.power).name}`, "ping", 1200);
            break;
          case "point": {
            const mine = e.side === me;
            playSfx(mine ? "chime" : "drop");
            if (!mine) vibrate(30);
            const [a, b] = [g.s.score[me], g.s.score[them]];
            const mp = g.over === null && (a === g.target - 1 || b === g.target - 1) ? ", match point" : "";
            referee(mine ? `Point to you. ${a}–${b}${mp}` : `Point to ${rival}. ${a}–${b}${mp}`, mine ? "flap" : "look");
            break;
          }
          case "over":
            break;
        }
      }
    },
    [me, them, rival, referee],
  );

  const report = useCallback(() => {
    if (reported.current) return;
    reported.current = true;
    const [a, b] = game.current.s.score;
    onOverRef.current([a, b]);
  }, []);

  // Messages from the other browser.
  useEffect(() => {
    listen((data) => {
      const g = game.current;
      if (host) {
        const m = readGuestMsg(data);
        if (!m) return;
        guestAt.current = performance.now();
        if (m.t === "hi") guestHi.current = m.key;
        else if (m.t === "in") {
          if (m.k > guestK.current) {
            guestK.current = m.k;
            guestY.current = m.y;
          }
        } else if (m.t === "fire" && m.key === matchKey && !guestFires.current.includes(m.slot)) guestFires.current.push(m.slot);
        return;
      }
      const m = readHostMsg(data);
      // The host's court just opened: tell it we're here (anything sent before was missed).
      if (m?.t === "hi") {
        link?.send(JSON.stringify({ t: "hi", key: matchKey }));
        return;
      }
      if (!m || m.key !== matchKey) return;
      lastSnapAt.current = performance.now();
      // A late snapshot from play is skipped; between plays (the host may have
      // reopened its page and picked up from its last save) any is taken.
      if (m.run === "play" && m.snap.tick < lastSnapTick.current) return;
      const fresh = m.snap.tick > lastSnapTick.current;
      lastSnapTick.current = m.snap.tick;
      prevPads.current = [g.pads[0].y, g.pads[1].y];
      prevBalls.current = g.balls.map((b) => ({ x: b.x, y: b.y }));
      applySnap(g, m.snap);
      g.pads[me].y = ownY.current;
      g.pads[me].target = myTarget.current;
      ahead.current = 0;
      acc.current = 0;
      if (fresh) react(m.ev);
      setCountLeft(m.wait);
      setRunState(m.run);
      if (m.run === "over") report();
    });
    return () => listen(null);
  }, [listen, host, link, matchKey, me, react, report, setRunState]);

  // Say hello when the link opens (and again for each new game).
  useEffect(() => {
    if (linkStatus === "open") link?.send(JSON.stringify({ t: "hi", key: matchKey }));
  }, [link, linkStatus, matchKey]);

  // Link lost: count down the time the other player has to come back.
  const lostAtRef = useRef<number | null>(null);
  lostAtRef.current = lostAt;
  useEffect(() => {
    if (linkStatus === "open") {
      setLostAt(null);
      setSlowLink(false);
      return;
    }
    if (linkStatus === "lost") setLostAt((t) => t ?? performance.now());
    const id = window.setInterval(() => {
      const now = performance.now();
      if (linkStatus === "connecting" && now - linkSince.current > SLOW_LINK_MS) setSlowLink(true);
      setLostLeft((left) => {
        const at = lostAtRef.current;
        return at === null ? left : Math.max(0, RETURN_SECS - Math.floor((now - at) / 1000));
      });
    }, 500);
    return () => window.clearInterval(id);
  }, [linkStatus]);

  useFitCanvas(wrapRef, canvasRef);

  useEffect(() => {
    wrapRef.current?.scrollIntoView({ block: "center", behavior: "smooth" });
  }, []);

  // Dev builds only: lets automated browser checks read the court and play.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const w = window as unknown as { __rally?: unknown };
    w.__rally = {
      game: game.current,
      control: control.current,
      online: { host, run: () => runRef.current, link: () => statusRef.current, hi: () => guestHi.current, key: matchKey, snapAt: () => lastSnapAt.current, acc: () => acc.current },
    };
    return () => {
      delete w.__rally;
    };
  }, [host]);

  // The loop.
  useEffect(() => {
    let raf = 0;
    let last = performance.now();
    const send = (msg: unknown, sure = false) => link?.send(JSON.stringify(msg), !sure);

    const hostFrame = (now: number, dt: number) => {
      const g = game.current;
      const open = statusRef.current === "open";
      if (g.over !== null) {
        if (runRef.current !== "over") {
          setRunState("over");
          forgetMatch(code);
          report();
        }
      } else if (!open || guestHi.current !== matchKey || now - guestAt.current > GUEST_QUIET_MS) {
        setRunState("wait");
      } else if (runRef.current === "wait") {
        countEnd.current = now + COUNT_MS;
        setRunState("count");
      } else if (runRef.current === "count" && now >= countEnd.current) {
        acc.current = 0;
        setRunState("play");
      }
      if (runRef.current === "count") setCountLeft(Math.max(0, countEnd.current - now));

      if (runRef.current === "play") {
        acc.current += dt;
        let steps = 0;
        while (g.over === null && steps < MAX_TICKS_PER_FRAME && acc.current >= TICK_MS) {
          acc.current -= TICK_MS;
          prevPads.current = [g.pads[0].y, g.pads[1].y];
          prevBalls.current = g.balls.map((b) => ({ x: b.x, y: b.y }));
          const mine = control.current.next(g);
          const y = guestY.current;
          const theirs: Control = {
            target: y !== null && y !== g.pads[1].target ? y : null,
            fire: null,
          };
          while (guestFires.current.length > 0 && theirs.fire === null) {
            const slot = guestFires.current.shift()!;
            if (g.canFire(1, slot)) theirs.fire = slot;
          }
          g.step([mine, theirs]);
          react(g.events);
          evBuf.current.push(...g.events);
          steps++;
          if (g.tick % SNAP_EVERY === 0) {
            send(
              {
                t: "st",
                key: matchKey,
                run: g.over === null ? "play" : "over",
                wait: 0,
                snap: snapOf(g),
                ev: evBuf.current,
              },
              g.over !== null,
            );
            evBuf.current = [];
            lastSnapSent.current = now;
          }
          if (g.tick % 60 === 0) saveMatch(code, matchKey, g);
        }
        if (g.over !== null) {
          setRunState("over");
          forgetMatch(code);
          report();
        }
      }
      // Between plays (countdown, waiting, done): a snapshot now and then.
      if (runRef.current !== "play" && open && now - lastSnapSent.current > 120) {
        const over = runRef.current === "over";
        send(
          {
            t: "st",
            key: matchKey,
            run: runRef.current,
            wait: Math.round(countEnd.current - now),
            snap: snapOf(g),
            ev: evBuf.current,
          },
          over,
        );
        evBuf.current = [];
        lastSnapSent.current = now + (over ? 400 : 0);
      }
    };

    const guestFrame = (now: number, dt: number) => {
      const g = game.current;
      const open = statusRef.current === "open";
      // No news for a while, or the host is still waiting for us: say hello again.
      if (open && (now - lastSnapAt.current > 1000 || runRef.current !== "play") && now - lastHi.current > 1000) {
        send({ t: "hi", key: matchKey }, true);
        lastHi.current = now;
      }
      if (runRef.current === "play" && open && g.over === null && now - lastSnapAt.current < 500) {
        acc.current += dt;
        let steps = 0;
        while (steps < MAX_TICKS_PER_FRAME && acc.current >= TICK_MS && ahead.current < MAX_AHEAD && g.over === null) {
          acc.current -= TICK_MS;
          prevPads.current = [g.pads[0].y, g.pads[1].y];
          prevBalls.current = g.balls.map((b) => ({ x: b.x, y: b.y }));
          const pad = g.pads[me];
          pad.target = myTarget.current;
          const ctl = control.current.next(g);
          if (ctl.target !== null) myTarget.current = ctl.target;
          if (ctl.fire !== null) send({ t: "fire", key: matchKey, slot: ctl.fire }, true);
          // Your own paddle moves at once, whatever the snapshots say.
          if (pad.freeze === 0) ownY.current += clamp(myTarget.current - ownY.current, -rules.pad_speed, rules.pad_speed);
          const h = padH(pad);
          ownY.current = clamp(ownY.current, h / 2, rules.height - h / 2);
          g.step([NO_INPUT, { target: null, fire: null }]);
          g.pads[me].y = ownY.current;
          ahead.current++;
          steps++;
          if (myTarget.current !== lastSentY.current || g.tick % 6 === 0) {
            sentK.current++;
            send({ t: "in", y: myTarget.current, k: sentK.current });
            lastSentY.current = myTarget.current;
          }
        }
        if (ahead.current >= MAX_AHEAD) acc.current = Math.min(acc.current, TICK_MS);
        // A point scored only in the guess is undone by the next snapshot.
        if (g.over !== null) g.over = null;
      }
    };

    const loop = () => {
      const now = performance.now();
      const dt = Math.min(now - last, MAX_FRAME_MS);
      last = now;
      if (host) hostFrame(now, dt);
      else guestFrame(now, dt);
      if (runRef.current === "play") setFrame((f) => (f + 1) % 1_000_000);
      bursts.current.step(dt);
      rings.current = rings.current.filter((r) => now - r.born < RING_MS);
      const cv = canvasRef.current;
      const ctx = cv?.getContext("2d");
      if (cv && ctx) {
        const dpr = cv.width / Math.max(1, cv.clientWidth);
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        drawFrame(
          ctx,
          cv.clientWidth,
          {
            game: game.current,
            prevPads: prevPads.current,
            prevBalls: prevBalls.current,
            alpha: runRef.current === "play" ? Math.min(1, acc.current / TICK_MS) : 1,
            rings: rings.current,
            time: now,
            bursts: bursts.current,
            me,
          },
          art.current,
        );
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  }, [host, me, code, link, matchKey, react, report, setRunState]);

  const playing = run === "play" && linkStatus === "open";

  // Keyboard: up, down and powers (no pause online: the clock is shared).
  useEffect(() => {
    const onDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const a = actionForKey(e.code, useSettings.getState().keys);
      if (a === null || a === "pause") return;
      e.preventDefault();
      if (!playing) return;
      if (a === "up") control.current.up = true;
      else if (a === "down") control.current.down = true;
      else if (!e.repeat) control.current.fire(a === "power1" ? 0 : a === "power2" ? 1 : 2);
    };
    const onUp = (e: KeyboardEvent) => {
      const a = actionForKey(e.code, useSettings.getState().keys);
      if (a === "up") control.current.up = false;
      else if (a === "down") control.current.down = false;
    };
    const onBlur = () => control.current.reset();
    window.addEventListener("keydown", onDown);
    window.addEventListener("keyup", onUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onDown);
      window.removeEventListener("keyup", onUp);
      window.removeEventListener("blur", onBlur);
    };
  }, [playing]);

  const pointAt = (clientY: number) => {
    const el = wrapRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    control.current.point(courtY((clientY - r.top) / Math.max(1, r.height)));
  };

  const g = game.current;
  const mine = g.pads[me];
  const theirs = g.pads[them];
  const chaos = mine.kit.length > 0;
  const upKey = keyLabel(keysFor(GAME_ID, "up", keys)[0] ?? "ArrowUp");
  const downKey = keyLabel(keysFor(GAME_ID, "down", keys)[0] ?? "ArrowDown");
  const powerKeys = (["power1", "power2", "power3"] as const).map((a, i) => keyLabel(keysFor(GAME_ID, a, keys)[0] ?? `Digit${i + 1}`));

  let overlay: React.ReactNode = null;
  if (run !== "over") {
    if (linkStatus === "lost") {
      overlay = (
        <div className="wam-paused rally-linknote">
          <strong>Link lost. Reconnecting…</strong>
          <small>
            {lostLeft > 0
              ? `The game is paused. ${host ? "Your friend has" : "You have"} ${lostLeft} s to come back before the room can end the match.`
              : "Still trying. If your friend closed the game, the room ends the match in a moment."}
          </small>
        </div>
      );
    } else if (linkStatus === "connecting") {
      overlay = (
        <div className="wam-paused rally-linknote">
          <strong>Linking up with {rival}…</strong>
          <small>
            {slowLink
              ? "This is taking long. Some networks (school, office, some mobile data) block direct links between devices. Still trying; another Wi-Fi or network may work."
              : "Your browsers connect to each other directly for a smooth game."}
          </small>
        </div>
      );
    } else if (run === "wait") {
      overlay = (
        <div className="wam-paused rally-linknote">
          <strong>{g.tick > 0 ? `Waiting for ${rival}…` : "Linked. Getting ready…"}</strong>
        </div>
      );
    } else if (run === "count") {
      overlay = (
        <span key={Math.ceil(countLeft / 1000)} className="wam-count">
          {Math.max(1, Math.ceil(countLeft / 1000))}
        </span>
      );
    }
  }

  const [hostName, guestName] = names;
  return (
    <div className="rally-round">
      <div className="rally-hud panel" aria-live="off">
        <div className="rally-side">
          <small>{host ? "You" : hostName}</small>
          <strong>{g.s.score[0]}</strong>
        </div>
        <div className="rally-ref">
          <PingCanvas pose={call.pose} scale={1} still={light} className="rally-ref-ping" />
          <span className="rally-call" role="status" aria-live="polite">
            {call.text}
          </span>
        </div>
        <div className="rally-side right">
          <small>{host ? guestName : "You"}</small>
          <strong>{g.s.score[1]}</strong>
        </div>
      </div>

      <div
        ref={wrapRef}
        className="rally-board"
        onPointerDown={(e) => {
          if (!playing) return;
          if (e.pointerType !== "mouse") e.currentTarget.setPointerCapture(e.pointerId);
          pointAt(e.clientY);
        }}
        onPointerMove={(e) => {
          if (!playing) return;
          if (e.pointerType === "mouse" || e.buttons > 0 || e.currentTarget.hasPointerCapture(e.pointerId)) pointAt(e.clientY);
        }}
        onContextMenu={(e) => e.preventDefault()}
        role="img"
        aria-label={`Echo Rally court. ${hostName} ${g.s.score[0]}, ${guestName} ${g.s.score[1]}, first to ${g.target}. You play on the ${me === 0 ? "left" : "right"}.`}
      >
        <canvas ref={canvasRef} />
        {run === "over" && (
          <div className={`wam-overlay rally-ko ${g.s.winner === me ? "won" : "lost"}`} role="status">
            <strong>{g.s.winner === me ? "You win the game" : g.s.winner === them ? `${rival} wins the game` : "Time's up"}</strong>
          </div>
        )}
        {overlay && (
          <div className="wam-overlay" aria-live="polite">
            {overlay}
          </div>
        )}
      </div>

      {chaos && (
        <PowerKit
          me={mine}
          them={theirs}
          playing={playing}
          buttons={buttons}
          powerKeys={powerKeys}
          rival={rival}
          onFire={(slot) => control.current.fire(slot)}
        />
      )}
      {buttons && <PhonePads control={control.current} playing={playing} />}
      <p className="wam-hint rally-turn">Turn your phone sideways for a bigger court.</p>
      <p className="wam-hint rally-help">
        You play on the {me === 0 ? "left" : "right"}.{" "}
        {buttons ? "Drag on the court or hold the arrows." : `Move the mouse or drag on the court, or use ${upKey} ${downKey}.`}
        {chaos && !buttons ? ` ${powerKeys.join(" ")} fire your powers.` : ""}
      </p>
    </div>
  );
}
