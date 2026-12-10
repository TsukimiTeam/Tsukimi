import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { ApiError, TsukimiClient } from "../../packages/sdk/dist/index.js";

const direct = { proxy: { mode: "direct", endpoint: null }, sourcePolicy: "officialFirst", sourceProxies: {}, sourcePolicies: {}, sourceOverrides: {} };
const configuration = { manager: direct, runtime: { ...direct, sourcePolicy: "auto" } };
const unavailable = { code: "TASK_EXECUTOR_UNAVAILABLE", message: "The explicit contract scenario does not contact any target",
  detail: null, retryable: false, suggestedActions: ["use-real-service"], requestId: "network-contract" };
const manual = (url, credentialId = null) => ({ proxy: { mode: "manual", endpoint: { url, credentialId } }, sourcePolicy: "officialFirst" });

test("network configuration separates scopes, restricts source keys and rejects inline proxy credentials", async () => {
  const ajv = new Ajv2020({ strict: true });
  const schema = JSON.parse(await readFile(new URL("../../schemas/network.schema.json", import.meta.url), "utf8"));
  const validate = ajv.compile(schema);
  assert.ok(validate(configuration), ajv.errorsText(validate.errors));
  assert.ok(validate({ manager: manual("http://127.0.0.1:7890", "separate-credential"), runtime: direct }));
  for (const manager of [
    manual("http://user:password@127.0.0.1:7890"), manual("http://127.0.0.1:7890/path"), manual("http://127.0.0.1:7890?token=x"),
    manual("http://127.0.0.1:7890#fragment"), manual("file:///local"), manual("http://127.0.0.1:7890", "bad credential"),
    { ...direct, proxy: { mode: "manual" } }, { ...direct, proxy: { mode: "direct", endpoint: { url: "http://127.0.0.1:7890" } } },
    { ...direct, sourceProxies: { unknown: { mode: "direct" } } }, { ...direct, sourcePolicies: { node: "unchecked" } },
  ]) assert.equal(validate({ manager, runtime: direct }), false, JSON.stringify(manager));
  assert.equal(validate({ manager: direct }), false);
  assert.equal(validate({ ...configuration, password: "forbidden" }), false);
});

test("network Mock additionally parses proxy URLs and checks UTF-8 bytes without changing global environment", async () => {
  const before = process.env.PATH;
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "GET", path: "/api/v1/network/settings", reply: configuration },
    { method: "PUT", path: "/api/v1/network/settings", reply: configuration },
  ]));
  assert.deepEqual(await client.networkSettings(), configuration);
  for (const url of ["http://127.0.0.1:7890", "https://127.0.0.1:7890/", "socks5://127.0.0.1:7890", "socks5h://127.0.0.1:7890"]) {
    assert.deepEqual(await client.updateNetworkSettings({ manager: manual(url), runtime: direct }, "proxy-scenario"), configuration);
  }
  await assert.rejects(client.updateNetworkSettings({ manager: manual("http://127.0.0.1:99999"), runtime: direct }, "invalid-port"), /validProxyUrl/);
  await assert.rejects(client.updateNetworkSettings({ manager: manual("http://" + "月".repeat(700) + ".test"), runtime: direct }, "byte-limit"), /maxUtf8Bytes/);
  assert.equal(process.env.PATH, before);
});

test("network probes only accept source categories and can explicitly report unpublished sources", async () => {
  const client = new TsukimiClient(createDevelopmentMock("test", [{ method: "POST", path: "/api/v1/network/probe", error: { status: 503, body: unavailable } }]));
  await assert.rejects(client.probeNetwork({ source: "node" }, "no-network"), (error) => error instanceof ApiError && error.body.code === unavailable.code);
  for (const body of [{ source: "unknown" }, { source: "node", target: "https://nodejs.org/dist/index.json" },
    { source: "node", proxy: { mode: "direct" } }, { source: "node", confirmed: true }]) {
    await assert.rejects(client.probeNetwork(body, "source-only"), /violates NetworkProbeInput/);
  }
  const unpublished = new TsukimiClient(createDevelopmentMock("test", [{ method: "POST", path: "/api/v1/network/probe",
    error: { status: 422, body: { ...unavailable, code: "SOURCE_NOT_CONFIGURED" } } }]));
  for (const source of ["bridge", "manager"]) {
    await assert.rejects(unpublished.probeNetwork({ source }, "no-invented-source"), (error) => error instanceof ApiError && error.status === 422 && error.body.code === "SOURCE_NOT_CONFIGURED");
  }
});

test("configured artifact sources preserve provenance and enforce HTTPS, category, count and byte limits", async () => {
  const ajv = new Ajv2020({ strict: true });
  const validate = ajv.compile(JSON.parse(await readFile(new URL("../../schemas/network.schema.json", import.meta.url), "utf8")));
  const override = { url: "https://mirror.example.test/pinned/archive.zip", kind: "mirror" };
  const settings = (sources) => ({ manager: { ...direct, sourceOverrides: { node: sources } }, runtime: direct });
  assert.ok(validate(settings([override, { ...override, kind: "custom" }])));
  assert.ok(validate(settings([])));
  for (const source of [
    { ...override, kind: "official" }, { ...override, kind: "unverified" },
    { ...override, url: "http://mirror.example.test/archive" },
    { ...override, url: "https://user:secret@mirror.example.test/archive" },
    { ...override, url: "https://mirror.example.test/archive?token=secret" },
    { ...override, url: "https://mirror.example.test/archive#fragment" },
    { ...override, command: "unexpected" },
  ]) assert.equal(validate(settings([source])), false);
  assert.equal(validate(settings(Array.from({ length: 9 }, () => override))), false);
  assert.equal(validate({ manager: { ...direct, sourceOverrides: { unknown: [override] } }, runtime: direct }), false);
  const client = new TsukimiClient(createDevelopmentMock("test", [{ method: "PUT", path: "/api/v1/network/settings", reply: configuration }]));
  assert.deepEqual(await client.updateNetworkSettings(settings([override]), "source-overrides"), configuration);
  await assert.rejects(client.updateNetworkSettings(settings([{ ...override, url: "https://mirror.example.test:99999/archive" }]), "invalid-artifact-port"), /validArtifactUrl/);
  await assert.rejects(client.updateNetworkSettings(settings([{ ...override, url: "https://mirror.example.test/" + "月".repeat(2800) }]), "artifact-byte-limit"), /maxUtf8Bytes/);
});
