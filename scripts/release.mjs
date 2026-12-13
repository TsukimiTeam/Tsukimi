import assert from "node:assert/strict";
import { createHash, createPublicKey, sign, verify } from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const digest = bytes => createHash("sha256").update(bytes).digest("hex");
const domain = Buffer.from("tsukimi:release-acceptance:v1\0");
const shaPattern = /^[a-f0-9]{64}$/;
const commitPattern = /^[a-f0-9]{40}$/;
const versionPattern = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const filenamePattern = /^[a-zA-Z0-9][a-zA-Z0-9._-]{0,150}$/;

export const requiredChecks = [
  "automated-checks", "security-review", "license-review", "windows-requirements",
  "windows10-clean-install", "windows11-clean-install", "webview2-missing",
  "upgrade-data-migration", "uninstall-reinstall-data-retention", "portable-cross-volume",
  "miao-cold-install", "trss-cold-install", "multi-instance-background", "terminal-reconnect",
  "plugins-guoba", "backup-restore", "schedule-dst", "remote-rbac", "second-user-ipc",
  "isolation-files-processes", "isolation-ipv4-ipv6", "update-tamper-rollback", "failure-recovery",
  "ui-keyboard-dpi-motion", "miao-account", "trss-icqq", "onebot-v11", "qqbot", "qqguild", "telegram", "discord", "kook",
];

async function json(file) { return JSON.parse(await fs.readFile(file, "utf8")); }
async function writeJson(file, value) { await fs.writeFile(file, `${JSON.stringify(value, null, 2)}\n`, { flag: "wx" }); }

const testerPreviews = await json(path.join(root, "distribution/tester-previews.json"));

export async function releaseVersion() {
  const pkg = await json(path.join(root, "package.json"));
  assert.match(pkg.version, versionPattern, "Release packages require a plain X.Y.Z version");
  for (const name of ["Cargo.toml", "apps/desktop/Cargo.toml"]) {
    const source = await fs.readFile(path.join(root, name), "utf8");
    assert.equal(/^version\s*=\s*"([^"]+)"/m.exec(source)?.[1], pkg.version, `Version mismatch: ${name}`);
  }
  for (const name of ["apps/desktop/tauri.conf.json", "apps/frontend/package.json"]) {
    assert.equal((await json(path.join(root, name))).version, pkg.version, `Version mismatch: ${name}`);
  }
  return pkg.version;
}

export function expectedAssets(version) {
  assert.match(version, versionPattern);
  return [
    `tsukimi-${version}-windows-x64-portable.zip`, `tsukimi-${version}-windows-x64-setup.exe`,
    `tsukimi-${version}-windows-x64-tools.zip`, `tsukimi-${version}-source.tar.gz`,
    "tsukimi-desktop.exe", "tsukimi-daemon.exe", "SBOM.windows-x64.cdx.json",
    "NOTICE.txt", "THIRD-PARTY-LICENSES.txt", "LICENSE", "BUILDING.md",
  ];
}

async function fileBytes(directory, name, limit = 512 * 1024 * 1024) {
  assert.match(name, filenamePattern, "Only a flat artifact directory is accepted");
  assert.ok(!/^(con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(name), "Reserved filename");
  const file = path.join(directory, name);
  const stat = await fs.lstat(file);
  assert.ok(stat.isFile() && !stat.isSymbolicLink() && stat.size > 0 && stat.size <= limit, `Invalid artifact: ${name}`);
  assert.equal(await fs.realpath(file), path.resolve(file), "Artifact must not traverse links");
  const bytes = await fs.readFile(file);
  assert.equal(bytes.length, stat.size, "Artifact changed while reading");
  return bytes;
}

export async function collectCandidate(directory, commit) {
  assert.match(commit, commitPattern, "Candidate requires an actual source commit");
  const version = await releaseVersion();
  const repository = (await json(path.join(root, "distribution/repositories.json"))).application;
  const artifacts = [];
  for (const name of expectedAssets(version)) {
    const bytes = await fileBytes(directory, name);
    artifacts.push({ name, bytes: bytes.length, sha256: digest(bytes) });
  }
  const candidate = { format: "tsukimi.release-candidate.v1", repository, version, sourceCommit: commit,
    target: "x86_64-pc-windows-msvc", authenticode: false,
    updateFeed: process.env.TSUKIMI_DESKTOP_UPDATE_FEED || null,
    updatePublicKey: process.env.TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY || null,
    schemaVersion: Math.max(...(await fs.readdir(path.join(root, "crates/core/migrations"))).filter(name => /^\d+_.+\.sql$/.test(name)).map(name => Number(name.split("_")[0]))),
    protocolVersion: 1, artifacts };
  await writeJson(path.join(directory, "candidate.json"), candidate);
  const manifest = await fs.readFile(path.join(directory, "candidate.json"));
  await fs.writeFile(path.join(directory, "SHA256SUMS"), [...artifacts.map(item => `${item.sha256}  ${item.name}`), `${digest(manifest)}  candidate.json`, ""].join("\n"), { flag: "wx" });
  return candidate;
}

export async function verifyCandidate(directory, version, commit) {
  assert.match(version, versionPattern);
  assert.match(commit, commitPattern);
  const bytes = await fileBytes(directory, "candidate.json", 64 * 1024);
  const candidate = JSON.parse(bytes);
  const repositories = await json(path.join(root, "distribution/repositories.json"));
  assert.equal(candidate.format, "tsukimi.release-candidate.v1");
  assert.equal(candidate.repository, repositories.application);
  assert.equal(candidate.version, version);
  assert.equal(candidate.sourceCommit, commit);
  assert.equal(candidate.target, "x86_64-pc-windows-msvc");
  assert.equal(candidate.authenticode, false);
  assert.ok(Number.isInteger(candidate.schemaVersion) && candidate.schemaVersion > 0 && candidate.schemaVersion <= 1024);
  assert.equal(candidate.protocolVersion, 1);
  assert.deepEqual(candidate.artifacts.map(item => item.name), expectedAssets(version));
  assert.deepEqual((await fs.readdir(directory)).sort(), [...expectedAssets(version), "candidate.json", "SHA256SUMS"].sort(), "Unexpected/missing release files");
  for (const item of candidate.artifacts) {
    assert.match(item.sha256, shaPattern);
    const content = await fileBytes(directory, item.name);
    assert.equal(content.length, item.bytes, `${item.name}: size mismatch`);
    assert.equal(digest(content), item.sha256, `${item.name}: digest mismatch`);
  }
  const sums = [...candidate.artifacts.map(item => `${item.sha256}  ${item.name}`), `${digest(bytes)}  candidate.json`, ""].join("\n");
  assert.equal((await fileBytes(directory, "SHA256SUMS", 64 * 1024)).toString("utf8"), sums);
  return { candidate, sha256: digest(bytes) };
}

export async function verifyAcceptance(directory, evidenceDirectory, version, commit, publicKeyPem) {
  assert.ok(publicKeyPem, "Configure RELEASE_ACCEPTANCE_PUBLIC_KEY with the independent acceptance Ed25519 public key");
  const { candidate, sha256 } = await verifyCandidate(directory, version, commit);
  assert.equal(candidate.updateFeed, "https://tsukimiteam.github.io/Tsukim/updates/", "Full Windows release requires the configured official update channel");
  assert.match(candidate.updatePublicKey ?? "", shaPattern, "Missing compiled update trust key");
  const bytes = await fileBytes(evidenceDirectory, "acceptance.json", 256 * 1024);
  const signature = (await fileBytes(evidenceDirectory, "acceptance.sig", 130)).toString("utf8").trim();
  assert.match(signature, /^[a-f0-9]{128}$/);
  const key = createPublicKey(publicKeyPem);
  assert.equal(key.asymmetricKeyType, "ed25519");
  assert.ok(verify(null, Buffer.concat([domain, bytes]), key, Buffer.from(signature, "hex")), "Acceptance signature invalid");
  const receipt = JSON.parse(bytes);
  assert.equal(receipt.format, "tsukimi.release-acceptance.v1");
  assert.equal(receipt.sourceCommit, commit);
  assert.equal(receipt.repository, candidate.repository);
  assert.equal(receipt.version, version);
  assert.equal(receipt.candidateSha256, sha256, "Acceptance was for different bytes");
  assert.ok(typeof receipt.reviewer === "string" && receipt.reviewer.trim().length > 0);
  assert.ok(Number.isFinite(Date.parse(receipt.reviewedAt)) && Date.parse(receipt.reviewedAt) <= Date.now(), "Invalid review time");
  assert.deepEqual(receipt.checks.map(check => check.id).sort(), [...requiredChecks].sort(), "Every required check must be present once");
  for (const check of receipt.checks) {
    assert.equal(check.status, "passed", `Release blocked: ${check.id}`);
    assert.ok(typeof check.environment === "string" && check.environment.trim().length > 0, `Missing environment: ${check.id}`);
    assert.match(check.evidenceSha256, shaPattern);
    const evidence = await fileBytes(evidenceDirectory, check.evidenceFile, 8 * 1024 * 1024);
    assert.equal(digest(evidence), check.evidenceSha256, `Evidence mismatch: ${check.id}`);
  }
  return candidate;
}

export async function initializeAcceptance(directory, evidenceDirectory) {
  const manifest = JSON.parse(await fileBytes(directory, "candidate.json", 64 * 1024));
  const { candidate, sha256 } = await verifyCandidate(directory, manifest.version, manifest.sourceCommit);
  await fs.mkdir(evidenceDirectory, { recursive: true });
  await writeJson(path.join(evidenceDirectory, "acceptance.json"), {
    format: "tsukimi.release-acceptance.v1", repository: candidate.repository,
    version: candidate.version, sourceCommit: candidate.sourceCommit, candidateSha256: sha256,
    reviewer: "", reviewedAt: null,
    checks: requiredChecks.map(id => ({ id, status: "not-tested", environment: "", evidenceFile: `${id}.txt`, evidenceSha256: "" })),
  });
}

function gh(args) { return execFileSync("gh", args, { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 }); }

async function downloadCandidate(directory, commit) {
  assert.match(commit, commitPattern);
  const url = (await json(path.join(root, "distribution/repositories.json"))).application;
  const repository = new URL(url).pathname.slice(1);
  const runs = JSON.parse(gh(["api", `repos/${repository}/actions/workflows/windows-candidate.yml/runs?head_sha=${commit}&status=success&per_page=100`])).workflow_runs;
  for (const run of runs) {
    if (run.head_sha !== commit || run.head_repository?.full_name !== repository || !["push", "workflow_dispatch"].includes(run.event)) continue;
    const artifacts = JSON.parse(gh(["api", `repos/${repository}/actions/runs/${run.id}/artifacts?per_page=100`])).artifacts;
    if (!artifacts.some(item => item.name === `windows-candidate-${commit}` && !item.expired)) continue;
    gh(["run", "download", String(run.id), "--repo", repository, "--name", `windows-candidate-${commit}`, "--dir", directory]);
    return;
  }
  throw new Error("No successful, retained Windows candidate exists for the tagged commit. Build and accept this exact commit first.");
}

async function main() {
  const [command, directory, commit] = process.argv.slice(2);
  if (command === "download-latest") {
    const repository = new URL((await json(path.join(root, "distribution/repositories.json"))).application).pathname.slice(1);
    const latest = JSON.parse(gh(["api", `repos/${repository}/releases/latest`]));
    assert.ok(!latest.draft && !latest.prerelease);
    assert.match(latest.tag_name, /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/);
    gh(["release", "download", latest.tag_name, "--repo", repository, "--dir", directory]);
    if (process.env.GITHUB_OUTPUT) await fs.appendFile(process.env.GITHUB_OUTPUT, `tag=${latest.tag_name}\n`);
    return;
  }
  if (command === "version") { console.log(await releaseVersion()); return; }
  if (command === "channel") { console.log(testerPreviews.includes(await releaseVersion()) ? "preview" : "stable"); return; }
  if (command === "init-acceptance") { await initializeAcceptance(directory, commit); return; }
  if (command === "collect") { await collectCandidate(directory, commit); return; }
  if (command === "download") { await downloadCandidate(directory, commit); return; }
  if (command === "verify-preview") {
    const version = await releaseVersion();
    assert.ok(testerPreviews.includes(version), "Version must be an approved tester preview");
    assert.equal(process.env.GITHUB_REF_NAME, `v${version}`, "Tag does not match package versions");
    const { candidate } = await verifyCandidate(directory, version, commit);
    assert.equal(candidate.updateFeed, null, "Tester preview must not contain an update feed");
    assert.equal(candidate.updatePublicKey, null, "Tester preview must not contain an update key");
    console.log(`Verified ${version} preview: source, attachment hashes and disabled updates`);
    return;
  }
  if (command === "verify") {
    const version = await releaseVersion();
    assert.ok(!testerPreviews.includes(version), "Tester previews use the separate prerelease workflow");
    assert.equal(process.env.GITHUB_REF_NAME, `v${version}`, "Tag does not match package versions");
    await verifyAcceptance(directory, process.env.RELEASE_EVIDENCE_DIRECTORY, version, commit, process.env.RELEASE_ACCEPTANCE_PUBLIC_KEY);
    console.log(`Verified ${version}: source, assets, checksums and independently signed acceptance`);
    return;
  }
  if (command === "sign-acceptance") {
    // Explicit local file paths; neither the key nor its bytes are emitted.
    const privateKey = await fs.readFile(commit);
    const bytes = await fileBytes(directory, "acceptance.json", 256 * 1024);
    const signature = sign(null, Buffer.concat([domain, bytes]), privateKey);
    await fs.writeFile(path.join(directory, "acceptance.sig"), `${signature.toString("hex")}\n`, { flag: "wx" });
    return;
  }
  throw new Error("Usage: release.mjs version/channel | collect/download/verify/verify-preview DIRECTORY COMMIT | init-acceptance CANDIDATE_DIRECTORY EVIDENCE_DIRECTORY | sign-acceptance EVIDENCE_DIRECTORY PRIVATE_KEY_FILE | download-latest DIRECTORY");
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await main();
}
