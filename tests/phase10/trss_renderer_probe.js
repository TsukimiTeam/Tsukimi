import { writeFile } from "node:fs/promises";
import loader from "../../lib/renderer/loader.js";

export class TsukimiRendererCheck extends globalThis.plugin {
  constructor() {
    super({ name: "Tsukimi isolated renderer check", event: "message", rule: [
      { reg: "^#phase10-screenshot$", fnc: "render" },
      { reg: "^#phase10-crash$", fnc: "crash" },
    ] });
  }

  async render(event) {
    if (event.self_id !== "stdin") return false;
    const template = "data/phase10-renderer.html";
    await writeFile(template, '<!doctype html><meta charset="utf-8"><body><h1>月见 渲染测试</h1><p>Tsukimi · 机器人 · 中文截图</p></body>', { flag: "wx" });
    const renderer = loader.getRenderer("puppeteer");
    const png = await renderer.render("tsukimi-phase10", { tplFile: template, imgType: "png" });
    if (!png || !renderer.browser?.process()?.pid) throw new Error("The upstream Puppeteer renderer did not capture the page");
    await writeFile("data/phase10-renderer.png", Buffer.from(png), { flag: "wx" });
    await writeFile("data/phase10-renderer.pid", String(renderer.browser.process().pid), { flag: "wx" });
    return true;
  }

  crash(event) {
    if (event.self_id !== "stdin") return false;
    process.exit(17);
  }
}
