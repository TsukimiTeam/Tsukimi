const assert = require("node:assert/strict");
const crypto = require("node:crypto");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

async function verify() {
  const [executablePath, modulesPath] = process.argv.slice(2);
  if (!executablePath || !modulesPath) {
    throw new Error("usage: node browser.cjs <trusted-browser-path> <existing-trusted-node_modules>");
  }
  const { chromium } = require(require.resolve("playwright-core", { paths: [modulesPath] }));
  const sharp = require(require.resolve("sharp", { paths: [modulesPath] }));
  const browser = await chromium.launch({
    executablePath: fs.realpathSync(executablePath),
    headless: true,
    chromiumSandbox: true,
    timeout: 15000,
    args: ["--enable-automation", "--disable-background-networking", "--no-first-run"],
  });
  try {
    const page = await browser.newPage({ viewport: { width: 360, height: 110 } });
    await page.route("**/*", (route) => route.abort());
    await page.setContent('<meta charset="utf-8"><style>body{background:white}span{font:44px "Microsoft YaHei","Noto Sans CJK SC",sans-serif;color:black}</style><span id="text">月见环境</span>');
    await page.evaluate(() => document.fonts.ready);
    const session = await page.context().newCDPSession(page);
    const version = await session.send("Browser.getVersion");
    const { arguments: flags } = await session.send("Browser.getBrowserCommandLine");
    assert.ok(!flags.includes("--no-sandbox"), "browser sandbox must remain enabled");
    await session.send("DOM.enable");
    await session.send("CSS.enable");
    const { root } = await session.send("DOM.getDocument");
    const { nodeId } = await session.send("DOM.querySelector", { nodeId: root.nodeId, selector: "#text" });
    const { fonts } = await session.send("CSS.getPlatformFontsForNode", { nodeId });
    assert.ok(fonts.some((font) => font.glyphCount > 0), "expected a platform font");
    const png = await page.screenshot();
    const { data, info } = await sharp(png).greyscale().raw().toBuffer({ resolveWithObject: true });
    const darkPixels = data.reduce((total, pixel) => total + Number(pixel < 128), 0);
    assert.ok(darkPixels > 50 && darkPixels < info.width * info.height / 2);
    console.log(JSON.stringify({
      os: `${os.platform()} ${os.release()} ${os.arch()}`, node: process.version,
      modulesABI: process.versions.modules, nodeAPI: process.versions.napi,
      nativeAddon: `sharp ${sharp.versions.sharp}, libvips ${sharp.versions.vips}`,
      browser: version.product, sandboxDisabledFlagPresent: false, fonts, darkPixels,
      width: info.width, height: info.height, pngSha256: crypto.createHash("sha256").update(png).digest("hex"),
    }, null, 2));
  } finally {
    await browser.close();
  }
}

verify().catch((error) => { console.error(error.message); process.exitCode = 1; });
