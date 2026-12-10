import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import Ajv2020 from "ajv/dist/2020.js";
import { Validator } from "@seriousme/openapi-schema-validator";
import { standaloneSchema } from "./contract-schema.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
assert.ok(args.length === 0 || (args.length === 1 && ["--check", "--freeze"].includes(args[0])),
  "Use pnpm generate, pnpm contracts:check, or pnpm contracts:freeze");
const freeze = args[0] === "--freeze";
const check = args[0] === "--check";
const file = path.join(root, "schemas/openapi.json");
const source = (await fs.readFile(file, "utf8")).replaceAll("\r\n", "\n");
const api = JSON.parse(source);
assert.equal(api.openapi, "3.1.0");
const openapiValidator = new Validator();
const validation = await openapiValidator.validate(api);
assert.ok(validation.valid, JSON.stringify(validation.errors));
const schemas = api.components.schemas;
const ajv = new Ajv2020({ strict: true });
for (const name of Object.keys(schemas)) ajv.compile(standaloneSchema(api, name));
ajv.compile(JSON.parse(await fs.readFile(path.join(root, "schemas/bridge.schema.json"), "utf8")));
const banner = `// Generated from schemas/openapi.json; SHA-256 ${createHash("sha256").update(source).digest("hex")}\n`;

function type(schema) {
  if (schema.$ref) {
    const name = schema.$ref.split("/").at(-1);
    assert.ok(Object.hasOwn(schemas, name), `unknown schema ${name}`);
    return name;
  }
  if (Object.hasOwn(schema, "const")) return JSON.stringify(schema.const);
  if (schema.enum) return schema.enum.map((entry) => JSON.stringify(entry)).join(" | ");
  if (schema.oneOf || schema.anyOf) return (schema.oneOf ?? schema.anyOf).map(type).join(" | ");
  if (Array.isArray(schema.type)) return schema.type.map((entry) => type({ ...schema, type: entry })).join(" | ");
  if (schema.type === "array") return `Array<${type(schema.items)}>`;
  if (schema.type === "object") {
    const members = Object.entries(schema.properties ?? {}).map(([name, value]) =>
      `${JSON.stringify(name)}${schema.required?.includes(name) ? "" : "?"}: ${type(value)};`);
    if (schema.additionalProperties && typeof schema.additionalProperties === "object") {
      members.push(`[key: string]: ${type(schema.additionalProperties)};`);
    }
    return members.length ? `{ ${members.join(" ")} }` : "Record<string, never>";
  }
  return ({ integer: "number", number: "number", string: "string", boolean: "boolean", null: "null" })[schema.type] ?? "unknown";
}

const declarations = Object.entries(schemas).map(([name, schema]) => `export type ${name} = ${type(schema)};`);
const methods = [];
const operations = [];
const seen = new Set();
for (const [route, entry] of Object.entries(api.paths)) {
  assert.ok(route.startsWith("/api/v1/"));
  for (const [method, operation] of Object.entries(entry)) {
    if (!["get", "post", "put", "delete", "patch"].includes(method)) continue;
    assert.ok(operation.operationId && !seen.has(operation.operationId), "missing/duplicate operationId");
    seen.add(operation.operationId);
    const result = Object.entries(operation.responses).find(([code]) => code.startsWith("2"));
    if (!result) continue;
    const resultSchema = result[1].content?.["application/json"]?.schema;
    if (!resultSchema) continue;
    const bodySchema = operation.requestBody?.content?.["application/json"]?.schema;
    const parameters = (operation.parameters ?? []).map((item) => item.$ref
      ? api.components.parameters[item.$ref.split("/").at(-1)] : item);
    const inputs = [];
    const pathParameters = parameters.filter((item) => item.in === "path");
    const identifiers = [...route.matchAll(/\{([A-Za-z][A-Za-z0-9_]*)\}/g)].map((part) => part[1]);
    assert.deepEqual(new Set(identifiers), new Set(pathParameters.map((param) => param.name)), `Invalid path parameters for ${route}`);
    for (const param of pathParameters) {
      inputs.push(`${param.name}: string`);
    }
    const routeExpression = pathParameters.length
      ? "`" + route.replace(/\{([A-Za-z][A-Za-z0-9_]*)\}/g, (_, name) => `\${encodeURIComponent(${name})}`) + "`"
      : JSON.stringify(route);
    if (bodySchema) inputs.push(`body: Types.${type(bodySchema)}`);
    const queries = parameters.filter((item) => item.in === "query");
    if (queries.length) inputs.push(`query: { ${queries.map((item) => `${item.name}?: ${type(item.schema)}`).join("; ")} } = {}`);
    const idempotent = parameters.some((item) => item.name === "Idempotency-Key");
    operations.push({ method: method.toUpperCase(), path: route, body: bodySchema ? type(bodySchema) : null, response: type(resultSchema), idempotent,
      pathParameters: Object.fromEntries(pathParameters.map((item) => [item.name, item.schema])),
      queries: Object.fromEntries(queries.map((item) => [item.name, item.schema])) });
    if (idempotent) inputs.push("idempotencyKey: string");
    const routeArgument = queries.length ? `withQuery(${routeExpression}, query)` : routeExpression;
    const parts = [`method: ${JSON.stringify(method.toUpperCase())}`, `path: ${routeArgument}`];
    if (bodySchema) parts.push("body");
    if (idempotent) parts.push("idempotencyKey");
    methods.push(`  ${operation.operationId}(${inputs.join(", ")}): Promise<Types.${type(resultSchema)}> {\n    return this.transport.request<Types.${type(resultSchema)}>({ ${parts.join(", ")} });\n  }`);
  }
}
const sdk = `${banner}import type * as Types from "@tsukimi/types";\nimport { withQuery, type Transport } from "./transport.js";\n\nexport class TsukimiClient {\n  constructor(readonly transport: Transport) {}\n\n${methods.join("\n\n")}\n}\n`;
const definitions = Object.assign({}, ...Object.keys(schemas).map((name) => standaloneSchema(api, name).$defs));
const mockContracts = `${banner}export const operations = ${JSON.stringify(operations, null, 2)} as const;\n\nexport const definitions = ${JSON.stringify(definitions, null, 2)};\n`;
const outputs = {
  "packages/types/src/generated.ts": `${banner}${declarations.join("\n\n")}\n`,
  "packages/sdk/src/generated.ts": sdk,
  "packages/mock/src/generated.ts": mockContracts,
  "packages/sdk/src/event-types.ts": `${banner}export const eventTypes = ${JSON.stringify(schemas.Event.properties.type.enum)} as const;\n`,
  ...Object.fromEntries(Object.entries({ event: "Event", stream: "StreamMessage", config: "Settings", task: "Task",
    "runtime-manifest": "RuntimeManifest", runtime: "Runtime", "runtime-plan": "RuntimePlan", platform: "PlatformReport",
    "runtime-bindings": "RuntimeBindings", network: "NetworkConfiguration", "instance-configuration": "InstanceConfiguration", "instance-isolation": "InstanceIsolation",
    "instance-process": "InstanceProcess", "instance-metrics": "InstanceMetrics", "instance-logs": "InstanceLogPage", "instance-bridge": "InstanceBridge",
    "config-document": "ConfigDocument", "framework-config-profile": "FrameworkConfigProfile", "guoba-form": "GuobaForm",
    "plugin-inventory": "PluginInventory", "plugin-change-plan": "PluginChangePlan", "dependency-change-plan": "DependencyChangePlan",
    "diagnostic-report": "DiagnosticReport", "leveldb-inspection": "LevelDbInspection", "sqlite-data-page": "SqliteDataPage",
    "sqlite-backup-manifest": "SqliteBackupManifest", "redis-value-page": "RedisValuePage", "redis-write-receipt": "RedisWriteReceipt",
    "resource-history": "ResourceHistoryPage",
    "instance-schedule": "InstanceSchedule", "schedule-runs": "ScheduleRunPage", "remote-event": "RemoteEvent",
    "remote-stream": "RemoteStreamMessage", "plugin-market":"MarketPage", "plugin-market-target":"MarketTarget", "plugin-market-change-plan":"MarketChangePlan", "plugin-protection":"PluginProtectionStatus" }).map(([file, name]) =>
    [`schemas/${file}.schema.json`, `${JSON.stringify(standaloneSchema(api, name), null, 2)}\n`])),
};
for (const [target, text] of Object.entries(outputs)) {
  const destination = path.join(root, target);
  if (check || freeze) {
    assert.equal((await fs.readFile(destination, "utf8")).replaceAll("\r\n", "\n"), text, `${target} is stale; run pnpm generate`);
  } else {
    await fs.mkdir(path.dirname(destination), { recursive: true });
    await fs.writeFile(destination, text, "utf8");
  }
}
if (check || freeze) {
  const targets = ["openapi.json", ...(await fs.readdir(path.join(root, "schemas")))
    .filter((name) => name.endsWith(".schema.json"))].sort();
  const hashes = Object.fromEntries(await Promise.all(targets.map(async (name) => {
    const relative = `schemas/${name}`;
    const text = (await fs.readFile(path.join(root, relative), "utf8")).replaceAll("\r\n", "\n");
    return [relative, createHash("sha256").update(text).digest("hex")];
  })));
  const destination = path.join(root, "schemas/v1.freeze.json");
  if (freeze) {
    const git = (...parameters) => spawnSync("git", parameters, { cwd: root, encoding: "utf8" });
    const worktree = git("rev-parse", "--is-inside-work-tree");
    assert.equal(worktree.stdout?.trim(), "true", "Freeze only from the project Git worktree");
    const head = git("rev-parse", "--verify", "--quiet", "HEAD");
    assert.ok(head.status === 0 || head.status === 1, "Could not determine the freeze source commit");
    const sourceCommit = head.status === 0 ? head.stdout.trim() : null;
    await fs.writeFile(destination, `${JSON.stringify({ wireMajor: 1, apiVersion: api.info.version,
      hashAlgorithm: "sha256-normalized-lf", sourceCommit, hashes }, null, 2)}\n`, "utf8");
    console.log(`Explicit v1 freeze recorded for ${targets.length} contracts (base commit: ${sourceCommit ?? "unborn"}).`);
  } else {
    const frozen = JSON.parse(await fs.readFile(destination, "utf8"));
    assert.equal(frozen.wireMajor, 1);
    assert.equal(frozen.apiVersion, api.info.version);
    assert.equal(frozen.hashAlgorithm, "sha256-normalized-lf");
    assert.ok(frozen.sourceCommit === null || /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(frozen.sourceCommit ?? ""));
    assert.deepEqual(Object.keys(frozen.hashes).sort(), Object.keys(hashes).sort(), "Frozen contract files changed");
    for (const [relative, hash] of Object.entries(hashes)) {
      assert.equal(frozen.hashes[relative], hash, `${relative} differs from the approved v1 freeze`);
    }
    console.log(`Verified v1 freeze: ${targets.length} contracts.`);
  }
}
console.log(`Validated OpenAPI 3.1, ${Object.keys(schemas).length} DTO schemas and ${seen.size} operations; ${check ? "no drift" : freeze ? "generated files current" : "generated SDK/types"}.`);
