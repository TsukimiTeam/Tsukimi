import assert from "node:assert/strict";
import { createPrivateKey, createPublicKey, sign } from "node:crypto";
import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { verifyAcceptance } from "./release.mjs";

export function signedUpdateManifests(candidate, privateKeyPem, publicKeyHex, now = Math.floor(Date.now() / 1000)) {
  const key = createPrivateKey(privateKeyPem);
  assert.equal(key.asymmetricKeyType, "ed25519");
  const publicDer = createPublicKey(key).export({ format: "der", type: "spki" });
  assert.equal(publicDer.subarray(-32).toString("hex"), publicKeyHex, "Update private key must match the public key compiled into the accepted candidate");
  assert.equal(candidate.updatePublicKey, publicKeyHex);
  assert.equal(candidate.updateFeed, "https://tsukimiteam.github.io/Tsukim/updates/");
  const image = name => {
    const item = candidate.artifacts.find(artifact => artifact.name === name);
    assert.ok(item && item.bytes >= 2 && item.bytes <= 128 * 1024 * 1024);
    return { bytes: item.bytes, sha256: item.sha256 };
  };
  return ["installed", "portable"].map(flavor => {
    const manifest = { format: "tsukimi.desktop-update.v1", channel: "stable", target: candidate.target, flavor,
      version: candidate.version, issuedAt: now, expiresAt: now + 21 * 86400,
      schemaVersion: candidate.schemaVersion, protocolVersion: candidate.protocolVersion,
      desktop: image("tsukimi-desktop.exe"), daemon: image("tsukimi-daemon.exe") };
    const bytes = Buffer.from(`${JSON.stringify(manifest)}\n`);
    const signature = sign(null, Buffer.concat([Buffer.from("tsukimi:desktop-update:v1\0"), bytes]), key).toString("hex");
    return { flavor, bytes, signature };
  });
}

async function main() {
  const [directory, evidence, output] = process.argv.slice(2);
  const candidate = JSON.parse(await fs.readFile(path.join(directory, "candidate.json"), "utf8"));
  await verifyAcceptance(directory, evidence, candidate.version, candidate.sourceCommit, process.env.RELEASE_ACCEPTANCE_PUBLIC_KEY);
  const manifests = signedUpdateManifests(candidate, process.env.DESKTOP_UPDATE_PRIVATE_KEY, process.env.TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY);
  for (const manifest of manifests) {
    const destination = path.join(output, "updates", manifest.flavor);
    await fs.mkdir(destination, { recursive: true });
    await fs.writeFile(path.join(destination, "manifest.json"), manifest.bytes, { flag: "wx" });
    await fs.writeFile(path.join(destination, "manifest.sig"), `${manifest.signature}\n`, { flag: "wx" });
  }
  await fs.writeFile(path.join(output, "index.html"), '<!doctype html><meta charset="utf-8"><title>Tsukimi updates</title><a href="https://github.com/TsukimiTeam/Tsukim/releases">Tsukimi releases</a>\n', { flag: "wx" });
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main();
