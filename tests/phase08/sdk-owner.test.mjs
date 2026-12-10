import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { lstat, mkdtemp, readFile, realpath, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, dirname, isAbsolute, join } from "node:path";
import { createInterface } from "node:readline";
import test from "node:test";
import { ApiError, HttpTransport, RequestAbortedError, TsukimiClient, watchEvents, withRequestOptions } from "../../packages/sdk/dist/index.js";

const executable = process.env.TSUKIMI_PHASE08_SERVER;
const runPrefix = "tsukimi-phase08-sdk-";

async function startOwner(context, binary) {
  assert.ok(isAbsolute(binary), "TSUKIMI_PHASE08_SERVER must be an absolute path to a local owner binary");
  const base = await realpath(tmpdir());
  const run = await mkdtemp(join(base, runPrefix));
  const data = join(run, "月见 data");
  const child = spawn(binary, ["--data-dir", data, "--host", "127.0.0.1", "--port", "0"], {
    windowsHide: true, stdio: ["ignore", "pipe", "ignore"],
  });
  const closed = new Promise((resolve) => child.once("close", resolve));
  context.after(async () => {
    if (child.pid !== undefined && child.exitCode === null && child.signalCode === null) child.kill();
    await closed;
    const actual = await realpath(run);
    assert.ok(actual === run && dirname(actual) === base && basename(actual).startsWith(runPrefix) && !(await lstat(run)).isSymbolicLink());
    await rm(run, { recursive: true, maxRetries: 8, retryDelay: 100 });
  });
  const ready = Promise.withResolvers();
  child.once("error", ready.reject);
  child.once("exit", (code) => ready.reject(new Error(`Owned server exited before readiness: ${code}`)));
  createInterface({ input: child.stdout }).on("line", (line) => {
    const match = /^listening=(http:\/\/127\.0\.0\.1:[1-9][0-9]{0,4})$/.exec(line);
    if (match) ready.resolve(match[1]);
  });
  const timer = setTimeout(() => ready.reject(new Error("Owned server readiness timed out")), 15000);
  const origin = await ready.promise.finally(() => clearTimeout(timer));
  const token = (await readFile(join(data, "bootstrap.secret"), "utf8")).trim();
  return { origin, token };
}

async function update(updates, kind) {
  const result = await updates.next();
  assert.equal(result.done, false);
  assert.equal(result.value.kind, kind);
  return result.value;
}

test("real Rust loopback owner: abandoned write receipt, filtered cursor, reconnect and resnapshot", {
  skip: executable ? false : "set TSUKIMI_PHASE08_SERVER to an absolute path to the built Rust Server",
  timeout: 30000,
}, async (context) => {
  const { origin, token } = await startOwner(context, executable);
  const secret = randomBytes(24).toString("base64url");
  const abandon = new AbortController();
  const stop = new AbortController();
  context.after(() => stop.abort());
  let abandonWrite = false;
  let dropPage = false;
  let invalidCursor = false;
  let committedStatus;
  let droppedStatus;
  let invalidStatus;
  const reads = [];
  const writes = [];
  const transport = new HttpTransport({ baseUrl: origin, timeoutMs: 5000, fetch: async (url, init) => {
    const isEventPage = url.pathname === "/api/v1/events";
    if (isEventPage) reads.push(url.searchParams.get("after"));
    if (init.method !== "GET") writes.push([init.method, url.pathname]);
    if (isEventPage && invalidCursor) {
      invalidCursor = false;
      const future = new URL(url);
      future.searchParams.set("after", String(Number.MAX_SAFE_INTEGER));
      const response = await fetch(future, init);
      invalidStatus = response.status;
      return response;
    }
    const response = await fetch(url, init);
    if (isEventPage && dropPage) {
      dropPage = false;
      droppedStatus = response.status;
      await response.body?.cancel();
      throw new Error("fixture discarded a real server reply");
    }
    if (abandonWrite && init.method === "PUT" && url.pathname === "/api/v1/settings") {
      abandonWrite = false;
      committedStatus = response.status;
      abandon.abort();
    }
    return response;
  } });
  const admin = new TsukimiClient(transport);
  const viewerTransport = new HttpTransport({ baseUrl: origin });
  const viewer = new TsukimiClient(viewerTransport);
  assert.equal((await admin.setup({ token, password: secret })).role, "admin");
  assert.equal((await viewer.login({ password: secret, readOnly: true })).role, "viewer");
  await assert.rejects(viewer.updateSettings({ theme: "dark" }, "phase08-viewer-denied"),
    (error) => error instanceof ApiError && error.status === 403);
  const options = { signal: stop.signal, pollIntervalMs: 50, pageSize: 2 };
  const adminUpdates = watchEvents(transport, { kind: "local" }, options);
  const viewerUpdates = watchEvents(viewerTransport, { kind: "local" }, options);
  const initial = await update(adminUpdates, "snapshot");
  const viewerInitial = await update(viewerUpdates, "snapshot");
  assert.equal(viewerInitial.snapshot.settings, null);
  assert.equal(viewerInitial.cursor.position, initial.cursor.position);
  const theme = initial.snapshot.settings.theme === "dark" ? "light" : "dark";
  const abandoningClient = new TsukimiClient(withRequestOptions(transport, { signal: abandon.signal }));
  abandonWrite = true;
  await assert.rejects(abandoningClient.updateSettings({ theme }, "phase08-abandoned-write"),
    (error) => error instanceof RequestAbortedError && error.dispatched && error.reason === "aborted");
  assert.equal(committedStatus, 200);
  assert.equal((await admin.settings()).theme, theme);
  assert.deepEqual(writes, [["POST", "/api/v1/auth/setup"], ["PUT", "/api/v1/settings"]]);
  const viewerPage = await update(viewerUpdates, "events");
  assert.deepEqual(viewerPage.items, []);
  assert.ok(viewerPage.cursor.position > viewerInitial.cursor.position);
  dropPage = true;
  assert.equal((await update(adminUpdates, "reconnecting")).attempt, 1);
  const recovered = await update(adminUpdates, "events");
  assert.equal(droppedStatus, 200);
  assert.deepEqual(reads, Array(2).fill(String(initial.cursor.position)));
  assert.deepEqual(recovered.items.map(({ type }) => type), ["settings.updated"]);
  assert.equal(recovered.cursor.position, viewerPage.cursor.position);
  invalidCursor = true;
  assert.equal((await update(adminUpdates, "resync")).reason, "cursorInvalid");
  assert.equal(invalidStatus, 409);
  const fresh = await update(adminUpdates, "snapshot");
  assert.equal(fresh.snapshot.settings.theme, theme);
  assert.deepEqual(fresh.cursor, recovered.cursor);
  stop.abort();
  assert.equal((await adminUpdates.next()).done, true);
  assert.equal((await viewerUpdates.next()).done, true);
  context.diagnostic("Real owner: committed HTTP 200 read back after abandonment; viewer 403 and filtered page; injected reply discard recovered from the same cursor; real 409 led to a fresh snapshot.");
});
