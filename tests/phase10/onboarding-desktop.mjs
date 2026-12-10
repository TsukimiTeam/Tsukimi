// Native WebView2 regression. Uses a new private owner; never attaches to user data.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { copyFile, mkdir, mkdtemp, readFile, realpath, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import net from "node:net";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const require = createRequire(new URL("../phase02/puppeteer-driver/package.json", import.meta.url));
const { connect } = require("puppeteer-core");
const [desktop, daemon, evidenceDirectory] = process.argv.slice(2);
assert.ok(desktop && daemon && evidenceDirectory, "Usage: node onboarding-desktop.mjs DESKTOP DAEMON EVIDENCE_DIRECTORY");
const evidence = await realpath(resolve(evidenceDirectory));
const trial = await mkdtemp(join(evidence, "月见 引导 "));
await copyFile(resolve(desktop), join(trial, "tsukimi-desktop.exe"));
await copyFile(resolve(daemon), join(trial, "tsukimi-daemon.exe"));
await writeFile(join(trial, "tsukimi.portable"), "", { flag: "wx" });
const state = join(trial, "data");
const socket = net.createServer();
socket.listen(0, "127.0.0.1");
await once(socket, "listening");
const { port } = socket.address();
await new Promise((done) => socket.close(done));
const gui = spawn(join(trial, "tsukimi-desktop.exe"), [], {
  cwd: trial, windowsHide: true, stdio: ["ignore", "pipe", "pipe"],
  env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
});
let output = "";
gui.stdout.on("data", (chunk) => { output = (output + chunk).slice(-8192); });
gui.stderr.on("data", (chunk) => { output = (output + chunk).slice(-8192); });
let browser;
let page;
const results = [];
let cleanupError;
async function stopTrialOwner() {
  const discovery = await readFile(join(state, "discovery.json"), "utf8").then(JSON.parse).catch(() => null);
  if (!discovery) return;
  const message = Buffer.from(JSON.stringify({ version: 1, token: discovery.token, request: {
    method: "POST", path: "/api/v1/owner/shutdown", body: { confirmed: true }, idempotencyKey: globalThis.crypto.randomUUID(),
  } }));
  const header = Buffer.alloc(4);
  header.writeUInt32BE(message.length);
  await new Promise((done, reject) => {
    const pipe = net.createConnection(discovery.endpoint);
    let response = Buffer.alloc(0);
    pipe.setTimeout(10000, () => pipe.destroy(new Error("Trial IPC shutdown timed out")));
    pipe.on("error", reject);
    pipe.on("connect", () => pipe.write(Buffer.concat([header, message])));
    pipe.on("data", (chunk) => {
      response = Buffer.concat([response, chunk]);
      if (response.length < 4) return;
      const length = response.readUInt32BE(0);
      if (length > 1048576) return pipe.destroy(new Error("Unexpected trial IPC frame"));
      if (response.length < length + 4) return;
      const reply = JSON.parse(response.subarray(4, length + 4));
      pipe.destroy();
      if (reply.status === 200) done();
      else reject(new Error("Trial owner refused shutdown"));
    });
  });
  for (let attempt = 0; attempt < 100; attempt++) {
    const receipt = await readFile(join(state, "owner.shutdown.result.json"), "utf8").then(JSON.parse).catch(() => null);
    if (receipt?.status === "succeeded" && receipt.ownerGeneration === discovery.ownerGeneration) return;
    await delay(100);
  }
  throw new Error("Trial owner did not confirm shutdown");
}
try {
  for (let attempt = 0; attempt < 100; attempt++) {
    assert.equal(gui.exitCode, null, "Trial Desktop exited before WebView readiness");
    try {
      browser = await connect({ browserURL: `http://127.0.0.1:${port}`, defaultViewport: null });
      break;
    } catch { await delay(300); }
  }
  assert.ok(browser, "Could not connect to the trial WebView2");
  for (let attempt = 0; attempt < 100 && !page; attempt++) {
    page = (await browser.pages()).find((candidate) => candidate.url().startsWith("http://tauri.localhost"));
    if (!page) await delay(200);
  }
  assert.ok(page, "No production Tauri page");
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.waitForSelector(".wizard-page", { timeout: 30000 });
  const nativePaths = await page.evaluate(() => globalThis.__TAURI__.core.invoke("desktop_request", { action: { operation: "storagePaths" } }));
  assert.deepEqual(nativePaths, { dataRoot: state, runtimeRoot: join(state, "runtimes"), projectRoot: join(state, "instances") });
  const before = await page.evaluate(() => globalThis.__TAURI__.core.invoke("api_request", { request: { method: "GET", path: "/api/v1/settings" } }));
  assert.equal(before.status, 200);
  assert.equal(before.body.runtimeRoot, null);
  assert.equal(before.body.projectRoot, null);
  assert.equal(before.body.dataRoot, null);

  for (const viewport of [{ width: 1024, height: 480 }, { width: 800, height: 600 }, { width: 390, height: 640 }]) {
    await page.setViewport(viewport);
    await page.evaluate(() => globalThis.document.querySelectorAll(".wizard-step-btn")[1].click());
    await page.waitForSelector('[data-storage-path="dataRoot"]');
    for (const [key, value] of Object.entries(nativePaths)) {
      assert.equal(await page.$eval(`[data-storage-path="${key}"]`, (el) => el.textContent), value);
    }
    const region = await page.$(".wizard-body");
    await region.evaluate((el) => { el.scrollTop = 0; });
    await page.screenshot({ path: join(trial, `paths-top-${viewport.width}x${viewport.height}.png`) });
    const box = await region.boundingBox();
    assert.ok(box && box.height > 60, "Wizard content has no usable height");
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.wheel({ deltaY: 450 });
    await page.waitForFunction(() => globalThis.document.querySelector(".wizard-body").scrollTop > 0);
    const wheel = await region.evaluate((el) => el.scrollTop);
    await region.focus();
    await page.keyboard.press("Control+End");
    await page.waitForFunction(() => {
      const el = globalThis.document.querySelector(".wizard-body");
      return el.scrollHeight - el.clientHeight - el.scrollTop < 3;
    });
    const footer = await page.$eval(".wizard-footer", (el) => {
      const box = el.getBoundingClientRect();
      return { top: box.top, bottom: box.bottom, width: globalThis.document.documentElement.scrollWidth, viewport: globalThis.innerWidth };
    });
    assert.ok(footer.top >= 0 && footer.bottom <= viewport.height + 1, "Wizard actions clipped");
    assert.ok(footer.width <= footer.viewport, "Wizard overflows horizontally");
    await page.screenshot({ path: join(trial, `paths-${viewport.width}x${viewport.height}.png`) });
    await page.click(".wizard-footer .btn-primary");
    await page.waitForSelector("#wiz-proxy-mode");
    assert.equal(await region.evaluate((el) => el.scrollTop), 0, "New step retained previous scroll offset");
    for (const step of [0, 3, 4]) {
      await page.evaluate((index) => globalThis.document.querySelectorAll(".wizard-step-btn")[index].click(), step);
      await delay(100);
      assert.ok(await page.$eval(".wizard-footer", (el) => el.getBoundingClientRect().bottom <= globalThis.innerHeight + 1));
    }
    results.push({ viewport, wheelScrollTop: wheel, keyboardReachedEnd: true, footerVisible: true, nextStepWorks: true });
  }
  // Viewing defaults and moving between steps must not replace null preferences.
  const after = await page.evaluate(() => globalThis.__TAURI__.core.invoke("api_request", { request: { method: "GET", path: "/api/v1/settings" } }));
  assert.deepEqual(after.body, before.body);
  assert.deepEqual(errors, []);
  await writeFile(join(trial, "result.json"), JSON.stringify({ nativePaths, results, settingsUnchanged: true, pageErrors: errors }, null, 2));
  console.log(JSON.stringify({ trial, passed: results.length, nativePathsVerified: true, settingsUnchanged: true }));
} catch (error) {
  await writeFile(join(trial, "failure.json"), JSON.stringify({ message: error.message }, null, 2));
  throw error;
} finally {
  try {
    await stopTrialOwner();
  } catch (error) {
    cleanupError = error;
    await writeFile(join(trial, "cleanup-failure.json"), JSON.stringify({ message: error.message }, null, 2));
  } finally {
    await browser?.disconnect();
    if (gui.exitCode === null && gui.signalCode === null) gui.kill();
    await mkdir(join(trial, "evidence"), { recursive: true });
    await writeFile(join(trial, "evidence/desktop.log"), output);
  }
}
if (cleanupError) throw cleanupError;
