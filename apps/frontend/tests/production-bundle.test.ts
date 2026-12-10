import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const frontendRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const distDir = path.join(frontendRoot, "dist");

function listFilesRecursive(dir: string): string[] {
  if (!fs.existsSync(dir)) return [];
  const entries = fs.readdirSync(dir, { withFileTypes: true });
  const results: string[] = [];
  for (const entry of entries) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...listFilesRecursive(full));
    } else {
      results.push(full);
    }
  }
  return results;
}

describe("Production build integrity & security boundaries", () => {
  it("contains built index.html, brand icons, and zero fixture leakage in dist/", () => {
    expect(fs.existsSync(path.join(distDir, "index.html"))).toBe(true);
    expect(fs.existsSync(path.join(distDir, "favicon.svg"))).toBe(true);
    expect(fs.existsSync(path.join(distDir, "tsukimi-mark.svg"))).toBe(true);
    expect(fs.existsSync(path.join(distDir, "tsukimi-tray-dark.svg"))).toBe(true);
    expect(fs.existsSync(path.join(distDir, "tsukimi-tray-light.svg"))).toBe(true);

    const html = fs.readFileSync(path.join(distDir, "index.html"), "utf8");
    // Strict CSP compliance: no inline <style> blocks
    expect(html).not.toMatch(/<style[\s>]/i);

    const jsFiles = listFilesRecursive(path.join(distDir, "assets")).filter((f) => f.endsWith(".js"));
    expect(jsFiles.length).toBeGreaterThan(0);

    for (const file of jsFiles) {
      const content = fs.readFileSync(file, "utf8");
      expect(content).not.toContain("tsukimi-development-fixture");
      expect(content).not.toContain("Synthetic viewer denial");
    }
  });
});
