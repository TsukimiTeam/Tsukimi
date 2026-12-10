import { createHmac, randomBytes, timingSafeEqual } from "node:crypto";
import { monitorEventLoopDelay } from "node:perf_hooks";
import { isAbsolute, join } from "node:path";
import { pathToFileURL } from "node:url";
import { GuobaRuntime, guobaGrants, guobaMethod } from "./guoba.js";

type Framework = "trss" | "miao";
type Properties = Record<string, unknown>;
type AccountState = "online" | "offline" | "connecting" | "unknown";
type EventHandler = (...args: unknown[]) => unknown;
type Host = Properties & { on?: (event: string, handler: EventHandler) => void; off?: (event: string, handler: EventHandler) => void };
const host = globalThis as typeof globalThis & { Bot?: Host; redis?: { isReady?: boolean; isOpen?: boolean } };
const MAX_FRAME_BYTES = 65536;

function record(value: unknown): Properties | undefined {
  return value !== null && typeof value === "object" ? value as Properties : undefined;
}

function publicText(value: unknown, maximum: number): string | undefined {
  if (typeof value !== "string" || value.length === 0 || Buffer.byteLength(value) > maximum || /[\p{Cc}\p{Cf}]/u.test(value)) return;
  return value;
}

function identifier(value: unknown): string | undefined {
  const text = typeof value === "number" && Number.isSafeInteger(value) ? String(value) : publicText(value, 96);
  return text && /^[a-zA-Z0-9._-]+$/.test(text) ? text : undefined;
}

function accountStatus(client: Properties | undefined): AccountState {
  if (typeof client?.isOnline !== "function") return "unknown";
  try {
    const online = client.isOnline.call(client);
    return online === true ? "online" : online === false ? "offline" : "unknown";
  } catch {
    return "unknown";
  }
}

type Account = { adapter: string; accountId: string; state: AccountState; nickname: string | null; avatarUrl: string | null; onlineSince: number | null };

function account(adapterId: string, platform: string, accountId: string, state: AccountState, nickname: unknown, avatar: unknown): Account {
  const value: Account = { adapter: `${platform}:${adapterId}`, accountId, state, nickname: null, avatarUrl: null, onlineSince: null };
  const safeName = publicText(nickname, 96);
  if (safeName) value.nickname = safeName;
  const raw = publicText(avatar, 512);
  if (raw) {
    try {
      const url = new URL(raw);
      if (url.protocol === "https:" && !url.username && !url.password && !url.search && !url.hash) value.avatarUrl = url.href;
    } catch {
      return value;
    }
  }
  return value;
}

function trssAccounts(bot: Host): Account[] {
  const accounts: Account[] = [];
  const bots = record(bot.bots);
  if (!bots) return accounts;
  for (const key of Object.keys(bots).slice(0, 512)) {
    const item = record(bots[key]);
    const adapter = record(item?.adapter);
    if (!item || !adapter) continue;
    try {
      if (adapter.name === "OneBotv11" && adapter.id === "QQ") {
        if (!/^[1-9][0-9]{0,15}$/.test(key)) continue;
        const socket = record(item.ws);
        const info = record(item.info);
        const state = socket?.readyState === 1 && String(info?.user_id) === key ? "online" : socket?.readyState === 0 ? "connecting" : "unknown";
        accounts.push(account("onebot_v11", "qq", key, state, info?.nickname, undefined));
      } else if (adapter.name === "ICQQ" && adapter.id === "QQ") {
        if (!/^[1-9][0-9]{0,15}$/.test(key)) continue;
        const client = record(item.sdk);
        accounts.push(account("icqq", "qq", key, accountStatus(client), client?.nickname, undefined));
      } else if (adapter.name === "QQBot" && adapter.id === "QQBot") {
        const socket = record(record(item.sdk)?.ws);
        const info = record(item.info);
        const accountId = identifier(info?.id);
        const name = publicText(info?.username, 96);
        if (!accountId || !name) continue;
        const state = socket?.readyState === 1 ? "online" : socket?.readyState === 0 ? "connecting" : "unknown";
        const avatar = typeof info?.avatar === "string" && !info.avatar.startsWith("https://q.qlogo.cn/g?") ? info.avatar : undefined;
        accounts.push(account("qqbot", "qq", accountId, state, name, avatar));
      }
      if (accounts.length >= 64) break;
    } catch {
      continue;
    }
  }
  return accounts;
}

type Loader = { priority?: unknown[]; pluginCountMap?: Map<string, number> };
type ReadOnlyConfig = { getConfig(name: string): unknown };

class RuntimeObservation {
  readonly delay = monitorEventLoopDelay({ resolution: 20 });
  private remove: (() => void)[] = [];
  private monitoring = false;
  constructor(readonly framework: Framework, readonly loader: Loader, readonly config?: ReadOnlyConfig) {}

  metricsEnabled(enabled: boolean) {
    if (enabled === this.monitoring) return;
    this.monitoring = enabled;
    if (enabled) {
      this.delay.reset();
      this.delay.enable();
    } else {
      this.delay.disable();
      this.delay.reset();
    }
  }

  observe(event: string, listener: EventHandler) {
    const bot = host.Bot;
    if (typeof bot?.on !== "function" || typeof bot.off !== "function") return;
    bot.on(event, listener);
    this.remove.push(() => bot.off?.(event, listener));
  }

  dispose() {
    this.metricsEnabled(false);
    for (const remove of this.remove.splice(0)) remove();
  }

  private miaoSkipLogin(): boolean | undefined {
    try {
      const settings = record(this.config?.getConfig("bot"));
      return typeof settings?.skip_login === "boolean" ? settings.skip_login : undefined;
    } catch {
      return;
    }
  }

  ready(): boolean | null {
    const bot = host.Bot;
    if (!bot) return null;
    if (this.framework === "trss") {
      const value = record(bot.stat)?.online;
      return value === 2 ? true : value === 0 || value === 1 ? false : null;
    }
    if (this.miaoSkipLogin() === true) return null;
    return accountStatus(bot) === "online" ? true : null;
  }

  accounts(): Account[] {
    const bot = host.Bot;
    if (!bot) return [];
    if (this.framework === "trss") return trssAccounts(bot);
    if (this.miaoSkipLogin() !== false) return [];
    const identity = identifier(bot.uin);
    if (!identity || !/^[1-9][0-9]{4,14}$/.test(identity)) return [];
    return [account("icqq", "qq", identity, accountStatus(bot), bot.nickname, undefined)];
  }

  plugins(): { name: string; status: "loaded" | "unknown" }[] {
    if (!Array.isArray(this.loader.priority)) return [];
    const keys = new Set<string>();
    for (const item of this.loader.priority.slice(0, 1024)) {
      const key = publicText(record(item)?.key, 128);
      if (key && /^[\p{L}\p{N}_.-]+(?:\/[\p{L}\p{N}_.-]+)?$/u.test(key)) keys.add(key);
      if (keys.size >= 128) break;
    }
    const plugins: { name: string; status: "loaded" | "unknown" }[] = [...keys].sort().map(name => ({ name, status: "loaded" }));
    if (this.loader.pluginCountMap instanceof Map) {
      for (const name of this.loader.pluginCountMap.keys()) {
        if (plugins.length >= 128) break;
        if (!keys.has(name) && publicText(name, 128) && /^[\p{L}\p{N}_.-]+(?:\/[\p{L}\p{N}_.-]+)?$/u.test(name)) plugins.push({ name, status: "unknown" });
      }
    }
    return plugins;
  }

  metrics() {
    if (!this.monitoring) return null;
    const memory = process.memoryUsage();
    const cpu = process.cpuUsage();
    const mean = this.delay.mean;
    const result = {
      uptimeSeconds: process.uptime(), rssBytes: memory.rss, heapUsedBytes: memory.heapUsed, heapTotalBytes: memory.heapTotal,
      cpuUserMicros: cpu.user, cpuSystemMicros: cpu.system, eventLoopDelayMs: Number.isFinite(mean) ? mean / 1e6 : null,
    };
    this.delay.reset();
    return result;
  }

  snapshot(allowAccounts: boolean) {
    const accounts = allowAccounts ? this.accounts() : [];
    let accountBudget = 40_000;
    const boundedAccounts = accounts.filter(account => {
      accountBudget -= Buffer.byteLength(JSON.stringify(account)) + 1;
      return accountBudget >= 0;
    });
    return {
      ready: this.ready(),
      plugins: this.plugins(),
      redis: host.redis?.isReady === true ? "connected" : host.redis?.isOpen === false ? "disconnected" : "unknown",
      metrics: this.metrics(),
      accounts: boundedAccounts,
    };
  }
}

type Options = {
  url: string;
  token: Buffer;
  instanceId: string;
  sessionId: string;
  framework: Framework;
  frameworkRoot: string;
  monitoring: boolean;
  guoba: ReturnType<typeof guobaGrants>;
};

function options(): Options | undefined {
  const token = process.env.TSUKIMI_BRIDGE_TOKEN;
  delete process.env.TSUKIMI_BRIDGE_TOKEN;
  const guoba = guobaGrants(process.env.TSUKIMI_BRIDGE_GUOBA_GRANTS);
  delete process.env.TSUKIMI_BRIDGE_GUOBA_GRANTS;
  if (!token) return;
  const url = process.env.TSUKIMI_BRIDGE_URL;
  const instanceId = process.env.TSUKIMI_BRIDGE_INSTANCE_ID;
  const sessionId = process.env.TSUKIMI_BRIDGE_SESSION_ID;
  const framework = process.env.TSUKIMI_BRIDGE_FRAMEWORK;
  const frameworkRoot = process.env.TSUKIMI_BRIDGE_FRAMEWORK_ROOT;
  const port = /^ws:\/\/127\.0\.0\.1:([1-9][0-9]{0,4})\/bridge$/.exec(url ?? "")?.[1];
  if (!url || !port || Number(port) > 65535 || !/^[a-f0-9]{64}$/.test(token)
    || !instanceId || !/^[a-f0-9]{32}$/.test(instanceId)
    || !sessionId || !/^[a-f0-9]{32}$/.test(sessionId)
    || (framework !== "trss" && framework !== "miao")
    || !frameworkRoot || !isAbsolute(frameworkRoot)) return;
  return { url, token: Buffer.from(token, "hex"), instanceId, sessionId, framework, frameworkRoot, monitoring: process.env.TSUKIMI_BRIDGE_ADVANCED_MONITORING !== "false", guoba };
}

const startup = options();
const runtimeId = randomBytes(16).toString("hex");
const capabilities = (settings: Options) => ["accounts.observe", ...(settings.guoba.size ? ["guoba.config"] : []), ...(settings.framework === "trss" ? ["runtime.lifecycle"] : []), "runtime.snapshot"].sort();

class Connection {
  private socket: WebSocket | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private sampleTimer: ReturnType<typeof setInterval> | undefined;
  private deadlineTimer: ReturnType<typeof setTimeout> | undefined;
  private active = false;
  private welcomed = false;
  private attempt = 0;
  private sequence = 0;
  private lifecycleInstalled = false;
  private accountsAllowed = false;
  private guobaAllowed = false;
  private sentChallenge = "";
  private expectedServerProof: Buffer | undefined;
  private recentRequests = new Set<string>();
  private lastResponseAt = 0;
  private readonly guoba: GuobaRuntime;

  constructor(readonly settings: Options, readonly observation: RuntimeObservation) {
    this.guoba = new GuobaRuntime(settings.frameworkRoot, settings.guoba);
  }

  start() {
    if (this.active) return;
    this.active = true;
    this.observation.metricsEnabled(this.settings.monitoring);
    this.connect();
  }

  stop() {
    this.active = false;
    this.welcomed = false;
    clearTimeout(this.timer);
    clearTimeout(this.deadlineTimer);
    clearInterval(this.sampleTimer);
    this.observation.dispose();
    this.socket?.close(1000);
    this.settings.token.fill(0);
  }

  private send(message: Properties) {
    if (this.socket?.readyState !== WebSocket.OPEN) return;
    const encoded = JSON.stringify(message);
    if (Buffer.byteLength(encoded) > MAX_FRAME_BYTES || this.socket.bufferedAmount > MAX_FRAME_BYTES) {
      this.socket.close(4009);
      return;
    }
    this.socket.send(encoded);
  }

  private sample(requestId?: string) {
    if (!this.welcomed) return;
    if (this.sequence >= Number.MAX_SAFE_INTEGER) return this.stop();
    let snapshot: ReturnType<RuntimeObservation["snapshot"]>;
    try {
      snapshot = this.observation.snapshot(this.accountsAllowed);
    } catch {
      this.socket?.close(4008);
      return;
    }
    this.sequence += 1;
    this.send(requestId ? { kind: "response", requestId, seq: this.sequence, snapshot }
      : { kind: "snapshot", seq: this.sequence, snapshot });
  }

  private intent(reason: unknown) {
    if (!this.welcomed || (reason !== "restart" && reason !== "exit")) return;
    if (this.sequence >= Number.MAX_SAFE_INTEGER) return this.stop();
    this.sequence += 1;
    this.send({ kind: "event", seq: this.sequence, event: reason === "restart" ? "restart_intent" : "shutdown_intent", source: "framework" });
  }

  private connect() {
    if (!this.active) return;
    this.welcomed = false;
    this.accountsAllowed = false;
    this.guobaAllowed = false;
    this.sentChallenge = "";
    this.expectedServerProof = undefined;
    this.recentRequests.clear();
    const socket = new WebSocket(this.settings.url);
    this.socket = socket;
    this.deadlineTimer = setTimeout(() => socket.close(4008), 5000);
    this.deadlineTimer.unref();
    socket.addEventListener("message", event => {
      if (this.socket !== socket) return;
      try {
        if (typeof event.data !== "string" || Buffer.byteLength(event.data) > MAX_FRAME_BYTES) throw new Error("frame");
        const message = record(JSON.parse(event.data));
        if (!message) throw new Error("message");
        this.message(message);
      } catch {
        socket.close(4008);
      }
    });
    socket.addEventListener("error", () => socket.close());
    socket.addEventListener("close", () => {
      if (this.socket !== socket) return;
      this.welcomed = false;
      clearTimeout(this.deadlineTimer);
      clearInterval(this.sampleTimer);
      if (!this.active) return;
      const wait = Math.min(30_000, 500 * 2 ** Math.min(this.attempt++, 6)) + randomBytes(2).readUInt16LE() % 250;
      this.timer = setTimeout(() => this.connect(), wait);
      this.timer.unref();
    });
  }

  private message(message: Properties) {
    if (message.kind === "challenge" && !this.welcomed && !this.sentChallenge) {
      if (Object.keys(message).length !== 2 || typeof message.challenge !== "string" || !/^[a-f0-9]{64}$/.test(message.challenge)) throw new Error("challenge");
      this.sentChallenge = message.challenge;
      const negotiated = capabilities(this.settings);
      const clientNonce = randomBytes(32).toString("hex");
      const input = `tsukimi-bridge-v1\n${message.challenge}\n${this.settings.instanceId}\n${this.settings.sessionId}\n${runtimeId}\n${negotiated.join(",")}\n${clientNonce}`;
      const proof = createHmac("sha256", this.settings.token).update(input).digest("hex");
      this.expectedServerProof = createHmac("sha256", this.settings.token).update(input.replace("tsukimi-bridge-v1\n", "tsukimi-bridge-server-v1\n")).digest();
      this.send({ kind: "hello", protocolVersion: 1, instanceId: this.settings.instanceId, sessionId: this.settings.sessionId, runtimeId, challenge: message.challenge, clientNonce, proof, capabilities: negotiated });
      return;
    }
    if (message.kind === "welcome" && this.sentChallenge && !this.welcomed) {
      const expected = capabilities(this.settings);
      if (Object.keys(message).length !== 6 || message.protocolVersion !== 1 || message.maxMessageBytes !== MAX_FRAME_BYTES || message.heartbeatMs !== 5000
        || typeof message.proof !== "string" || !/^[a-f0-9]{64}$/.test(message.proof)
        || !this.expectedServerProof || !timingSafeEqual(this.expectedServerProof, Buffer.from(message.proof, "hex"))
        || !Array.isArray(message.capabilities) || !message.capabilities.every(value => typeof value === "string" && expected.includes(value))
        || new Set(message.capabilities).size !== message.capabilities.length
        || !message.capabilities.includes("runtime.snapshot")) throw new Error("welcome");
      this.welcomed = true;
      this.accountsAllowed = message.capabilities.includes("accounts.observe");
      this.guobaAllowed = message.capabilities.includes("guoba.config");
      this.attempt = 0;
      clearTimeout(this.deadlineTimer);
      if (!this.lifecycleInstalled && message.capabilities.includes("runtime.lifecycle")) {
        this.observation.observe("exit", reason => this.intent(reason));
        this.lifecycleInstalled = true;
      }
      this.sampleTimer = setInterval(() => this.sample(), 2000);
      this.sampleTimer.unref();
      return;
    }
    if (message.kind === "request" && this.welcomed) {
      const requestId = message.requestId;
      if (Object.keys(message).length !== 3 || message.method !== "snapshot.get" || !this.acceptRequest(requestId) || Date.now() - this.lastResponseAt < 100) throw new Error("request");
      this.lastResponseAt = Date.now();
      this.sample(requestId);
      return;
    }
    if (message.kind === "guobaRequest" && this.welcomed && this.guobaAllowed) {
      const { requestId, method, pluginId, sha256, params } = message;
      if (Object.keys(message).length !== 6 || !["pluginId", "sha256", "params"].every(key => Object.hasOwn(message, key))
        || !guobaMethod(method) || !this.acceptRequest(requestId)) throw new Error("request");
      const socket = this.socket;
      const current = () => this.socket === socket && socket?.readyState === WebSocket.OPEN && this.welcomed;
      void this.guoba.run(method, pluginId, sha256, params, current).then(result => {
        if (current()) this.send({ kind: "guobaResponse", requestId, method, ...result });
      }).catch(() => {
        if (current()) socket?.close(4008);
      });
      return;
    }
    throw new Error("unsupported");
  }

  private acceptRequest(requestId: unknown): requestId is string {
    if (typeof requestId !== "string" || !/^[a-f0-9]{32}$/.test(requestId) || this.recentRequests.has(requestId)) return false;
    this.recentRequests.add(requestId);
    if (this.recentRequests.size > 32) this.recentRequests.delete(this.recentRequests.values().next().value!);
    return true;
  }
}

let connection: Connection | undefined;
let starting: Promise<void> | undefined;
let waitTimer: ReturnType<typeof setInterval> | undefined;
async function activate() {
  if (!startup || connection) return;
  const loaderUrl = pathToFileURL(join(startup.frameworkRoot, "lib", "plugins", "loader.js")).href;
  const loader = record((await import(loaderUrl)).default) as Loader | undefined;
  if (!loader) return;
  const config = startup.framework === "miao"
    ? (await import(pathToFileURL(join(startup.frameworkRoot, "lib", "config", "config.js")).href)).default as ReadOnlyConfig
    : undefined;
  connection = new Connection(startup, new RuntimeObservation(startup.framework, loader, config));
  connection.start();
}

function ensureStarted() {
  if (starting || !startup) return;
  starting = activate().catch(() => { startup.token.fill(0); });
}

if (startup) {
  waitTimer = setInterval(() => {
    if (host.Bot && typeof (globalThis as Properties).plugin === "function") {
      clearInterval(waitTimer);
      ensureStarted();
    }
  }, 100);
  waitTimer.unref();
}

export default class TsukimiBridge {
  name = "tsukimi-manager-bridge";
  dsc = "Tsukimi runtime observation and opt-in configuration";
  event = "message";
  priority = 10000;
  rule: never[] = [];
  task: never[] = [];
  init() { clearInterval(waitTimer); ensureStarted(); }
  destroy() { clearInterval(waitTimer); connection?.stop(); }
}
