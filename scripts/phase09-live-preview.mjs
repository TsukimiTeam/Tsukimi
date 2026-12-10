/**
 * Starts a real isolated `tsukimi-server.exe` and Vite dev server wired via
 * exact-origin proxy (`TSUKIMI_DEV_SERVER`) for live browser E2E testing.
 * Automatically cleans up its temp directory and child processes on exit.
 */
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const serverBin = path.join(repoRoot, "target/debug", process.platform === "win32" ? "tsukimi-server.exe" : "tsukimi-server");
const frontendDir = path.join(repoRoot, "apps/frontend");
const viteBin = path.join(frontendDir, "node_modules/vite/bin/vite.js");

const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "tsukimi-phase09-browser-"));
const dataDir = path.join(tempRoot, "owner");

const server = spawn(serverBin, ["--data-dir", dataDir, "--host", "127.0.0.1", "--port", "0"], {
  stdio: ["ignore", "pipe", "pipe"],
});

let viteProc = null;

function shutdown() {
  if (viteProc && !viteProc.killed) viteProc.kill();
  if (!server.killed) server.kill("SIGINT");
  setTimeout(() => {
    try {
      fs.rmSync(tempRoot, { recursive: true, force: true });
    } catch {
      // Best-effort temp cleanup
    }
    process.exit(0);
  }, 400);
}

process.on("SIGINT", shutdown);
process.on("SIGTERM", shutdown);

const backendOrigin = await new Promise((resolve, reject) => {
  let out = "";
  const timer = setTimeout(() => reject(new Error(`Backend timeout: ${out}`)), 15000);
  const onChunk = (c) => {
    out += c.toString("utf8");
    const m = /listening=(http:\/\/127\.0\.0\.1:\d+)/.exec(out) ?? /(http:\/\/127\.0\.0\.1:\d+)/.exec(out);
    if (m) {
      clearTimeout(timer);
      resolve(m[1]);
    }
  };
  server.stdout.on("data", onChunk);
  server.stderr.on("data", onChunk);
});

const secretFile = path.join(dataDir, "bootstrap.secret");
for (let i = 0; i < 60 && !fs.existsSync(secretFile); i++) {
  await new Promise((r) => setTimeout(r, 100));
}
const bootstrapToken = fs.readFileSync(secretFile, "utf8").trim();

viteProc = spawn(process.execPath, [viteBin, "--host", "127.0.0.1", "--port", "5179", "--strictPort"], {
  cwd: frontendDir,
  env: { ...process.env, TSUKIMI_DEV_SERVER: backendOrigin },
  stdio: ["ignore", "pipe", "pipe"],
});

await new Promise((resolve, reject) => {
  let out = "";
  const timer = setTimeout(() => reject(new Error(`Vite timeout: ${out}`)), 15000);
  const onChunk = (c) => {
    out += c.toString("utf8");
    if (out.includes("5179")) {
      clearTimeout(timer);
      resolve();
    }
  };
  viteProc.stdout.on("data", onChunk);
  viteProc.stderr.on("data", onChunk);
});

console.log(
  JSON.stringify({
    ready: true,
    frontendUrl: "http://127.0.0.1:5179",
    backendOrigin,
    dataDir,
    bootstrapToken,
  }),
);
