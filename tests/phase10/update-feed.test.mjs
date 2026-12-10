import assert from "node:assert/strict";
import { test } from "node:test";
import { generateKeyPairSync, verify } from "node:crypto";
import { signedUpdateManifests } from "../../scripts/update-feed.mjs";

test("update index signs exact existing protocol bytes with the compiled trust key", () => {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const key = publicKey.export({ type: "spki", format: "der" }).subarray(-32).toString("hex");
  const candidate = { version: "0.1.0", target: "x86_64-pc-windows-msvc", schemaVersion: 14, protocolVersion: 1,
    updateFeed: "https://tsukimiteam.github.io/Tsukim/updates/", updatePublicKey: key,
    artifacts: ["tsukimi-desktop.exe", "tsukimi-daemon.exe"].map(name => ({ name, bytes: 512, sha256: "a".repeat(64) })) };
  const pem = privateKey.export({ type: "pkcs8", format: "pem" });
  const outputs = signedUpdateManifests(candidate, pem, key, 1000);
  assert.deepEqual(outputs.map(item => item.flavor), ["installed", "portable"]);
  for (const output of outputs) {
    const manifest = JSON.parse(output.bytes);
    assert.equal(manifest.expiresAt - manifest.issuedAt, 21 * 86400);
    assert.equal(manifest.version, "0.1.0");
    const message = Buffer.concat([Buffer.from("tsukimi:desktop-update:v1\0"), output.bytes]);
    assert.ok(verify(null, message, publicKey, Buffer.from(output.signature, "hex")));
    assert.equal(verify(null, Buffer.concat([message, Buffer.from(" ")]), publicKey, Buffer.from(output.signature, "hex")), false);
  }
  assert.throws(() => signedUpdateManifests(candidate, pem, "b".repeat(64)), /match the public key/);
  assert.throws(() => signedUpdateManifests({ ...candidate, updatePublicKey: "c".repeat(64) }, pem, key));
});
