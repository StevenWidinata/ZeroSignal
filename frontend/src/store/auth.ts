import { create } from "zustand";
import { api, getToken, setToken } from "../api/client";
import type { AuthResponse, MergeSummary, User } from "../api/types";

interface AuthState {
  user: User | null;
  loading: boolean;
  initialized: boolean;
  /** The last try at starting a guest session failed. */
  guestFailed: boolean;
  /** One-time message after register/login (e.g. "your guest progress was kept"). */
  notice: string | null;
  init: () => Promise<void>;
  /** Make sure someone is signed in, starting a guest session if needed. */
  ensureGuest: () => Promise<User | null>;
  login: (username: string, password: string) => Promise<void>;
  register: (username: string, email: string, password: string) => Promise<void>;
  logout: () => void;
  clearNotice: () => void;
  /** After a rename: new token (it carries the name) and user. */
  renamed: (token: string, user: User) => void;
  /** After requesting deletion: sign out and say when it happens. */
  deleted: (deleteAt: string) => void;
}

/** True for a real (registered) account. */
export function isMember(user: User | null): boolean {
  return !!user && !user.is_guest;
}

const fmt = (n: number) => n.toLocaleString();

/** Notice shown after logging in from a guest session. */
export function mergeNotice(m: MergeSummary): string {
  const parts: string[] = [];
  if (m.scores) parts.push(`${fmt(m.scores)} score${m.scores === 1 ? "" : "s"}`);
  if (m.coins) parts.push(`${fmt(m.coins)} coins`);
  if (m.tokens) parts.push(`${m.tokens} token${m.tokens === 1 ? "" : "s"}`);
  if (m.xp) parts.push(`${fmt(m.xp)} XP`);
  if (m.items) parts.push(`${m.items} item${m.items === 1 ? "" : "s"}`);
  if (parts.length === 0) return "Welcome back! Your guest session had nothing to move.";
  const capped = m.coins_capped > 0 ? ` (${fmt(m.coins_capped)} coins didn't fit under today's 1,000-coin limit)` : "";
  return `Your guest progress moved to this account: ${parts.join(", ")}${capped}.`;
}

let guestPromise: Promise<User | null> | null = null;

/** The last signed-in user, shown at once on the next visit while the
 * server confirms the session (so the header doesn't jump). Display only:
 * the server still checks the token on every request. */
const HINT_KEY = "zs_user";

function readHint(): User | null {
  try {
    if (!getToken()) return null;
    const u = JSON.parse(localStorage.getItem(HINT_KEY) ?? "null") as Partial<User> | null;
    if (u && typeof u.id === "string" && typeof u.username === "string" && typeof u.email === "string" && typeof u.is_guest === "boolean")
      return { id: u.id, username: u.username, email: u.email, is_guest: u.is_guest };
  } catch {
    // No storage (tests, private mode): start signed out.
  }
  return null;
}

function writeHint(user: User | null) {
  try {
    if (user) localStorage.setItem(HINT_KEY, JSON.stringify({ id: user.id, username: user.username, email: user.email, is_guest: user.is_guest }));
    else localStorage.removeItem(HINT_KEY);
  } catch {
    // Storage full or blocked: the hint is optional.
  }
}

/** Same person, same details (keeps the old object so effects don't rerun). */
export function sameUser(a: User | null, b: User): boolean {
  return !!a && a.id === b.id && a.username === b.username && a.email === b.email && a.is_guest === b.is_guest;
}

export const useAuth = create<AuthState>((set, get) => ({
  user: readHint(),
  loading: false,
  initialized: false,
  guestFailed: false,
  notice: null,

  async init() {
    if (!getToken()) {
      set({ user: null, initialized: true });
      return;
    }
    try {
      const { token, ...me } = await api.me();
      if (token) setToken(token); // guests: keep the session alive
      const user: User = { id: me.id, username: me.username, email: me.email, is_guest: me.is_guest };
      const shown = get().user;
      set({ user: sameUser(shown, user) ? shown : user, initialized: true });
    } catch {
      setToken(null);
      set({ user: null, initialized: true });
    }
  },

  ensureGuest() {
    const current = get().user;
    if (current) return Promise.resolve(current);
    if (!guestPromise) set({ guestFailed: false });
    guestPromise ??= api
      .guest()
      .then((res) => {
        setToken(res.token);
        set({ user: res.user });
        return res.user;
      })
      .catch((e: unknown) => {
        set({ guestFailed: true });
        throw e;
      })
      .finally(() => {
        guestPromise = null;
      });
    return guestPromise;
  },

  async login(username, password) {
    set({ loading: true });
    try {
      const res = await api.login(username, password);
      finish(res);
      const notes = [
        res.deletion_cancelled ? "Welcome back! Your account deletion was cancelled." : null,
        res.merged ? mergeNotice(res.merged) : null,
      ].filter(Boolean);
      set({ notice: notes.length ? notes.join(" ") : null });
    } finally {
      set({ loading: false });
    }
  },

  async register(username, email, password) {
    set({ loading: true });
    try {
      const res = await api.register(username, email, password);
      finish(res);
      set({
        notice: res.kept_guest_progress ? "Account created! Everything you played as a guest is saved to it." : null,
      });
    } finally {
      set({ loading: false });
    }
  },

  logout() {
    setToken(null);
    set({ user: null, notice: null });
  },

  clearNotice() {
    set({ notice: null });
  },

  renamed(token, user) {
    setToken(token);
    set({ user });
  },

  deleted(deleteAt) {
    setToken(null);
    const day = new Date(deleteAt).toLocaleDateString(undefined, { dateStyle: "long" });
    set({
      user: null,
      notice: `Your account will be deleted on ${day}. Changed your mind? Just log in before then to cancel.`,
    });
  },
}));

function finish(res: AuthResponse) {
  setToken(res.token);
  useAuth.setState({ user: res.user });
}

// Remember who's signed in for the next visit (forgotten on sign-out).
useAuth.subscribe((s, prev) => {
  if (s.user !== prev.user) writeHint(s.user);
});
