import { createHash, createPublicKey, verify } from "node:crypto";
import { constants, createWriteStream } from "node:fs";
import { lstat, mkdir, open, readFile, rename } from "node:fs/promises";
import path from "node:path";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../", import.meta.url));
const selectedDestination = process.argv[2];
if (!selectedDestination || !path.isAbsolute(selectedDestination) || process.argv.length !== 3) {
  throw new Error("Usage: node tests/phase02/fetch-assets.mjs <absolute-private-test-cache>");
}
const destination = path.resolve(selectedDestination);
const envelope = JSON.parse(await readFile(path.join(root, "manifests/runtimes/catalog.json"), "utf8"));
const trust = JSON.parse(await readFile(path.join(root, "manifests/runtimes/trust.json"), "utf8"));
const payload = Buffer.from(envelope.payload, "base64");
const catalog = JSON.parse(payload);
const key = trust.keys.find((candidate) => candidate.id === envelope.keyId);
if (!key) throw new Error("No trusted catalog key");
const publicKey = createPublicKey({
  key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), Buffer.from(key.publicKey, "hex")]),
  format: "der", type: "spki",
});
const now = Math.floor(Date.now() / 1000);
if (!verify(null, payload, publicKey, Buffer.from(envelope.signature, "base64")) ||
    catalog.schemaVersion !== 1 || catalog.channel !== key.channel ||
    catalog.sequence < key.firstSequence || catalog.sequence > key.lastSequence ||
    now < key.notBefore || now >= key.notAfter || now < catalog.issuedAt || now >= catalog.expiresAt) {
  throw new Error("Catalog signature, sequence, channel or validity rejected");
}
async function checkDirectoryAncestors(directory, allowMissing = false) {
  const ancestors = [];
  for (let ancestor = path.resolve(directory); ; ancestor = path.dirname(ancestor)) {
    ancestors.push(ancestor);
    if (ancestor === path.dirname(ancestor)) break;
  }
  for (const ancestor of ancestors.reverse()) {
    const metadata = await lstat(ancestor).catch((error) => {
      if (allowMissing && error.code === "ENOENT") return null;
      throw error;
    });
    if (metadata && (!metadata.isDirectory() || metadata.isSymbolicLink())) {
      throw new Error("Test asset directory ancestors must not traverse links or non-directories");
    }
  }
}

await checkDirectoryAncestors(destination, true);
if (!await lstat(destination).then(() => true, (error) => {
  if (error.code !== "ENOENT") throw error;
  return false;
})) {
  await mkdir(destination, { recursive: true });
}
await checkDirectoryAncestors(destination);

function checkArchiveMetadata(metadata, manifest) {
  if (!metadata.isFile() || metadata.isSymbolicLink() || metadata.nlink !== 1n ||
      metadata.size !== BigInt(manifest.archiveBytes)) {
    throw new Error("Archive file identity or byte count rejected");
  }
}

function checkSameArchive(expected, observed, manifest) {
  checkArchiveMetadata(observed, manifest);
  if (expected.dev !== observed.dev || expected.ino !== observed.ino ||
      expected.mtimeNs !== observed.mtimeNs || expected.ctimeNs !== observed.ctimeNs) {
    throw new Error("Archive file changed while being verified");
  }
}

async function validate(filename, manifest) {
  await checkDirectoryAncestors(path.dirname(filename));
  const metadata = await lstat(filename, { bigint: true });
  checkArchiveMetadata(metadata, manifest);
  const archive = await open(filename, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0));
  try {
    checkSameArchive(metadata, await archive.stat({ bigint: true }), manifest);
    const sha256 = createHash("sha256");
    const sha512 = createHash("sha512");
    for await (const chunk of archive.createReadStream({ autoClose: false })) {
      sha256.update(chunk);
      sha512.update(chunk);
    }
    checkSameArchive(metadata, await archive.stat({ bigint: true }), manifest);
    await checkDirectoryAncestors(path.dirname(filename));
    checkSameArchive(metadata, await lstat(filename, { bigint: true }), manifest);
    if (sha256.digest("hex") !== manifest.integrity.sha256 ||
        (manifest.integrity.sha512Sri && "sha512-" + sha512.digest("base64") !== manifest.integrity.sha512Sri)) {
      throw new Error("Trusted archive digest mismatch");
    }
  } finally {
    await archive.close();
  }
}

async function responseFor(source) {
  let current = new URL(source);
  for (let redirects = 0; redirects <= 5; redirects++) {
    if (current.protocol !== "https:" || current.username || current.password) throw new Error("Non-HTTPS asset URL rejected");
    const response = await fetch(current, { redirect: "manual", signal: AbortSignal.timeout(180000) });
    if (response.status >= 300 && response.status < 400) {
      const location = response.headers.get("location");
      await response.body?.cancel();
      if (!location) throw new Error("Missing redirect location");
      current = new URL(location, current);
      continue;
    }
    if (!response.ok || !response.body) throw new Error(`Official archive HTTP ${response.status}`);
    return response;
  }
  throw new Error("Too many HTTPS redirects");
}

for (const manifest of catalog.manifests) {
  await checkDirectoryAncestors(destination);
  const basename = new URL(manifest.source).pathname.split("/").at(-1);
  if (!/^[a-zA-Z0-9._-]+$/.test(basename) || !Number.isSafeInteger(manifest.archiveBytes) ||
      manifest.archiveBytes <= 0 || manifest.archiveBytes > 512 * 1024 * 1024) throw new Error("Invalid bounded archive");
  const filename = path.join(destination, basename);
  const exists = await lstat(filename).then(() => true, (error) => {
    if (error.code !== "ENOENT") throw error;
    return false;
  });
  if (!exists) {
    const temporary = filename + ".partial";
    const response = await responseFor(manifest.source);
    await checkDirectoryAncestors(destination);
    let received = 0;
    await pipeline(Readable.fromWeb(response.body), new Transform({
      transform(chunk, encoding, callback) {
        received += chunk.length;
        callback(received > manifest.archiveBytes ? new Error("Download exceeds trusted byte count") : null, chunk);
      },
    }), createWriteStream(temporary, { flags: "wx", mode: 0o600 }));
    await validate(temporary, manifest);
    await checkDirectoryAncestors(destination);
    await rename(temporary, filename);
  }
  await validate(filename, manifest);
  console.log(JSON.stringify({ artifact: basename, verifiedBytes: manifest.archiveBytes, sha256: manifest.integrity.sha256, reused: exists }));
}
