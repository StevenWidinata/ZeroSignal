import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { memoryMatch } from "../../api/client";
import type { MemoryBotGame, MemoryBotLevel, MemoryCollection, MemoryMode, MemorySize } from "../../api/types";
import GameHeader from "../../components/GameHeader";
import OnlineLobby from "../../online/OnlineLobby";
import { playSfx } from "../../platform/sound";
import { useWallet } from "../../store/wallet";
import BotGame from "./BotGame";
import KitPicker from "./KitPicker";
import Locker from "./Locker";
import { BOT_LEVELS, botLevelName, POWERS, SIZES } from "./logic";
import OnlineMemory from "./OnlineMemory";
import "./memory.css";

const MODES: { id: MemoryMode; icon: string; name: string; text: string }[] = [
  { id: "classic", icon: "🃏", name: "Classic", text: "Plain pairs. Pure memory: find a pair and go again." },
  { id: "chaos", icon: "⚡", name: "Chaos", text: "Each side brings 3 power-ups that shuffle, swap, fog and confuse." },
];

type Opponent = "bot" | "online";
type Screen = { kind: "menu" } | { kind: "kit" } | { kind: "bot"; game: MemoryBotGame } | { kind: "online"; code: string };

/** Memory Match: pick a mode and board, then play Zero-Bot or open a room. */
export default function Play() {
  const [params, setParams] = useSearchParams();
  const roomParam = params.get("room");
  const [screen, setScreen] = useState<Screen>(roomParam ? { kind: "online", code: roomParam.toUpperCase() } : { kind: "menu" });
  const [opponent, setOpponent] = useState<Opponent>(roomParam ? "online" : "bot");
  const [mode, setMode] = useState<MemoryMode>("classic");
  const [size, setSize] = useState<MemorySize>("medium");
  const [level, setLevel] = useState<MemoryBotLevel>("easy");
  const [collection, setCollection] = useState<MemoryCollection | null>(null);
  const [resume, setResume] = useState<MemoryBotGame | null>(null);
  const [lockerOpen, setLockerOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const coins = useWallet((s) => s.wallet?.coins ?? 0);
  const refreshWallet = useWallet((s) => s.refresh);

  function refresh() {
    memoryMatch
      .collection()
      .then(setCollection)
      .catch(() => setCollection(null));
    memoryMatch
      .botActive()
      .then(setResume)
      .catch(() => setResume(null));
  }
  useEffect(refresh, []);

  async function buy(id: string) {
    setBusy(true);
    setError(null);
    try {
      setCollection(await memoryMatch.buy(id));
      playSfx("reward");
      void refreshWallet();
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not buy that");
    } finally {
      setBusy(false);
    }
  }

  async function startBot(kit?: string[]) {
    setBusy(true);
    setError(null);
    try {
      const g = await memoryMatch.botStart(level, mode, size, kit);
      playSfx("click");
      setResume(null);
      setScreen({ kind: "bot", game: g });
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not start");
    } finally {
      setBusy(false);
    }
  }

  function back() {
    setScreen({ kind: "menu" });
    refresh();
  }

  const shop = { collection, coins, busy, onBuy: (id: string) => void buy(id) };
  const ownedCount = POWERS.filter((p) => p.price === null || collection?.powers.find((c) => c.id === p.id)?.owned).length;
  const errorBox = error && (
    <div className="error" role="alert">
      {error}
    </div>
  );

  const header = (
    <GameHeader
      gameId="memory-match"
      tag={
        <>
          {screen.kind === "online" && <span className="tag tag-yellow">🌐 Online · {screen.code}</span>}
          {screen.kind === "bot" && <span className="tag tag-blue">vs Zero-Bot · {botLevelName(screen.game.level)}</span>}
        </>
      }
    />
  );

  if (screen.kind === "online")
    return (
      <>
        {header}
        {errorBox}
        <OnlineMemory
          code={screen.code}
          shop={shop}
          onExit={() => {
            setParams({}, { replace: true });
            setScreen({ kind: "menu" });
          }}
        />
      </>
    );
  if (screen.kind === "bot")
    return (
      <>
        {header}
        <BotGame key={screen.game.id} initial={screen.game} onExit={back} onRematch={(g) => setScreen({ kind: "bot", game: g })} />
      </>
    );
  if (screen.kind === "kit")
    return (
      <>
        {header}
        <div className="c4-menu">
          <KitPicker
            collection={collection}
            coins={coins}
            busy={busy}
            rivalNote={`Zero-Bot (${botLevelName(level)}) brings 3 random powers.`}
            readyLabel={busy ? "Starting…" : "▶ Start game"}
            onBuy={(id) => void buy(id)}
            onReady={(kit) => void startBot(kit)}
          />
          {errorBox}
          <div className="game-controls">
            <button className="btn-ghost" onClick={back} disabled={busy}>
              ← Back
            </button>
          </div>
        </div>
      </>
    );

  const sizeRow = (
    <div className="row-label">
      <span id="mm-size">Board</span>
      <div className="segmented" role="radiogroup" aria-labelledby="mm-size">
        {SIZES.map((s) => (
          <button
            key={s.id}
            role="radio"
            aria-checked={size === s.id}
            className={`btn-sm${size === s.id ? "" : " btn-ghost"}`}
            onClick={() => setSize(s.id)}
          >
            {s.label}
          </button>
        ))}
      </div>
    </div>
  );
  const pairsLine = `${mode === "chaos" ? "⚡ Chaos" : "🃏 Classic"} · ${SIZES.find((s) => s.id === size)?.pairs} pairs.`;

  return (
    <>
      {header}
      <div className="c4-menu mm-menu">
        {resume && (
          <div className="panel c4-resume">
            <span>
              Unfinished game vs <strong>Zero-Bot · {botLevelName(resume.level)}</strong> (pairs {resume.board.pairs?.[0] ?? 0}–{resume.board.pairs?.[1] ?? 0})
            </span>
            <button className="btn-green btn-sm" onClick={() => setScreen({ kind: "bot", game: resume })}>
              ▶ Resume
            </button>
          </div>
        )}

        <fieldset className="wam-modes mm-modes">
          <legend>Pick a mode</legend>
          {MODES.map((m) => (
            <button
              key={m.id}
              type="button"
              className={`wam-mode${mode === m.id ? " selected" : ""}`}
              aria-pressed={mode === m.id}
              onClick={() => setMode(m.id)}
            >
              <span className="wam-mode-icon" aria-hidden="true">
                {m.icon}
              </span>
              <strong>{m.name}</strong>
              <small>{m.text}</small>
            </button>
          ))}
        </fieldset>

        <div className="panel c4-panel">
          <div className="segmented c4-modes" role="radiogroup" aria-label="Opponent">
            {(
              [
                ["bot", "🤖 vs Zero-Bot"],
                ["online", "🌐 Online"],
              ] as const
            ).map(([id, label]) => (
              <button key={id} role="radio" aria-checked={opponent === id} className={opponent === id ? "" : "btn-ghost"} onClick={() => setOpponent(id)}>
                {label}
              </button>
            ))}
          </div>

          {opponent === "online" && (
            <OnlineLobby
              game="memory-match"
              options={{ memory_mode: mode, memory_size: size }}
              onEnter={(c) => {
                setParams({ room: c }, { replace: true });
                setScreen({ kind: "online", code: c });
              }}
              extra={
                <>
                  {sizeRow}
                  <p className="wam-hint">{pairsLine} Your friend plays the room's mode and board.</p>
                </>
              }
            />
          )}

          {opponent === "bot" && (
            <>
              <fieldset className="c4-diffs mm-levels">
                <legend>Zero-Bot level</legend>
                {BOT_LEVELS.map((l) => (
                  <button
                    key={l.id}
                    type="button"
                    className={`c4-diff diff-${l.id === "master" ? "impossible" : l.id}${level === l.id ? " selected" : ""}`}
                    aria-pressed={level === l.id}
                    onClick={() => setLevel(l.id)}
                  >
                    <strong>{l.name}</strong>
                    <small>{l.blurb}</small>
                    <small>Win: {l.coins} coins</small>
                  </button>
                ))}
              </fieldset>
              {sizeRow}
              {errorBox}
              <div className="game-controls">
                <button
                  className="btn-green"
                  disabled={busy}
                  onClick={() => {
                    setError(null);
                    if (mode === "chaos") setScreen({ kind: "kit" });
                    else void startBot();
                  }}
                >
                  {busy ? "Starting…" : mode === "chaos" ? "▶ Pick powers" : "▶ Start game"}
                </button>
              </div>
              <p className="hint">
                {pairsLine} You go first; most pairs wins. Wins pay coins and XP and count toward Memory Match quests and achievements.
                {resume ? " Starting a new game resigns your unfinished one." : ""}
              </p>
            </>
          )}
        </div>

        <section className="panel mm-locker-panel">
          <div className="mm-locker-head">
            <span aria-hidden="true">🧰</span>
            <span className="mm-locker-sum">
              <strong>Power locker</strong>
              <small>
                {ownedCount}/{POWERS.length} owned · you have 🪙 {coins.toLocaleString()}
              </small>
            </span>
            <button className="btn-blue btn-sm" onClick={() => setLockerOpen((o) => !o)} aria-expanded={lockerOpen}>
              {lockerOpen ? "Close" : "Open"}
            </button>
          </div>
          {lockerOpen && <Locker collection={collection} coins={coins} busy={busy} onBuy={(id) => void buy(id)} />}
          {opponent === "online" && errorBox}
          <p className="wam-hint">Chaos games: bring 3 different powers, each works once. 5 are free; the other 5 are bought once with coins.</p>
        </section>
      </div>
    </>
  );
}
