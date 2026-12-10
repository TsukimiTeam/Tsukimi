import { createHash } from 'node:crypto';
import { readFile, readdir, lstat, mkdir, realpath } from 'node:fs/promises';
import path from 'node:path';
import { spawn } from 'node:child_process';

const [trialInput, alias, pnpmInput] = process.argv.slice(2);
if (!trialInput || !['TRSS 月见', 'Miao 月见'].includes(alias) || !pnpmInput || !path.isAbsolute(trialInput) || !path.isAbsolute(pnpmInput)) {
  throw new Error('Usage: node framework-install-trial.mjs <absolute owned trial root> <TRSS 月见|Miao 月见> <absolute pnpm JavaScript entry>');
}
const trial = await realpath(trialInput);
if (!['tsukimi-phase03-月见 中文 -', 't3f-'].some(prefix => path.basename(trial).startsWith(prefix))) throw new Error('Owned Phase 03 trial root required');
const project = await realpath(path.join(trial, alias));
if (path.dirname(project) !== trial) throw new Error('Project escaped trial root');
const pnpm = await realpath(pnpmInput);
if (!['pnpm.mjs', 'pnpm.cjs', 'pnpm.js'].includes(path.basename(pnpm))) throw new Error('Direct pnpm entry required');
const checkpoint = JSON.parse(await readFile(path.join(project, '.git/tsukimi-install-lock.json'), 'utf8'));
if (checkpoint.phase !== 'candidate_lock_review_required' || checkpoint.target !== project || checkpoint.scriptsExecuted) throw new Error('Reviewed candidate checkpoint required');
const digest = async filename => createHash('sha256').update(await readFile(path.join(project, filename))).digest('hex');
const before = await digest('pnpm-lock.yaml');
if (before !== checkpoint.dependencyLockSha256) throw new Error('Candidate lock changed');
const home = path.join(project, '.git/tsukimi-dependency-home');
await mkdir(home, { recursive: true });
const environment = {};
for (const name of ['SystemRoot', 'WINDIR', 'TEMP', 'TMP', 'TMPDIR']) if (process.env[name]) environment[name] = process.env[name];
for (const name of ['HOME', 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA', 'XDG_DATA_HOME', 'XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'PNPM_HOME']) environment[name] = home;
Object.assign(environment, {
  LANG: 'C.UTF-8', LC_ALL: 'C.UTF-8',
  npm_config_manage_package_manager_versions: 'false',
  npm_config_userconfig: path.join(home, 'npmrc'),
  npm_config_globalconfig: path.join(home, 'npmrc'),
  npm_config_registry: 'https://registry.npmjs.org/', npm_config_strict_ssl: 'true',
  PUPPETEER_SKIP_DOWNLOAD: 'true',
});
const args = [pnpm, 'install', '--frozen-lockfile', '--ignore-scripts', '--ignore-pnpmfile', '--store-dir', path.join(home, 'store')];
if (process.env.TSUKIMI_TRIAL_COPY_PACKAGES === '1') args.push('--package-import-method=copy');
console.log(JSON.stringify({ phase: 'frozen_dependency_trial', alias, node: process.version, lockSha256: before, scripts: false, project }));
const child = spawn(process.execPath, args, { cwd: project, env: environment, shell: false, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
let total = 0;
for (const stream of [child.stdout, child.stderr]) stream.on('data', bytes => {
  total += bytes.length;
  if (total > 1024 * 1024) child.kill();
  else process.stdout.write(bytes);
});
const timeout = setTimeout(() => child.kill(), 240000);
const code = await new Promise((resolve, reject) => { child.once('exit', resolve); child.once('error', reject); });
clearTimeout(timeout);
if (await digest('pnpm-lock.yaml') !== before) throw new Error('Frozen install changed the approved lock');
const storePath = path.join(project, 'node_modules/.pnpm');
const native = [];
for (const filename of await readdir(storePath).catch(() => [])) {
  if (!['sqlite3@', '@karinjs+sqlite3@', '@karinjs+sqlite3-win32', 'classic-level@', 'puppeteer@'].some(prefix => filename.startsWith(prefix))) continue;
  const folder = path.join(storePath, filename, 'node_modules');
  for (const dependency of await readdir(folder)) {
    const namespace = path.join(folder, dependency);
    const names = dependency.startsWith('@') ? (await readdir(namespace)).map(name => path.join(namespace, name)) : [namespace];
    for (const name of names) {
      const info = await lstat(name);
      if (!info.isDirectory() || info.isSymbolicLink()) continue;
      const packageText = await readFile(path.join(name, 'package.json'), 'utf8').catch(() => null);
      if (packageText === null) { native.push({ package: name, state: 'incomplete' }); continue; }
      const metadata = JSON.parse(packageText);
      if (!['sqlite3', '@karinjs/sqlite3', 'classic-level', 'puppeteer'].includes(metadata.name) && !metadata.name.startsWith('@karinjs/sqlite3-win32')) continue;
      native.push({ name: metadata.name, version: metadata.version, engines: metadata.engines, scripts: metadata.scripts, package: name });
    }
  }
}
console.log(JSON.stringify({ phase: 'frozen_dependency_result', alias, code, lockUnchanged: true, lifecycleScripts: false, native }));
process.exitCode = code === 0 ? 0 : 1;
