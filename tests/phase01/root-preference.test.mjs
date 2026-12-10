import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { TsukimiClient } from "../../packages/sdk/dist/index.js";

const rejected = ["../escape", "path//child", "AUX", "\\\\host\\share",
  "", ".", "..", "ok/../escape", "ok\\..\\escape", "./relative", "C:relative", "\\\\?\\C:\\data",
  "\\\\.\\PIPE\\manager", "//host/share", "\0path", "one\nsecond", "last\n", "file:stream", "trailing.",
  "trailing ", "COM1.txt", "folder/nUl.txt", "LPT9", "path/child//", "a\u007fb", "a\u0085b", "a|b", "a?b", "a*b"];
const relative = [null, "runtimes", "运行 环境/node", "月见/运行环境", "托管\\实例", "managed/instances/", "COM10", "console.log"];
const settings = { schemaVersion: 1, revision: 1, locale: "zh-CN", theme: "system", onboardingComplete: false,
  installStrategy: "hybrid", runtimeMode: "managed", runtimeRoot: null, projectRoot: null, dataRoot: null };
const scenario = { method: "PUT", path: "/api/v1/settings", reply: settings };

test("shared RootPreference rejects the Rust lexical failures in all settings and override fields", async () => {
  const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
  const ajv = new Ajv2020({ strict: true });
  const rootValidator = ajv.compile(standaloneSchema(api, "RootPreference"));
  for (const value of rejected) assert.equal(rootValidator(value), false, `Accepted ${JSON.stringify(value)}`);
  for (const value of [...relative, "C:\\月见 数据\\运行", "D:/", "D://", "/var/tmp/月见", "/"]) {
    assert.ok(rootValidator(value), `Rejected ${JSON.stringify(value)}: ${ajv.errorsText(rootValidator.errors)}`);
  }
  for (const name of ["Settings", "SettingsPatch", "InstanceOverrides"]) {
    const validate = ajv.compile(standaloneSchema(api, name));
    for (const field of ["runtimeRoot", "projectRoot", "dataRoot"]) {
      const base = name === "Settings" ? settings : {};
      for (const value of rejected) assert.equal(validate({ ...base, [field]: value }), false, `${name}.${field}`);
      for (const value of relative) assert.ok(validate({ ...base, [field]: value }), `${name}.${field}`);
    }
  }
});

test("development mock rejects invalid roots and requires an explicit owning platform for absolute preferences", async () => {
  for (const options of [{}, { hostPlatform: "windows" }, { hostPlatform: "unix" }]) {
    const client = new TsukimiClient(createDevelopmentMock("test", [scenario], options));
    for (const field of ["runtimeRoot", "projectRoot", "dataRoot"]) {
      for (const value of rejected) await assert.rejects(client.updateSettings({ [field]: value }, "invalid-root"), /violates SettingsPatch/);
      for (const value of relative) assert.deepEqual(await client.updateSettings({ [field]: value }, "valid-root"), settings);
    }
    for (const value of ["../escape", "path//child", "AUX", "\\\\host\\share"]) {
      assert.throws(() => createDevelopmentMock("test", [{ ...scenario, reply: { ...settings, runtimeRoot: value } }], options), /violates Settings/);
    }
  }
  for (const [platform, supported, foreign] of [["windows", "C:\\管理目录\\月见", "/var/tmp/月见"], ["unix", "/var/tmp/月见", "C:\\管理目录\\月见"]]) {
    const client = new TsukimiClient(createDevelopmentMock("test", [scenario], { hostPlatform: platform }));
    assert.deepEqual(await client.updateSettings({ runtimeRoot: supported }, "own-host"), settings);
    await assert.rejects(client.updateSettings({ runtimeRoot: foreign }, "foreign-host"), /violates SettingsPatch/);
    assert.throws(() => createDevelopmentMock("test", [{ ...scenario, reply: { ...settings, runtimeRoot: foreign } }], { hostPlatform: platform }), /violates Settings/);
    const unspecified = new TsukimiClient(createDevelopmentMock("test", [scenario]));
    await assert.rejects(unspecified.updateSettings({ runtimeRoot: supported }, "unknown-host"), /hostPlatform=relative-only/);
  }
  assert.throws(() => createDevelopmentMock("test", [scenario], { hostPlatform: "unspecified" }), /Unknown/);
});

test("development mock enforces UTF-8 byte limits and root rules inside nested instance contracts", async () => {
  const instance = { id: "5".repeat(32), index: 1, name: "月见", framework: "custom", projectPath: "/contract-only",
    overrides: {}, effectiveSettings: settings, desiredState: "stopped", observedState: "unknown", bridgeConnectivity: "unavailable", createdAt: 1 };
  const input = { name: "月见", framework: "custom", projectPath: "/contract-only" };
  const client = new TsukimiClient(createDevelopmentMock("test", [scenario, { method: "POST", path: "/api/v1/instances", reply: instance }], { hostPlatform: "unix" }));
  await client.updateSettings({ runtimeRoot: "月".repeat(1365) }, "4095-bytes");
  await assert.rejects(client.updateSettings({ runtimeRoot: "月".repeat(1366) }, "4098-bytes"), /maxUtf8Bytes/);
  await client.registerInstance({ ...input, overrides: { runtimeRoot: "月见/实例" } }, "valid-override");
  for (const value of ["../escape", "path//child", "AUX", "\\\\host\\share", "月".repeat(1366)]) {
    await assert.rejects(client.registerInstance({ ...input, overrides: { runtimeRoot: value } }, "invalid-override"), /violates InstanceInput/);
    assert.throws(() => createDevelopmentMock("test", [{ method: "GET", path: "/api/v1/instances", reply: {
      items: [{ ...instance, effectiveSettings: { ...settings, runtimeRoot: value } }], cursor: 1, hasMore: false,
    } }]), /violates InstancePage/);
  }
});
