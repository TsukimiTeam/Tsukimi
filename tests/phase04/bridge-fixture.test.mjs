import assert from "node:assert/strict";
import { createHash, createHmac, randomBytes } from "node:crypto";
import { lstat, mkdtemp, mkdir, readFile, realpath, writeFile, rm } from "node:fs/promises";
import http from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { pathToFileURL } from "node:url";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";

const artifact = path.resolve("packages/manager-bridge/artifact/index.js");
const validate = new Ajv2020({ strict: true }).compile(JSON.parse(await readFile(new URL("../../schemas/bridge.schema.json", import.meta.url), "utf8")));
const timeout = (milliseconds) => new Promise(resolve => setTimeout(resolve, milliseconds));

function accept(request, socket) {
  assert.equal(request.headers.origin, undefined);
  assert.equal(request.headers.cookie, undefined);
  assert.equal(request.url, "/bridge");
  const key = createHash("sha1").update(request.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64");
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key}\r\n\r\n`);
  let bytes = Buffer.alloc(0);
  const messages = [];
  socket.on("error", error => { if (error.code !== "ECONNRESET") throw error; });
  socket.on("data", chunk => {
    bytes = Buffer.concat([bytes, chunk]);
    while (bytes.length >= 2) {
      const opcode = bytes[0] & 0x0f;
      let length = bytes[1] & 0x7f;
      let offset = 2;
      if (length === 126) { if (bytes.length < 4) return; length = bytes.readUInt16BE(2); offset = 4; }
      if (length === 127) { if (bytes.length < 10) return; length = Number(bytes.readBigUInt64BE(2)); offset = 10; }
      assert.ok(length <= 65536);
      assert.ok(bytes[1] & 0x80);
      if (bytes.length < offset + 4 + length) return;
      const mask = bytes.subarray(offset, offset + 4);
      const body = Buffer.from(bytes.subarray(offset + 4, offset + 4 + length));
      for (let index = 0; index < body.length; index += 1) body[index] ^= mask[index % 4];
      bytes = bytes.subarray(offset + 4 + length);
      if (opcode === 1) {
        const message = JSON.parse(body.toString("utf8"));
        assert.ok(validate(message), JSON.stringify(validate.errors));
        messages.push(message);
      }
      else if (opcode === 8) { socket.end(Buffer.from([0x88, 0])); return; }
    }
  });
  return {
    socket, messages,
    send(value) {
      const text = Buffer.from(JSON.stringify(value));
      const header = text.length < 126 ? Buffer.from([0x81, text.length]) : Buffer.from([0x81, 126, text.length >> 8, text.length & 255]);
      socket.write(Buffer.concat([header, text]));
    },
    async next(kind) {
      const until = Date.now() + 8000;
      while (Date.now() < until) {
        const found = messages.findIndex(message => message.kind === kind);
        if (found !== -1) return messages.splice(found, 1)[0];
        await timeout(20);
      }
      throw new Error(`Fixture did not receive ${kind}`);
    },
  };
}

async function harness(context, { framework = "trss", monitoring = true } = {}) {
  const parent = await realpath(tmpdir());
  const root = await mkdtemp(path.join(parent, "tsukimi-bridge-fixture-"));
  const identity = await lstat(root, { bigint: true });
  assert.ok(path.basename(root).startsWith("tsukimi-bridge-fixture-"));
  await mkdir(path.join(root, "lib/plugins"), { recursive: true });
  await mkdir(path.join(root, "lib/config"), { recursive: true });
  await writeFile(path.join(root, "package.json"), '{"type":"module"}');
  await writeFile(path.join(root, "lib/plugins/loader.js"), 'export default {priority:[{key:"fixture/plugin"}],pluginCountMap:new Map([["fixture/plugin",1],["fixture/unobserved",0]])};');
  await writeFile(path.join(root, "lib/config/config.js"), 'export default {getConfig(){return {skip_login:true}}};');
  await writeFile(path.join(root, "run.mjs"), `import {EventEmitter} from 'node:events';
globalThis.plugin=class {};
globalThis.Bot=new EventEmitter();
Object.assign(Bot,{stat:{online:2},uin:88888,bots:{
  '12345':{adapter:{id:'QQ',name:'OneBotv11'},ws:{readyState:1},info:{user_id:12345,nickname:'Fixture only',secret:'must-not-escape'}},
  '54321':{adapter:{id:'QQ',name:'ICQQ'},sdk:{isOnline(){return false},nickname:'Offline fixture',token:'must-not-escape'}}}});
globalThis.redis={isReady:true,isOpen:true};
console.log(JSON.stringify({fixture:true,tokenRemoved:process.env.TSUKIMI_BRIDGE_TOKEN===undefined}));
process.stdin.on('data',()=>Bot.emit('exit','restart'));
setInterval(()=>{},1000);`);
  const server = http.createServer();
  const connections = [];
  server.on("upgrade", (request, socket) => connections.push(accept(request, socket)));
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  const token = randomBytes(32).toString("hex");
  const instanceId = randomBytes(16).toString("hex");
  const sessionId = randomBytes(16).toString("hex");
  const child = spawn(process.execPath, ["--import", pathToFileURL(artifact).href, path.join(root, "run.mjs")], {
    cwd: root, windowsHide: true, env: {
      ...process.env, TSUKIMI_BRIDGE_URL: `ws://127.0.0.1:${server.address().port}/bridge`,
      TSUKIMI_BRIDGE_TOKEN: token, TSUKIMI_BRIDGE_INSTANCE_ID: instanceId, TSUKIMI_BRIDGE_SESSION_ID: sessionId,
      TSUKIMI_BRIDGE_FRAMEWORK: framework, TSUKIMI_BRIDGE_FRAMEWORK_ROOT: root, TSUKIMI_BRIDGE_ADVANCED_MONITORING: String(monitoring),
    }, stdio: ["pipe", "pipe", "pipe"],
  });
  let output = "";
  let errors = "";
  child.stdout.on("data", chunk => { output += chunk.toString(); });
  child.stderr.on("data", chunk => { errors += chunk.toString(); });
  context.after(async () => {
    child.kill();
    if (child.exitCode === null && child.signalCode === null) await once(child, "exit");
    for (const connection of connections) connection.socket.destroy();
    await new Promise(resolve => server.close(resolve));
    assert.ok(!output.includes(token) && !errors.includes(token));
    const remaining = await lstat(root, { bigint: true });
    assert.ok(remaining.isDirectory() && remaining.ino === identity.ino && remaining.dev === identity.dev);
    assert.equal(await realpath(root), root);
    assert.equal(path.dirname(root), parent);
    await rm(root, { recursive: true, force: false, maxRetries: 4, retryDelay: 25 });
  });
  async function connection(index = 0) {
    const until = Date.now() + 8000;
    while (Date.now() < until) {
      if (connections[index]) return connections[index];
      assert.equal(child.exitCode, null, `fixture child exited: ${errors}`);
      await timeout(20);
    }
    throw new Error("Fixture child did not connect");
  }
  async function authenticate(link, challenge = randomBytes(32).toString("hex")) {
    link.send({ kind: "challenge", challenge });
    const hello = await link.next("hello");
    assert.match(hello.clientNonce, /^[a-f0-9]{64}$/);
    const message = `tsukimi-bridge-v1\n${challenge}\n${instanceId}\n${sessionId}\n${hello.runtimeId}\n${hello.capabilities.join(",")}\n${hello.clientNonce}`;
    assert.equal(hello.proof, createHmac("sha256", Buffer.from(token, "hex")).update(message).digest("hex"));
    assert.equal(hello.protocolVersion, 1);
    assert.equal(hello.instanceId, instanceId);
    assert.equal(hello.sessionId, sessionId);
    assert.equal(hello.token, undefined);
    const serverProof = createHmac("sha256", Buffer.from(token, "hex")).update(message.replace("tsukimi-bridge-v1\n", "tsukimi-bridge-server-v1\n")).digest("hex");
    const welcome = { kind: "welcome", protocolVersion: 1, heartbeatMs: 5000, maxMessageBytes: 65536, capabilities: hello.capabilities, proof: serverProof };
    link.send(welcome);
    const requestId = randomBytes(16).toString("hex");
    link.send({ kind: "request", requestId, method: "snapshot.get" });
    const response = await link.next("response");
    assert.equal(response.requestId, requestId);
    assert.deepEqual(JSON.parse(output.trim()), { fixture: true, tokenRemoved: true });
    return { hello, response, welcome };
  }
  return { child, connection, authenticate };
}

test("Bridge compiled preload authenticates; fixture snapshot whitelists account fields and real Node metrics", async context => {
  const trial = await harness(context);
  const link = await trial.connection();
  const { response } = await trial.authenticate(link);
  assert.ok(response.snapshot.metrics.uptimeSeconds > 0);
  assert.ok(response.snapshot.metrics.rssBytes > response.snapshot.metrics.heapUsedBytes);
  assert.equal(response.snapshot.redis, "connected");
  assert.equal(response.snapshot.ready, true);
  assert.deepEqual(response.snapshot.plugins, [{ name: "fixture/plugin", status: "loaded" }, { name: "fixture/unobserved", status: "unknown" }]);
  assert.equal(response.snapshot.accounts[0].adapter, "qq:onebot_v11");
  assert.equal(response.snapshot.accounts[1].state, "offline");
  assert.ok(response.snapshot.accounts.every(account => account.onlineSince === null));
  assert.ok(!JSON.stringify(response).includes("must-not-escape"));
  trial.child.stdin.write("fixture-exit\n");
  const event = await link.next("event");
  assert.equal(event.event, "restart_intent");
  assert.ok(event.seq > response.seq);
});

test("Bridge reconnect retains runtime identity and monotonic event sequence", async context => {
  const trial = await harness(context);
  const first = await trial.authenticate(await trial.connection());
  (await trial.connection()).socket.destroy();
  const second = await trial.authenticate(await trial.connection(1));
  assert.equal(second.hello.runtimeId, first.hello.runtimeId);
  assert.notEqual(second.hello.clientNonce, first.hello.clientNonce);
  assert.ok(second.response.seq > first.response.seq);
});

test("Miao skip_login fixture is never an account; advanced monitoring can be disabled", async context => {
  const trial = await harness(context, { framework: "miao", monitoring: false });
  const { hello, response } = await trial.authenticate(await trial.connection());
  assert.deepEqual(response.snapshot.accounts, []);
  assert.equal(response.snapshot.metrics, null);
  assert.equal(response.snapshot.ready, null);
  assert.ok(!hello.capabilities.includes("runtime.lifecycle"));
});

test("Bridge refuses arbitrary RPC and re-establishes a clean authenticated connection", async context => {
  const trial = await harness(context);
  const link = await trial.connection();
  await trial.authenticate(link);
  link.send({ kind: "request", requestId: randomBytes(16).toString("hex"), method: "shell.exec" });
  await new Promise(resolve => link.socket.once("close", resolve));
  await trial.authenticate(await trial.connection(1));
});

test("Bridge rejects a malformed challenge before disclosing any hello or snapshot", async context => {
  const trial = await harness(context);
  const link = await trial.connection();
  link.send({ kind: "challenge", challenge: "bad", extra: "ignored-never" });
  await new Promise(resolve => link.socket.once("close", resolve));
  assert.deepEqual(link.messages, []);
});

test("Bridge verifies the daemon proof before sending telemetry", async context => {
  const trial = await harness(context);
  const link = await trial.connection();
  link.send({ kind: "challenge", challenge: randomBytes(32).toString("hex") });
  const hello = await link.next("hello");
  link.send({ kind: "welcome", protocolVersion: 1, heartbeatMs: 5000, maxMessageBytes: 65536, capabilities: hello.capabilities, proof: randomBytes(32).toString("hex") });
  await new Promise(resolve => link.socket.once("close", resolve));
  assert.deepEqual(link.messages, []);
});

test("Bridge rejects a replayed valid welcome under the same server challenge", async context => {
  const trial = await harness(context);
  const link = await trial.connection();
  const challenge = randomBytes(32).toString("hex");
  const first = await trial.authenticate(link, challenge);
  link.socket.destroy();
  const reconnect = await trial.connection(1);
  reconnect.send({ kind: "challenge", challenge });
  const hello = await reconnect.next("hello");
  assert.notEqual(hello.clientNonce, first.hello.clientNonce);
  assert.equal(hello.runtimeId, first.hello.runtimeId);
  reconnect.send(first.welcome);
  reconnect.send({ kind: "request", requestId: randomBytes(16).toString("hex"), method: "snapshot.get" });
  await once(reconnect.socket, "close");
  assert.deepEqual(reconnect.messages, []);
});

test("Bridge wire schema gates Guoba on a nonce and accepts only method-specific envelopes", () => {
  const id = "a".repeat(32);
  const digest = "b".repeat(64);
  const hello = { kind: "hello", protocolVersion: 1, instanceId: id, sessionId: id, runtimeId: id, challenge: digest,
    proof: digest, capabilities: ["runtime.snapshot"] };
  const withGuoba = { ...hello, capabilities: ["guoba.config", "runtime.snapshot"] };
  assert.ok(validate(hello));
  assert.equal(validate(withGuoba), false);
  assert.ok(validate({ ...withGuoba, clientNonce: digest }));

  const request = { kind: "guobaRequest", requestId: id, method: "save", pluginId: "guoba-plugin", sha256: digest,
    params: { changes: { visible: true }, revision: digest, allowSecrets: false } };
  assert.ok(validate(request));
  assert.equal(validate({ ...request, method: "read" }), false);
  assert.equal(validate({ ...request, pluginId: "../guoba-plugin" }), false);
  assert.equal(validate({ ...request, pluginId: "con.js" }), false);
  assert.equal(validate({ ...request, params: { ...request.params, changes: JSON.parse('{"nested.__proto__":true}') } }), false);

  const reply = { kind: "guobaResponse", requestId: id, method: "save", ok: false, error: { code: "GUOBA_CONFLICT" } };
  assert.ok(validate(reply));
  assert.equal(validate({ ...reply, error: { ...reply.error, message: "raw plugin diagnostic" } }), false);
  assert.equal(validate({ ...reply, result: { status: "saved", restart: "unknown" } }), false);
});
