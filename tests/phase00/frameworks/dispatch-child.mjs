import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const fromRoot = (relative) => import(pathToFileURL(path.resolve(relative)).href);
const record = (fields) => fs.writeSync(1, `DISPATCH ${JSON.stringify(fields)}\n`);
try {
  const directory = fs.realpathSync(process.cwd());
  const root = fs.realpathSync(process.env.DISPATCH_ROOT);
  assert.ok(/^phase00-dispatch-[\w-]+$/.test(path.basename(root)));
  assert.ok(path.dirname(directory) === root && ["restart", "stop"].includes(path.basename(directory)));
  assert.match(process.env.DISPATCH_PERMIT ?? "", /^[a-f\d]{64}$/);
  assert.equal(fs.readFileSync(path.join(root, ".permit"), "ascii"), process.env.DISPATCH_PERMIT);
  (await fromRoot("lib/config/log.js")).default();
  const { default: BotClass } = await fromRoot("lib/bot.js");
  globalThis.Bot = new BotClass();
  globalThis.start_type = "external";
  const { default: config } = await fromRoot("lib/config/config.js");
  assert.ok(config.master.stdin.includes("stdin"));
  const { createClient } = await fromRoot("../../node_modules/redis/dist/index.js");
  globalThis.redis = createClient({ socket: { host: "127.0.0.1", port: Number(process.env.DISPATCH_PORT),
    connectTimeout: 3000, reconnectStrategy: false }, password: process.env.DISPATCH_SECRET });
  await redis.connect();
  assert.equal(await redis.get("phase00:owner"), process.env.DISPATCH_PERMIT);
  const { default: loader } = await fromRoot("lib/plugins/loader.js");
  for (const file of await loader.getPlugins()) await loader.importPlugin(file, []);
  assert.ok(loader.priority.some((entry) => entry.name === "进程管理"));
  const { default: listeners } = await fromRoot("lib/listener/loader.js");
  await listeners.loadEvent("message.js");
  assert.ok(Bot.listeners("message").length > 0);
  const adapter = Bot.adapter.find((entry) => entry.id === "stdin");
  assert.ok(adapter);
  Bot.once("message.private", (event) => record({ input: event.raw_message, adapter: event.self_id }));
  Bot.once("exit", (reason) => record({ reason }));
  await adapter.load(true);
  assert.equal(Bot.server.listening, false);
  record({ ready: true, httpListening: false, configuredStdinMaster: true });
} catch (error) {
  record({ error: String(error?.name ?? "Error"), message: String(error?.message ?? "").split("\n")[0].slice(0, 220) });
  process.exit(1);
}
