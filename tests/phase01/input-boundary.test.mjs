import assert from "node:assert/strict";
import test from "node:test";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { TsukimiClient } from "../../packages/sdk/dist/index.js";

const session = { csrfToken: "contract-only", expiresAt: 2_000_000_000, role: "admin" };
const instance = { id: "5".repeat(32), index: 1, name: "月见", framework: "custom", projectPath: "/contract-only",
  overrides: {}, effectiveSettings: null, desiredState: "stopped", observedState: "unknown", bridgeConnectivity: "unavailable", createdAt: 1 };
const scenario = { method: "POST", path: "/api/v1/instances", reply: instance };
const input = { name: instance.name, framework: instance.framework, projectPath: instance.projectPath };

test("development passwords enforce Unicode setup length and UTF-8 bytes without changing login minimum", async () => {
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "POST", path: "/api/v1/auth/setup", reply: session },
    { method: "POST", path: "/api/v1/auth/login", reply: session },
  ]));
  for (const password of ["月".repeat(12), "🌙".repeat(12), "🌙".repeat(64), "月".repeat(85) + "x"]) {
    assert.deepEqual(await client.setup({ token: "contract-only", password }), session);
    assert.deepEqual(await client.login({ password }), session);
  }
  for (const password of ["月".repeat(11), "🌙".repeat(11), ""]) {
    await assert.rejects(client.setup({ token: "contract-only", password }), /violates SetupRequest/);
    assert.deepEqual(await client.login({ password }), session);
  }
  for (const password of ["月".repeat(86), "🌙".repeat(65), "月".repeat(85) + "xx"]) {
    await assert.rejects(client.setup({ token: "contract-only", password }), /maxUtf8Bytes/);
    await assert.rejects(client.login({ password }), /maxUtf8Bytes/);
  }
});

test("instance registration rejects blank names, controls and oversized UTF-8 fields", async () => {
  const client = new TsukimiClient(createDevelopmentMock("test", [scenario], { hostPlatform: "unix" }));
  for (const [field, value] of [["name", "月".repeat(40)], ["name", "🌙".repeat(30)], ["name", "\ufeff"],
    ["framework", "月".repeat(21) + "x"], ["framework", " "], ["projectPath", "/" + "月".repeat(1365)]]) {
    assert.deepEqual(await client.registerInstance({ ...input, [field]: value }, "valid-input"), instance);
  }
  for (const [field, value] of [["name", "月".repeat(40) + "x"], ["name", "🌙".repeat(31)],
    ["framework", "月".repeat(22)], ["projectPath", "/" + "月".repeat(1365) + "x"]]) {
    await assert.rejects(client.registerInstance({ ...input, [field]: value }, "oversized-input"), /maxUtf8Bytes/);
  }
  for (const name of ["", " ", "\u00a0\u1680\u2000\u2028\u2029\u202f\u205f\u3000"]) {
    await assert.rejects(client.registerInstance({ ...input, name }, "blank-name"), /violates InstanceInput/);
  }
  for (const field of ["name", "framework", "projectPath"]) {
    for (const control of ["\0", "\n", "\u007f", "\u0085", "\u009f"]) {
      await assert.rejects(client.registerInstance({ ...input, [field]: input[field] + control }, "control"), /violates InstanceInput/);
    }
  }
});

test("instance registration requires a declared host and native absolute project paths", async () => {
  for (const [platform, accepted, rejected] of [
    ["windows", ["C:\\月见\\实例", "D:/project", "\\\\server\\share\\project", "\\\\?\\C:\\project"],
      ["project", "C:project", "\\project", "/project", "\\\\server", "\\\\?\\C:project"]],
    ["unix", ["/月见/实例", "/", "/contract/../only"], ["project", "C:\\project", "\\project"]],
  ]) {
    const client = new TsukimiClient(createDevelopmentMock("test", [scenario], { hostPlatform: platform }));
    for (const projectPath of accepted) assert.deepEqual(await client.registerInstance({ ...input, projectPath }, "native-path"), instance);
    for (const projectPath of rejected) await assert.rejects(client.registerInstance({ ...input, projectPath }, "invalid-path"), /nativeAbsolutePath/);
  }
  const unspecified = new TsukimiClient(createDevelopmentMock("test", [scenario]));
  for (const projectPath of ["relative", "/project", "C:\\project"]) {
    await assert.rejects(unspecified.registerInstance({ ...input, projectPath }, "unknown-platform"), /nativeAbsolutePath/);
  }
});
