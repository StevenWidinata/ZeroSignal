import { describe, expect, it } from "vitest";
import { guestShouldAnswer, hostShouldAccept, hostShouldReoffer, signalKey } from "./link";

describe("link setup", () => {
  it("the host takes only the answer to its current offer", () => {
    expect(hostShouldAccept({ gen: 3, kind: "answer", sdp: "v=0" }, 3)).toBe(true);
    expect(hostShouldAccept({ gen: 2, kind: "answer", sdp: "v=0" }, 3)).toBe(false);
    expect(hostShouldAccept({ gen: 3, kind: "restart", n: 1 }, 3)).toBe(false);
    expect(hostShouldAccept(null, 3)).toBe(false);
  });

  it("the host offers again once per restart, unless the guest already saw a newer offer", () => {
    const ask = { gen: 3, kind: "restart" as const, n: 42 };
    expect(hostShouldReoffer(ask, 3, "")).toBe(true);
    expect(hostShouldReoffer(ask, 3, signalKey(ask))).toBe(false);
    expect(hostShouldReoffer(ask, 4, "")).toBe(false);
    expect(hostShouldReoffer({ ...ask, n: 43 }, 3, signalKey(ask))).toBe(true);
  });

  it("the guest answers each new offer once, and none from before its page opened", () => {
    const offer = { gen: 5, kind: "offer" as const, sdp: "v=0" };
    expect(guestShouldAnswer(offer, 4, 0)).toBe(true);
    expect(guestShouldAnswer(offer, 5, 0)).toBe(false);
    expect(guestShouldAnswer(offer, 0, 6)).toBe(false);
    expect(guestShouldAnswer({ ...offer, gen: 6 }, 0, 6)).toBe(true);
    expect(guestShouldAnswer({ gen: 6, kind: "offer" }, 0, 0)).toBe(false);
  });
});
