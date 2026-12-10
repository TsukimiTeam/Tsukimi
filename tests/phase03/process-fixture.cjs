const net = require("node:net");
const readline = require("node:readline");

async function command(parts) {
  const socket = net.createConnection({ host: process.env.TSUKIMI_DATABASE_HOST, port: Number(process.env.TSUKIMI_DATABASE_PORT) });
  let input = Buffer.alloc(0);
  let waiting;
  socket.on("data", (bytes) => { input = Buffer.concat([input, bytes]); waiting?.(); });
  socket.on("error", () => waiting?.());
  const line = async () => {
    while (!input.includes("\r\n")) {
      await new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error("database deadline")), 2000);
        waiting = () => { clearTimeout(timer); resolve(); };
      });
    }
    const end = input.indexOf("\r\n");
    const result = input.subarray(0, end).toString("utf8");
    input = input.subarray(end + 2);
    return result;
  };
  const send = async (argumentsList) => {
    socket.write(`*${argumentsList.length}\r\n${argumentsList.map((value) => `$${Buffer.byteLength(value)}\r\n${value}\r\n`).join("")}`);
    const header = await line();
    if (!header.startsWith("$")) return header;
    const length = Number(header.slice(1));
    if (length === -1) return "not_found";
    const value = await line();
    if (Buffer.byteLength(value) !== length) throw new Error("database length mismatch");
    return value;
  };
  try {
    if (await send(["AUTH", process.env.TSUKIMI_DATABASE_PASSWORD]) !== "+OK") throw new Error("authentication failed");
    return await send(parts);
  } finally {
    socket.destroy();
  }
}

if (process.argv.includes("crash")) {
  console.log("phase03-fixture: 明确的崩溃 fixture，不是框架运行证据");
  setTimeout(() => process.exit(17), 80);
} else {
  const identity = process.env.TEST_INSTANCE;
  console.log(`\u001b[32mphase03-fixture: 中文 ${identity} pid=${process.pid}\u001b[0m`);
  const input = readline.createInterface({ input: process.stdin, terminal: false });
  input.on("line", async (text) => {
    try {
      if (text === "save") console.log(`database-save:${await command(["SET", "phase03:中文", identity])}`);
      else if (text === "load") console.log(`database-load:${await command(["GET", "phase03:中文"])}`);
      else if (text === "flood") process.stdout.write(Array.from({ length: 6000 }, (_, index) => `日志${index}:${identity}\n`).join(""));
      else console.log(`input:${text}:${identity}`);
    } catch (error) {
      console.error(`fixture-error:${error.message}`);
    }
  });
  const timer = setInterval(() => console.log(`heartbeat:${identity}`), 200);
  process.on("SIGINT", () => {
    clearInterval(timer);
    console.log(`phase03-fixture: 优雅停止 ${identity}`);
    input.close();
    process.exit(0);
  });
}
