import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, createHmac, randomBytes } from "node:crypto";
import { once } from "node:events";
import { lstat, mkdtemp, readFile, realpath, rm, writeFile } from "node:fs/promises";
import http from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import Ajv2020 from "ajv/dist/2020.js";

const artifact = new URL("../../packages/manager-bridge/artifact/index.js", import.meta.url);
const validate = new Ajv2020({ strict: true }).compile(JSON.parse(await readFile(new URL("../../schemas/bridge.schema.json", import.meta.url), "utf8")));

export const hashBytes = bytes => createHash("sha256").update(bytes).digest("hex");

export async function scratch(context, parent = tmpdir(), closeChild = async () => {}) {
  const canonical = await realpath(parent);
  const root = await mkdtemp(path.join(canonical, "t5g-"));
  const identity = await lstat(root, { bigint: true });
  assert.equal(path.dirname(root), canonical);
  assert.match(path.basename(root), /^t5g-[a-zA-Z0-9]{6}$/);
  context.after(async () => {
    await closeChild();
    const remaining = await lstat(root, { bigint: true });
    assert.ok(remaining.isDirectory() && remaining.ino === identity.ino && remaining.dev === identity.dev);
    assert.equal(await realpath(root), root);
    await rm(root, { recursive: true, force: false, maxRetries: 4, retryDelay: 25 });
  });
  return root;
}

function serverSocket(request, socket) {
  assert.equal(request.url, "/bridge");
  assert.equal(request.headers.origin, undefined);
  const key = createHash("sha1").update(request.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key}\r\n\r\n`);
  const messages = [];
  let bytes = Buffer.alloc(0);
  socket.on("error", error => { if (error.code !== "ECONNRESET") throw error; });
  socket.on("data", chunk => {
    bytes = Buffer.concat([bytes, chunk]);
    while (bytes.length > 1) {
      const opcode = bytes[0] & 0x0f;
      const size = bytes[1] & 0x7f;
      const header = size === 126 ? 4 : size === 127 ? 10 : 2;
      if (bytes.length < header + 4) return;
      const length = size === 126 ? bytes.readUInt16BE(2) : size === 127 ? Number(bytes.readBigUInt64BE(2)) : size;
      assert.ok(length <= 65536 && (bytes[1] & 0x80), "bounded WS client frame");
      if (bytes.length < header + 4 + length) return;
      const body = Buffer.from(bytes.subarray(header + 4, header + 4 + length));
      for (let index = 0; index < length; index += 1) body[index] ^= bytes[header + index % 4];
      bytes = bytes.subarray(header + 4 + length);
      if (opcode === 8) { socket.end(Buffer.from([0x88, 0])); return; }
      if (opcode !== 1) continue;
      const message = JSON.parse(body.toString("utf8"));
      assert.ok(validate(message), JSON.stringify(validate.errors));
      messages.push(message);
    }
  });
  return {
    socket,
    send(value, malformed = false) {
      if (!malformed) assert.ok(validate(value), JSON.stringify(validate.errors));
      const bytes = Buffer.from(JSON.stringify(value));
      assert.ok(bytes.length < 65536);
      const header = bytes.length < 126 ? [0x81, bytes.length] : [0x81, 126, bytes.length >> 8, bytes.length & 255];
      socket.write(Buffer.concat([Buffer.from(header), bytes]));
    },
    async receive(kind, requestId) {
      const deadline = Date.now() + 8000;
      while (!socket.destroyed && Date.now() < deadline) {
        const index = messages.findIndex(message => message.kind === kind && (requestId === undefined || message.requestId === requestId));
        if (index !== -1) return messages.splice(index, 1)[0];
        await sleep(10);
      }
      throw new Error(`Bridge did not return ${kind}`);
    },
  };
}

export async function bridgeHost(context, { root, grants, childEntry, framework = "trss" }) {
  const connections = [];
  const server = http.createServer();
  server.on("upgrade", (request, socket) => {
    if (connections.length > 2) return socket.destroy();
    connections.push(serverSocket(request, socket));
  });
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  const instanceId = randomBytes(16).toString("hex");
  const sessionId = randomBytes(16).toString("hex");
  const token = randomBytes(32);
  const entry = path.join(root, "tsukimi-guoba-probe.mjs");
  await writeFile(entry, childEntry, { flag: "wx" });
  const child = spawn(process.execPath, ["--import", artifact.href, entry], {
    cwd: root, windowsHide: true, stdio: ["ignore", "pipe", "pipe"],
    env: {
      SystemRoot: process.env.SystemRoot,
      PATH: path.dirname(process.execPath), TEMP: root, TMP: root, TMPDIR: root,
      TSUKIMI_BRIDGE_URL: `ws://127.0.0.1:${server.address().port}/bridge`,
      TSUKIMI_BRIDGE_TOKEN: token.toString("hex"), TSUKIMI_BRIDGE_INSTANCE_ID: instanceId, TSUKIMI_BRIDGE_SESSION_ID: sessionId,
      TSUKIMI_BRIDGE_FRAMEWORK: framework, TSUKIMI_BRIDGE_FRAMEWORK_ROOT: root,
      TSUKIMI_BRIDGE_GUOBA_GRANTS: JSON.stringify(grants), TSUKIMI_BRIDGE_ADVANCED_MONITORING: "false",
    },
  });
  let privateOutput = "";
  const capture = chunk => { privateOutput = (privateOutput + chunk.toString()).slice(-8192); };
  child.stdout.on("data", capture);
  child.stderr.on("data", capture);
  let closed = false;
  async function close() {
    if (closed) return;
    closed = true;
    if (child.exitCode === null && child.signalCode === null) {
      const exited = once(child, "exit");
      child.kill();
      await exited;
    }
    for (const connection of connections) connection.socket.destroy();
    await new Promise(resolve => server.close(resolve));
    assert.ok(!privateOutput.includes(token.toString("hex")), "Bridge must not emit its launch token");
  }
  context.after(close);

  async function connection(index = 0) {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline) {
      if (connections[index]) return connections[index];
      assert.equal(child.exitCode, null, "isolated Node child exited before Bridge connected");
      await sleep(10);
    }
    throw new Error("Bridge connection deadline");
  }

  async function authenticate(link) {
    const challenge = randomBytes(32).toString("hex");
    link.send({ kind: "challenge", challenge });
    const hello = await link.receive("hello");
    const proof = (side = "") => createHmac("sha256", token)
      .update(`tsukimi-bridge${side}-v1\n${challenge}\n${instanceId}\n${sessionId}\n${hello.runtimeId}\n${hello.capabilities.join(",")}\n${hello.clientNonce}`).digest("hex");
    assert.equal(hello.proof, proof());
    assert.equal(hello.capabilities.includes("guoba.config"), grants.length > 0);
    link.send({ kind: "welcome", protocolVersion: 1, heartbeatMs: 5000, maxMessageBytes: 65536, capabilities: hello.capabilities, proof: proof("-server") });
    const requestId = randomBytes(16).toString("hex");
    link.send({ kind: "request", requestId, method: "snapshot.get" });
    await link.receive("response", requestId);
    return (method, grant, params = {}, options = {}) => {
      const requestId = randomBytes(16).toString("hex");
      link.send({ kind: "guobaRequest", requestId, method, pluginId: grant.pluginId, sha256: grant.sha256, params }, options.malformed);
      return link.receive("guobaResponse", requestId);
    };
  }
  return { connection, authenticate, close };
}

export function result(frame) {
  assert.equal(frame.ok, true, `unexpected Bridge response code ${frame.error?.code ?? "none"}`);
  return frame.result;
}
