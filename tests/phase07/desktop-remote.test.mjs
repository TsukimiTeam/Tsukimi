import assert from "node:assert/strict";
import test from "node:test";
import { DesktopRemoteTransport, listDesktopRemoteHosts } from "../../packages/sdk/dist/desktop-remote.js";

const firstId = "1".repeat(32);
const secondId = "2".repeat(32);
const metadata = (hostId, role) => ({ hostId, protocolVersion: 1, version: "0.1.0", role, capabilities: [] });
const snapshot = { method: "GET", path: "/api/v1/remote/snapshot" };

test("desktop remote SDK never forwards a URL, path or credential-bearing session response", async () => {
  const calls = [];
  const invoke = async (command, { action }) => {
    calls.push({ command, action: action.operation });
    assert.equal(command, "remote_host_request");
    if (action.operation === "list") return { items: [] };
    if (action.operation === "login") {
      assert.equal(action.host, "alpha");
      return metadata(firstId, "operator");
    }
    throw new Error("unexpected SDK command");
  };
  assert.deepEqual(await listDesktopRemoteHosts(invoke), []);
  const selected = new DesktopRemoteTransport(invoke, "alpha");
  await assert.rejects(selected.request({ method: "GET", path: "https://127.0.0.1/api/v1/remote/host" }), { code: "REMOTE_OPERATION_UNSUPPORTED" });
  await assert.rejects(selected.request({ method: "POST", path: "/api/v1/auth/login", body: {} }), { code: "REMOTE_OPERATION_UNSUPPORTED" });
  await assert.rejects(selected.request({ method: "GET", path: "/api/v1/instances" }), { code: "REMOTE_OPERATION_UNSUPPORTED" });
  await assert.rejects(selected.request({ method: "POST", path: "/api/v1/remote/instances/1/files/list", body: {} }), { code: "REMOTE_OPERATION_UNSUPPORTED" });
  const connected = await selected.login({ password: "unit test input", username: "reader" });
  assert.deepEqual(connected, metadata(firstId, "operator"));
  assert.deepEqual(calls.map(({ action }) => action), ["list", "login"]);
});

test("desktop remote SDK binds same-valued cursors to the selected host and permits filtered gaps", async () => {
  const invoke = async (_command, { action }) => {
    const hostId = action.host === "alpha" ? firstId : secondId;
    if (action.operation === "snapshot") return { hostId, items: [], cursor: 3 };
    assert.deepEqual(action, { operation: "events", host: "beta", hostId: secondId, after: 3, limit: 5 });
    return { hostId, cursor: 8, items: [], hasMore: true };
  };
  const alpha = new DesktopRemoteTransport(invoke, "alpha");
  const beta = new DesktopRemoteTransport(invoke, "beta");
  await alpha.request(snapshot);
  await beta.request(snapshot);
  await assert.rejects(beta.poll(alpha.cursor), { code: "REMOTE_CURSOR_HOST_MISMATCH" });
  await assert.rejects(beta.request({ method: "GET", path: "/api/v1/remote/events?after=3&after=4" }), { code: "REMOTE_INVALID_CURSOR" });
  const page = await beta.request({ method: "GET", path: "/api/v1/remote/events?after=3&limit=5" });
  assert.deepEqual(page, { hostId: secondId, cursor: 8, items: [], hasMore: true });
  assert.equal(alpha.cursor.position, 3);
  assert.equal(beta.cursor.position, 8);
});

test("desktop remote SDK retains a cursor on transient outage and clears it on lost authorization", async () => {
  const outcomes = ["offline", "online", "unauthorized"];
  const invoke = async (_command, { action }) => {
    if (action.operation === "snapshot") return { hostId: firstId, items: [], cursor: 9 };
    switch (outcomes.shift()) {
      case "offline": throw { code: "REMOTE_CONNECTION_FAILED", status: null, retryable: true };
      case "online": return { hostId: firstId, items: [], cursor: 10, hasMore: false };
      case "unauthorized": throw { code: "REMOTE_AUTHENTICATION_REQUIRED", status: 401, retryable: false };
      default: throw new Error("unexpected SDK action");
    }
  };
  const selected = new DesktopRemoteTransport(invoke, "alpha");
  await selected.request(snapshot);
  const cursor = selected.cursor;
  await assert.rejects(selected.poll(cursor), { code: "REMOTE_CONNECTION_FAILED", retryable: true });
  assert.equal(selected.cursor, cursor);
  await selected.poll(cursor);
  assert.equal(selected.cursor.position, 10);
  await assert.rejects(selected.poll(selected.cursor), { code: "REMOTE_AUTHENTICATION_REQUIRED", status: 401 });
  assert.equal(selected.cursor, undefined);
});

test("desktop remote SDK handles identity change without reusing a cursor", async () => {
  const invoke = async (_command, { action }) => action.operation === "snapshot"
    ? { hostId: firstId, items: [], cursor: 2 }
    : metadata(secondId, "viewer");
  const selected = new DesktopRemoteTransport(invoke, "alpha");
  await selected.request(snapshot);
  await assert.rejects(selected.request({ method: "GET", path: "/api/v1/remote/host" }), { code: "REMOTE_HOST_MISMATCH" });
  assert.equal(selected.cursor, undefined);
});
