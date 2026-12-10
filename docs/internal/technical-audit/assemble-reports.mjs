import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import * as filesystem from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const auditDirectory = path.dirname(fileURLToPath(import.meta.url));
const workspaceDirectory = path.resolve(auditDirectory, "../../..");
const chapterNames = [
  "01-软件总体架构.md",
  "02-软件启动与首次使用.md",
  "03-运行环境管理.md",
  "04-Yunzai安装与导入.md",
  "05-Yunzai托管与生命周期.md",
  "06-插件市场与插件管理.md",
  "07-依赖与配置管理.md",
  "08-Bridge与机器人账号.md",
  "09-数据库与高级运维.md",
  "10-网络代理与镜像源.md",
  "11-前后端通信与安全.md",
  "12-跨平台构建与发行.md",
  "13-数据存储与目录结构.md",
  "14-功能完成度与风险审计.md",
  "15-第三方依赖与外部资源来源.md",
  "16-审计方法与源码证据索引.md",
];
const mergedName = "TSUKIMI_TECHNICAL_REPORT.md";
const snapshotName = "SOURCE_SNAPSHOT.json";
const generatedNames = new Set([mergedName, snapshotName]);
const documentNames = ["README.md", ...chapterNames];
const sourceRoots = ["crates", "apps", "packages", "schemas", "manifests", "scripts", "tests", ".github", "distribution"];
const rootSources = ["AGENTS.md", "Cargo.toml", "Cargo.lock", "package.json", "pnpm-lock.yaml", "pnpm-workspace.yaml", "rust-toolchain.toml", ".node-version", ".gitignore", ".gitattributes", "eslint.config.mjs", "tsconfig.json", "tsconfig.base.json"];
const skippedDirectories = new Set(["target", "dist", "node_modules", ".git", "gen", "__pycache__"]);
const textExtensions = new Set([".rs", ".ts", ".vue", ".mjs", ".cjs", ".js", ".json", ".toml", ".lock", ".sql", ".yml", ".yaml", ".py", ".ps1", ".html", ".css", ".md", ".txt"]);
const sensitivePattern = /(?:[A-Za-z]:\\[^\s`"'<>|]+|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|github_pat_[A-Za-z0-9_]{20}|ghp_[A-Za-z0-9_]{20}|sk-[A-Za-z0-9]{24})/i;

function relativeName(absoluteName) {
  const relative = path.relative(workspaceDirectory, absoluteName);
  assert(relative && !relative.startsWith("..") && !path.isAbsolute(relative), "Path left the workspace");
  return relative.split(path.sep).join("/");
}

async function regularFile(absoluteName) {
  const information = await filesystem.lstat(absoluteName);
  assert(information.isFile() && !information.isSymbolicLink(), `Not an ordinary file: ${relativeName(absoluteName)}`);
  return information;
}

async function writeGenerated(name, text) {
  assert(generatedNames.has(name), "Only the named audit outputs may be written");
  const destination = path.join(auditDirectory, name);
  try {
    await regularFile(destination);
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
  await filesystem.writeFile(destination, text, "utf8");
}

async function sourceFiles(directory, destination) {
  const directoryInformation = await filesystem.lstat(directory);
  assert(directoryInformation.isDirectory() && !directoryInformation.isSymbolicLink(), "Source root must be an ordinary directory");
  for (const entry of await filesystem.readdir(directory, { withFileTypes: true })) {
    if (entry.isSymbolicLink()) continue;
    const absolute = path.join(directory, entry.name);
    if (entry.isDirectory() && !skippedDirectories.has(entry.name)) await sourceFiles(absolute, destination);
    if (entry.isFile() && textExtensions.has(path.extname(entry.name).toLowerCase())) destination.push(absolute);
  }
}

async function fingerprint(absoluteName) {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const before = await regularFile(absoluteName);
    const bytes = await filesystem.readFile(absoluteName);
    const after = await regularFile(absoluteName);
    if (before.size === after.size && before.mtimeMs === after.mtimeMs && before.ino === after.ino) {
      return { path: relativeName(absoluteName), bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
    }
  }
  throw new Error(`Source was changing during fingerprinting: ${relativeName(absoluteName)}`);
}

async function validateDocument(name, document) {
  assert(document.startsWith("# "), `Missing chapter title: ${name}`);
  assert(!sensitivePattern.test(document), `Sensitive pattern detected in ${name}; content is not printed`);
  const fenceLines = document.split(/\r?\n/).filter((line) => /^```/.test(line));
  assert(fenceLines.length % 2 === 0, `Unbalanced Markdown fences: ${name}`);
  for (const match of document.matchAll(/\[[^\]]*\]\(([^)]+)\)/g)) {
    const target = match[1].split("#")[0];
    if (!target || /^(?:https?:\/\/|mailto:)/.test(target)) continue;
    const absolute = path.resolve(auditDirectory, target);
    relativeName(absolute);
    if (absolute === path.join(auditDirectory, mergedName)) continue;
    await filesystem.access(absolute);
  }
}

assert((await filesystem.stat(path.join(workspaceDirectory, "Cargo.toml"))).isFile(), "Unexpected audit location");
const documents = [];
for (const name of documentNames) {
  const absolute = path.join(auditDirectory, name);
  await regularFile(absolute);
  const document = await filesystem.readFile(absolute, "utf8");
  await validateDocument(name, document);
  documents.push(document.replaceAll("\r\n", "\n").trimEnd());
}

const sourcePaths = rootSources.map((name) => path.join(workspaceDirectory, name));
for (const root of sourceRoots) await sourceFiles(path.join(workspaceDirectory, root), sourcePaths);
sourcePaths.sort((first, second) => relativeName(first).localeCompare(relativeName(second), "en"));
const records = [];
for (const source of sourcePaths) records.push(await fingerprint(source));
const snapshot = {
  format: "tsukimi.technical-audit.source-fingerprints.v1",
  capturedAt: new Date().toISOString(),
  gitHead: null,
  hashAlgorithm: "sha256-raw-bytes",
  scope: "Repository-relative source, configuration, locks and text contracts; no logs, generated build trees, binaries or local credentials",
  consistency: "Per-file stability checked; concurrent work prevents an atomic cross-file snapshot. Not a Git revision or release attestation.",
  fileCount: records.length,
  files: records,
};
await writeGenerated(snapshotName, `${JSON.stringify(snapshot, null, 2)}\n`);

const prefix = "# Tsukimi（月见）技术白皮书与功能实现报告 · 完整合并版\n\n本文件由审计索引及01～16章完整合并，不增加独立的实现结论。证据分级、源码截点、并行改动和发行限制以索引及16章为准。原始分章仍可单独阅读；源码/测试引用为仓库相对位置，不包含本机账号或凭据。\n\n---\n\n";
const merged = `${prefix}${documents.join("\n\n---\n\n")}\n`;
await writeGenerated(mergedName, merged);
assert.equal(await filesystem.readFile(path.join(auditDirectory, mergedName), "utf8"), merged, "Merged report differs from its inputs");
const mermaidCount = documents.reduce((total, document) => total + (document.match(/^```mermaid$/gm)?.length ?? 0), 0);
console.log(JSON.stringify({ chapters: chapterNames.length, sourceFiles: records.length, mermaidDiagrams: mermaidCount, mergedBytes: Buffer.byteLength(merged), capturedAt: snapshot.capturedAt, result: "audit_outputs_verified" }));
