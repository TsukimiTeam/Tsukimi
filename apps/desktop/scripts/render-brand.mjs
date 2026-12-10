import assert from "node:assert/strict";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const require = createRequire(new URL("../../../tests/phase02/puppeteer-driver/package.json", import.meta.url));
const { launch } = require("puppeteer-core");

const executablePath = process.argv[2];
assert.ok(executablePath, "Supply a verified Chromium or Edge executable");
const source = new URL("../../frontend/public/", import.meta.url);
const output = new URL("../brand/", import.meta.url);
const profile = await mkdtemp(join(tmpdir(), "tsukimi-brand-"));
const task = await launch({ executablePath, userDataDir: profile, headless: true });
try {
  await mkdir(output, { recursive: true });
  const page = await task.newPage();
  async function render(asset, size) {
    const svg = await readFile(new URL(`${asset}.svg`, source), "utf8");
    await page.setViewport({ width: size, height: size });
    await page.setContent(`<style>html,body,svg{margin:0;width:100%;height:100%;display:block}</style>${svg}`);
    return Buffer.from(await page.screenshot({ omitBackground: true }));
  }
  const images = new Map();
  for (const size of [16, 24, 32, 48, 64, 128, 256, 512]) {
    images.set(size, await render("tsukimi-mark", size));
  }
  await writeFile(new URL("icon.png", output), images.get(256));
  for (const variant of ["dark", "light"]) {
    await writeFile(new URL(`tray-${variant}.png`, output), await render(`tsukimi-tray-${variant}`, 32));
  }
  const icoImages = [...images].filter(([size]) => size <= 256);
  const header = Buffer.alloc(6 + icoImages.length * 16);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(icoImages.length, 4);
  let offset = header.length;
  for (const [index, [size, bytes]] of icoImages.entries()) {
    const entry = 6 + index * 16;
    header[entry] = size % 256;
    header[entry + 1] = size % 256;
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(bytes.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += bytes.length;
  }
  await writeFile(new URL("icon.ico", output), Buffer.concat([header, ...icoImages.map(([, bytes]) => bytes)]));
  const chunks = [[16, "icp4"], [32, "icp5"], [64, "icp6"], [128, "ic07"], [256, "ic08"], [512, "ic09"]]
    .map(([size, type]) => {
      const image = images.get(size);
      const chunk = Buffer.alloc(8);
      chunk.write(type);
      chunk.writeUInt32BE(image.length + 8, 4);
      return Buffer.concat([chunk, image]);
    });
  const icns = Buffer.alloc(8);
  icns.write("icns");
  icns.writeUInt32BE(8 + chunks.reduce((total, part) => total + part.length, 0), 4);
  await writeFile(new URL("icon.icns", output), Buffer.concat([icns, ...chunks]));
  console.log(`Rendered Phase 09 brand assets into ${fileURLToPath(output)}`);
} finally {
  await task.close();
  await rm(profile, { recursive: true, maxRetries: 6, retryDelay: 500 });
}
