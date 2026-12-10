import assert from 'node:assert/strict';
import { realpath, readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';
import { createInterface } from 'node:readline';
import { createRequire } from 'node:module';
import { createServer } from 'node:net';
import path from 'node:path';

const project = await realpath(process.cwd());
assert(path.basename(path.dirname(project)).startsWith('t3f-'));
assert.equal(path.basename(project), 'Miao 月见');
const lock = await readFile(path.join(project, 'pnpm-lock.yaml'));
assert.equal(createHash('sha256').update(lock).digest('hex'), 'b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76');
const loadDependency = createRequire(path.join(project, 'package.json'));
const settings = loadDependency('yaml').parse(await readFile(path.join(project, 'config/config/bot.yaml'), 'utf8'));
const probes = {};
for (const host of ['127.0.0.1', '::1']) {
  probes[host] = await new Promise(resolve => {
    const listener = createServer();
    listener.once('error', error => resolve(error.code));
    listener.once('listening', () => listener.close(() => resolve('unexpected_free')));
    listener.listen({ host, port: settings.restart_port, exclusive: true });
  });
}
console.log(`MIAO_HANDOFF_PREFLIGHT ${JSON.stringify({ cwd: process.cwd(), restartPort: settings.restart_port, probes })}`);
await import(pathToFileURL(path.join(project, 'app.js')).href);
const { default: loader } = await import(pathToFileURL(path.join(project, 'lib/plugins/loader.js')).href);
assert.equal(globalThis.Bot.uin, 88888);
console.log('MIAO_LOCAL_COMMAND_FIXTURE_READY noAccount=true productionEntrypointImported=true');
const input = createInterface({ input: process.stdin, terminal: false });
for await (const text of input) {
  assert(['#重启', '#停机'].includes(text));
  await loader.deal({
    test: true,
    self_id: globalThis.Bot.uin,
    user_id: 'tsukimi-local-fixture',
    post_type: 'message',
    message_type: 'private',
    sub_type: 'friend',
    message: [{ type: 'text', text }],
    raw_message: text,
    sender: { nickname: 'Tsukimi local command fixture' },
    reply: async message => console.log(`MIAO_LOCAL_REPLY ${String(message)}`),
  });
  console.log(`MIAO_LOCAL_COMMAND_COMPLETE ${text}`);
}
