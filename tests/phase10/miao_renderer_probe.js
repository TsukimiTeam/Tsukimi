import { existsSync } from "node:fs";
import { writeFile } from "node:fs/promises";
import { setTimeout as delay } from "node:timers/promises";

async function waitForMarker(name) {
  for (let attempt = 0; attempt < 300; attempt++) {
    if (existsSync(`data/${name}`)) return;
    await delay(200);
  }
  throw new Error(`Renderer acceptance handshake timed out: ${name}`);
}

export class TsukimiMiaoRendererCheck extends globalThis.plugin {
  constructor() {
    super({ name: "Tsukimi isolated Miao renderer check" });
  }

  async init() {
    if (existsSync("data/phase10-miao-renderer.png")) return;
    const { default: loader } = await import("../../lib/renderer/loader.js");
    const template = "data/phase10-miao-renderer.html";
    await writeFile(template, '<!doctype html><meta charset="utf-8"><body><main id="container"><h1>月见 渲染测试</h1><p>Miao · Chrome · 中文截图</p></main></body>', { flag: "wx" });
    const renderer = loader.getRenderer("puppeteer");
    if (existsSync("data/r1-browser-fault")) {
      if (renderer.browser || renderer.lock) throw new Error("The renderer was already running or initializing before the fault test");
      await writeFile("data/r1-before-launch", "ready", { flag: "wx" });
      await waitForMarker("r1-image-withheld");
      const launched = await renderer.browserInit();
      if (launched !== false || renderer.browser || renderer.lock) throw new Error("The unavailable Chromium did not leave the renderer idle");
      await writeFile("data/r1-launch-refused", "failed", { flag: "wx" });
      await waitForMarker("r1-image-restored");
    }
    const png = await renderer.render("tsukimi-phase10-miao", { tplFile: template, imgType: "png" });
    if (!png || !renderer.browser?.process()?.pid) throw new Error("The real Miao renderer did not capture the page");
    await writeFile("data/phase10-miao-renderer.png", Buffer.from(png), { flag: "wx" });
    await writeFile("data/phase10-miao-renderer.pid", String(renderer.browser.process().pid), { flag: "wx" });
  }
}
