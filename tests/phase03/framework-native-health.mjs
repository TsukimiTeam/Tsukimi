import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { realpath, readFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';

const trial = await realpath(process.argv[2]);
assert(path.basename(trial).startsWith('t3f-'));
let failures = 0;
for (const alias of ['TRSS 月见', 'Miao 月见']) {
  const project = await realpath(path.join(trial, alias));
  assert.equal(path.dirname(project), trial);
  const loadDependency = createRequire(path.join(project, 'package.json'));
  const lock = await readFile(path.join(project, 'pnpm-lock.yaml'));
  const record = {
    project, node: process.version,
    lockSha256: createHash('sha256').update(lock).digest('hex'),
  };
  try {
    const sqlite = loadDependency('sqlite3');
    const database = new sqlite.Database(':memory:');
    const row = await new Promise((resolve, reject) => {
      database.get('SELECT ? AS value, sqlite_version() AS version', ['月见 原生验证'], (error, result) => {
        if (error) reject(error);
        else resolve(result);
      });
    });
    assert.equal(row.value, '月见 原生验证');
    await new Promise((resolve, reject) => database.close(error => error ? reject(error) : resolve()));
    record.sqlite = { loadable: true, sqliteVersion: row.version, actualChineseQuery: true };
  } catch (error) {
    failures++;
    record.sqlite = { loadable: false, error: String(error.message) };
  }
  if (alias.startsWith('TRSS')) {
    try {
      const { Level } = loadDependency('level');
      const database = new Level(path.join(project, '.git', `tsukimi-native-level-${Date.now()}`));
      await database.put('月见', '独立数据');
      assert.equal(await database.get('月见'), '独立数据');
      await database.close();
      record.level = { loadable: true, actualWriteRead: true };
    } catch (error) {
      failures++;
      record.level = { loadable: false, error: String(error.message) };
    }
  }
  console.log(JSON.stringify(record));
}
process.exitCode = failures ? 1 : 0;
