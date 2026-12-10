import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes, randomUUID, createHmac, timingSafeEqual } from "node:crypto";
import { once } from "node:events";
import fs from "node:fs/promises";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(process.argv[2] || "");
const pinTable = JSON.parse(await fs.readFile(path.join(root, "source-pins.json"), "utf8"));
assert.ok(pinTable.some((entry) => entry.commit === "d94cb7f884b13206649b48701b1a9a5d47a2e2f4"));
assert.ok(pinTable.some((entry) => entry.commit === "de0971381cc168038e740559be28cf354acf6985"));
const work = await fs.mkdtemp(path.join(root, "phase00-"));
const permit = randomBytes(32).toString("hex");
await fs.writeFile(path.join(work, ".tsukimi-probe-permit"), permit, { flag: "wx", mode: 0o600 });
const stdinOnly = process.argv[3] === "--stdin-only";
const modes = stdinOnly ? ["trss:stdin"] : ["trss:bridge", "miao:bridge", "miao:dynamic", "trss:static", "trss:static-fork"];
if (!stdinOnly && process.platform === "win32") modes.push("trss:restart", "trss:exit");
let failures = 0;

for (const mode of modes) {
  const [flavor, requested] = mode.split(":");
  const action = requested === "static-fork" ? "static" : requested;
  const directory = path.join(work, `${flavor}-${requested}`);
  const upstream = path.join(root, flavor);
  await fs.mkdir(directory);
  for (const item of ["lib", "config", "package.json", "CHANGELOG.md"]) {
    await fs.cp(path.join(upstream, item), path.join(directory, item), { recursive: true });
  }
  await fs.mkdir(path.join(directory, "config/config"), { recursive: true });
  await fs.mkdir(path.join(directory, "renderers"));
  await fs.mkdir(path.join(directory, "plugins"));
  if (action === "stdin") {
    await fs.mkdir(path.join(directory, "plugins/adapter"));
    await fs.copyFile(path.join(upstream, "plugins/adapter/stdin.js"), path.join(directory, "plugins/adapter/stdin.js"));
  }
  if (flavor === "miao") {
    const companion = path.join(root, "miao-plugin-objects");
    for (const item of ["components", "config", "models", "tools", "resources", "package.json", "CHANGELOG.md", "guoba.support.js"]) {
      await fs.cp(path.join(companion, item), path.join(directory, "plugins/miao-plugin", item), { recursive: true });
    }
    await fs.cp(path.join(upstream, "plugins/genshin"), path.join(directory, "plugins/genshin"), { recursive: true });
  } else {
    for (const module of ["oicq", "md5", "node-fetch"]) {
      await fs.cp(path.join(upstream, "lib/modules", module), path.join(directory, "node_modules", module), { recursive: true });
    }
  }
  if (action === "static" || action === "dynamic") {
    const pluginRoot = path.join(root, requested === "static-fork" ? "trss-guoba" : "guoba");
    await fs.cp(pluginRoot, path.join(directory, "plugins/guoba-plugin"), { recursive: true });
  }
  await fs.mkdir(path.join(directory, "plugins/tsukimi-phase00-bridge"));
  await fs.copyFile(path.join(here, "bridge-probe.mjs"), path.join(directory, "plugins/tsukimi-phase00-bridge/index.js"));

  const secret = randomBytes(32).toString("hex");
  const session = randomUUID();
  let accepted = 0;
  let rejected = 0;
  const sockets = new Set();
  const server = net.createServer((socket) => {
    if (sockets.size >= 4) return socket.destroy();
    sockets.add(socket);
    socket.on("close", () => sockets.delete(socket));
    socket.on("error", () => {});
    socket.setTimeout(3500, () => socket.destroy());
    const nonce = randomBytes(32).toString("hex");
    const expected = createHmac("sha256", secret).update(`1|${session}|${nonce}`).digest("hex");
    socket.write(`${nonce}\n`);
    let line = "";
    socket.setEncoding("ascii");
    socket.on("data", (chunk) => {
      line += chunk;
      if (line.length > 128) return socket.destroy();
      if (!line.includes("\n")) return;
      const valid = /^1\|[\da-f-]{36}\|[a-f0-9]{64}\n$/.test(line)
        && line.split("|")[1] === session
        && timingSafeEqual(Buffer.from(line.split("|")[2].trim()), Buffer.from(expected));
      socket.removeAllListeners("data");
      if (valid) { accepted++; socket.end("accepted\n"); }
      else { rejected++; socket.end(); }
    });
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const child = spawn(process.execPath, [path.join(here, "probe-child.mjs"), flavor, action], {
    cwd: directory, windowsHide: true, stdio: [action === "stdin" ? "pipe" : "ignore", "pipe", "pipe"],
    env: { SystemRoot: process.env.SystemRoot, TEMP: directory, TMP: directory, TMPDIR: directory,
      PATH: path.dirname(process.execPath), PROBE_SECRET: secret, PROBE_SESSION: session,
      PROBE_WORK: work, PROBE_PERMIT: permit,
      PROBE_PORT: String(server.address().port) },
  });
  let output = "";
  if (action === "stdin") {
    child.stdin.on("error", () => {});
    child.stdin.write("月见输入\n", "utf8");
  }
  const collect = (chunk) => { output = (output + chunk.toString()).slice(-12000); };
  child.stdout.on("data", collect);
  child.stderr.on("data", collect);
  const timer = setTimeout(() => child.kill(), 15000);
  const [code, signal] = await once(child, "close");
  clearTimeout(timer);
  for (const socket of sockets) socket.destroy();
  await new Promise((resolve) => server.close(resolve));
  const detail = output.split(/\r?\n/).filter((line) => line.startsWith("PHASE00 ")).map((line) =>
    JSON.parse(line.slice(8)));
  const passed = code === (action === "exit" ? 255 : 0) && detail.length > 0
    && !detail.some((row) => row.error) && (action !== "bridge" || (accepted === 2 && rejected === 1))
    && (!["restart", "exit"].includes(action) || detail.some((row) => row.upstreamExitEvent === action));
  console.log(JSON.stringify({ mode, platform: process.platform, node: process.version, code, signal,
    status: passed ? "passed" : "blocked", accepted, rejected, detail }));
  if (!passed) failures++;
}
process.exitCode = failures ? 1 : 0;
