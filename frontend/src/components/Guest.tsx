import { Link, useLocation } from "react-router-dom";
import { getToken } from "../api/client";
import { findGame } from "../platform/registry";
import { useAuth } from "../store/auth";

/** A signed-out visitor on a live game page: a guest session is starting
 * (PlayGame asks for one). Lay out the header and banner as a guest's
 * right away, so the page doesn't jump down when it arrives. */
export function useGuestSoon(): boolean {
  const { pathname } = useLocation();
  const user = useAuth((s) => s.user);
  const failed = useAuth((s) => s.guestFailed);
  if (user || failed || getToken()) return false;
  const id = /^\/play\/([^/]+)/.exec(pathname)?.[1];
  const game = id ? findGame(id) : undefined;
  return game?.meta.status === "live" && !!game.Play;
}

/** Slim reminder at the top while playing as a guest. */
export function GuestBanner() {
  const user = useAuth((s) => s.user);
  const soon = useGuestSoon();
  const { pathname } = useLocation();
  if (!(user?.is_guest || soon) || pathname === "/register" || pathname === "/login") return null;
  return (
    <div className="guest-banner" role="note">
      <span>
        👤 <strong>Playing as a guest.</strong> Register to save your scores to the leaderboards. Everything you play now is kept.
      </span>
      <span className="guest-banner-actions">
        <Link to="/register" className="btn btn-green btn-sm">
          Register
        </Link>
        <Link to="/login" className="btn btn-ghost btn-sm">
          Log in
        </Link>
      </span>
    </div>
  );
}

/** One-time message after register/login (guest progress kept or moved). */
export function AuthNotice() {
  const notice = useAuth((s) => s.notice);
  const clear = useAuth((s) => s.clearNotice);
  if (!notice) return null;
  return (
    <div className="guest-notice" role="status">
      <span>✅ {notice}</span>
      <button className="btn-ghost btn-sm" onClick={clear} aria-label="Dismiss">
        ✕
      </button>
    </div>
  );
}

/** Shown instead of an account-only page (shop, wardrobe, quests...) for guests. */
export function GuestGate({ feature }: { feature: string }) {
  const location = useLocation();
  return (
    <div className="panel notice guest-gate">
      <span className="notice-icon" aria-hidden="true">
        🔒
      </span>
      <h2>{feature} needs an account</h2>
      <p>
        You're playing as a guest. Register (free) to use {feature.toLowerCase()}. Everything you've played so far is kept, and your
        scores go on the leaderboards.
      </p>
      <div className="game-controls">
        <Link to="/register" className="btn btn-green">
          Register
        </Link>
        <Link to="/login" state={{ from: location }} className="btn btn-ghost">
          Log in
        </Link>
      </div>
    </div>
  );
}

/** "Register to save this score" on results screens (guests only). */
export function SaveScorePrompt() {
  const user = useAuth((s) => s.user);
  if (!user?.is_guest) return null;
  return (
    <div className="save-score" role="note">
      <span>🏆 This score isn't on the leaderboard yet. Register to save it (and everything else you've played).</span>
      <span className="guest-banner-actions">
        <Link to="/register" className="btn btn-green btn-sm">
          Register to save
        </Link>
        <Link to="/login" className="btn btn-ghost btn-sm">
          Log in
        </Link>
      </span>
    </div>
  );
}
