import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, mkdir, readFile, realpath, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const require = createRequire(new URL("../phase02/puppeteer-driver/package.json", import.meta.url));
const { launch } = require("puppeteer-core");
const [serverPath, chromiumPath, screenshots] = process.argv.slice(2);
assert.ok(serverPath && chromiumPath, "Usage: node tests/phase10/browser.mjs SERVER CHROMIUM [SCREENSHOT_DIRECTORY]");
const root = await mkdtemp(join(await realpath(tmpdir()), "tsukimi-phase10-browser-"));
const dataDir = join(root, "owner");
const owner = spawn(resolve(serverPath), ["--data-dir", dataDir, "--host", "127.0.0.1", "--port", "0"], {
  stdio: ["ignore", "pipe", "pipe"], windowsHide: true,
});
const exited = once(owner, "exit");
let browser;
try {
  let output = "";
  owner.stdout.on("data", (chunk) => { output = (output + chunk).slice(-16384); });
  owner.stderr.on("data", (chunk) => { output = (output + chunk).slice(-16384); });
  let origin;
  for (let attempt = 0; attempt < 200 && !origin; attempt++) {
    assert.equal(owner.exitCode, null, `Server exited before readiness: ${output}`);
    origin = /^listening=(http:\/\/127\.0\.0\.1:\d+)/m.exec(output)?.[1];
    if (!origin) await delay(75);
  }
  assert.ok(origin, "Expected a real loopback Server");
  const request = (path, options) => fetch(`${origin}${path}`, options);
  const home = await request("/");
  const index = await home.text();
  const asset = /<script[^>]+src="(\/assets\/[^"]+\.js)"/.exec(index)?.[1];
  assert.ok(asset, "Server must serve the produced Vue application");
  assert.equal(home.headers.get("cache-control"), "no-store");
  assert.match(home.headers.get("content-security-policy"), /script-src 'self';/);
  assert.doesNotMatch(index, /__TAURI_STYLE_NONCE__|Development test page/);
  const replay = await request("/settings", { headers: { Accept: "text/html" } });
  assert.equal(replay.status, 200);
  assert.notEqual(replay.headers.get("content-security-policy"), home.headers.get("content-security-policy"));
  const embedded = await request(asset, { method: "HEAD" });
  assert.equal(embedded.status, 200);
  assert.match(embedded.headers.get("content-type"), /javascript/);
  assert.match(embedded.headers.get("cache-control"), /immutable/);
  assert.equal(await embedded.text(), "");
  for (const path of ["/api", "/api/v2/health", "/assets/missing.js", "/assets/missing"]) {
    const response = await request(path, { headers: { Accept: "text/html" } });
    assert.equal(response.status, 404);
    assert.match(response.headers.get("content-type"), /json/);
  }
  assert.equal((await request("/favicon.svg")).headers.get("content-type"), "image/svg+xml");

  browser = await launch({ executablePath: resolve(chromiumPath), userDataDir: join(root, "browser"), headless: true });
  const page = await browser.newPage();
  await page.setViewport({ width: 1280, height: 800 });
  await page.evaluateOnNewDocument(() => {
    if (!globalThis.localStorage.getItem("tsukimi.ui.locale")) globalThis.localStorage.setItem("tsukimi.ui.locale", "en");
    globalThis.document.addEventListener("securitypolicyviolation", (event) => console.error(`CSP: ${event.effectiveDirective} ${event.blockedURI}`));
  });
  const browserErrors = [];
  const establishment = [];
  const client = await page.createCDPSession();
  await client.send("Network.enable");
  client.on("Network.webSocketHandshakeResponseReceived", ({ response }) => establishment.push(response.status));
  page.on("pageerror", (error) => browserErrors.push(error.message));
  page.on("console", (message) => {
    if (message.text().startsWith("CSP:")) browserErrors.push(message.text());
  });
  const navigation = page.waitForResponse((response) => response.url().endsWith("/api/v1/auth/session"));
  await page.goto(`${origin}/settings`);
  assert.equal((await navigation).status(), 401);
  await page.waitForSelector('button[role="tab"]:nth-child(2)');
  await page.click('button[role="tab"]:nth-child(2)');
  const token = (await readFile(join(dataDir, "bootstrap.secret"), "utf8")).trim();
  const secret = randomBytes(24).toString("hex");
  await page.waitForSelector("#bootstrap-token");
  await page.type("#bootstrap-token", token);
  await page.type("#auth-password", secret);
  const setup = page.waitForResponse((response) => response.url().endsWith("/api/v1/auth/setup"));
  await page.click('button[type="submit"]');
  assert.equal((await setup).status(), 200);
  await page.waitForFunction(() => globalThis.location.pathname !== "/login");

  const resumed = page.waitForResponse((response) => response.url().endsWith("/api/v1/auth/session") && response.status() === 200);
  await page.goto(`${origin}/settings`);
  const resumedSession = await resumed;
  assert.equal(resumedSession.headers()["set-cookie"], undefined);
  assert.equal(await page.evaluate(async () => (await (await fetch("/api/v1/auth/session", {
    headers: { "X-Tsukimi-Protocol": "1" },
  })).json()).role), "admin");
  await page.waitForSelector('#set-theme');
  await page.select('#set-theme', 'light');
  await page.evaluate(() => {
    const button = [...globalThis.document.querySelectorAll("button")].find((item) => item.textContent.includes("Jade"));
    if (!button) throw new Error("Accent preset not found");
    button.click();
  });
  await page.select('#set-locale', 'zh-CN');
  const afterReload = page.waitForResponse((response) => response.url().endsWith("/api/v1/auth/session") && response.status() === 200);
  await page.reload();
  await afterReload;
  await page.waitForSelector('html[lang="zh-CN"][data-theme="light"][data-accent="jade"]');
  await page.waitForSelector('#set-locale');
  await page.select('#set-locale', 'en');
  await page.click('[role="tablist"] button[role="tab"]:nth-child(2)');
  const storage = await page.waitForSelector('section button.btn-primary:enabled');
  assert.ok(storage);
  const save = page.waitForResponse((response) => response.url().endsWith("/api/v1/settings") && response.request().method() === "PUT");
  await storage.click();
  assert.equal((await save).status(), 200, "A real Vue write must succeed after F5");
  for (let attempt = 0; attempt < 60 && !establishment.includes(101); attempt++) await delay(100);
  assert.ok(establishment.includes(101), "Expected a same-origin WebSocket under production CSP");

  const cookie = (await browser.cookies()).find((item) => item.name === "tsukimi_session");
  assert.ok(cookie?.httpOnly && cookie.sameSite === "Strict");
  const forbidden = await request("/api/v1/auth/session", { headers: { Cookie: `${cookie.name}=${cookie.value}` } });
  assert.equal(forbidden.status, 403);
  const crossSite = await request("/api/v1/auth/session", {
    headers: { Cookie: `${cookie.name}=${cookie.value}`, Origin: "http://127.0.0.1:1", "X-Tsukimi-Protocol": "1" },
  });
  assert.equal(crossSite.status, 403);
  assert.equal(crossSite.headers.get("access-control-allow-origin"), null);

  await page.goto(`${origin}/market`);
  await page.waitForSelector("#market-search");
  await page.evaluate(() => {
    const button = [...globalThis.document.querySelectorAll(".page-actions button")].find((element) => element.textContent.includes("Sync indexes"));
    if (!button) throw new Error("Actual market sync action missing");
    button.click();
  });
  await page.waitForFunction(() => globalThis.document.querySelectorAll("[data-market-id]").length > 4, { timeout: 160000 });
  assert.equal(await page.evaluate(() => {
    const identifiers = [...globalThis.document.querySelectorAll("[data-market-id]")].map((element) => element.dataset.marketId);
    return new Set(identifiers).size === identifiers.length;
  }), true, "The embedded market displayed duplicate identities");
  await page.select("#market-category", "javascript");
  await page.waitForFunction(() => [...globalThis.document.querySelectorAll("[data-market-id] header .badge")].length > 0 && [...globalThis.document.querySelectorAll("[data-market-id] header .badge")].every((element) => element.textContent === "JS"));
  await page.select("#market-verified", "true");
  await page.waitForFunction(() => globalThis.document.querySelectorAll("[data-market-id]").length === 0);
  assert.equal(await page.evaluate(() => globalThis.document.body.textContent.includes("No plugins match")), true, "An unconfigured production key minted verified plugins");
  await page.select("#market-verified", "");
  await page.select("#market-category", "");
  await page.type("#market-search", "miao-plugin");
  await page.waitForFunction(() => [...globalThis.document.querySelectorAll("[data-market-id]")].some((element) => element.textContent.includes("yoimiya-kokomi/miao-plugin")));
  await page.evaluate(() => {
    const card = [...globalThis.document.querySelectorAll("[data-market-id]")].find((element) => element.textContent.includes("https://github.com/yoimiya-kokomi/miao-plugin"));
    if (!card) throw new Error("Real community source was not searchable");
    card.querySelector("footer button").click();
  });
  await page.waitForSelector('[role="dialog"] #market-version-kind');
  assert.equal(await page.evaluate(() => [...globalThis.document.querySelectorAll('[role="dialog"] button')].some((element) => element.textContent.includes("Create installation plan"))), false, "Web admin bypassed current-user IPC installation authorization");
  await page.evaluate(() => {
    const button = [...globalThis.document.querySelectorAll('[role="dialog"] button')].find((element) => element.textContent.includes("Resolve target"));
    if (!button) throw new Error("Read-only target resolution missing");
    button.click();
  });
  try {
    await page.waitForFunction(() => globalThis.document.querySelector('[role="dialog"] [data-market-target-pin]')?.textContent.match(/^[a-f0-9]{40}$/), { timeout: 90000 });
  } catch (error) {
    console.error(await page.$eval('[role="dialog"]', (element) => element.textContent?.slice(0, 3000)));
    throw error;
  }
  await page.waitForSelector("#market-version-kind:enabled");
  await page.select("#market-version-kind", "commit");
  await page.type('[role="dialog"] input[list="market-versions"]', "7eb13927ec6cc9b3d55516a61adfcd5de353656f");
  await page.evaluate(() => [...globalThis.document.querySelectorAll('[role="dialog"] button')].find((element) => element.textContent.includes("Resolve target")).click());
  await page.waitForFunction(() => globalThis.document.querySelector('[role="dialog"] [data-market-target-pin]')?.textContent.trim() === "7eb13927ec6cc9b3d55516a61adfcd5de353656f", { timeout: 90000 });
  await page.evaluate(() => globalThis.document.querySelector('[role="dialog"] .modal-header button').click());
  await page.evaluate(() => [...globalThis.document.querySelectorAll(".page-actions button")].find((element) => element.textContent.includes("Plugin sources")).click());
  await page.waitForSelector("#market-sources-title");
  assert.equal(await page.evaluate(() => globalThis.document.body.textContent.includes("No production verification key is enabled")), true);
  console.log("Real embedded market: community sync, search, JS filter, identity deduplication, fixed/latest target resolution, unconfigured Registry and IPC-only install permissions passed");

  if (screenshots) {
    await mkdir(screenshots, { recursive: true });
    await page.screenshot({ path: join(screenshots, "r2-market-desktop.png") });
    await page.goto(`${origin}/settings`);
    await page.waitForSelector("#set-theme");
    await page.select("#set-theme", "dark");
    await page.select("#set-locale", "zh-CN");
    await page.goto(`${origin}/market`);
    await page.waitForSelector("#market-search");
    await page.screenshot({ path: join(screenshots, "r2-market-dark-zh.png") });
    await page.setViewport({ width: 390, height: 844, isMobile: true, hasTouch: true });
    await page.goto(`${origin}/market`);
    await page.waitForSelector("#market-search");
    assert.equal(await page.evaluate(() => globalThis.document.documentElement.scrollWidth <= globalThis.innerWidth), true, "Mobile market overflowed horizontally");
    await page.screenshot({ path: join(screenshots, "r2-market-mobile.png") });
  }

  const viewer = await page.evaluate(async (secret) => {
    const response = await fetch("/api/v1/auth/login", {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ password: secret, readOnly: true }),
    });
    return response.status;
  }, secret);
  assert.equal(viewer, 200);
  const resumedViewer = page.waitForResponse((response) => response.url().endsWith("/api/v1/auth/session") && response.status() === 200);
  await page.reload();
  assert.equal((await resumedViewer).status(), 200);
  assert.deepEqual(await page.evaluate(async () => {
    const auth = await (await fetch("/api/v1/auth/session", { headers: { "X-Tsukimi-Protocol": "1" } })).json();
    const request = await fetch("/api/v1/settings", {
      method: "PUT", headers: { "Content-Type": "application/json", "X-CSRF-Token": auth.csrfToken, "Idempotency-Key": globalThis.crypto.randomUUID() },
      body: JSON.stringify({ theme: "dark" }),
    });
    const logout = await fetch("/api/v1/auth/logout", { method: "POST", headers: { "Content-Type": "application/json", "X-CSRF-Token": auth.csrfToken }, body: "{}" });
    const check = await fetch("/api/v1/auth/session", { headers: { "X-Tsukimi-Protocol": "1" } });
    return [auth.role, request.status, logout.status, check.status];
  }), ["viewer", 403, 200, 401]);
  assert.deepEqual(browserErrors, []);
  console.log(`${await browser.version()}: embedded Vue, SPA refresh, native browser fetch, setup, CSRF restore/write, viewer denied, logout, static CSP and WebSocket passed`);
} finally {
  await browser?.close();
  if (owner.exitCode === null && owner.signalCode === null) owner.kill();
  await exited;
  const actual = await realpath(root);
  assert.equal(actual, root);
  assert.equal(dirname(actual), await realpath(tmpdir()));
  await rm(root, { recursive: true, maxRetries: 10, retryDelay: 500 });
}
