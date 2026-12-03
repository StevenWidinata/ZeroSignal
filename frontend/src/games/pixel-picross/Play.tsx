import { useEffect, useState } from "react";
import { picross } from "../../api/client";
import type { PicrossCampaign, PicrossCollection, PicrossGame, PicrossItemKind } from "../../api/types";
import GameHeader from "../../components/GameHeader";
import { playSfx } from "../../platform/sound";
import { useWallet } from "../../store/wallet";
import Game, { Stars } from "./Game";
import { BOARDS, FILLS, KIND_NAME, MARKS, findBoard, findFill, findMark, owns, useControlStyle, useLooks, wearable, type Item } from "./items";
import MarkGlyph from "./MarkGlyph";
import Picture from "./Picture";
import { PACKS, colorsOf, inPack, picture } from "./pictures";
import "./picross.css";

type Tab = "campaign" | "random";
const SIZES: { size: 10 | 15 | 20; par: string; coins: number; blurb: string }[] = [
  { size: 10, par: "par 3 min", coins: 10, blurb: "A quick one" },
  { size: 15, par: "par 7 min", coins: 25, blurb: "Room to think" },
  { size: 20, par: "par 12 min", coins: 45, blurb: "The long haul. 20% chance of a cosmetic" },
];

function gameTag(g: PicrossGame): string {
  if (g.mode === "random") return `Random ${g.size}×${g.size}`;
  const p = g.picture ? picture(g.picture) : undefined;
  const k = p ? inPack(p.pack).findIndex((x) => x.id === p.id) + 1 : 0;
  return `${PACKS.find((x) => x.id === p?.pack)?.name ?? "Campaign"} · No. ${k}`;
}

/** A tiny preview of a cosmetic. */
function Swatch({ kind, id }: { kind: PicrossItemKind; id: string }) {
  const board = kind === "board" ? findBoard(id).art : findBoard("paper").art;
  const fill = kind === "fill" ? findFill(id).art : findFill("ink").art;
  const mark = kind === "mark" ? findMark(id).art : findMark("cross").art;
  const pattern = [1, 1, 0, 1, 2, 1, 0, 1, 1];
  return (
    <span className={`pp-swatch fill-${fill.style}`} style={{ "--pp-cell": board.cell, "--pp-line": board.line, "--pp-fill": fill.color, "--pp-mark": mark.color, background: board.bg, borderColor: board.bold } as React.CSSProperties} aria-hidden="true">
      {pattern.map((v, i) => (
        <span key={i} className={`pp-cell${v === 1 ? " f" : v === 2 ? " x" : ""}`}>
          {v === 2 && <MarkGlyph style={mark.style} />}
        </span>
      ))}
    </span>
  );
}

export default function Play() {
  const [tab, setTab] = useState<Tab>("campaign");
  const [game, setGame] = useState<PicrossGame | null>(null);
  const [resume, setResume] = useState<PicrossGame | null>(null);
  const [camp, setCamp] = useState<PicrossCampaign | null>(null);
  const [collection, setCollection] = useState<PicrossCollection | null>(null);
  const [looks, setLook] = useLooks();
  const [style, setStyle] = useControlStyle();
  const [starting, setStarting] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loadError, setLoadError] = useState(false);
  const coins = useWallet((s) => s.wallet?.coins ?? 0);
  const refreshWallet = useWallet((s) => s.refresh);

  function loadMenu() {
    setLoadError(false);
    picross.active().then(setResume, () => setResume(null));
    picross.campaign().then(setCamp, () => setLoadError(true));
    picross.collection().then(setCollection, () => setCollection(null));
  }
  useEffect(loadMenu, []);

  const worn = wearable(looks, collection);
  const progress = (id: string) => camp?.pictures.find((p) => p.id === id);

  async function start(req: { mode: "campaign"; picture: string } | { mode: "random"; size: 10 | 15 | 20 }) {
    const key = req.mode === "campaign" ? req.picture : `r${req.size}`;
    setStarting(key);
    setError(null);
    try {
      const g = await picross.create(req);
      playSfx("click");
      setResume(null);
      setGame(g);
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not start a puzzle");
    } finally {
      setStarting(null);
    }
  }

  async function buy(kind: PicrossItemKind, id: string) {
    setBusy(true);
    setError(null);
    try {
      setCollection(await picross.buy(kind, id));
      setLook(kind, id);
      playSfx("reward");
      void refreshWallet();
    } catch (e) {
      setError(e instanceof Error ? e.message : "could not buy that");
    } finally {
      setBusy(false);
    }
  }

  /** After a solve: the next picture you haven't solved in the same pack, or another board of the size. */
  function nextFor(g: PicrossGame): { label: string; go: () => void } | null {
    if (g.mode === "random") return { label: `New ${g.size}×${g.size} board`, go: () => void start({ mode: "random", size: g.size as 10 | 15 | 20 }) };
    const p = g.picture ? picture(g.picture) : undefined;
    if (!p) return null;
    const pics = inPack(p.pack);
    const at = pics.findIndex((x) => x.id === p.id);
    const solvedNow = new Set([...(camp?.pictures.map((x) => x.id) ?? []), p.id]);
    const nextPic = [...pics.slice(at + 1), ...pics.slice(0, at)].find((x) => !solvedNow.has(x.id));
    return nextPic ? { label: "Next picture", go: () => void start({ mode: "campaign", picture: nextPic.id }) } : null;
  }

  const header = <GameHeader gameId="pixel-picross" tag={game ? <span className="tag">{gameTag(game)}</span> : null} />;

  if (game) {
    return (
      <>
        {header}
        <Game
          key={game.id}
          initial={game}
          looks={worn}
          style={style}
          onStyle={setStyle}
          next={nextFor(game)}
          onMenu={() => {
            setGame(null);
            loadMenu();
          }}
        />
      </>
    );
  }

  const shop: { kind: PicrossItemKind; list: Item<unknown>[] }[] = [
    { kind: "board", list: BOARDS },
    { kind: "fill", list: FILLS },
    { kind: "mark", list: MARKS },
  ];

  return (
    <>
      {header}
      <div className="c4-menu pp-menu">
        {resume && (
          <div className="panel c4-resume">
            <span>
              Unfinished puzzle: <strong>{gameTag(resume)}</strong>
            </span>
            <button className="btn-green btn-sm" onClick={() => setGame(resume)}>
              ▶ Resume
            </button>
          </div>
        )}

        <div className="panel c4-panel">
          <fieldset className="wam-modes pp-modes">
            <legend>Pick a mode</legend>
            <button type="button" className={`wam-mode${tab === "campaign" ? " selected" : ""}`} aria-pressed={tab === "campaign"} onClick={() => setTab("campaign")}>
              <strong>Campaign</strong>
              <small>40 pictures in 4 packs, from 5×5 to 20×20</small>
              <small>{camp ? `${camp.solved}/40 solved · ${camp.total_stars} of 120 stars` : "Stars for clean solves"}</small>
            </button>
            <button type="button" className={`wam-mode${tab === "random" ? " selected" : ""}`} aria-pressed={tab === "random"} onClick={() => setTab("random")}>
              <strong>Random boards</strong>
              <small>A new puzzle every time, timed</small>
              <small>Leaderboards for 10×10, 15×15 and 20×20</small>
            </button>
          </fieldset>
          <p className="wam-hint">
            The numbers beside each row and above each column are the runs of painted squares in that line, in order. Every puzzle has one
            answer and never needs a guess. A wrong fill shows at once, turns into an X and adds 30 s.
          </p>
          {error && (
            <div className="error" role="alert">
              {error}
            </div>
          )}
        </div>

        {tab === "campaign" &&
          (loadError ? (
            <div className="panel pp-pack">
              <p className="error" role="alert">
                Couldn't load your campaign.
              </p>
              <button className="btn-sm" onClick={loadMenu}>
                Try again
              </button>
            </div>
          ) : !camp ? (
            <div className="panel pp-pack" aria-busy="true">
              <p className="wam-hint">Loading your gallery…</p>
            </div>
          ) : (
            camp.packs.map((pack, pi) => {
              const pics = inPack(pack.id);
              const before = camp.packs[pi - 1];
              return (
                <section key={pack.id} className={`panel pp-pack${pack.open ? "" : " locked"}`} aria-labelledby={`pack-${pack.id}`}>
                  <header className="pp-pack-head">
                    <h3 id={`pack-${pack.id}`}>
                      {pack.name} <small>{pack.size}×{pack.size}</small>
                    </h3>
                    <span className="pp-pack-meta">
                      {pack.solved}/10 solved · {pack.stars} ★
                    </span>
                  </header>
                  {!pack.open && before && (
                    <p className="pp-note">
                      Solve {camp.unlock_after} in {before.name} to open this pack ({before.solved}/{camp.unlock_after})
                    </p>
                  )}
                  <ul className="pp-gallery">
                    {pics.map((p, i) => {
                      const done = progress(p.id);
                      const n = pack.size;
                      return (
                        <li key={p.id}>
                          <button
                            type="button"
                            className={`pp-tile${done ? " solved" : ""}`}
                            disabled={!pack.open || starting !== null}
                            onClick={() => void start({ mode: "campaign", picture: p.id })}
                            aria-label={done ? `${p.name}, ${done.stars} of 3 stars, play again` : `Picture ${i + 1}, not solved yet`}
                          >
                            {done ? <Picture n={n} colors={colorsOf(p)} /> : <span className="pp-blank" style={{ "--n": n } as React.CSSProperties} aria-hidden="true" />}
                            <span className="pp-tile-name">{starting === p.id ? "Starting…" : done ? p.name : `No. ${i + 1}`}</span>
                            {done ? <Stars n={done.stars} /> : <span className="pp-tile-sub">{pack.open ? "Not solved" : "Locked"}</span>}
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                </section>
              );
            })
          ))}

        {tab === "random" && (
          <div className="panel c4-panel">
            <fieldset className="wam-modes pp-sizes">
              <legend>Pick a size</legend>
              {SIZES.map((s) => (
                <button key={s.size} type="button" className="wam-mode" onClick={() => void start({ mode: "random", size: s.size })} disabled={starting !== null}>
                  <strong>{starting === `r${s.size}` ? "Starting…" : `${s.size}×${s.size}`}</strong>
                  <small>
                    {s.par} · {s.coins} coins
                  </small>
                  <small>{s.blurb}</small>
                </button>
              ))}
            </fieldset>
            <p className="wam-hint">Faster solves score more on the size's leaderboard. Each mistake adds 30 s.</p>
          </div>
        )}

        <div className="panel pp-shop">
          <h3>
            Looks <small>· you have 🪙 {coins.toLocaleString()}</small>
          </h3>
          {shop.map(({ kind, list }) => (
            <div key={kind} className="pp-shop-row">
              <h4>{KIND_NAME[kind]}</h4>
              <ul className="pp-looks">
                {list.map((t) => {
                  const have = owns(collection, kind, t.id);
                  const on = worn[kind] === t.id;
                  return (
                    <li key={t.id} className={`pp-look rarity-${t.rarity}${on ? " selected" : ""}`}>
                      <button
                        type="button"
                        className="pp-look-pick"
                        onClick={() => have && setLook(kind, t.id)}
                        disabled={!have}
                        aria-pressed={on}
                        aria-label={`${t.name}${have ? (on ? " (in use)" : "") : " (locked)"}`}
                      >
                        <Swatch kind={kind} id={t.id} />
                        <span>{t.name}</span>
                      </button>
                      {!have &&
                        (collection ? (
                          <button className="btn-green btn-sm" onClick={() => void buy(kind, t.id)} disabled={busy || coins < (t.price ?? 0)}>
                            🪙 {t.price?.toLocaleString()}
                          </button>
                        ) : (
                          <small>🔒 {t.price?.toLocaleString()}</small>
                        ))}
                    </li>
                  );
                })}
              </ul>
            </div>
          ))}
          <p className="hint">Random 20×20 solves can also drop one for free (20% chance).</p>
        </div>
      </div>
    </>
  );
}
