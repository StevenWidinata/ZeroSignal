/**
 * The direct link between the two browsers in an Echo Rally room (WebRTC
 * data channels). The room passes the setup messages: the host posts an
 * offer, the guest posts its answer, and a free public STUN server helps
 * each side find its address. There is no relay server, so a few strict
 * networks can't link up at all; the room says so.
 *
 * Each offer has a number (`gen`). When the link drops, the host makes a new
 * offer; a guest that reopens the page asks for one ("restart"). Two
 * channels: "sure" (reliable, in order) for hellos and power fires, "fast"
 * (no resends) for snapshots and paddle moves, where only the newest counts.
 */
import type { RallySignal } from "../../api/types";

export type LinkStatus = "connecting" | "open" | "lost";

const ICE: RTCConfiguration = {
  iceServers: [{ urls: "stun:stun.l.google.com:19302" }],
};
/** Longest wait for the browser to find its addresses before posting. */
const GATHER_MS = 2500;
/** Host: a new offer if nothing linked up in this long. */
const OFFER_RETRY_MS = 15_000;
/** Host: how long a "disconnected" link may recover by itself. */
const RECOVER_MS = 3000;
/** Guest: ask for a fresh offer after this long without one. */
const ASK_AGAIN_MS = 9000;

// ---------------------------------------------------------------------------
// Who answers what (pure, tested)
// ---------------------------------------------------------------------------

/** Host: the guest asks for a fresh offer, and hasn't seen a newer one than ours. */
export function hostShouldReoffer(sig: RallySignal | null, gen: number, handled: string): boolean {
  return sig?.kind === "restart" && sig.gen >= gen && signalKey(sig) !== handled;
}

/** Host: this is the guest's answer to our current offer. */
export function hostShouldAccept(sig: RallySignal | null, gen: number): boolean {
  return sig?.kind === "answer" && sig.gen === gen && typeof sig.sdp === "string";
}

/** Guest: a host offer we haven't answered, and not one from before this page opened. */
export function guestShouldAnswer(sig: RallySignal | null, answered: number, minGen: number): boolean {
  return sig?.kind === "offer" && sig.gen > answered && sig.gen >= minGen && typeof sig.sdp === "string";
}

export const signalKey = (s: RallySignal) => `${s.kind}:${s.gen}:${s.n ?? ""}`;

// ---------------------------------------------------------------------------
// The link
// ---------------------------------------------------------------------------

interface Hooks {
  /** Post a link message through the room. */
  post: (s: RallySignal) => Promise<boolean>;
  message: (data: string) => void;
  status: (s: LinkStatus) => void;
}

async function gathered(pc: RTCPeerConnection): Promise<void> {
  if (pc.iceGatheringState === "complete") return;
  await new Promise<void>((done) => {
    const t = window.setTimeout(done, GATHER_MS);
    pc.addEventListener("icegatheringstatechange", () => {
      if (pc.iceGatheringState === "complete") {
        window.clearTimeout(t);
        done();
      }
    });
  });
}

export class RallyLink {
  status: LinkStatus = "connecting";
  private pc: RTCPeerConnection | null = null;
  private sure: RTCDataChannel | null = null;
  private fast: RTCDataChannel | null = null;
  /** Host: our current offer. Guest: the offer we last answered. */
  private gen = 0;
  /** Guest: only answer offers from this number on. */
  private minGen = 0;
  /** Host: the last restart we acted on. */
  private handled = "";
  private timer = 0;
  private closed = false;
  private started = false;

  constructor(
    readonly host: boolean,
    private hooks: Hooks,
  ) {}

  /** Begin with the room's link messages: theirs and our own last one. */
  start(theirs: RallySignal | null, mine: RallySignal | null): void {
    if (this.started || this.closed) return;
    this.started = true;
    if (this.host) {
      this.gen = mine?.gen ?? 0;
      if (theirs?.kind === "restart") this.handled = signalKey(theirs);
      void this.offer();
    } else if (theirs?.kind === "offer") {
      // That offer may have been answered by an earlier page: ask for a fresh one.
      this.minGen = theirs.gen + 1;
      void this.askAgain(theirs.gen);
    }
  }

  /** The other seat's latest message from the room. */
  signal(theirs: RallySignal | null): void {
    if (!this.started || this.closed || !theirs) return;
    if (this.host) {
      if (hostShouldAccept(theirs, this.gen) && this.pc?.signalingState === "have-local-offer") {
        void this.pc.setRemoteDescription({ type: "answer", sdp: theirs.sdp! }).catch(() => this.renew());
      } else if (hostShouldReoffer(theirs, this.gen, this.handled)) {
        this.handled = signalKey(theirs);
        void this.offer();
      }
    } else if (guestShouldAnswer(theirs, this.gen, this.minGen)) {
      void this.answer(theirs);
    }
  }

  /** Send on the reliable channel (or the fast one). False if not linked. */
  send(data: string, fast = false): boolean {
    const ch = fast ? this.fast : this.sure;
    if (!ch || ch.readyState !== "open") return false;
    // Don't let snapshots pile up behind a slow link.
    if (fast && ch.bufferedAmount > 64_000) return false;
    try {
      ch.send(data);
      return true;
    } catch {
      return false;
    }
  }

  close(): void {
    this.closed = true;
    window.clearTimeout(this.timer);
    this.drop();
  }

  private setStatus(s: LinkStatus): void {
    if (this.status === s) return;
    this.status = s;
    this.hooks.status(s);
  }

  private drop(): void {
    const pc = this.pc;
    this.pc = null;
    this.sure = null;
    this.fast = null;
    if (pc) {
      pc.onconnectionstatechange = null;
      pc.ondatachannel = null;
      try {
        pc.close();
      } catch {
        /* already closed */
      }
    }
  }

  private newPeer(): RTCPeerConnection {
    // The old connection is going away: not linked until the new one opens.
    if (this.status === "open") this.setStatus("lost");
    this.drop();
    const pc = new RTCPeerConnection(ICE);
    this.pc = pc;
    pc.onconnectionstatechange = () => {
      if (pc !== this.pc) return;
      const st = pc.connectionState;
      if (st === "failed") this.lost(0);
      else if (st === "disconnected") this.lost(RECOVER_MS);
      else if (st === "connected" && this.sure?.readyState === "open" && this.fast?.readyState === "open") {
        // Came back by itself.
        window.clearTimeout(this.timer);
        this.setStatus("open");
      }
    };
    return pc;
  }

  private wire(ch: RTCDataChannel, pc: RTCPeerConnection): void {
    const fast = ch.label === "fast";
    if (fast) this.fast = ch;
    else this.sure = ch;
    ch.onmessage = (e) => {
      if (pc === this.pc && typeof e.data === "string") this.hooks.message(e.data);
    };
    ch.onopen = () => {
      if (pc !== this.pc) return;
      if (this.sure?.readyState === "open" && this.fast?.readyState === "open") {
        window.clearTimeout(this.timer);
        this.setStatus("open");
      }
    };
    ch.onclose = () => {
      if (pc === this.pc) this.lost(0);
    };
  }

  /** The link dropped: the host offers again (after `wait`), the guest waits for that. */
  private lost(wait: number): void {
    if (this.closed) return;
    if (this.status === "open") this.setStatus("lost");
    window.clearTimeout(this.timer);
    if (this.host) {
      this.timer = window.setTimeout(() => {
        if (this.pc?.connectionState !== "connected") this.renew();
      }, wait);
    } else {
      const gen = this.gen;
      this.timer = window.setTimeout(() => {
        if (this.gen === gen && this.status !== "open") void this.askAgain(gen);
      }, ASK_AGAIN_MS);
    }
  }

  /** Host: a fresh offer. */
  private renew(): void {
    if (!this.closed && this.host) void this.offer();
  }

  private async offer(): Promise<void> {
    if (this.closed) return;
    this.gen += 1;
    const gen = this.gen;
    const pc = this.newPeer();
    this.wire(pc.createDataChannel("sure", { ordered: true }), pc);
    this.wire(pc.createDataChannel("fast", { ordered: false, maxRetransmits: 0 }), pc);
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      if (pc === this.pc && this.status !== "open") this.renew();
    }, OFFER_RETRY_MS);
    try {
      await pc.setLocalDescription(await pc.createOffer());
      await gathered(pc);
      if (pc !== this.pc || !pc.localDescription) return;
      await this.hooks.post({
        gen,
        kind: "offer",
        sdp: pc.localDescription.sdp,
      });
    } catch {
      /* the retry timer makes another offer */
    }
  }

  private async answer(offer: RallySignal): Promise<void> {
    this.gen = offer.gen;
    const pc = this.newPeer();
    pc.ondatachannel = (e) => this.wire(e.channel, pc);
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      if (pc === this.pc && this.status !== "open") void this.askAgain(offer.gen);
    }, OFFER_RETRY_MS + ASK_AGAIN_MS);
    try {
      await pc.setRemoteDescription({ type: "offer", sdp: offer.sdp! });
      await pc.setLocalDescription(await pc.createAnswer());
      await gathered(pc);
      if (pc !== this.pc || !pc.localDescription) return;
      await this.hooks.post({
        gen: offer.gen,
        kind: "answer",
        sdp: pc.localDescription.sdp,
      });
    } catch {
      if (pc === this.pc) void this.askAgain(offer.gen);
    }
  }

  /** Guest: ask the host for a fresh offer. */
  private async askAgain(seen: number): Promise<void> {
    if (this.closed) return;
    await this.hooks.post({
      gen: seen,
      kind: "restart",
      n: Math.floor(Math.random() * 1e9),
    });
    // Keep asking now and then until a newer offer comes.
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      if (this.status !== "open" && this.gen <= seen) void this.askAgain(seen);
    }, ASK_AGAIN_MS * 2);
  }
}
