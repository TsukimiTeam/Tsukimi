import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import net from "node:net";
import { setTimeout as sleep } from "node:timers/promises";

async function connect(secret, session, port) {
  return new Promise((resolve, reject) => {
    const socket = net.createConnection({ host: "127.0.0.1", port });
    let buffer = "";
    let authenticated = false;
    socket.setTimeout(3000, () => socket.destroy(new Error("bridge timeout")));
    socket.setEncoding("ascii");
    socket.on("error", reject);
    socket.on("data", (chunk) => {
      buffer += chunk;
      if (buffer.length > 512) return socket.destroy(new Error("oversized server frame"));
      while (buffer.includes("\n")) {
        const next = buffer.indexOf("\n");
        const frame = buffer.slice(0, next);
        buffer = buffer.slice(next + 1);
        if (/^[a-f0-9]{64}$/.test(frame)) {
          const proof = createHmac("sha256", secret).update(`1|${session}|${frame}`).digest("hex");
          socket.write(`1|${session}|${proof}\n`);
        } else if (frame === "accepted") {
          authenticated = true;
        } else {
          return socket.destroy(new Error("unexpected server frame"));
        }
      }
    });
    socket.on("close", () => resolve(authenticated));
  });
}

export class LocalBridgeProbe extends globalThis.plugin {
  constructor() {
    super({ name: "tsukimi-phase00-bridge", event: "message", rule: [] });
  }

  async init() {
    const { PROBE_SECRET: secret, PROBE_SESSION: session, PROBE_PORT: port } = process.env;
    assert.ok(secret && session && port);
    assert.equal(await connect(`${secret}invalid`, session, Number(port)), false);
    assert.equal(await connect(secret, session, Number(port)), true);
    await sleep(75);
    assert.equal(await connect(secret, session, Number(port)), true);
  }
}
