import { defineConfig, searchForWorkspaceRoot } from "vite";
import react from "@vitejs/plugin-react";
import { readFileSync } from "node:fs";

// The security headers live in ../vercel.json (what production sends);
// `vite preview` sends the same ones so they can be tested locally.
const vercel = JSON.parse(readFileSync(new URL("../vercel.json", import.meta.url), "utf8"));
const siteHeaders: Record<string, string> = Object.fromEntries(
  (vercel.services.frontend.headers[0].headers as { key: string; value: string }[]).map((h) => [h.key, h.value]),
);

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    fs: {
      // The character catalog lives in ../shared so the backend reads the
      // exact same file.
      allow: [searchForWorkspaceRoot(process.cwd()), "../shared"],
    },
  },
  // `vite preview` serves the production build: same headers as the live
  // site, and /api passed to a local backend (PREVIEW_API overrides where).
  preview: { headers: siteHeaders, proxy: { "/api": process.env.PREVIEW_API ?? "http://127.0.0.1:8080" } },
});
