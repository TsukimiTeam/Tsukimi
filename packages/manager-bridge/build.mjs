import { readFile, writeFile, mkdir } from "node:fs/promises";
import { createHash } from "node:crypto";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(fileURLToPath(import.meta.url));
const runtime = await readFile(path.join(root, "dist/guoba.js"), "utf8");
const bridge = await readFile(path.join(root, "dist/index.js"), "utf8");
const localImport = /^import \{ GuobaRuntime, guobaGrants, guobaMethod \} from "\.\/guoba\.js";\r?\n/m;
if (!localImport.test(bridge)) throw new Error("Bridge entry must use the single Guoba helper import");
const inlined = runtime.replace(/^export (?=(?:function|class) (?:GuobaRuntime|guobaGrants|guobaMethod)\b)/gm, "");
if (/^export |^import .* from ["'](?!node:)/m.test(inlined)) throw new Error("Guoba runtime must be self-contained");
const content = Buffer.from(`${inlined}\n${bridge.replace(localImport, "")}`.replaceAll("\r\n", "\n"));
const target = path.join(root, "artifact/index.js");
if (process.argv.includes("--check")) {
  const current = await readFile(target);
  if (!current.equals(content)) throw new Error("Bridge artifact differs from the TypeScript build");
} else {
  await mkdir(path.dirname(target), { recursive: true });
  await writeFile(target, content);
}
console.log(JSON.stringify({ artifact: "packages/manager-bridge/artifact/index.js", bytes: content.byteLength, sha256: createHash("sha256").update(content).digest("hex"), checked: process.argv.includes("--check") }));
