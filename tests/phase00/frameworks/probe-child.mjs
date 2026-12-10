import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";

const [flavor, action] = process.argv.slice(2);
const fromRoot = (relative) => import(pathToFileURL(path.resolve(relative)).href);
const record = (fields) => process.stdout.write(`PHASE00 ${JSON.stringify(fields)}\n`);

try {
  const actual = fs.realpathSync(process.cwd());
  const supplied = process.env.PROBE_WORK;
  const permit = process.env.PROBE_PERMIT;
  assert.ok(supplied && /^[\da-f]{64}$/.test(permit ?? ""), "probe requires its isolated parent");
  const work = fs.realpathSync(supplied);
  assert.ok(/^phase00-[\da-zA-Z]{6}$/.test(path.basename(work)) && path.dirname(actual) === work);
  assert.ok([`${flavor}-${action}`, ...(action === "static" ? [`${flavor}-static-fork`] : [])].includes(path.basename(actual)));
  assert.equal(fs.readFileSync(path.join(work, ".tsukimi-probe-permit"), "ascii"), permit);
  if (action === "dynamic") {
    const { supportGuoba } = await fromRoot("plugins/miao-plugin/guoba.support.js");
    const { default: Result } = await fromRoot("plugins/guoba-plugin/framework/src/components/Result.js");
    const { configInfo } = supportGuoba();
    const field = configInfo.schemas.find((entry) => entry.field === "rankNumber");
    assert.ok(field);
    const before = await configInfo.getConfigData();
    const changed = Number(before.rankNumber) === 13 ? 14 : 13;
    const saved = await configInfo.setConfigData({ rankNumber: changed }, { Result });
    assert.ok(saved instanceof Result && saved.code === 0);
    assert.equal((await configInfo.getConfigData()).rankNumber, changed);
    const persisted = fs.readFileSync("plugins/miao-plugin/config/cfg.js", "utf8");
    assert.match(persisted, new RegExp(`rankNumber\\s*[:=]\\s*${changed}\\b`));
    record({ action, schemaFields: configInfo.schemas.length, field: field.field,
      before: before.rankNumber, after: changed, resultCode: saved.code, fileReadBack: true });
  } else {
    if (flavor === "trss") {
      (await fromRoot("lib/config/log.js")).default();
      const { default: BotClass } = await fromRoot("lib/bot.js");
      globalThis.Bot = new BotClass();
    } else {
      (await fromRoot("lib/config/log.js")).default();
    }
    if (action === "stdin") {
      await fromRoot("plugins/adapter/stdin.js");
      const adapter = Bot.adapter.find((entry) => entry.id === "stdin");
      assert.ok(adapter);
      const received = new Promise((resolve) => Bot.once("message.private", resolve));
      await adapter.load(true);
      const event = await received;
      assert.equal(event.raw_message, "月见输入");
      assert.equal(event.self_id, "stdin");
      const reply = await event.reply("月见回复");
      assert.ok(reply.message_id);
      let persisted = false;
      for (let attempt = 0; attempt < 50 && !persisted; attempt++) {
        await sleep(10);
        persisted = fs.existsSync("data/stdin/history") && fs.readFileSync("data/stdin/history", "utf8").includes("月见输入");
      }
      assert.ok(persisted);
      record({ action, flavor, upstreamEvent: "message.private", adapter: event.self_id,
        utf8Input: event.raw_message, replyHadMessageId: true, historyReadBack: true, accountLogin: false });
    } else if (action === "bridge") {
      const { default: loader } = await fromRoot("lib/plugins/loader.js");
      const files = await loader.getPlugins();
      const file = files.find((entry) => entry.name === "tsukimi-phase00-bridge");
      assert.ok(file, "upstream discovery must find real index.js");
      await loader.importPlugin(file, []);
      assert.ok(loader.priority.some((entry) => entry.name === "tsukimi-phase00-bridge"));
      record({ action, flavor, discovery: true, upstreamPriority: true, accountLogin: false });
    } else if (action === "restart" || action === "exit") {
      globalThis.start_type = "external";
      Bot.once("exit", (reason) => record({ action, upstreamExitEvent: reason }));
      await Bot[action]();
      throw new Error("upstream did not exit");
    } else if (action === "static") {
      const { supportGuoba } = await fromRoot("plugins/guoba-plugin/guoba.support.js");
      const { default: Result } = await fromRoot("plugins/guoba-plugin/framework/src/components/Result.js");
      const { configInfo } = supportGuoba();
      assert.ok(Array.isArray(configInfo.schemas));
      const values = await configInfo.getConfigData();
      const next = !values.base.loginInGroup;
      const result = await configInfo.setConfigData({ "base.loginInGroup": next }, { Result });
      assert.ok(result instanceof Result && result.code === 0);
      assert.equal((await configInfo.getConfigData()).base.loginInGroup, next);
      const written = fs.readFileSync("plugins/guoba-plugin/config/application.yaml", "utf8");
      assert.match(written, new RegExp(`loginInGroup:\\s*${next}\\b`));
      record({ action, flavor, field: "base.loginInGroup", schemaFields: configInfo.schemas.length,
        before: values.base.loginInGroup, after: next, resultCode: result.code, fileReadBack: true });
    } else {
      throw new Error("unknown probe action");
    }
  }
  process.exit(0);
} catch (error) {
  const reason = String(error?.message ?? error).split("\n").slice(0, 2).join(" ")
    .replaceAll(process.cwd(), "<instance>").replaceAll(process.cwd().replaceAll("\\", "/"), "<instance>");
  record({ action, flavor, error: reason });
  process.exit(1);
}
