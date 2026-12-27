import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

// The site's security headers live in ../vercel.json. These checks keep the
// Content-Security-Policy strict and the page compatible with it.
const root = resolve(__dirname, "../../..");
const vercel = JSON.parse(readFileSync(resolve(root, "vercel.json"), "utf8"));
const headers: { key: string; value: string }[] = vercel.services.frontend.headers[0].headers;
const header = (k: string) => headers.find((h) => h.key === k)?.value ?? "";
const csp = header("Content-Security-Policy");
const directive = (name: string) =>
  csp
    .split(";")
    .map((d) => d.trim())
    .find((d) => d.startsWith(name + " ")) ?? "";

describe("security headers", () => {
  it("only runs the site's own scripts", () => {
    // Only compiling WebAssembly is allowed on top (Sling Squad's physics),
    // never eval of JavaScript.
    expect(directive("script-src")).toBe("script-src 'self' 'wasm-unsafe-eval'");
    expect(csp).not.toMatch(/'unsafe-eval'/);
    expect(directive("object-src")).toBe("object-src 'none'");
    expect(directive("frame-ancestors")).toBe("frame-ancestors 'none'");
  });

  it("index.html has no inline scripts (the CSP would block them)", () => {
    const html = readFileSync(resolve(root, "frontend/index.html"), "utf8");
    const scripts = html.match(/<script\b[^>]*>/g) ?? [];
    expect(scripts.length).toBeGreaterThan(0);
    for (const tag of scripts) expect(tag).toMatch(/\bsrc="/);
  });

  it("sends the other protective headers", () => {
    expect(header("X-Content-Type-Options")).toBe("nosniff");
    expect(header("X-Frame-Options")).toBe("DENY");
    expect(header("Referrer-Policy")).not.toBe("");
    // The Tic-Tac-Toe photo face uses the camera.
    expect(header("Permissions-Policy")).toContain("camera=(self)");
  });
});
