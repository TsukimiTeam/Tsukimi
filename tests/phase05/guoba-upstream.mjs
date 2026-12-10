import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { cp, lstat, mkdir, readFile, realpath } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { bridgeHost, hashBytes, result, scratch } from "./guoba-peer.mjs";

const sourceInput = process.env.TSUKIMI_PHASE05_UPSTREAM;
assert.ok(sourceInput, "set TSUKIMI_PHASE05_UPSTREAM to the verified Phase 00 scratch cache; do not use a project root");
const source = await realpath(sourceInput);
const temporary = await realpath(tmpdir());
assert.equal(path.dirname(source), temporary);
assert.match(path.basename(source), /^tsukimi-(?:phase00-recheck-)?frameworks-[a-zA-Z0-9-]+$/);
const json = async file => JSON.parse(await readFile(file, "utf8"));
const catalog = await json(new URL("../../manifests/plugins/guoba-compat.json", import.meta.url));
const framework = await json(new URL("../../packages/manager-bridge/framework-pins.json", import.meta.url));
assert.deepEqual(await json(path.join(source, "source-pins.json")), await json(new URL("../../docs/evidence/phase-00/framework-source-pins.json", import.meta.url)));
assert.deepEqual(await json(path.join(source, "package-lock.json")), await json(new URL("../phase00/frameworks/probe-deps/package-lock.json", import.meta.url)));

async function copy(sourcePath, targetPath) {
  await cp(sourcePath, targetPath, { force: false, errorOnExist: true, recursive: true, filter: async entry => {
    const stat = await lstat(entry);
    assert.ok(!stat.isSymbolicLink() && (stat.isDirectory() || stat.isFile()), "verified source may not use links or special entries");
    return !["node_modules", "logs", "data", ".env"].includes(path.basename(entry));
  } });
}

for (const pin of catalog.sources) {
  test(`live Bridge reads and saves fixed upstream ${pin.id}`, { timeout: 45000 }, async context => {
    const pluginSource = path.join(source, pin.alias);
    const moduleDigest = hashBytes(await readFile(path.join(pluginSource, catalog.supportEntry)));
    assert.equal(moduleDigest, pin.sha256);
    assert.equal((await json(path.join(pluginSource, "package.json"))).version, pin.version);
    const isMiao = pin.id === "miao-plugin";
    if (isMiao) {
      assert.equal(execFileSync("git", ["-C", pluginSource, "rev-parse", "HEAD"], { encoding: "utf8", windowsHide: true }).trim(), pin.commit);
    }
    const flavor = isMiao ? "miao" : "trss";
    const frameworkSource = path.join(source, flavor);
    for (const [file, digest] of Object.entries(framework[flavor].files)) {
      assert.equal(hashBytes(await readFile(path.join(frameworkSource, file))), digest);
    }
    let host;
    const root = await scratch(context, source, () => host?.close());
    for (const name of ["lib", "config", "CHANGELOG.md", "package.json"]) await copy(path.join(frameworkSource, name), path.join(root, name));
    await mkdir(path.join(root, "config/config"), { recursive: true });
    await mkdir(path.join(root, "renderers"));
    await mkdir(path.join(root, "plugins"));
    const pluginRoot = path.join(root, "plugins", pin.pluginId);
    if (isMiao) {
      await mkdir(pluginRoot);
      for (const name of [".git", "components", "config", "models", "tools", "resources", "package.json", "CHANGELOG.md", catalog.supportEntry]) {
        await copy(path.join(pluginSource, name), path.join(pluginRoot, name));
      }
      await copy(path.join(frameworkSource, "plugins/genshin"), path.join(root, "plugins/genshin"));
    } else {
      await copy(pluginSource, pluginRoot);
      for (const name of ["oicq", "md5", "node-fetch"]) await copy(path.join(frameworkSource, "lib/modules", name), path.join(root, "node_modules", name));
    }
    const grant = { pluginId: pin.pluginId, sha256: pin.sha256, allowSecrets: false };
    host = await bridgeHost(context, { root, grants: [grant], framework: flavor, childEntry: `
      import { EventEmitter } from "node:events";
      import path from "node:path";
      import { pathToFileURL } from "node:url";
      const load = relative => import(pathToFileURL(path.resolve(relative)).href);
      (await load("lib/config/log.js")).default();
      if (${JSON.stringify(flavor)} === "trss") {
        const { default: BotClass } = await load("lib/bot.js");
        globalThis.Bot = new BotClass();
      } else {
        globalThis.Bot = new EventEmitter();
      }
      await load("lib/plugins/loader.js");
      setInterval(() => {}, 1000);`,
    });
    const request = await host.authenticate(await host.connection());
    const schema = result(await request("schema", grant));
    assert.equal(schema.fields.length, isMiao ? 35 : pin.id === "guoba-upstream" ? 11 : 6);
    assert.ok(schema.writable);
    const field = isMiao ? "rankNumber" : "base.loginInGroup";
    const before = result(await request("read", grant));
    const next = isMiao ? (before.values[field] === 13 ? 14 : 13) : !before.values[field];
    assert.equal(typeof before.values[field], isMiao ? "number" : "boolean");
    const changes = { [field]: next };
    assert.deepEqual(result(await request("validate", grant, { changes })), { valid: true, issues: [] });
    assert.deepEqual(result(await request("save", grant, { changes, revision: before.revision, allowSecrets: false })), { status: "saved", restart: "unknown" });
    const after = result(await request("read", grant));
    assert.equal(after.values[field], next);
    assert.notEqual(after.revision, before.revision);
    const persisted = await readFile(path.join(pluginRoot, isMiao ? "config/cfg.js" : "config/application.yaml"), "utf8");
    assert.match(persisted, isMiao ? new RegExp(`rankNumber\\s*[:=]\\s*${next}\\b`) : new RegExp(`loginInGroup:\\s*${next}\\b`));
    assert.equal(hashBytes(await readFile(path.join(pluginSource, catalog.supportEntry))), pin.sha256);
    console.log(JSON.stringify({ id: pin.id, commit: pin.commit, supportSha256: pin.sha256, framework: framework[flavor].commit, fields: schema.fields.length,
      field, before: before.values[field], after: next, persistedReadBack: true, guobaWeb: false, accountLogin: false, platform: process.platform, node: process.version }));
  });
}
