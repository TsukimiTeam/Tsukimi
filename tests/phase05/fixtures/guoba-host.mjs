import path from "node:path";
import { pathToFileURL } from "node:url";

const fromProject = relative => import(pathToFileURL(path.resolve(relative)).href);
let stage = "log";
try {
  (await fromProject("lib/config/log.js")).default();
  stage = "bot";
  const { default: BotClass } = await fromProject("lib/bot.js");
  globalThis.Bot = new BotClass();
  stage = "loader";
  await fromProject("lib/plugins/loader.js");
} catch (error) {
  console.error(`phase05-guoba-host-failed stage=${stage} code=${error.code ?? error.name}`);
  throw error;
}
if (process.env.TSUKIMI_BRIDGE_TOKEN || process.env.TSUKIMI_BRIDGE_GUOBA_GRANTS) throw new Error("Bridge launch secrets were not consumed by preload");
if (process.argv.includes("--check")) {
  process.stdout.write("phase05-guoba-host-ready\n", () => process.exit(0));
} else {
  console.log("phase05-guoba-host-ready");
  setInterval(() => {}, 1000);
}
