import { useEffect, useRef, useState } from "react";
import { memoryMatch } from "../../api/client";
import type { MemoryBoard, MemoryBotGame } from "../../api/types";
import { VersusBar, ZERO_BOT } from "../../character/Live";
import { SaveScorePrompt } from "../../components/Guest";
import { pingResult } from "../../mascot/bus";
import { playSfx } from "../../platform/sound";
import { useWallet } from "../../store/wallet";
import { botLevelName, stepPause } from "./logic";
import Table from "./Table";

const wait = (ms: number) => new Promise((r) => window.setTimeout(r, ms));

/**
 * A game vs Zero-Bot. The server plays the bot's whole turn at once; its
 * reply lists the board after each action, which this screen shows one by
 * one so you can watch (and remember) the cards it turns.
 */
export default function BotGame({
  initial,
  onExit,
  onRematch,
}: {
  initial: MemoryBotGame;
  onExit: () => void;
  onRematch: (g: MemoryBotGame) => void;
}) {
  const [game, setGame] = useState(initial);
  const [shown, setShown] = useState<MemoryBoard>(initial.board);
  const [shownNo, setShownNo] = useState(0);
  /** Sending a move, or showing Zero-Bot's turn. */
  const [busy, setBusy] = useState(false);
  const [botMoving, setBotMoving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmResign, setConfirmResign] = useState(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const active = game.status === "active";
  const rival = `Zero-Bot · ${botLevelName(game.level)}`;

  function announce(g: MemoryBotGame) {
    if (g.status === "active") return;
    playSfx(g.status === "won" ? "win" : g.status === "drawn" ? "draw" : "lose");
    pingResult(g.status === "won" ? "cheer" : g.status === "drawn" ? "draw" : "sad");
    useWallet.getState().celebrate(g.rewards);
  }

  async function send(action: string) {
    if (!active || busy) return;
    setBusy(true);
    setError(null);
    try {
      const g = await memoryMatch.botMove(game.id, action);
      if (!mounted.current) return;
      // Your own action first, then each of Zero-Bot's, at a readable pace.
      for (let i = 0; i < g.steps.length; i++) {
        setShown(g.steps[i]);
        setShownNo((n) => n + 1);
        if (i > 0) setBotMoving(true);
        if (i < g.steps.length - 1) {
          await wait(stepPause(g.steps[i]));
          if (!mounted.current) return;
        }
      }
      if (g.steps.length === 0) {
        setShown(g.board);
        setShownNo((n) => n + 1);
      }
      setBotMoving(false);
      setGame(g);
      announce(g);
    } catch (e) {
      if (mounted.current) setError(e instanceof Error ? e.message : "move failed");
    } finally {
      if (mounted.current) {
        setBusy(false);
        setBotMoving(false);
      }
    }
  }

  async function run(action: () => Promise<MemoryBotGame>) {
    setBusy(true);
    setError(null);
    try {
      const g = await action();
      if (!mounted.current) return null;
      return g;
    } catch (e) {
      setError(e instanceof Error ? e.message : "something went wrong");
      return null;
    } finally {
      if (mounted.current) setBusy(false);
    }
  }

  async function resign() {
    const g = await run(() => memoryMatch.botResign(game.id));
    if (!g) return;
    setConfirmResign(false);
    setGame(g);
    setShown(g.board);
    announce(g);
  }

  async function rematch() {
    const b = game.board;
    const kit = b.mode === "chaos" ? b.powers?.[0]?.map((p) => p.id) : undefined;
    const g = await run(() => memoryMatch.botStart(game.level, b.mode, b.size, kit));
    if (g) onRematch(g);
  }

  const pairs = shown.pairs ?? [0, 0];
  const myTurn = active && !busy && shown.turn === 0;
  const halfFlipped = shown.cells.some((c) => c > 0);
  const result = game.status === "won" ? "win" : game.status === "drawn" ? "draw" : active ? null : "loss";
  let status: string;
  if (game.status === "won") status = `🏆 You beat Zero-Bot on ${botLevelName(game.level)}, ${pairs[0]} pairs to ${pairs[1]}.`;
  else if (game.status === "lost") status = `Zero-Bot wins this one, ${pairs[1]} pairs to ${pairs[0]}.`;
  else if (game.status === "drawn") status = `🤝 A draw: ${pairs[0]} pairs each.`;
  else if (game.status === "resigned") status = "🏳 You resigned.";
  else if (botMoving || shown.turn === 1) status = "Zero-Bot is turning cards…";
  else status = halfFlipped ? "Now find its match." : "Your turn: turn over two cards.";

  return (
    <div className="c4-play mm-play">
      <VersusBar opponent={ZERO_BOT} opponentName={rival} turn={!active ? null : shown.turn === 1 || botMoving ? "them" : "me"} result={result} />
      <div className="status-bar" role="status" aria-live="polite">
        {status}
      </div>
      <Table
        info={shown}
        me={0}
        rival="Zero-Bot"
        myTurn={myTurn}
        over={!active}
        moveKey={`${game.id}:${shownNo}`}
        resetKey={`${game.id}:${shown.turn}:${active}`}
        onFlip={(pos) => void send(String(pos))}
        onPower={(code) => void send(code)}
      />
      {error && (
        <div className="error" role="alert">
          {error}
        </div>
      )}
      <div className="game-controls">
        {active &&
          (confirmResign ? (
            <span className="g2048-confirm">
              Resign this game? It counts as a loss.
              <button className="btn-danger btn-sm" onClick={() => void resign()} disabled={busy}>
                Yes, resign
              </button>
              <button className="btn-ghost btn-sm" onClick={() => setConfirmResign(false)}>
                Keep playing
              </button>
            </span>
          ) : (
            <button className="btn-ghost" disabled={busy} onClick={() => setConfirmResign(true)}>
              🏳 Resign
            </button>
          ))}
        {!active && (
          <button className="btn-green" disabled={busy} onClick={() => void rematch()}>
            ↻ Play again
          </button>
        )}
        <button className="btn-ghost" onClick={onExit} disabled={busy && active}>
          ← Menu
        </button>
      </div>
      {!active && <SaveScorePrompt />}
      {active && (
        <p className="hint">
          Find a pair and you go again. Zero-Bot only knows the cards it has seen turned over, the same as you.
        </p>
      )}
    </div>
  );
}
