import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile, realpath } from 'node:fs/promises';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const [sourceInput, flavor, state] = process.argv.slice(2);
assert.ok(['miao', 'trss'].includes(flavor));
assert.ok(['enabled', 'inactive'].includes(state));
const alias = flavor === 'miao' ? 'Miao 月见' : 'TRSS 月见';
const temporary = await realpath(tmpdir());
const source = await realpath(sourceInput);
const project = await realpath(process.cwd());
assert.equal(path.basename(source), alias);
assert.equal(path.basename(project), alias);
assert.equal(path.dirname(path.dirname(source)), temporary);
assert.equal(path.dirname(path.dirname(project)), temporary);
assert.match(path.basename(path.dirname(source)), /^t3f-[a-zA-Z0-9]+$/);
assert.match(path.basename(path.dirname(project)), /^t5p-月见-[a-zA-Z0-9]+$/);

const pins = JSON.parse(await readFile(new URL('../../packages/manager-bridge/framework-pins.json', import.meta.url), 'utf8'));
for (const [relative, digest] of Object.entries(pins[flavor].files)) {
  assert.equal(createHash('sha256').update(await readFile(path.join(project, relative))).digest('hex'), digest);
}
const lock = flavor === 'miao' ? 'b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76' : '1681495e8dbd6680163bc960c537cd4a27c80ccf69680f9e390ff87e53c767f3';
assert.equal(createHash('sha256').update(await readFile(path.join(source, 'pnpm-lock.yaml'))).digest('hex'), lock);
const projectModules = pathToFileURL(`${project}${path.sep}`).href;
const sourceManifest = pathToFileURL(path.join(source, 'package.json')).href;
const companionModules = pathToFileURL(`${path.join(project, 'plugins', 'miao-plugin')}${path.sep}`).href;
const sourceCompanion = pathToFileURL(path.join(source, 'plugins', 'miao-plugin', 'package.json')).href;
const testedPlugin = pathToFileURL(`${path.join(project, 'plugins', 'planet-plugin')}${path.sep}`).href;
registerHooks({
  resolve(specifier, context, nextResolve) {
    const bare = !/^(?:\.|\/|#|[a-z][a-z\d+.-]*:)/i.test(specifier);
    const resolution = bare && context.parentURL?.startsWith(projectModules)
      ? nextResolve(specifier, { ...context, parentURL: context.parentURL.startsWith(companionModules) ? sourceCompanion : sourceManifest })
      : nextResolve(specifier, context);
    assert.ok(!resolution.url.startsWith(testedPlugin), 'Enumeration must not import the installed plugin');
    return resolution;
  },
});

const load = relative => import(pathToFileURL(path.join(project, relative)).href);
(await load('lib/config/log.js')).default();
if (flavor === 'trss') {
  const { default: BotClass } = await load('lib/bot.js');
  globalThis.Bot = new BotClass();
}
const { default: loader } = await load('lib/plugins/loader.js');
const candidates = (await loader.getPlugins()).map(candidate => candidate.name).sort();
assert.deepEqual(candidates, (state === 'enabled' ? ['planet-plugin', '测试脚本/sample.js'] : ['测试脚本/sample.js']).sort());
process.stdout.write(`${JSON.stringify({ framework: flavor, commit: pins[flavor].commit, state, candidates, catalogPluginImports: false, accountLogin: false, node: process.version })}\n`, () => process.exit(0));
