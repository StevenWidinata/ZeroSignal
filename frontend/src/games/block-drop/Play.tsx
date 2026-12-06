import { useCallback, useEffect, useRef, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { blockDrop } from "../../api/client";
import type { BlockCollection, BlockFinish, BlockItemKind, BlockStart } from "../../api/types";
import GameHeader from "../../components/GameHeader";
import OnlineLobby from "../../online/OnlineLobby";
import { playSfx } from "../../platform/sound";
import { useWallet } from "../../store/wallet";
import { Game, WIDTH } from "./engine";
import { LISTS, PALETTE, findBlock, findBoard, findEffect, isItem, type Item } from "./items";
import { DEFAULT_PREFS, loadPrefs, savePrefs, type Prefs } from "./prefs";
import { EDGE, drawBackground, drawCell, drawClear } from "./render";
import Results from "./Results";
import Round, { type RoundLook } from "./Round";
import Versus from "./Versus";
import "./block.css";

type Tab = "endless" | "versus";

type Screen =
  | { kind: "setup" }
  | { kind: "round"; run: BlockStart; game: Game; look: RoundLook }
  | { kind: "submitting" }
  | { kind: "results"; result: BlockFinish };

const KINDS: { kind: BlockItemKind; legend: string }[] = [
  { kind: "block", legend: "Block style" },
  { kind: "board", legend: "Board" },
  { kind: "effect", legend: "Line-clear effect" },
];

const listOf = (c: BlockCollection | null, kind: BlockItemKind) => (kind === "block" ? c?.blocks : kind === "board" ? c?.boards : c?.effects);

/** A small canvas preview drawn with the game's own renderer. */
function Swatch({ kind, id }: { kind: BlockItemKind; id: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const cv = ref.current;
    const ctx = cv?.getContext("2d");
    if (!cv || !ctx) return;
    const w = 48;
    const h = 32;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    cv.width = w * dpr;
    cv.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    if (kind === "board") {
      drawBackground(ctx, w, h, findBoard(id).art);
      return;
    }
    ctx.fillStyle = "#151b28";
    ctx.fillRect(0, 0, w, h);
    const s = 10;
    if (kind === "block") {
      const style = findBlock(id).art.style;
      const cells: [number, number, number][] = [
        [1, 1, 3],
        [2, 1, 3],
        [3, 1, 3],
        [3, 0, 3],
        [0, 2, 8],
        [1, 2, 8],
      ];
      const at = (x: number, y: number) => cells.find(([cx, cy]) => cx === x && cy === y)?.[2] ?? -1;
      for (const [cx, cy, k] of cells) {
        const edges =
          (at(cx, cy - 1) !== k ? EDGE.top : 0) |
          (at(cx + 1, cy) !== k ? EDGE.right : 0) |
          (at(cx, cy + 1) !== k ? EDGE.bottom : 0) |
          (at(cx - 1, cy) !== k ? EDGE.left : 0);
        drawCell(ctx, 4 + cx * s, 1 + cy * s, s, PALETTE[k], style, false, edges);
      }
      return;
    }
    // Effect: a row of 8 px cells clearing, caught a third of the way in
    // (drawn on a 96 px wide board; the swatch shows its left half).
    const cell = 8;
    for (let x = 0; x < WIDTH; x++) drawCell(ctx, x * cell, 2 * cell, cell, PALETTE[x % PALETTE.length], "flat", false);
    drawClear(ctx, WIDTH * cell, { rows: [2], start: 0, ms: 1000, link: 1 }, 320, {
      block: { style: "flat" },
      board: findBoard("midnight").art,
      effect: findEffect(id).art,
      light: false,
    });
  }, [kind, id]);
  return <canvas ref={ref} className="bd-swatch" aria-hidden="true" />;
}

function Picker({
  legend,
  kind,
  value,
  collection,
  busy,
  onPick,
  onBuy,
}: {
  legend: string;
  kind: BlockItemKind;
  value: string;
  collection: BlockCollection | null;
  busy: boolean;
  onPick: (id: string) => void;
  onBuy: (id: string) => void;
}) {
  const items = LISTS[kind] as Item<unknown>[];
  const owned = (id: string) => listOf(collection, kind)?.find((i) => i.id === id)?.owned ?? items.find((i) => i.id === id)?.price === null;
  return (
    <fieldset className="wam-items">
      <legend>{legend}</legend>
      {items.map((it) => {
        const mine = owned(it.id);
        return (
          <button
            key={it.id}
            type="button"
            className={`wam-item${value === it.id ? " selected" : ""}${mine ? "" : " locked"}`}
            aria-pressed={value === it.id}
            disabled={busy}
            title={mine ? it.name : `${it.name}: buy for ${it.price} coins`}
            onClick={() => (mine ? onPick(it.id) : onBuy(it.id))}
          >
            <span className="wam-item-art">
              <Swatch kind={kind} id={it.id} />
            </span>
            <small>{it.name}</small>
            {!mine && <small className="wam-price">{it.price} coins</small>}
          </button>
        );
      })}
    </fieldset>
  );
}

/** A little stack for the intro: three pieces with seams, one about to fall. */
function IntroStack() {
  const cells: [number, number, number][] = [
    [0, 4, 0],
    [1, 4, 0],
    [2, 4, 0],
    [3, 4, 2],
    [4, 4, 2],
    [4, 3, 2],
    [4, 2, 2],
    [1, 2, 7],
    [1, 3, 7],
    [2, 3, 7],
    [0, 3, 7],
  ];
  return (
    <svg className="bd-intro-art" viewBox="0 0 5 5" aria-hidden="true">
      {cells.map(([x, y, k]) => (
        <rect key={`${x},${y}`} x={x + 0.05} y={y + 0.05} width={0.9} height={0.9} fill={PALETTE[k]} stroke="rgba(0, 0, 0, 0.5)" strokeWidth={0.1} />
      ))}
    </svg>
  );
}

function initialPrefs(): Prefs {
  return loadPrefs(isItem);
}

export default function Play() {
  const [params, setParams] = useSearchParams();
  const roomParam = params.get("room");
  const [room, setRoom] = useState<string | null>(roomParam ? roomParam.toUpperCase() : null);
  const [tab, setTab] = useState<Tab>(roomParam ? "versus" : "endless");
  const [screen, setScreen] = useState<Screen>({ kind: "setup" });
  const [prefs, setPrefs] = useState<Prefs>(initialPrefs);
  const [error, setError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [collection, setCollection] = useState<BlockCollection | null>(null);
  const [buying, setBuying] = useState(false);
  const [confirmBuy, setConfirmBuy] = useState<{ kind: BlockItemKind; id: string } | null>(null);
  /** Your Endless best as far as this visit knows (from the last result). */
  const [best, setBest] = useState(0);

  useEffect(() => {
    blockDrop
      .collection()
      .then(setCollection)
      .catch(() => setCollection(null));
  }, []);

  function update(patch: Partial<Prefs>) {
    setPrefs((p) => {
      const next = { ...p, ...patch };
      savePrefs(next);
      return next;
    });
  }

  async function buy(kind: BlockItemKind, id: string) {
    setBuying(true);
    setError(null);
    try {
      const c = await blockDrop.buy(kind, id);
      setCollection(c);
      playSfx("reward");
      void useWallet.getState().refresh();
      update({ [kind]: id });
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not buy that");
    } finally {
      setBuying(false);
      setConfirmBuy(null);
    }
  }

  /** The looks you picked, falling back to the free ones if a saved choice isn't owned (any more). */
  function worn(): RoundLook {
    const own = (kind: BlockItemKind, id: string) => {
      const list = listOf(collection, kind);
      return !list || list.some((i) => i.id === id && i.owned) ? id : DEFAULT_PREFS[kind];
    };
    return { block: own("block", prefs.block), board: own("board", prefs.board), effect: own("effect", prefs.effect) };
  }

  async function start() {
    const look = worn();
    if (look.block !== prefs.block || look.board !== prefs.board || look.effect !== prefs.effect) update(look);
    setStarting(true);
    setError(null);
    try {
      const run = await blockDrop.start(look);
      playSfx("click");
      setScreen({ kind: "round", run, game: new Game(run.seed), look });
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not start a run");
      setScreen({ kind: "setup" });
    } finally {
      setStarting(false);
    }
  }

  const finish = useCallback(async (runId: string, inputs: [number, number][], quitAt: number | null) => {
    setScreen({ kind: "submitting" });
    try {
      const result = await blockDrop.finish(runId, inputs, quitAt);
      playSfx(result.new_best ? "reward" : "win");
      setScreen({ kind: "results", result });
      setBest((b) => Math.max(b, result.previous_best, result.summary.score));
      useWallet.getState().celebrate(result.rewards);
      if (result.drop) {
        blockDrop
          .collection()
          .then(setCollection)
          .catch(() => undefined);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : "the server could not score this run");
      setScreen({ kind: "setup" });
    }
  }, []);

  const header = (
    <GameHeader
      gameId="block-drop"
      tag={room ? <span className="tag">Online · {room}</span> : screen.kind === "round" ? <span className="tag">Endless</span> : undefined}
    />
  );

  if (room) {
    return (
      <>
        {header}
        <Versus
          code={room}
          look={worn()}
          onExit={() => {
            setParams({}, { replace: true });
            setRoom(null);
          }}
        />
      </>
    );
  }

  if (screen.kind === "round") {
    const { run, game, look } = screen;
    return (
      <>
        {header}
        <Round key={run.run_id} game={game} look={look} best={best} onDone={(inputs, quitAt) => void finish(run.run_id, inputs, quitAt)} />
      </>
    );
  }
  if (screen.kind === "submitting") {
    return (
      <>
        {header}
        <div className="panel notice">
          <div className="loading">The server is replaying your run</div>
        </div>
      </>
    );
  }
  if (screen.kind === "results") {
    return (
      <>
        {header}
        <Results result={screen.result} onAgain={() => void start()} onMenu={() => setScreen({ kind: "setup" })} />
      </>
    );
  }

  return (
    <>
      {header}
      <div className="c4-menu">
        <div className="panel c4-panel bd-menu">
          <div className="bd-intro">
            <IntroStack />
            <p>
              <strong>Block Drop</strong>
              <small>Pieces of 3, 4 and 5 cells fall one at a time. Fill a row from side to side to clear it.</small>
            </p>
          </div>

          <fieldset className="wam-modes">
            <legend>Pick a mode</legend>
            <button type="button" className={`wam-mode${tab === "endless" ? " selected" : ""}`} aria-pressed={tab === "endless"} onClick={() => setTab("endless")}>
              <strong>Endless</strong>
              <small>Clear rows as the pieces speed up. Every 10 lines is a new level, and from level 4 the five-cell pieces join in.</small>
            </button>
            <button type="button" className={`wam-mode${tab === "versus" ? " selected" : ""}`} aria-pressed={tab === "versus"} onClick={() => setTab("versus")}>
              <strong>Versus a friend</strong>
              <small>Online, both on the same pieces. Clear 2 or more lines at once to send junk rows. Whoever tops out first loses.</small>
            </button>
          </fieldset>

          {error && (
            <div className="error" role="alert">
              {error}
            </div>
          )}

          {tab === "endless" && (
            <div className="game-controls">
              <button className="btn-green" onClick={() => void start()} disabled={starting}>
                {starting ? "Starting…" : "▶ Play Endless"}
              </button>
            </div>
          )}
        </div>

        {tab === "versus" && (
          <OnlineLobby
            game="block-drop"
            onEnter={(c) => {
              setParams({ room: c }, { replace: true });
              setRoom(c);
            }}
            extra={
              <p className="wam-hint">
                Junk rows: 2 lines at once send 1, 3 send 2, 4 or more send 4, and every chain link adds 1 more. Each junk row has one gap.
              </p>
            }
          />
        )}

        <div className="panel c4-panel bd-menu">
          <fieldset className="wam-legend bd-legend">
            <legend>How a cascade works</legend>
            <div>
              <span className="bd-legend-art" aria-hidden="true">
                <svg viewBox="0 0 3 3">
                  <rect x={0.05} y={1.05} width={0.9} height={0.9} fill={PALETTE[3]} stroke="rgba(0,0,0,0.55)" strokeWidth={0.1} />
                  <rect x={1.05} y={1.05} width={0.9} height={0.9} fill={PALETTE[3]} stroke="rgba(0,0,0,0.55)" strokeWidth={0.1} />
                  <rect x={1.05} y={0.05} width={0.9} height={0.9} fill={PALETTE[3]} stroke="rgba(0,0,0,0.55)" strokeWidth={0.1} />
                  <rect x={2.05} y={1.05} width={0.9} height={0.9} fill={PALETTE[10]} stroke="rgba(0,0,0,0.55)" strokeWidth={0.1} />
                </svg>
              </span>
              <small>Each piece keeps its cells together. The dark seams show where one piece ends and the next begins.</small>
            </div>
            <div>
              <span className="bd-legend-art" aria-hidden="true">
                <svg viewBox="0 0 3 3">
                  <rect x={0.05} y={2.05} width={2.9} height={0.9} fill="#ffffff" opacity={0.85} />
                  <rect x={1.05} y={0.05} width={0.9} height={0.9} fill={PALETTE[7]} stroke="rgba(0,0,0,0.55)" strokeWidth={0.1} />
                  <path d="M1.5 1.15 V1.85 M1.25 1.6 L1.5 1.9 L1.75 1.6" stroke="currentColor" strokeWidth={0.12} fill="none" />
                </svg>
              </span>
              <small>When a row clears, every piece left hanging falls as one. If that fills another row, it clears too: a chain, worth double, triple and more.</small>
            </div>
          </fieldset>

          {KINDS.map(({ kind, legend }) => (
            <Picker
              key={kind}
              legend={legend}
              kind={kind}
              value={prefs[kind]}
              collection={collection}
              busy={buying}
              onPick={(id) => update({ [kind]: id })}
              onBuy={(id) => setConfirmBuy({ kind, id })}
            />
          ))}
          {confirmBuy && (
            <div className="panel wam-confirm" role="alertdialog" aria-label="Confirm purchase">
              {(() => {
                const it = (LISTS[confirmBuy.kind] as Item<unknown>[]).find((i) => i.id === confirmBuy.id)!;
                return (
                  <>
                    <span>
                      Buy <strong>{it.name}</strong> for <strong>{it.price} coins</strong>?
                    </span>
                    <div className="game-controls">
                      <button className="btn-green btn-sm" disabled={buying} onClick={() => void buy(confirmBuy.kind, confirmBuy.id)}>
                        {buying ? "Buying…" : "Buy"}
                      </button>
                      <button className="btn-ghost btn-sm" onClick={() => setConfirmBuy(null)}>
                        Cancel
                      </button>
                    </div>
                  </>
                );
              })()}
            </div>
          )}
          <p className="wam-hint">Locked looks can be bought with coins, or drop by luck after a run of 20,000 points or more.</p>
        </div>
      </div>
    </>
  );
}
