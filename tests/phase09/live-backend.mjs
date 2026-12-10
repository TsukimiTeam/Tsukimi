/**
 * Phase 09 Real Live Backend Integration Verification
 * Spawns the real compiled `tsukimi-server.exe` in an isolated temp root,
 * verifies real auth setup/login/viewer/logout, settings, runtimes, network,
 * plugin catalog, instance registration, watchEvents cursor progression, and
 * real WebSocket event delivery & reconnect.
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { HttpTransport, TsukimiClient, watchEvents, ApiError, eventStreamUrl, parseStreamFrame } from "../../packages/sdk/dist/index.js";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const binaries = process.argv[2] ? path.resolve(process.argv[2]) : path.join(repoRoot, "target/debug");
const serverBin = path.join(binaries, process.platform === "win32" ? "tsukimi-server.exe" : "tsukimi-server");
const daemonBin = path.join(binaries, process.platform === "win32" ? "tsukimi-daemon.exe" : "tsukimi-daemon");
const cliBin = path.join(binaries, process.platform === "win32" ? "tsukimi.exe" : "tsukimi");
assert.ok(fs.existsSync(serverBin), `Expected built server binary at ${serverBin}`);

function openRawWebSocket(wsUrlString, { origin, cookie }) {
  return new Promise((resolve, reject) => {
    const parsed = new URL(wsUrlString);
    const key = crypto.randomBytes(16).toString("base64");
    const req = http.request({
      hostname: parsed.hostname,
      port: Number(parsed.port),
      path: `${parsed.pathname}${parsed.search}`,
      method: "GET",
      headers: {
        Host: parsed.host,
        Origin: origin,
        Cookie: cookie,
        Connection: "Upgrade",
        Upgrade: "websocket",
        "Sec-WebSocket-Version": "13",
        "Sec-WebSocket-Key": key,
      },
    });
    req.once("upgrade", (res, socket, head) => {
      if (res.statusCode !== 101) {
        socket.destroy();
        reject(new Error(`Unexpected WS upgrade status ${res.statusCode}`));
        return;
      }
      let buf = Buffer.from(head);
      const frames = [];
      const waiters = [];
      const parseAvailable = () => {
        while (buf.length >= 2) {
          const opcode = buf[0] & 0x0f;
          const masked = (buf[1] & 0x80) !== 0;
          let payloadLen = buf[1] & 0x7f;
          let offset = 2;
          if (payloadLen === 126) {
            if (buf.length < 4) return;
            payloadLen = buf.readUInt16BE(2);
            offset = 4;
          } else if (payloadLen === 127) {
            if (buf.length < 10) return;
            payloadLen = Number(buf.readBigUInt64BE(2));
            offset = 10;
          }
          const maskLen = masked ? 4 : 0;
          if (buf.length < offset + maskLen + payloadLen) return;
          const payload = Buffer.from(buf.subarray(offset + maskLen, offset + maskLen + payloadLen));
          if (masked) {
            const mask = buf.subarray(offset, offset + 4);
            for (let i = 0; i < payload.length; i += 1) payload[i] ^= mask[i % 4];
          }
          buf = buf.subarray(offset + maskLen + payloadLen);
          if (opcode === 0x1) {
            const text = payload.toString("utf8");
            const next = waiters.shift();
            if (next) next(text);
            else frames.push(text);
          } else if (opcode === 0x8) {
            socket.end();
          }
        }
      };
      socket.on("data", (chunk) => {
        buf = Buffer.concat([buf, chunk]);
        parseAvailable();
      });
      socket.on("error", () => {});
      parseAvailable();
      resolve({
        nextFrame(timeoutMs = 5000) {
          if (frames.length > 0) return Promise.resolve(frames.shift());
          return new Promise((resFrame, rejFrame) => {
            const timer = setTimeout(() => rejFrame(new Error("Timed out waiting for WS frame")), timeoutMs);
            waiters.push((text) => {
              clearTimeout(timer);
              resFrame(text);
            });
          });
        },
        close() {
          socket.destroy();
        },
      });
    });
    req.once("response", (res) => {
      reject(new Error(`WS handshake rejected with HTTP ${res.statusCode}`));
    });
    req.once("error", reject);
    req.end();
  });
}

const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "tsukimi-phase09-live-"));
const dataDir = path.join(tempRoot, "owner");

function waitForListening(proc) {
  return new Promise((resolve, reject) => {
    let buffer = "";
    const timer = setTimeout(() => reject(new Error(`Server startup timeout. Output:\n${buffer}`)), 15000);
    const onData = (chunk) => {
      buffer += chunk.toString("utf8");
      const match = /listening=(http:\/\/127\.0\.0\.1:\d+)/.exec(buffer) ?? /(http:\/\/127\.0\.0\.1:\d+)/.exec(buffer);
      if (match) {
        clearTimeout(timer);
        resolve(match[1]);
      }
    };
    proc.stdout.on("data", onData);
    proc.stderr.on("data", onData);
    proc.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`Server exited early with code ${code}. Output:\n${buffer}`));
    });
  });
}

async function waitForFile(filePath, timeoutMs = 8000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (fs.existsSync(filePath)) {
      const content = fs.readFileSync(filePath, "utf8").trim();
      if (content.length > 0) return content;
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`Timed out waiting for ${filePath}`);
}

const server = spawn(serverBin, ["--data-dir", dataDir, "--host", "127.0.0.1", "--port", "0"], {
  stdio: ["ignore", "pipe", "pipe"],
});

try {
  const origin = await waitForListening(server);
  const bootstrapToken = await waitForFile(path.join(dataDir, "bootstrap.secret"));
  const devPassword = crypto.randomBytes(24).toString("hex");

  const cookieJar = new Map();
  const capturingFetch = async (input, init) => {
    const res = await fetch(input, init);
    const setCookies = typeof res.headers.getSetCookie === "function" ? res.headers.getSetCookie() : [];
    for (const raw of setCookies) {
      const pair = raw.split(";")[0]?.trim();
      if (!pair) continue;
      const eq = pair.indexOf("=");
      if (eq > 0) cookieJar.set(pair.slice(0, eq), pair.slice(eq + 1));
    }
    return res;
  };
  const cookieHeader = () => Array.from(cookieJar.entries()).map(([k, v]) => `${k}=${v}`).join("; ");

  const transport = new HttpTransport({ baseUrl: origin, fetch: capturingFetch });
  const client = new TsukimiClient(transport);

  // 1. Anonymous request must fail with 401
  await assert.rejects(
    () => client.health(),
    (err) => err instanceof ApiError && err.status === 401,
    "Anonymous health check must return 401",
  );

  // 2. Real bootstrap setup
  const session = await client.setup({ token: bootstrapToken, password: devPassword });
  assert.equal(session.role, "admin");
  assert.ok(session.csrfToken.length > 0);

  // 3. Real health & capabilities
  const health = await client.health();
  assert.equal(health.status, "ok");
  assert.equal(health.protocolVersion, 1);

  const caps = await client.capabilities();
  const capMap = new Map(caps.items.map((c) => [c.id, c]));
  assert.equal(capMap.get("settings")?.status, "available");
  assert.equal(capMap.get("runtime.detect")?.status, "available");
  assert.equal(capMap.get("plugins.catalog")?.status, "available");
  assert.equal(capMap.get("instance.lifecycle")?.status, "unsupported");

  // 4. Real settings read & update (onboardingComplete + theme + locale)
  const initialSettings = await client.settings();
  assert.equal(initialSettings.onboardingComplete, false);
  const updatedSettings = await client.updateSettings(
    { revision: initialSettings.revision, onboardingComplete: true, theme: "dark", locale: "zh-CN" },
    crypto.randomUUID(),
  );
  assert.equal(updatedSettings.onboardingComplete, true);
  assert.equal(updatedSettings.theme, "dark");
  assert.equal(updatedSettings.revision, initialSettings.revision + 1);

  // 5. Real platform detection, runtime catalog, plugin catalog, network settings
  const platform = await client.runtimePlatform();
  assert.ok(platform.os.length > 0 && platform.availableBytes > 0);

  const rtCatalog = await client.runtimeCatalog();
  assert.ok(rtCatalog.items.length >= 4, "Expected verified runtime catalog items");

  const plCatalog = await client.pluginCatalog();
  assert.equal(plCatalog.source, "bundled_reviewed");
  assert.ok(plCatalog.items.length >= 2, "Expected bundled plugin catalog items");

  const netCfg = await client.networkSettings();
  assert.ok(netCfg.manager && netCfg.runtime);

  // 6. Real instance metadata registration on loopback HTTP admin
  const samplePath = process.platform === "win32" ? "C:\\tsukimi-phase09-live-meta\\bot" : "/tmp/tsukimi-phase09-live-meta/bot";
  const regInst = await client.registerInstance(
    { name: "月见联调测试实例", framework: "trss", projectPath: samplePath },
    crypto.randomUUID(),
  );
  assert.equal(regInst.name, "月见联调测试实例");
  assert.equal(regInst.observedState, "unknown");

  // 7. Real watchEvents snapshot + durable event cursor progression
  const watchAbort = new AbortController();
  let seenSnapshot = false;
  let lastSeq = 0;
  for await (const update of watchEvents(transport, { kind: "local" }, { signal: watchAbort.signal, pollIntervalMs: 100 })) {
    if (update.kind === "snapshot") {
      seenSnapshot = true;
      assert.equal(update.snapshot.instances.length, 1);
      assert.equal(update.snapshot.instances[0]?.id, regInst.id);
      assert.ok(update.cursor.position >= 1);
      lastSeq = update.cursor.position;
      watchAbort.abort();
      break;
    }
  }
  assert.ok(seenSnapshot, "watchEvents must yield initial snapshot");

  async function waitForEventFrame(ws, minSeq, timeoutMs = 6000) {
    const deadline = Date.now() + timeoutMs;
    const seenKinds = [];
    while (Date.now() < deadline) {
      const remaining = Math.max(200, deadline - Date.now());
      const raw = await ws.nextFrame(remaining);
      const parsed = parseStreamFrame(raw);
      seenKinds.push(parsed.kind);
      if (parsed.kind === "event" && parsed.event.seq > minSeq) {
        return { frame: parsed, seenKinds };
      }
    }
    throw new Error(`Timed out waiting for event frame > ${minSeq}; saw kinds=${seenKinds.join(",")}`);
  }

  // 8. Real live WebSocket connect -> live event push -> disconnect -> missed mutation -> reconnect replay
  const wsUrl1 = eventStreamUrl(origin, lastSeq);
  assert.ok(wsUrl1.startsWith("ws://127.0.0.1:"));
  const ws1 = await openRawWebSocket(wsUrl1, { origin, cookie: cookieHeader() });
  const settingsBeforeWs = await client.settings();
  await client.updateSettings(
    { revision: settingsBeforeWs.revision, theme: "light" },
    crypto.randomUUID(),
  );
  const res1 = await waitForEventFrame(ws1, lastSeq, 6000);
  const seqAfterFirstWs = res1.frame.event.seq;
  ws1.close();

  // Trigger a second mutation while WS is disconnected
  const settingsWhileDisconnected = await client.settings();
  await client.updateSettings(
    { revision: settingsWhileDisconnected.revision, theme: "system" },
    crypto.randomUUID(),
  );

  // Reconnect from seqAfterFirstWs and verify real catchup event replay
  const ws2 = await openRawWebSocket(eventStreamUrl(origin, seqAfterFirstWs), { origin, cookie: cookieHeader() });
  const res2 = await waitForEventFrame(ws2, seqAfterFirstWs, 6000);
  ws2.close();

  // 9. Real read-only viewer role downgrade & isolation check
  const viewerTransport = new HttpTransport({ baseUrl: origin });
  const viewerClient = new TsukimiClient(viewerTransport);
  const viewerSession = await viewerClient.login({ password: devPassword, readOnly: true });
  assert.equal(viewerSession.role, "viewer");
  const viewerSnap = await viewerClient.snapshot();
  assert.equal(viewerSnap.settings, null);
  await assert.rejects(
    () => viewerClient.settings(),
    (err) => err instanceof ApiError && err.status === 403,
    "Viewer must be forbidden from reading global settings",
  );
  await viewerClient.logout({});

  // 10. Clean admin logout
  const logoutRes = await client.logout({});
  assert.equal(logoutRes.ok, true);

  // 11. Real native daemon IPC health check (Windows Named Pipe / Unix Socket via tsukimi CLI)
  let daemonHealth = null;
  if (fs.existsSync(daemonBin) && fs.existsSync(cliBin)) {
    const daemonDir = path.join(tempRoot, "daemon-ipc");
    const daemon = spawn(daemonBin, ["--data-dir", daemonDir], {
      stdio: ["ignore", "pipe", "pipe"],
    });
    try {
      await waitForFile(path.join(daemonDir, "daemon.json"), 8000).catch(() => null);
      // Poll `tsukimi health --data-dir <daemonDir>` until daemon IPC listener is ready
      const deadline = Date.now() + 8000;
      let lastOut = "";
      while (Date.now() < deadline) {
        const res = await new Promise((resolve) => {
          const cli = spawn(cliBin, ["health", "--data-dir", daemonDir], { stdio: ["ignore", "pipe", "pipe"] });
          let stdout = "";
          let stderr = "";
          cli.stdout.on("data", (d) => { stdout += d.toString("utf8"); });
          cli.stderr.on("data", (d) => { stderr += d.toString("utf8"); });
          cli.once("exit", (code) => resolve({ code, stdout, stderr }));
        });
        if (res.code === 0 && res.stdout.trim()) {
          daemonHealth = JSON.parse(res.stdout.trim());
          break;
        }
        lastOut = res.stderr || res.stdout;
        await new Promise((r) => setTimeout(r, 200));
      }
      assert.ok(
        daemonHealth && daemonHealth.status === 200 && daemonHealth.body?.status === "ok",
        `Daemon IPC health failed: ${lastOut || JSON.stringify(daemonHealth)}`,
      );
    } finally {
      daemon.kill("SIGINT");
      await new Promise((r) => setTimeout(r, 400));
      if (!daemon.killed) daemon.kill("SIGTERM");
    }
  }

  console.log(
    JSON.stringify(
      {
        status: "PASSED",
        origin,
        health,
        daemonHealth,
        capabilitiesCount: caps.items.length,
        platform: `${platform.os}/${platform.arch}`,
        runtimeCatalogCount: rtCatalog.items.length,
        pluginCatalogCount: plCatalog.items.length,
        registeredInstanceId: regInst.id,
        liveWsPushSeq: seqAfterFirstWs,
        liveWsKinds: res1.seenKinds,
        reconnectReplaySeq: res2.frame.event.seq,
      },
      null,
      2,
    ),
  );
} finally {
  server.kill("SIGINT");
  await new Promise((r) => setTimeout(r, 500));
  if (!server.killed) server.kill("SIGTERM");
  fs.rmSync(tempRoot, { recursive: true, force: true });
}
