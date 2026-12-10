import { DesktopTransport } from "./sdk/transport.js";
import { TsukimiClient } from "./sdk/generated.js";

const messages = {
  zh: {
    description: "开发验证页：调用同一份 TypeScript SDK 和本地 API。关闭窗口会隐藏到托盘；菜单可选择仅退出界面，或正常停止所有托管实例与守护进程后退出。",
    check: "检查真实连接",
    waiting: "正在查询本地守护进程…",
    ready: "已连接本地守护进程",
    failed: "连接失败；请检查数据目录权限及守护进程。",
    language: "English",
  },
  en: {
    description: "Development verification page using the shared TypeScript SDK and local API. Closing hides to the tray. The menu can exit only this window or stop all managed instances and the daemon before exiting.",
    check: "Check live connection",
    waiting: "Querying the local daemon…",
    ready: "Connected to the local daemon",
    failed: "Connection failed. Check the data directory permissions and daemon.",
    language: "简体中文",
  },
};

let locale = navigator.language.startsWith("zh") ? "zh" : "en";
const transport = new DesktopTransport((command, args) => window.__TAURI__.core.invoke(command, args));
const client = new TsukimiClient(transport);

function translate() {
  document.documentElement.lang = locale === "zh" ? "zh-CN" : "en";
  for (const key of ["description", "check", "language"]) {
    document.getElementById(key).textContent = messages[locale][key];
  }
  document.getElementById("status").textContent = "";
}

async function health() {
  const button = document.getElementById("check");
  button.disabled = true;
  document.getElementById("status").textContent = messages[locale].waiting;
  document.getElementById("result").textContent = "";
  try {
    const result = await client.health();
    document.getElementById("result").textContent = JSON.stringify(result, null, 2);
    document.getElementById("status").textContent = messages[locale].ready;
    document.title = `Tsukimi（月见） · ${messages[locale].ready}`;
  } catch {
    document.getElementById("status").textContent = messages[locale].failed;
  } finally {
    button.disabled = false;
  }
}

async function observeTestInstance(identifier) {
  let cursor = 0;
  let sessionId = null;
  let generation = null;
  let observed = 0;
  let text = "";
  document.getElementById("check").disabled = true;
  while (true) {
    try {
      const process = await client.instanceProcess(identifier);
      if (process.state !== "running" || !process.process || !/^[a-f0-9]{32}$/.test(process.sessionId)) {
        throw new Error("The test instance is not a live owned session");
      }
      if (sessionId !== null && (process.sessionId !== sessionId || process.generation !== generation)) {
        throw new Error("The test instance changed its process session");
      }
      sessionId = process.sessionId;
      generation = process.generation;
      const page = await client.instanceLogs(identifier, { after: cursor, limit: 64 });
      if (!Number.isSafeInteger(page.cursor) || page.cursor < cursor || !Array.isArray(page.items)) {
        throw new Error("Invalid actual log cursor");
      }
      cursor = page.cursor;
      for (const entry of page.items) {
        if (entry.sessionId === sessionId && entry.seq > observed && entry.text.length) {
          observed = entry.seq;
          text = (text + entry.text).slice(-8192);
        }
      }
      if (observed > 0) {
        document.getElementById("status").textContent = "Real owned instance / 真实托管实例日志";
        document.getElementById("result").textContent = text;
        document.title = `Tsukimi instance-probe:${identifier}:${sessionId}:${generation}:${observed}`;
      }
      await new Promise((resolve) => setTimeout(resolve, page.hasMore ? 0 : 200));
    } catch {
      document.getElementById("status").textContent = "Instance probe failed / 实例日志验收失败";
      document.title = "Tsukimi instance-probe-failed";
      return;
    }
  }
}

document.getElementById("check").addEventListener("click", health);
document.getElementById("language").addEventListener("click", () => {
  locale = locale === "zh" ? "en" : "zh";
  translate();
});
translate();
const testInstance = window.__TSUKIMI_INSTANCE_PROBE__;
if (typeof testInstance === "string" && /^[a-f0-9]{32}$/.test(testInstance)) {
  observeTestInstance(testInstance);
} else {
  health();
}
