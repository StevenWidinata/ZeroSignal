import { useState } from "react";
import type { PicrossCollection, PicrossPowerId } from "../../api/types";
import PowerIcon from "./PowerIcon";
import { KIT_SIZE, POWERS, findPower, ownsPower, toggleKit, usableKit } from "./race";

const SAVED = "zs.picross.kit";

function loadSaved(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(SAVED) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function save(kit: string[]) {
  try {
    localStorage.setItem(SAVED, JSON.stringify(kit));
  } catch {
    /* storage blocked: just don't remember it */
  }
}

export interface PowerShop {
  collection: PicrossCollection | null;
  coins: number;
  busy: boolean;
  onBuy: (id: PicrossPowerId) => void;
}

/** Pick the 3 powers you bring into this Chaos race (your last 3 come pre-picked). */
export default function KitPicker({ shop, rivalReady, onReady }: { shop: PowerShop; rivalReady: boolean; onReady: (kit: PicrossPowerId[]) => void }) {
  const owns = (id: string) => ownsPower(shop.collection, id);
  const [kit, setKit] = useState<PicrossPowerId[]>(() => usableKit(loadSaved(), owns));
  const [focus, setFocus] = useState<PicrossPowerId>(kit[0] ?? "reveal");
  const shown = kit.filter(owns);
  const detail = findPower(focus) ?? POWERS[0];

  return (
    <div className="panel pp-kit">
      <h3>
        Pick {KIT_SIZE} powers for this race <small>{shown.length} of {KIT_SIZE}</small>
      </h3>
      <div className="pp-kit-grid" role="group" aria-label="Powers">
        {POWERS.map((p) => {
          const have = owns(p.id);
          const on = shown.includes(p.id);
          return (
            <button
              key={p.id}
              type="button"
              className={`pp-kit-tile rarity-${p.rarity}${on ? " selected" : ""}${have ? "" : " locked"}`}
              aria-pressed={on}
              onClick={() => {
                setFocus(p.id);
                if (have) setKit((k) => toggleKit(k.filter(owns), p.id));
              }}
            >
              <PowerIcon power={p.id} />
              <strong>{p.name}</strong>
              <small>{on ? `Key ${shown.indexOf(p.id) + 1}` : have ? (p.price === null ? "Free" : "Owned") : `${p.price} coins`}</small>
            </button>
          );
        })}
      </div>
      <p className="pp-kit-detail" aria-live="polite">
        <strong>{detail.name}.</strong> {detail.text}
        {!owns(detail.id) && detail.price !== null && shop.collection && (
          <button className="btn-green btn-sm" onClick={() => shop.onBuy(detail.id)} disabled={shop.busy || shop.coins < detail.price}>
            Buy for {detail.price.toLocaleString()} coins
          </button>
        )}
      </p>
      <div className="pp-kit-foot">
        <button
          className="btn-green"
          disabled={shown.length !== KIT_SIZE || shop.busy}
          onClick={() => {
            save(shown);
            onReady(shown);
          }}
        >
          Ready
        </button>
        <span className="pp-note">{rivalReady ? "Your friend is ready." : "Your friend is picking."} Each power works once this race.</span>
      </div>
    </div>
  );
}

/** All 10 powers: what each does, and buy the ones you don't own yet. */
export function PowerLocker({ shop }: { shop: PowerShop }) {
  return (
    <ul className="pp-locker">
      {POWERS.map((p) => {
        const have = ownsPower(shop.collection, p.id);
        return (
          <li key={p.id} className={`pp-locker-row rarity-${p.rarity}`}>
            <PowerIcon power={p.id} size={22} />
            <span className="pp-locker-text">
              <strong>{p.name}</strong>
              <small>{p.text}</small>
            </span>
            {p.price === null ? (
              <span className="pp-tag">Free</span>
            ) : have ? (
              <span className="pp-tag owned">Owned</span>
            ) : shop.collection ? (
              <button className="btn-green btn-sm" onClick={() => shop.onBuy(p.id)} disabled={shop.busy || shop.coins < p.price}>
                {p.price.toLocaleString()} coins
              </button>
            ) : (
              <small>{p.price.toLocaleString()} coins</small>
            )}
          </li>
        );
      })}
    </ul>
  );
}
