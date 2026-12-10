import { createHash, createHmac } from "node:crypto";
import { readFileSync, renameSync, writeFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { join } from "node:path";
import { formatWithOptions } from "node:util";
import { pathToFileURL } from "node:url";

const framework = process.env.TSUKIMI_LAUNCH_FRAMEWORK;
const root = process.cwd();
const pins = JSON.parse(process.env.TSUKIMI_LAUNCH_PINS);
const instance = process.env.TSUKIMI_LAUNCH_INSTANCE;
const session = process.env.TSUKIMI_LAUNCH_SESSION;
const token = process.env.TSUKIMI_LAUNCH_TOKEN;
const directory = process.env.TSUKIMI_LAUNCH_DIRECTORY;
const secret = process.env.TSUKIMI_DATABASE_PASSWORD;
const port = Number(process.env.TSUKIMI_DATABASE_PORT);
const httpPort = Number(process.env.TSUKIMI_FRAMEWORK_HTTP_PORT);
const browser = process.env.PUPPETEER_EXECUTABLE_PATH;
if (!["trss", "miao"].includes(framework) || !/^[a-f0-9]{64}$/.test(token)
  || !/^[a-f0-9]{32}$/.test(secret) || !Number.isInteger(port) || port < 1 || port > 65535 || !browser) {
  throw new Error("Invalid managed framework launch");
}
for (const name of ["TSUKIMI_DATABASE_PASSWORD", "TSUKIMI_LAUNCH_TOKEN", "TSUKIMI_LAUNCH_PINS"]) delete process.env[name];
process.report.excludeEnv = true;

function notice(value, intent = false) {
  const timestamp = Date.now();
  const proof = createHmac("sha256", token).update(JSON.stringify([instance, session, value, timestamp])).digest("hex");
  const file = join(directory, intent ? "intent.json" : "status.json");
  writeFileSync(`${file}.new`, JSON.stringify({ instanceId: instance, sessionId: session, value, timestamp, proof }), { mode: 0o600 });
  renameSync(`${file}.new`, file);
}

function redact(text) {
  return text.replaceAll(secret, "[redacted]").replaceAll(token, "[redacted]")
    .replace(/redis(s)?:\/\/[^\s/@]*:[^\s/@]+@/g, "redis$1://[redacted]@");
}

const requireProject = createRequire(join(root, "package.json"));
const log4js = requireProject("log4js");
const getLogger = log4js.getLogger.bind(log4js);
const wrapped = new WeakSet();
log4js.getLogger = (...args) => {
  const logger = getLogger(...args);
  if (!wrapped.has(logger)) {
    wrapped.add(logger);
    const write = logger._log;
    if (typeof write !== "function") throw new Error("Unsupported framework logging implementation");
    logger._log = (level, values) => {
      const text = formatWithOptions({ depth: 5, maxArrayLength: 128, maxStringLength: 16384, customInspect: false }, ...values);
      return write.call(logger, level, [redact(text)]);
    };
  }
  return logger;
};

const managed = {
  notice,
  configure(configuration) {
    const getConfig = configuration.getConfig.bind(configuration);
    configuration.getConfig = name => {
      const original = getConfig(name);
      if (name === "redis") return { ...original, host: "127.0.0.1", port, username: "", password: secret, db: 0 };
      if (name === "bot") return { ...original, chromium_path: browser, puppeteer_ws: "", update_time: 0, restart_time: 0, update_cron: null, restart_cron: null, stop_cron: null, start_cron: null };
      if (name === "server" && framework === "trss") return { ...original, url: `http://127.0.0.1:${httpPort}`, port: { host: "127.0.0.1", port: httpPort, exclusive: true }, auth: { Authorization: `Bearer ${token}` }, https: {} };
      return original;
    };
  },
  async miaoIntent(plugin, action) {
    if (!plugin.e?.isMaster) return false;
    await plugin.e.reply(action === "restart" ? "Tsukimi 正在重启托管实例" : "Tsukimi 正在停止托管实例");
    notice(action, true);
    globalThis.Bot?.emit("exit", action === "restart" ? "restart" : "exit");
    setTimeout(() => process.exit(action === "restart" ? 0 : 255), 200);
    return true;
  },
};
globalThis[Symbol.for("tsukimi.managed.launch")] = managed;

const urls = new Map(Object.entries(pins).map(([relative, digest]) => [pathToFileURL(join(root, relative)).href, { relative, digest }]));
registerHooks({
  load(url, context, nextLoad) {
    const result = nextLoad(url, context);
    const pin = urls.get(url);
    if (!pin) return result;
    const bytes = readFileSync(new URL(url));
    if (createHash("sha256").update(bytes).digest("hex") !== pin.digest) throw new Error(`Managed framework source changed: ${pin.relative}`);
    let source = bytes.toString("utf8");
    const helper = 'globalThis[Symbol.for("tsukimi.managed.launch")]';
    if (pin.relative === "lib/config/config.js") {
      if (framework === "trss") source = source.replace("export default new (class Cfg", "const managedConfiguration = new (class Cfg");
      else source = source.replace("export default new Cfg()", "const managedConfiguration = new Cfg()");
      source += `\n${helper}.configure(managedConfiguration); export default managedConfiguration;\n`;
    } else if (pin.relative === "lib/config/redis.js") {
      if (framework === "trss") {
        source = source.replace("port: rc.port,", "port: rc.port, connectTimeout: 5000, reconnectStrategy: false,");
        source += `\nRedis.prototype.start = async function() { Bot.makeLog("error", "Managed Redis unavailable; framework autostart is disabled", "Redis"); if (this.exit) process.exit(1); return false; };\n`;
      }
      else source = `import { createClient } from "redis"; import cfg from "./config.js";
export default async function managedRedisInit() {
  const rc = cfg.redis;
  const client = createClient({ socket: { host: rc.host, port: rc.port, connectTimeout: 5000, reconnectStrategy: false }, password: rc.password, database: rc.db });
  client.on("error", () => { logger.error("Managed Redis connection failed; framework autostart is disabled"); process.exit(1); });
  await client.connect();
  if (await client.ping() !== "PONG") throw new Error("Managed Redis health failed");
  globalThis.redis = client;
  logger.info("Redis 连接成功 (Tsukimi managed)");
  return client;
}\n`;
    } else if (pin.relative === "lib/bot.js") {
      if (framework === "trss") source += `\nconst managedRun = Yunzai.prototype.run;
Yunzai.prototype.run = async function(...args) { const result = await managedRun.apply(this, args); if (this.stat.online === 2 && globalThis.redis?.isReady && this.server.listening) ${helper}.notice("initialized"); return result; };
const managedExitEvent = Yunzai.prototype.exitEvent;
Yunzai.prototype.exitEvent = async function(reason, ...args) { const result = await managedExitEvent.call(this, reason, ...args); if (reason === "restart" || reason === "exit") ${helper}.notice(reason === "restart" ? "restart" : "shutdown", true); return result; };\n`;
      else source += `\nconst managedRun = Yunzai.run;
Yunzai.run = async function(...args) { const result = await managedRun.apply(this, args); if (globalThis.redis?.isReady) ${helper}.notice(cfg.bot.skip_login ? "initialized_without_account" : "initialized"); return result; };\n`;
    } else if (framework === "miao" && pin.relative === "lib/config/qq.js") {
      source = source.replace("const ret = await inquirer.prompt(propmtList)", `${helper}.notice("awaiting_account");\n  const ret = await inquirer.prompt(propmtList)`);
      source = source.replace(/type: process\.platform == "win32" \? "Input" : "[^"\r\n]+",/, 'type: "password", mask: "*",');
    } else if (framework === "miao" && pin.relative === "lib/config/init.js") {
      source = source.replace("await createQQ()", "").replace("await redisInit()", "await redisInit()\n  await createQQ()\n  setLog()");
    } else if (framework === "miao" && pin.relative === "lib/config/check.js") {
      source = 'export async function checkRun() { console.info("[Tsukimi] process ownership is managed by Daemon; PM2 is not invoked"); }';
    } else if (framework === "miao" && pin.relative === "plugins/other/restart.js") {
      source += `\nRestart.prototype.restart = function() { return ${helper}.miaoIntent(this, "restart"); };\nRestart.prototype.stop = function() { return ${helper}.miaoIntent(this, "shutdown"); };\n`;
    } else if (framework === "miao" && pin.relative === "renderers/puppeteer/lib/puppeteer.js") {
      const start = source.indexOf("    let connectFlag = false");
      const end = source.indexOf('    this.browser.on("disconnected"', start);
      if (start < 0 || end <= start) throw new Error("Unexpected reviewed Miao renderer layout");
      source = source.slice(0, start) + `    try {
      this.browser = await puppeteer.launch(this.config);
    } catch (error) {
      logger.error("Managed Chromium failed to launch", error);
      return false;
    } finally {
      this.lock = false;
    }
    logger.info("Managed Chromium started");
` + source.slice(end);
    }
    return { ...result, format: "module", source };
  },
});

const puppeteer = (await import(pathToFileURL(requireProject.resolve("puppeteer")).href)).default;
const launchBrowser = puppeteer.launch.bind(puppeteer);
puppeteer.launch = options => launchBrowser({
  ...options,
  executablePath: browser,
  userDataDir: process.env.TSUKIMI_BROWSER_PROFILE,
  pipe: true,
  debuggingPort: undefined,
  env: Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.toUpperCase().startsWith("TSUKIMI_"))),
  args: (options?.args ?? []).filter(argument => {
    const name = argument.split("=", 1)[0].toLowerCase();
    return !name.startsWith("--remote-debugging-") && !["--no-sandbox", "--disable-setuid-sandbox", "--no-zygote", "--disable-web-security"].includes(name);
  }),
});
puppeteer.connect = async () => { throw new Error("Managed browser profiles do not reuse external or previous-session Chromium connections"); };
notice("initializing");
