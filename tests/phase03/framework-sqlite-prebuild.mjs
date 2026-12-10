import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';
import { realpath, readFile, writeFile, mkdir, lstat } from 'node:fs/promises';
import { gunzipSync } from 'node:zlib';
import path from 'node:path';

const trial = await realpath(process.argv[2]);
assert(path.basename(trial).startsWith('t3f-'));
const project = await realpath(path.join(trial, 'Miao 月见'));
assert.equal(path.dirname(project), trial);
const loadDependency = createRequire(path.join(project, 'package.json'));
const sqlitePackage = await realpath(path.dirname(loadDependency.resolve('sqlite3/package.json')));
assert(sqlitePackage.startsWith(project + path.sep));
const metadata = JSON.parse(await readFile(path.join(sqlitePackage, 'package.json'), 'utf8'));
assert.equal(metadata.version, '6.0.1');
assert.equal(metadata.repository.url, 'https://github.com/TryGhost/node-sqlite3.git');
const lockBefore = await readFile(path.join(project, 'pnpm-lock.yaml'));
const asset = 'sqlite3-v6.0.1-napi-v6-win32-x64.tar.gz';
const expected = 'e0bbbb6e43b45378e6d6e2c5cc096e61e4c8932dbc2d2c9c08b8e3aaa80c9adf';
const release = 'https://github.com/TryGhost/node-sqlite3/releases/expanded_assets/v6.0.1';
const source = `https://github.com/TryGhost/node-sqlite3/releases/download/v6.0.1/${asset}`;
async function download(address, maximum) {
  for (let redirect = 0; redirect < 5; redirect++) {
    const parsed = new URL(address);
    assert.equal(parsed.protocol, 'https:');
    assert(['github.com', 'release-assets.githubusercontent.com'].includes(parsed.hostname));
    const response = await fetch(address, { redirect: 'manual', signal: AbortSignal.timeout(45000) });
    if ([301, 302, 303, 307, 308].includes(response.status)) {
      address = new URL(response.headers.get('location'), address).href;
      await response.body.cancel();
      continue;
    }
    assert.equal(response.status, 200);
    const chunks = [];
    let size = 0;
    for await (const chunk of response.body) {
      size += chunk.length;
      assert(size <= maximum);
      chunks.push(chunk);
    }
    return Buffer.concat(chunks);
  }
  throw new Error('Release redirect budget exhausted');
}
const fromCache = process.argv[3] === '--cached-official-release';
const cache = path.join(project, '.git/tsukimi-prebuild-review');
const html = (fromCache ? await readFile(path.join(cache, 'release.html')) : await download(release, 1024 * 1024)).toString('utf8');
const item = html.split('<li ').find(part => part.includes(asset));
assert(item && item.split('</li>')[0].includes(`sha256:${expected}`));
const archive = fromCache ? await readFile(path.join(cache, asset)) : await download(source, 8 * 1024 * 1024);
assert(archive.length <= 8 * 1024 * 1024);
assert.equal(createHash('sha256').update(archive).digest('hex'), expected);
const sqliteRequire = createRequire(path.join(sqlitePackage, 'package.json'));
const { Parser } = sqliteRequire('tar');
let binary;
await new Promise((resolve, reject) => {
  const parser = new Parser({ strict: true });
  parser.on('entry', entry => {
    try {
      assert(['build', 'build/', 'build/Release', 'build/Release/', 'build/Release/node_sqlite3.node'].includes(entry.path));
      if (entry.type === 'Directory') { entry.resume(); return; }
      assert.equal(entry.type, 'File');
      assert.equal(entry.path, 'build/Release/node_sqlite3.node');
      assert(!binary && entry.size < 20 * 1024 * 1024);
      const chunks = [];
      entry.on('data', chunk => chunks.push(chunk));
      entry.on('end', () => { binary = Buffer.concat(chunks); });
    } catch (error) { reject(error); entry.resume(); }
  });
  parser.on('error', reject);
  parser.on('end', resolve);
  parser.end(gunzipSync(archive, { maxOutputLength: 24 * 1024 * 1024 }));
});
assert(binary && binary.length > 0);
const build = path.join(sqlitePackage, 'build');
assert.equal(await lstat(build).then(() => true, error => error.code === 'ENOENT' ? false : Promise.reject(error)), false);
await mkdir(path.join(build, 'Release'), { recursive: true });
await writeFile(path.join(build, 'Release/node_sqlite3.node'), binary, { flag: 'wx' });
assert.deepEqual(await readFile(path.join(project, 'pnpm-lock.yaml')), lockBefore);
const evidence = {
  source, release, sha256: expected, archiveBytes: archive.length,
  binarySha256: createHash('sha256').update(binary).digest('hex'), binaryBytes: binary.length,
  sqliteVersion: metadata.version, license: metadata.license, node: process.version,
  target: sqlitePackage, lockUnchanged: true, lifecycleScriptsExecuted: false,
  officialReleaseTransport: fromCache ? 'PowerShell Invoke-WebRequest platform proxy; archive SHA-256 rechecked here' : 'Node fetch',
  explicitAction: 'Verified official prebuild binary added only to this owned trial; no node-gyp fallback',
};
await writeFile(path.join(project, '.git/tsukimi-sqlite-prebuild.json'), JSON.stringify(evidence, null, 2), { flag: 'wx' });
console.log(JSON.stringify(evidence));
