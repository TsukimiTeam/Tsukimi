import assert from "node:assert/strict";
import test from "node:test";
import { ApiError, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";

const unsupported = [
  ["runtime.systemInstall", "system_package_installation_requires_separate_authorization_and_is_not_implemented"],
  ["runtime.customRoot", "private_default_runtime_root_only"],
  ["runtime.fonts", "managed_font_catalog_and_fontconfig_not_verified"],
  ["runtime.unixManaged", "native_linux_macos_archives_and_health_not_verified"],
  ["network.credentials", "persistent_proxy_secret_store_not_integrated"],
  ["tasks.pause", "cancel_and_retry_can_resume_verified_partial_downloads"],
  ["dependencies.apply", "project_lifecycle_scripts_and_native_addon_builds_not_implemented"],
];

test("explicit capability scenarios distinguish native IPC from HTTP without simulating runtime execution", async () => {
  for (const actor of ["local", "admin", "viewer"]) {
    const reply = { items: [
      actor === "local" ? { id: "runtime.register", status: "available" }
        : { id: "runtime.register", status: "unsupported", reason: "requires_authenticated_current_user_ipc" },
      ...unsupported.map(([id, reason]) => ({ id, status: "unsupported", reason })),
    ] };
    const client = new TsukimiClient(createDevelopmentMock("test", [{ method: "GET", path: "/api/v1/capabilities", reply }]));
    const observed = await client.capabilities();
    assert.deepEqual(observed, reply);
    assert.equal(observed.items.find((item) => item.id === "runtime.register").status, actor === "local" ? "available" : "unsupported");
    assert.ok(observed.items.filter((item) => item.status !== "available").every((item) => item.reason.length > 0));
  }
  for (const status of ["planned", "unsupported"]) {
    for (const reason of [{}, { reason: "" }]) {
      assert.throws(() => createDevelopmentMock("test", [{ method: "GET", path: "/api/v1/capabilities",
        reply: { items: [{ id: "runtime.register", status, ...reason }] } }]), /reason/);
    }
  }
});

test("HTTP external-runtime operations preserve explicit local-authorization failures", async () => {
  const taskId = "c".repeat(32);
  const runtimeId = "d".repeat(32);
  const failure = { code: "LOCAL_AUTHORIZATION_REQUIRED", message: "This explicit HTTP scenario cannot execute an external runtime",
    detail: null, retryable: false, suggestedActions: [], requestId: "local-permission-contract" };
  const routes = ["/api/v1/runtimes/register", `/api/v1/runtimes/${runtimeId}/health`, `/api/v1/tasks/${taskId}/retry`];
  const client = new TsukimiClient(createDevelopmentMock("test", routes.map((path) => ({ method: "POST", path,
    error: { status: 403, body: failure } })), { hostPlatform: "windows" }));
  const denied = (error) => error instanceof ApiError && error.status === 403 && error.body.code === "LOCAL_AUTHORIZATION_REQUIRED";
  await assert.rejects(client.registerRuntime({ provider: "node", ownership: "custom", executablePath: "C:\\contract-scene\\node.exe", confirmed: true }, "local-register"), denied);
  await assert.rejects(client.checkRuntimeHealth(runtimeId, { confirmed: true }, "local-health"), denied);
  await assert.rejects(client.retryTask(taskId, {}, "local-retry"), denied);
});
