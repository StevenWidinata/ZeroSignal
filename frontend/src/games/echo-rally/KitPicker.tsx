import { useState } from "react";
import type { RallyCollection } from "../../api/types";
import { rules, type Power } from "./engine";
import { POWER_ITEMS, findPower, owns } from "./items";
import { toggleKit } from "./modes";
import PowerIcon from "./PowerIcon";

/** Pick the 3 powers you bring into a Chaos match. */
export default function KitPicker({
  kit,
  collection,
  coins,
  busy,
  onKit,
  onBuy,
}: {
  kit: Power[];
  collection: RallyCollection | null;
  coins: number;
  busy: boolean;
  onKit: (kit: Power[]) => void;
  onBuy: (id: Power) => void;
}) {
  const [focus, setFocus] = useState<Power>(kit[0] ?? "grow");
  const detail = findPower(focus);
  const have = (p: Power) => owns(collection, "power", p);
  return (
    <fieldset className="rally-kitpick">
      <legend>
        Your powers{" "}
        <small>
          ({kit.length} of {rules.kit_size})
        </small>
      </legend>
      <div className="rally-kitgrid">
        {POWER_ITEMS.map((p) => {
          const mine = have(p.id);
          const on = kit.includes(p.id);
          return (
            <button
              key={p.id}
              type="button"
              className={`rally-kittile${on ? " selected" : ""}${mine ? "" : " locked"}`}
              aria-pressed={on}
              onClick={() => {
                setFocus(p.id);
                if (mine) onKit(toggleKit(kit, p.id));
              }}
            >
              <PowerIcon power={p.id} />
              <strong>{p.name}</strong>
              <small>{on ? `Slot ${kit.indexOf(p.id) + 1}` : mine ? (p.price === null ? "Free" : "Owned") : `${p.price} coins`}</small>
            </button>
          );
        })}
      </div>
      <p className="rally-kitdetail" aria-live="polite">
        <strong>{detail.name}.</strong> {detail.text}
        {!have(detail.id) && detail.price !== null && (
          <button className="btn-green btn-sm" onClick={() => onBuy(detail.id)} disabled={busy || coins < detail.price}>
            Buy for {detail.price.toLocaleString()} coins
          </button>
        )}
      </p>
    </fieldset>
  );
}
