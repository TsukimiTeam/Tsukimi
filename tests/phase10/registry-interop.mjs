import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { generateKeyPairSync } from "node:crypto";
import { mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { pathToFileURL } from "node:url";

assert.equal(process.argv.length, 4, "Supply the Rust verifier executable and independent Registry checkout");
const check = resolve(process.argv[2]);
const registryRoot = await realpath(process.argv[3]);
const { collect, encode, signFile } = await import(pathToFileURL(join(registryRoot, "scripts/lib.mjs")).href);
const parent = await realpath(tmpdir());
const trial = await mkdtemp(join(parent, "tsukimi-registry-interop-"));
try {
  const generatedAt = Math.floor(Date.now() / 1000) - 5;
  const header = { registryId: "interop-isolated-test", keyId: "key-test", sequence: 9, generatedAt, expiresAt: generatedAt + 86400 };
  const registry = await collect(registryRoot, header);
  const legacy = { ...registry, schemaVersion: 1 };
  delete legacy.advisories;
  delete legacy.withdrawals;
  const fixture = { id: "interop-only", name: "Inert interop fixture", url: "https://github.com/fixture/inert", javascript: false, description: "Isolated test data", categories: ["test"] };
  const advisory = { id: "interop-alert", plugin: fixture.id, at: generatedAt, by: "test signer", reason: "exercise signed negative decisions", evidence: "isolated fixture", scope: { commit: "a".repeat(40) } };
  const withAdvisory = { ...registry, sequence: 10, plugins: [...registry.plugins, fixture], advisories: [...registry.advisories, advisory] };
  const multiSource = { ...withAdvisory, sequence: 11, plugins: [...registry.plugins, { ...fixture, sources: [{ id: "gitee", url: "https://gitee.com/fixture/inert" }] }], advisories: [...withAdvisory.advisories, { ...advisory, id: "interop-source-alert", scope: { targets: [{ sourceId: "gitee", evidence: "isolated source fixture", scope: advisory.scope }] } }] };
  const verificationPath = join(trial, "owner-policy.json");
  const keys = generateKeyPairSync("ed25519");
  const publicKey = Buffer.from(keys.publicKey.export({ format: "jwk" }).x, "base64url").toString("hex");
  await writeFile(verificationPath, JSON.stringify({ registryId: header.registryId, url: "https://registry.example.invalid/registry.json", keys: [{ id: header.keyId, publicKey, notBefore: generatedAt - 100, notAfter: generatedAt + 86400 }] }));
  for (const manifest of [legacy, { ...withAdvisory, schemaVersion: 2 }, multiSource]) {
    const registryPath = join(trial, `v${manifest.schemaVersion}.json`);
    const original = encode(manifest);
    await writeFile(registryPath, original);
    await signFile(registryPath, keys.privateKey.export({ type: "pkcs8", format: "pem" }));
    const verify = () => spawnSync(check, [verificationPath, registryPath, `${registryPath}.sig`], { encoding: "utf8", windowsHide: true });
    const good = verify();
    assert.equal(good.status, 0, good.error?.message ?? good.stderr);
    assert.ok(good.stdout.includes(`interop-isolated-test: signed sequence ${manifest.sequence}`));
    await writeFile(registryPath, Buffer.concat([original, Buffer.from(" ")]));
    const tampered = verify();
    assert.notEqual(tampered.status, 0);
    assert.match(tampered.stderr, /REGISTRY_SIGNATURE_INVALID/);
    await writeFile(registryPath, original);
  }
  const verifyHistory = (next, previous) => spawnSync(check, [verificationPath, next, `${next}.sig`, previous, `${previous}.sig`], { encoding: "utf8", windowsHide: true });
  const legacyPath = join(trial, "v1.json");
  const secondPath = join(trial, "v2.json");
  const thirdPath = join(trial, "v3.json");
  for (const [next, previous] of [[secondPath, legacyPath], [thirdPath, secondPath], [thirdPath, legacyPath]]) {
    const result = verifyHistory(next, previous);
    assert.equal(result.status, 0, result.error?.message ?? result.stderr);
    const publisher = spawnSync(process.execPath, [join(registryRoot, "scripts/successor.mjs"), previous, next], { encoding: "utf8", windowsHide: true });
    assert.equal(publisher.status, 0, publisher.stderr);
  }
  const withdrawn = { ...multiSource, sequence: 12, withdrawals: [...multiSource.withdrawals, ...multiSource.advisories.filter((entry) => entry.plugin === fixture.id).map((entry) => ({ id: `withdraw-${entry.id}`, advisory: entry.id, at: generatedAt, by: "test signer", reason: "inert test complete" }))] };
  const withdrawnPath = join(trial, "withdrawn.json");
  await writeFile(withdrawnPath, encode(withdrawn));
  await signFile(withdrawnPath, keys.privateKey.export({ type: "pkcs8", format: "pem" }));
  const withdrawal = verifyHistory(withdrawnPath, thirdPath);
  assert.equal(withdrawal.status, 0, withdrawal.stderr);
  assert.match(withdrawal.stdout, /Accepted successor/);
  for (const [next, previous] of [[thirdPath, withdrawnPath], [thirdPath, thirdPath], [legacyPath, thirdPath]]) {
    const replay = verifyHistory(next, previous);
    assert.notEqual(replay.status, 0);
    assert.match(replay.stderr, /REGISTRY_REPLAY/);
  }
  console.log("Rust and Registry CLI verified v1-to-v2-to-v3 history, signed withdrawals and replay rejection.");
  console.log("Rust verified independent Registry v1, v2 and v3 signatures and rejected altered bytes in all formats.");
} finally {
  const actual = await realpath(trial);
  assert.equal(actual, trial);
  assert.equal(dirname(actual), parent);
  await rm(trial, { recursive: true });
}
