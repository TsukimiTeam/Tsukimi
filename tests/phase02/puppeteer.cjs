async function main() {
  const [assertModule, crypto, fs, os, path, moduleApi, urlApi] = await Promise.all([
    import("node:assert/strict"), import("node:crypto"), import("node:fs/promises"),
    import("node:os"), import("node:path"), import("node:module"), import("node:url"),
  ]);
  const assert = assertModule.default;
  const [browserArgument, modulesArgument, outputArgument, ...extra] = process.argv.slice(2);
  assert.ok(browserArgument && modulesArgument && outputArgument && !extra.length,
    "Usage: node puppeteer.cjs <verified-browser-executable> <driver-node_modules> <output-png>");
  for (const argument of [browserArgument, modulesArgument, outputArgument]) {
    assert.ok(path.isAbsolute(argument), "All probe paths must be absolute");
  }
  const browserPath = await fs.realpath(browserArgument);
  const modulesPath = await fs.realpath(modulesArgument);
  assert.equal(path.extname(outputArgument).toLowerCase(), ".png", "The output must name a PNG file");
  const outputParent = path.dirname(outputArgument);
  const outputPath = await fs.realpath(outputParent);
  const screenshotPath = path.join(outputPath, path.basename(outputArgument));
  const resultPath = path.join(outputPath, `${path.basename(outputArgument, path.extname(outputArgument))}.json`);
  assert.ok((await fs.stat(browserPath)).isFile(), "The selected browser must be a file");
  assert.ok((await fs.stat(modulesPath)).isDirectory(), "The driver modules must be a directory");
  assert.ok((await fs.stat(outputPath)).isDirectory(), "The PNG parent directory must already exist");
  for (let ancestor = path.resolve(outputParent); ; ancestor = path.dirname(ancestor)) {
    assert.ok(!(await fs.lstat(ancestor)).isSymbolicLink(), "The output directory must not traverse links");
    if (ancestor === path.dirname(ancestor)) break;
  }
  for (const destination of [screenshotPath, resultPath]) {
    await fs.lstat(destination).then(() => { throw new Error("The output files must not already exist"); },
      (error) => assert.equal(error.code, "ENOENT", "The output files must be accessible"));
  }
  const driverRoot = await fs.realpath(path.join(modulesPath, "puppeteer-core"));
  const relative = path.relative(modulesPath, driverRoot);
  assert.ok(relative && !relative.startsWith(`..${path.sep}`) && relative !== ".." && !path.isAbsolute(relative),
    "The pinned driver must resolve inside the supplied node_modules");
  const metadata = JSON.parse(await fs.readFile(path.join(driverRoot, "package.json"), "utf8"));
  assert.equal(metadata.name, "puppeteer-core");
  assert.equal(metadata.version, "26.0.0", "The compatibility probe requires its reviewed driver version");
  const [major, minor] = process.versions.node.split(".").map(Number);
  assert.ok(major > 22 || major === 22 && minor >= 12, "The selected Node must satisfy Puppeteer >=22.12.0");
  const resolve = moduleApi.createRequire(path.join(driverRoot, "package.json"));
  const entry = resolve.resolve("puppeteer-core");
  const loaded = await import(urlApi.pathToFileURL(entry).href);
  const puppeteer = loaded.default ?? loaded;
  assert.equal(typeof puppeteer.launch, "function");
  const profilePath = await fs.mkdtemp(path.join(outputPath, "puppeteer-profile-"));
  const previousPath = process.env.PUPPETEER_EXECUTABLE_PATH;
  const previousSkip = process.env.PUPPETEER_SKIP_DOWNLOAD;
  process.env.PUPPETEER_EXECUTABLE_PATH = browserPath;
  process.env.PUPPETEER_SKIP_DOWNLOAD = "true";
  let browser;
  let report;
  try {
    browser = await puppeteer.launch({ executablePath: browserPath, userDataDir: profilePath,
      headless: true, pipe: true, timeout: 20000, protocolTimeout: 10000,
      args: ["--disable-background-networking", "--no-first-run"], env: { ...process.env } });
    const browserProcess = browser.process();
    assert.ok(browserProcess && browserProcess.pid, "The probe must own a real browser process");
    assert.equal(await fs.realpath(browserProcess.spawnfile), browserPath, "The selected browser must be the launched process");
    const page = await browser.newPage();
    await page.setViewport({ width: 640, height: 220, deviceScaleFactor: 1 });
    await page.setRequestInterception(true);
    const interceptionErrors = [];
    page.on("request", (request) => { void request.abort().catch((error) => { interceptionErrors.push(error.message); }); });
    await page.setContent('<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src \'none\';style-src \'unsafe-inline\'"><style>body{margin:24px;background:#fff;color:#111}#chinese{font:44px "Microsoft YaHei","Noto Sans CJK SC","Noto Sans SC","PingFang SC",sans-serif}p{font:20px sans-serif}</style><span id="chinese">月见环境</span><p>Tsukimi Puppeteer compatibility</p>',
      { waitUntil: "domcontentloaded", timeout: 10000 });
    const glyphs = await page.evaluate(async () => {
      const document = globalThis.document;
      await document.fonts.ready;
      const text = document.querySelector("#chinese");
      const font = globalThis.getComputedStyle(text).font;
      const fingerprints = [];
      const inkPixels = [];
      for (const character of text.textContent) {
        const canvas = document.createElement("canvas");
        canvas.width = 80;
        canvas.height = 80;
        const context = canvas.getContext("2d");
        context.font = font;
        context.fillText(character, 5, 55);
        const pixels = context.getImageData(0, 0, 80, 80).data;
        const alpha = [];
        for (let offset = 3; offset < pixels.length; offset += 4) alpha.push(pixels[offset]);
        fingerprints.push(alpha.join(","));
        inkPixels.push(alpha.filter((value) => value > 0).length);
      }
      return { text: text.textContent, fontsReady: document.fonts.status === "loaded",
        uniqueGlyphs: new Set(fingerprints).size, inkPixels };
    });
    assert.equal(glyphs.text, "月见环境");
    assert.ok(glyphs.fontsReady && glyphs.uniqueGlyphs === 4 && glyphs.inkPixels.every((count) => count > 50),
      "Each Chinese character must render distinct visible glyphs");
    const session = await page.createCDPSession();
    const version = await session.send("Browser.getVersion");
    const { arguments: flags } = await session.send("Browser.getBrowserCommandLine");
    const disabledSandbox = ["--no-sandbox", "--disable-setuid-sandbox", "--disable-gpu-sandbox", "--single-process"];
    assert.ok(!flags.some((flag) => disabledSandbox.some((unsafe) => flag === unsafe || flag.startsWith(`${unsafe}=`))),
      "Sandbox-disabling flags must not be present");
    await session.send("DOM.enable");
    await session.send("CSS.enable");
    const { root } = await session.send("DOM.getDocument");
    const { nodeId } = await session.send("DOM.querySelector", { nodeId: root.nodeId, selector: "#chinese" });
    const { fonts } = await session.send("CSS.getPlatformFontsForNode", { nodeId });
    assert.ok(fonts.some((font) => !font.isCustomFont && font.glyphCount >= 4 && font.familyName),
      "CDP must identify a real platform font for all four Chinese characters");
    const png = Buffer.from(await page.screenshot({ type: "png", fullPage: false, captureBeyondViewport: false }));
    assert.ok(png.length > 100 && png.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])), "Expected actual PNG bytes");
    assert.equal(png.readUInt32BE(16), 640);
    assert.equal(png.readUInt32BE(20), 220);
    assert.deepEqual(interceptionErrors, [], "The page request policy must remain enforced");
    await fs.writeFile(screenshotPath, png, { flag: "wx" });
    report = { check: "puppeteer-core-real-browser", platform: `${os.platform()} ${os.release()} ${os.arch()}`,
      node: { executablePath: await fs.realpath(process.execPath), version: process.version,
        arch: process.arch, modulesABI: process.versions.modules, nodeAPI: process.versions.napi },
      driver: { name: metadata.name, version: metadata.version, engines: metadata.engines, license: metadata.license },
      browser: { executablePath: browserPath, pid: browserProcess.pid, product: version.product, protocolVersion: version.protocolVersion },
      browserCommandLineInspected: true, sandboxDisabledFlagPresent: false, osSandboxStrengthAttested: false,
      fontEvidence: fonts, glyphs, screenshot: { relativePath: path.basename(screenshotPath), bytes: png.length, width: 640, height: 220,
        sha256: crypto.createHash("sha256").update(png).digest("hex") },
      environmentScope: "probe-process-and-browser-only", accountLogin: false };
  } finally {
    try {
      if (browser) await browser.close();
    } finally {
      if (previousPath === undefined) delete process.env.PUPPETEER_EXECUTABLE_PATH;
      else process.env.PUPPETEER_EXECUTABLE_PATH = previousPath;
      if (previousSkip === undefined) delete process.env.PUPPETEER_SKIP_DOWNLOAD;
      else process.env.PUPPETEER_SKIP_DOWNLOAD = previousSkip;
    }
  }
  const output = JSON.stringify({ ...report, browserClosed: true }, null, 2);
  await fs.writeFile(resultPath, `${output}\n`, { flag: "wx" });
  console.log(output);
}

main().catch((error) => {
  console.error(JSON.stringify({ check: "puppeteer-core-real-browser", status: "failed", error: error.message }));
  process.exitCode = 1;
});
