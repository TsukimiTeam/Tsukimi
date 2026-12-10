import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { cp, lstat, mkdir, readFile, readdir, realpath, symlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";

const [sourceInput, targetInput] = process.argv.slice(2);
const source = await realpath(sourceInput);
const target = await realpath(targetInput);
const temp = await realpath(tmpdir());
assert.ok(source.startsWith(temp + path.sep) && path.basename(source).startsWith("t3f-"));
assert.ok(target.startsWith(temp + path.sep) && path.basename(target).startsWith("t4b-"));
assert.deepEqual(await readdir(target), []);
const pins = JSON.parse(await readFile(new URL("../../packages/manager-bridge/framework-pins.json", import.meta.url), "utf8"));
const locks = {
  trss: "1681495e8dbd6680163bc960c537cd4a27c80ccf69680f9e390ff87e53c767f3",
  miao: "b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76",
};
const digest = async file => createHash("sha256").update(await readFile(file)).digest("hex");

for (const [flavor, alias] of [["trss", "TRSS 月见"], ["miao", "Miao 月见"]]) {
  const upstream = path.join(source, alias);
  const project = path.join(target, alias);
  assert.equal(await realpath(upstream), upstream);
  assert.equal(await digest(path.join(upstream, "pnpm-lock.yaml")), locks[flavor]);
  for (const [file, expected] of Object.entries(pins[flavor].files)) assert.equal(await digest(path.join(upstream, file)), expected);
  await mkdir(project);
  const filter = async original => {
    if ([".git", "node_modules", "logs", "temp", "data", ".env"].includes(path.basename(original))) return false;
    const metadata = await lstat(original);
    assert.ok(!metadata.isSymbolicLink() && (metadata.isFile() || metadata.isDirectory()), "Refuse to copy a link or special file");
    return true;
  };
  const sources = ["app.js", "package.json", "pnpm-lock.yaml", "lib", "plugins", "renderers", "resources", "config/default_config"];
  if (flavor === "miao") sources.push("config/pm2");
  for (const relative of sources) {
    await cp(path.join(upstream, relative), path.join(project, relative), { recursive: true, force: false, errorOnExist: true, filter });
  }
  const modules = path.join(upstream, "node_modules");
  assert.equal(await realpath(modules), modules);
  await symlink(modules, path.join(project, "node_modules"), "junction");
  if (flavor === "miao") {
    const pluginModules = path.join(upstream, "plugins/miao-plugin/node_modules");
    try {
      assert.equal(await realpath(pluginModules), pluginModules);
      await symlink(pluginModules, path.join(project, "plugins/miao-plugin/node_modules"), "junction");
    } catch (error) {
      if (error.code !== "ENOENT") throw error;
    }
  }
  await mkdir(path.join(project, "config/config"));
  console.log(JSON.stringify({ flavor, commit: pins[flavor].commit, checkedSourceFiles: Object.keys(pins[flavor].files).length, frozenLockVerified: true }));
}
