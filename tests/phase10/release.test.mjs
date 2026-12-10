import assert from "node:assert/strict";
import { test } from "node:test";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { collectCandidate, expectedAssets, initializeAcceptance, releaseVersion, requiredChecks, verifyAcceptance, verifyCandidate } from "../../scripts/release.mjs";

const sha = bytes => createHash("sha256").update(bytes).digest("hex");
test("release gate binds independent acceptance to the exact commit and every artifact", async () => {
  const root = await fs.mkdtemp(path.join(await fs.realpath(os.tmpdir()), "tsukimi-release-test-"));
  const previousFeed = process.env.TSUKIMI_DESKTOP_UPDATE_FEED;
  const previousKey = process.env.TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY;
  try {
    process.env.TSUKIMI_DESKTOP_UPDATE_FEED = "https://tsukimiteam.github.io/Tsukim/updates/";
    process.env.TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY = "d".repeat(64);
    const candidate = path.join(root, "candidate");
    const evidence = path.join(root, "evidence");
    await fs.mkdir(candidate); await fs.mkdir(evidence);
    const version = await releaseVersion();
    const commit = "a".repeat(40);
    for (const name of expectedAssets(version)) await fs.writeFile(path.join(candidate, name), `test fixture ${name}`);
    const inventory = await collectCandidate(candidate, commit);
    const draft = path.join(root, "draft");
    await initializeAcceptance(candidate, draft);
    const template = JSON.parse(await fs.readFile(path.join(draft, "acceptance.json")));
    assert.ok(template.checks.every(check => check.status === "not-tested" && !check.evidenceSha256));
    assert.equal(template.reviewedAt, null);
    await assert.rejects(initializeAcceptance(candidate, draft), /EEXIST/);
    const { publicKey, privateKey } = generateKeyPairSync("ed25519");
    const key = publicKey.export({ type: "spki", format: "pem" });
    const report = "Test-only evidence: no product acceptance asserted.\n";
    await fs.writeFile(path.join(evidence, "test.log"), report);
    const receipt = { format: "tsukimi.release-acceptance.v1", repository: inventory.repository, version, sourceCommit: commit,
      candidateSha256: sha(await fs.readFile(path.join(candidate, "candidate.json"))), reviewer: "test fixture", reviewedAt: new Date().toISOString(),
      checks: requiredChecks.map(id => ({ id, status: "passed", environment: "unit-test fixture", evidenceFile: "test.log", evidenceSha256: sha(report) })) };
    const saveReceipt = async () => {
      const bytes = Buffer.from(JSON.stringify(receipt));
      await fs.writeFile(path.join(evidence, "acceptance.json"), bytes);
      await fs.writeFile(path.join(evidence, "acceptance.sig"), sign(null, Buffer.concat([Buffer.from("tsukimi:release-acceptance:v1\0"), bytes]), privateKey).toString("hex"));
    };
    await saveReceipt();
    await verifyAcceptance(candidate, evidence, version, commit, key);
    const unrelated = generateKeyPairSync("ed25519").publicKey.export({ type: "spki", format: "pem" });
    await assert.rejects(verifyAcceptance(candidate, evidence, version, commit, unrelated), /signature invalid/);
    await fs.appendFile(path.join(evidence, "test.log"), "changed");
    await assert.rejects(verifyAcceptance(candidate, evidence, version, commit, key), /Evidence mismatch/);
    await fs.writeFile(path.join(evidence, "test.log"), report);
    await assert.rejects(verifyAcceptance(candidate, evidence, version, commit, ""), /Configure RELEASE_ACCEPTANCE/);
    await assert.rejects(verifyCandidate(candidate, version, "b".repeat(40)));
    const first = path.join(candidate, expectedAssets(version)[0]);
    const original = await fs.readFile(first);
    await fs.appendFile(first, "tampered");
    await assert.rejects(verifyAcceptance(candidate, evidence, version, commit, key), /size mismatch/);
    await fs.writeFile(first, original);
    receipt.checks[0].status = "not-tested";
    await saveReceipt();
    await assert.rejects(verifyAcceptance(candidate, evidence, version, commit, key), /Release blocked/);
    receipt.checks[0].status = "passed";
    receipt.checks[0].evidenceFile = "../test.log";
    await saveReceipt();
    await assert.rejects(verifyAcceptance(candidate, evidence, version, commit, key), /flat artifact/);
    receipt.checks[0].evidenceFile = "test.log";
    receipt.checks.pop();
    await saveReceipt();
    await assert.rejects(verifyAcceptance(candidate, evidence, version, commit, key), /Every required check/);
    await fs.writeFile(path.join(candidate, "unexpected.txt"), "unreviewed");
    await assert.rejects(verifyCandidate(candidate, version, commit), /Unexpected\/missing/);
  } finally {
    if (previousFeed === undefined) delete process.env.TSUKIMI_DESKTOP_UPDATE_FEED; else process.env.TSUKIMI_DESKTOP_UPDATE_FEED = previousFeed;
    if (previousKey === undefined) delete process.env.TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY; else process.env.TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY = previousKey;
    await fs.rm(root, { recursive: true, force: true });
  }
});
